//! Model backend abstraction (Official Gemini REST API / Gemini CLI / Antigravity CLI / Local OpenAI),
//! quota auto-fallback, rate limiting, token accounting, and automatic context compaction.
//!
//! Strictly complies with Google Terms of Service:
//! - Only invokes Google's official documented Gemini REST API (`GEMINI_API_KEY`), official installed
//!   CLI binaries (`gemini`, `agy`), or user-configured local OpenAI APIs.
//! - Zero OAuth token extraction or private API hooking.

pub mod antigravity_cli;
pub mod compaction;
pub mod fallback;
pub mod gemini_api;
pub mod gemini_cli;
pub mod openai_compat;

use serde::{Deserialize, Serialize};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::mpsc;

pub use antigravity_cli::{resolved_agy_path, AntigravityCliBackend, ANTIGRAVITY_CLI_HINT};
pub use compaction::{CompactionResult, ContextManager, DEFAULT_COMPACTION_THRESHOLD};
pub use fallback::{FallbackRoute, QuotaFallbackChain};
pub use gemini_api::{
    probe_gemini_api_key, GeminiDirectApiBackend, GEMINI_MODELS_PROBE_URL, GEMINI_OPENAI_COMPAT_URL,
};
pub use gemini_cli::{
    find_node_bin_dir, has_configured_gemini_auth, probe_gemini_auth_status, resolved_gemini_path,
    GeminiAuthStatus, GeminiCliBackend, GEMINI_CLI_INSTALL_CMD,
};
pub use openai_compat::{
    resolve_chat_completions_endpoint, OpenAiCompatBackend, OpenAiCompatConfig,
};

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("Gemini CLI not found. Install with: {install_cmd}")]
    GeminiCliNotFound { install_cmd: String },
    #[error("Antigravity CLI (`agy`) not found in PATH")]
    AntigravityCliNotFound,
    #[error("rate limit exceeded (429); retry after {retry_after_ms} ms")]
    RateLimited { retry_after_ms: u64 },
    #[error("request timed out")]
    TimedOut,
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("authentication failed (HTTP {status}): {detail}. Check the API key configured for this endpoint.")]
    AuthFailed { status: u16, detail: String },
    #[error("process execution failed: {0}")]
    Process(String),
    #[error("request cancelled by user")]
    Cancelled,
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

impl BackendError {
    /// Returns true if this error is eligible for automatic quota fallback.
    pub fn is_fallback_eligible(&self) -> bool {
        match self {
            BackendError::RateLimited { .. }
            | BackendError::TimedOut
            | BackendError::GeminiCliNotFound { .. }
            | BackendError::AntigravityCliNotFound => true,
            BackendError::Process(msg) => {
                let lower = msg.to_ascii_lowercase();
                lower.contains("429")
                    || lower.contains("quota")
                    || lower.contains("rate limit")
                    || lower.contains("timeout")
                    || lower.contains("resource_exhausted")
            }
            BackendError::Http(e) => {
                e.is_timeout() || e.status().is_some_and(|s| s.as_u16() == 429)
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackendKind {
    GeminiCli,
    AntigravityCli,
    LocalOpenAi,
}

impl BackendKind {
    pub fn short_label(self) -> &'static str {
        match self {
            BackendKind::GeminiCli => "Gemini CLI",
            BackendKind::AntigravityCli => "Antigravity (agy)",
            BackendKind::LocalOpenAi => "Local LLM",
        }
    }

    pub fn next(self) -> Self {
        match self {
            BackendKind::GeminiCli => BackendKind::AntigravityCli,
            BackendKind::AntigravityCli => BackendKind::LocalOpenAi,
            BackendKind::LocalOpenAi => BackendKind::GeminiCli,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: MessageRole::System,
            content: content.into(),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: MessageRole::User,
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: MessageRole::Assistant,
            content: content.into(),
        }
    }

    pub fn tool(content: impl Into<String>) -> Self {
        Self {
            role: MessageRole::Tool,
            content: content.into(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub messages: Vec<ChatMessage>,
    pub model: Option<String>,
    pub working_dir: Option<PathBuf>,
    pub context_limit: u64,
    pub attachments: Vec<PathBuf>,
    #[serde(default)]
    pub auto_edit: bool,
    #[serde(default)]
    pub gemini_api_key: Option<String>,
}

impl std::fmt::Debug for ChatRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let api_key_debug = self.gemini_api_key.as_ref().map(|_| "[REDACTED]");
        f.debug_struct("ChatRequest")
            .field("messages", &self.messages)
            .field("model", &self.model)
            .field("working_dir", &self.working_dir)
            .field("context_limit", &self.context_limit)
            .field("attachments", &self.attachments)
            .field("auto_edit", &self.auto_edit)
            .field("gemini_api_key", &api_key_debug)
            .finish()
    }
}

impl ChatRequest {
    pub fn new(messages: Vec<ChatMessage>, context_limit: u64) -> Self {
        Self {
            messages,
            model: None,
            working_dir: None,
            context_limit,
            attachments: Vec::new(),
            auto_edit: false,
            gemini_api_key: None,
        }
    }
}

/// Streaming events emitted by any `ModelBackend`.
#[derive(Debug, Clone)]
pub enum StreamEvent {
    TextDelta(String),
    ToolCall {
        id: String,
        name: String,
        arguments: serde_json::Value,
    },
    TokenUsage {
        input_tokens: u64,
        output_tokens: u64,
        context_limit: u64,
    },
    CompactionNotice {
        before_tokens: u64,
        after_tokens: u64,
        summary: String,
    },
    FallbackNotice {
        from: String,
        to: String,
        reason: String,
    },
    Done,
    Error(String),
}

pub type BackendFuture<'a> = Pin<Box<dyn Future<Output = Result<(), BackendError>> + Send + 'a>>;

/// Unified asynchronous streaming interface implemented by all backends.
pub trait ModelBackend: Send + Sync {
    fn name(&self) -> &str;
    fn kind(&self) -> BackendKind;
    fn send_message(
        &self,
        request: ChatRequest,
        tx: mpsc::Sender<StreamEvent>,
        cancel: Arc<AtomicBool>,
    ) -> BackendFuture<'_>;
}

/// Token-bucket rate limiter to prevent burst spamming of CLI or API endpoints.
pub struct TokenBucketRateLimiter {
    capacity: f64,
    refill_per_sec: f64,
    state: Mutex<(f64, Instant)>,
}

impl TokenBucketRateLimiter {
    pub fn new(capacity: f64, refill_per_sec: f64) -> Self {
        Self {
            capacity: capacity.max(1.0),
            refill_per_sec: refill_per_sec.max(0.05),
            state: Mutex::new((capacity.max(1.0), Instant::now())),
        }
    }

    /// Consumes 1 token or returns the required wait duration.
    pub fn try_acquire(&self) -> Result<(), Duration> {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        let now = Instant::now();
        let elapsed = now.duration_since(guard.1).as_secs_f64();
        guard.0 = (guard.0 + elapsed * self.refill_per_sec).min(self.capacity);
        guard.1 = now;

        if guard.0 >= 1.0 {
            guard.0 -= 1.0;
            Ok(())
        } else {
            let needed = (1.0 - guard.0) / self.refill_per_sec;
            Err(Duration::from_secs_f64(needed.max(0.05)))
        }
    }
}

/// Computes bounded exponential backoff duration for retry attempt `attempt` (0-indexed).
pub fn exponential_backoff(attempt: u32, base_ms: u64, max_ms: u64) -> Duration {
    let shift = attempt.min(10);
    let delay = base_ms.saturating_mul(1u64 << shift).min(max_ms);
    Duration::from_millis(delay)
}
