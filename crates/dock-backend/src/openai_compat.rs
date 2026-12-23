use crate::{
    BackendError, BackendFuture, BackendKind, ChatRequest, ContextManager, ModelBackend,
    StreamEvent, TokenBucketRateLimiter,
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

const MAX_ERROR_BODY_BYTES: usize = 4 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiCompatConfig {
    pub base_url: String,
    pub model: String,
    /// Optional API key; local servers (e.g. Rust_NoHalf, llama.cpp, Ollama) may omit it.
    pub api_key: Option<String>,
}

impl Default for OpenAiCompatConfig {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:8080".to_string(),
            model: "local-model".to_string(),
            api_key: None,
        }
    }
}

#[derive(Serialize)]
struct OpenAiPayload<'a> {
    model: &'a str,
    messages: &'a [crate::ChatMessage],
    stream: bool,
}

#[derive(Deserialize)]
struct SseChunk {
    choices: Option<Vec<SseChoice>>,
    usage: Option<SseUsage>,
}

#[derive(Deserialize)]
struct SseChoice {
    delta: Option<SseDelta>,
}

#[derive(Deserialize)]
struct SseDelta {
    content: Option<String>,
}

#[derive(Deserialize)]
struct SseUsage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

/// Polls an `AtomicBool` cancellation flag cleanly for use in `tokio::select!`.
pub(crate) async fn wait_for_cancel(cancel: &AtomicBool) {
    while !cancel.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

/// Reads at most `max_bytes` from an HTTP response body stream (bounded against huge error pages).
pub(crate) async fn read_bounded_error_body(
    response: reqwest::Response,
    max_bytes: usize,
) -> Vec<u8> {
    let mut stream = response.bytes_stream();
    let mut buf = Vec::new();
    while let Some(Ok(chunk)) = stream.next().await {
        let remaining = max_bytes.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        buf.extend_from_slice(&chunk[..take]);
        if buf.len() >= max_bytes {
            break;
        }
    }
    buf
}

/// Parses an HTTP `Retry-After` header (delta-seconds or HTTP-date rejected) into milliseconds.
pub(crate) fn parse_retry_after_header(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let raw = headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim();
    let secs = raw.parse::<u64>().ok()?;
    Some(secs.saturating_mul(1000))
}

/// Extracts a concise error message from an OpenAI/Gemini JSON error payload or raw text snippet.
pub(crate) fn extract_http_error_message(body: &[u8]) -> String {
    if body.is_empty() {
        return String::new();
    }
    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) {
        if let Some(msg) = extract_json_error_str(&json) {
            return truncate_compact(&msg, 400);
        }
    }
    let text = String::from_utf8_lossy(body);
    truncate_compact(&text, 400)
}

fn extract_json_error_str(val: &serde_json::Value) -> Option<String> {
    if let Some(arr) = val.as_array() {
        for item in arr {
            if let Some(found) = extract_json_error_str(item) {
                return Some(found);
            }
        }
        return None;
    }
    let obj = val.as_object()?;
    if let Some(err) = obj.get("error") {
        if let Some(msg) = err.get("message").and_then(|v| v.as_str()) {
            let trimmed = msg.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        if let Some(s) = err.as_str() {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    if let Some(msg) = obj.get("message").and_then(|v| v.as_str()) {
        let trimmed = msg.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn truncate_compact(raw: &str, max_chars: usize) -> String {
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() > max_chars {
        let truncated: String = compact.chars().take(max_chars).collect();
        format!("{truncated}...")
    } else {
        compact
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SseStep {
    Continue,
    Done,
    ReceiverClosed,
}

/// Parses one complete SSE line (after accumulating raw UTF-8 bytes up to `\n`).
async fn process_sse_line(
    line_bytes: &[u8],
    tx: &mpsc::Sender<StreamEvent>,
    prompt_tokens: &mut u64,
    completion_chars: &mut usize,
    reported_output_tokens: &mut Option<u64>,
) -> SseStep {
    let line = String::from_utf8_lossy(line_bytes);
    let trimmed_line = line.trim();
    let Some(data) = trimmed_line.strip_prefix("data:") else {
        return SseStep::Continue;
    };
    let trimmed = data.trim();
    if trimmed == "[DONE]" {
        return SseStep::Done;
    }
    if let Ok(chunk) = serde_json::from_str::<SseChunk>(trimmed) {
        if let Some(usage) = chunk.usage {
            if let Some(p) = usage.prompt_tokens {
                *prompt_tokens = p;
            }
            if let Some(c) = usage.completion_tokens {
                *reported_output_tokens = Some(c);
            }
        }
        if let Some(choices) = chunk.choices {
            for ch in choices {
                if let Some(delta) = ch.delta {
                    if let Some(content) = delta.content {
                        *completion_chars += content.len();
                        if tx.send(StreamEvent::TextDelta(content)).await.is_err() {
                            return SseStep::ReceiverClosed;
                        }
                    }
                }
            }
        }
    }
    SseStep::Continue
}

/// Streams an OpenAI-compatible SSE response using raw byte line accumulation (`\n`-delimited)
/// so multi-byte UTF-8 characters (CJK/emoji) split across TCP packets are never corrupted,
/// and supports immediate cancellation via `tokio::select!`.
pub(crate) async fn stream_openai_sse_response(
    response: reqwest::Response,
    mut prompt_tokens: u64,
    context_limit: u64,
    tx: mpsc::Sender<StreamEvent>,
    cancel: Arc<AtomicBool>,
) -> Result<(), BackendError> {
    let mut stream = response.bytes_stream();
    let mut raw_buf: Vec<u8> = Vec::new();
    let mut completion_chars = 0usize;
    let mut reported_output_tokens: Option<u64> = None;

    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(BackendError::Cancelled);
        }
        let next_item = tokio::select! {
            biased;
            _ = wait_for_cancel(&cancel) => return Err(BackendError::Cancelled),
            item = stream.next() => item,
        };
        let Some(item) = next_item else {
            break;
        };
        let bytes = item?;
        raw_buf.extend_from_slice(&bytes);

        while let Some(idx) = raw_buf.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = raw_buf.drain(..=idx).collect();
            match process_sse_line(
                &line_bytes,
                &tx,
                &mut prompt_tokens,
                &mut completion_chars,
                &mut reported_output_tokens,
            )
            .await
            {
                SseStep::Done => {
                    let output_tokens = reported_output_tokens
                        .unwrap_or_else(|| (completion_chars.div_ceil(4)).max(1) as u64);
                    let _ = tx
                        .send(StreamEvent::TokenUsage {
                            input_tokens: prompt_tokens,
                            output_tokens,
                            context_limit,
                        })
                        .await;
                    let _ = tx.send(StreamEvent::Done).await;
                    return Ok(());
                }
                SseStep::Continue => {}
                SseStep::ReceiverClosed => return Ok(()),
            }
        }
    }

    if !raw_buf.is_empty() {
        let _ = process_sse_line(
            &raw_buf,
            &tx,
            &mut prompt_tokens,
            &mut completion_chars,
            &mut reported_output_tokens,
        )
        .await;
    }

    let output_tokens =
        reported_output_tokens.unwrap_or_else(|| (completion_chars.div_ceil(4)).max(1) as u64);
    let _ = tx
        .send(StreamEvent::TokenUsage {
            input_tokens: prompt_tokens,
            output_tokens,
            context_limit,
        })
        .await;
    let _ = tx.send(StreamEvent::Done).await;
    Ok(())
}

/// Resolves an OpenAI-compatible chat completions endpoint URL cleanly:
/// - If `base_url` already ends with `/chat/completions`, keep as-is.
/// - If it ends with `/v1` or `/openai`, append `/chat/completions`.
/// - Otherwise append `/v1/chat/completions`.
pub fn resolve_chat_completions_endpoint(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") || base.ends_with("/openai") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

/// Local OpenAI-compatible SSE streaming backend (`/v1/chat/completions`).
pub struct OpenAiCompatBackend {
    config: OpenAiCompatConfig,
    client: reqwest::Client,
    rate_limiter: TokenBucketRateLimiter,
}

impl OpenAiCompatBackend {
    pub fn new(config: OpenAiCompatConfig) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            config,
            client,
            rate_limiter: TokenBucketRateLimiter::new(10.0, 2.0),
        }
    }

    fn endpoint(&self) -> String {
        resolve_chat_completions_endpoint(&self.config.base_url)
    }

    fn inject_unreferenced_attachments(request: &mut ChatRequest) {
        if request.attachments.is_empty() {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        let mut missing = Vec::new();
        for p in &request.attachments {
            let raw = p.display().to_string();
            let normalized = raw.replace('\\', "/");
            if !seen.insert(normalized.clone()) {
                continue;
            }
            let already_present = request.messages.iter().any(|m| {
                let has_norm = normalized != raw && m.content.contains(&normalized);
                m.content.contains(&raw) || has_norm
            });
            if !already_present {
                missing.push(raw);
            }
        }
        if missing.is_empty() {
            return;
        }
        let mut header = String::from("[ATTACHMENTS]\n");
        for path in missing {
            header.push_str(&format!("- {path}\n"));
        }
        header.push('\n');
        if let Some(last_user) = request
            .messages
            .iter_mut()
            .rev()
            .find(|m| m.role == crate::MessageRole::User)
        {
            last_user.content = format!("{header}{}", last_user.content);
        } else {
            request.messages.push(crate::ChatMessage::user(header));
        }
    }
}

impl ModelBackend for OpenAiCompatBackend {
    fn name(&self) -> &str {
        "Local OpenAI-Compatible API"
    }

    fn kind(&self) -> BackendKind {
        BackendKind::LocalOpenAi
    }

    fn send_message(
        &self,
        mut request: ChatRequest,
        tx: mpsc::Sender<StreamEvent>,
        cancel: Arc<AtomicBool>,
    ) -> BackendFuture<'_> {
        Box::pin(async move {
            if cancel.load(Ordering::SeqCst) {
                return Err(BackendError::Cancelled);
            }

            if let Err(wait) = self.rate_limiter.try_acquire() {
                tokio::select! {
                    biased;
                    _ = wait_for_cancel(&cancel) => return Err(BackendError::Cancelled),
                    _ = tokio::time::sleep(wait) => {}
                }
            }

            let mut ctx_mgr = ContextManager::new(request.context_limit);
            if let Some(compacted) = ctx_mgr.compact_if_needed(&mut request.messages, 4) {
                let _ = tx
                    .send(StreamEvent::CompactionNotice {
                        before_tokens: compacted.before_tokens,
                        after_tokens: compacted.after_tokens,
                        summary: compacted.summary,
                    })
                    .await;
            }

            Self::inject_unreferenced_attachments(&mut request);

            let model_name = request
                .model
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(&self.config.model);

            let payload = OpenAiPayload {
                model: model_name,
                messages: &request.messages,
                stream: true,
            };

            let mut req_builder = self.client.post(self.endpoint()).json(&payload);
            let mut api_key_for_redact: Option<&str> = None;
            if let Some(ref key) = self.config.api_key {
                let trimmed = key.trim();
                if !trimmed.is_empty() {
                    req_builder = req_builder.bearer_auth(trimmed);
                    api_key_for_redact = Some(trimmed);
                }
            }

            let response = tokio::select! {
                biased;
                _ = wait_for_cancel(&cancel) => return Err(BackendError::Cancelled),
                res = req_builder.send() => res?,
            };

            let status = response.status();
            if !status.is_success() {
                let retry_after_ms = parse_retry_after_header(response.headers());
                let body = read_bounded_error_body(response, MAX_ERROR_BODY_BYTES).await;
                let mut detail = extract_http_error_message(&body);
                if let Some(k) = api_key_for_redact {
                    detail = detail.replace(k, "[REDACTED]");
                }
                let code = status.as_u16();
                let reason = status.canonical_reason().unwrap_or("Error");
                if code == 401 || code == 403 {
                    let safe_detail = if detail.is_empty() {
                        format!("HTTP {code} {reason}")
                    } else {
                        detail
                    };
                    return Err(BackendError::AuthFailed {
                        status: code,
                        detail: safe_detail,
                    });
                }
                let mut msg = if detail.is_empty() {
                    format!("HTTP {code} {reason}")
                } else {
                    format!("HTTP {code} {reason}: {detail}")
                };
                if code == 429 {
                    // Preserve the provider's quota detail while making the retry hint visible;
                    // `is_fallback_eligible()` recognises the `429` text and switches routes.
                    if let Some(ms) = retry_after_ms {
                        msg.push_str(&format!(" (retry after {} ms)", ms));
                    }
                }
                return Err(BackendError::Process(msg));
            }

            let prompt_tokens = ContextManager::estimate_messages_tokens(&request.messages);
            stream_openai_sse_response(response, prompt_tokens, request.context_limit, tx, cancel)
                .await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChatMessage;
    use std::path::PathBuf;

    #[test]
    fn endpoint_join_handles_v1_openai_and_full_paths() {
        assert_eq!(
            resolve_chat_completions_endpoint("http://127.0.0.1:11434"),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        assert_eq!(
            resolve_chat_completions_endpoint("http://127.0.0.1:1234/v1/"),
            "http://127.0.0.1:1234/v1/chat/completions"
        );
        let gemini_base = "https://generativelanguage.googleapis.com/v1beta/openai";
        assert_eq!(
            resolve_chat_completions_endpoint(gemini_base),
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
        );
        assert_eq!(
            resolve_chat_completions_endpoint("http://localhost:8080/custom/chat/completions"),
            "http://localhost:8080/custom/chat/completions"
        );
    }

    #[test]
    fn extracts_json_error_messages_cleanly() {
        let openai_err =
            br#"{"error":{"message":"model 'foo' not found","type":"invalid_request"}}"#;
        assert_eq!(
            extract_http_error_message(openai_err),
            "model 'foo' not found"
        );

        let gemini_arr_err = br#"[{"error":{"code":400,"message":"API key not valid."}}]"#;
        assert_eq!(
            extract_http_error_message(gemini_arr_err),
            "API key not valid."
        );

        let plain = b"Bad Gateway\nupstream down";
        assert_eq!(
            extract_http_error_message(plain),
            "Bad Gateway upstream down"
        );
    }

    #[tokio::test]
    async fn raw_byte_sse_buffer_preserves_split_multibyte_cjk_and_emoji() {
        let full_line = "data: {\"choices\":[{\"delta\":{\"content\":\"안녕 🚀 세계\"}}]}\n";
        let raw_bytes = full_line.as_bytes();
        // Split right in the middle of a 3-byte Korean UTF-8 char and 4-byte emoji.
        let mut raw_buf = Vec::new();
        let split_at = raw_bytes
            .windows(3)
            .position(|w| w == "안".as_bytes())
            .expect("korean bytes")
            + 1;
        raw_buf.extend_from_slice(&raw_bytes[..split_at]);
        assert!(!raw_buf.contains(&b'\n'));
        raw_buf.extend_from_slice(&raw_bytes[split_at..]);

        let pos = raw_buf.iter().position(|&b| b == b'\n').expect("newline");
        let line_bytes: Vec<u8> = raw_buf.drain(..=pos).collect();

        let (tx, mut rx) = mpsc::channel(8);
        let mut prompt_tokens = 10;
        let mut completion_chars = 0;
        let mut reported = None;
        let step = process_sse_line(
            &line_bytes,
            &tx,
            &mut prompt_tokens,
            &mut completion_chars,
            &mut reported,
        )
        .await;
        assert_eq!(step, SseStep::Continue);

        match rx.recv().await {
            Some(StreamEvent::TextDelta(text)) => {
                assert_eq!(text, "안녕 🚀 세계");
                assert!(!text.contains('\u{FFFD}'));
            }
            other => panic!("expected TextDelta, got {other:?}"),
        }
    }

    #[test]
    fn inject_attachments_avoids_duplication_and_includes_missing() {
        let mut req = ChatRequest {
            messages: vec![ChatMessage::user("[Attached: a.png]\nCheck these")],
            model: None,
            working_dir: None,
            context_limit: 128_000,
            attachments: vec![PathBuf::from("a.png"), PathBuf::from("b.rs")],
            auto_edit: false,
            gemini_api_key: None,
        };
        OpenAiCompatBackend::inject_unreferenced_attachments(&mut req);
        assert_eq!(req.messages.len(), 1);
        assert!(req.messages[0].content.contains("[ATTACHMENTS]\n- b.rs\n"));
        assert_eq!(req.messages[0].content.matches("a.png").count(), 1);
    }
}
