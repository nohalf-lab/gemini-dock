use crate::openai_compat::{
    extract_http_error_message, read_bounded_error_body, stream_openai_sse_response,
    wait_for_cancel,
};
use crate::{
    BackendError, BackendFuture, BackendKind, ChatMessage, ChatRequest, ContextManager,
    MessageRole, ModelBackend, StreamEvent, TokenBucketRateLimiter,
};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// Google's official OpenAI-compatible Gemini Chat Completions REST endpoint.
pub const GEMINI_OPENAI_COMPAT_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";

/// Official Gemini models listing endpoint used for lightweight `GEMINI_API_KEY` verification.
pub const GEMINI_MODELS_PROBE_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1";

const MAX_INLINE_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_ERROR_BODY_BYTES: usize = 4 * 1024;

#[derive(Serialize)]
#[serde(untagged)]
enum WireContent {
    Text(String),
    Parts(Vec<WireContentPart>),
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WireContentPart {
    Text { text: String },
    ImageUrl { image_url: WireImageUrl },
}

#[derive(Serialize)]
struct WireImageUrl {
    url: String,
}

#[derive(Serialize)]
struct WireMessage {
    role: MessageRole,
    content: WireContent,
}

#[derive(Serialize)]
struct GeminiOpenAiPayload<'a> {
    model: &'a str,
    messages: &'a [WireMessage],
    stream: bool,
}

/// Official Google Gemini REST API backend (`GEMINI_API_KEY`, zero Node.js / CLI required).
///
/// Uses Google's documented OpenAI-compatible SSE streaming endpoint:
/// `https://generativelanguage.googleapis.com/v1beta/openai/chat/completions`.
pub struct GeminiDirectApiBackend {
    api_key: String,
    default_model: String,
    endpoint: String,
    client: reqwest::Client,
    rate_limiter: TokenBucketRateLimiter,
}

impl GeminiDirectApiBackend {
    pub fn new(api_key: String, default_model: String) -> Self {
        Self::with_endpoint(api_key, default_model, GEMINI_OPENAI_COMPAT_URL.to_string())
    }

    pub fn with_endpoint(api_key: String, default_model: String, endpoint: String) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            api_key,
            default_model,
            endpoint,
            client,
            rate_limiter: TokenBucketRateLimiter::new(10.0, 2.0),
        }
    }

    fn effective_api_key<'a>(&'a self, request: &'a ChatRequest) -> Option<&'a str> {
        request
            .gemini_api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .or_else(|| {
                let k = self.api_key.trim();
                (!k.is_empty()).then_some(k)
            })
    }

    fn effective_model<'a>(&'a self, request: &'a ChatRequest) -> &'a str {
        if let Some(m) = request
            .model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty() && !matches!(*m, "agy-default" | "local" | "local-model"))
        {
            return m;
        }
        let default = self.default_model.trim();
        if !default.is_empty() {
            default
        } else {
            "gemini-2.5-flash"
        }
    }

    fn build_wire_messages(request: &ChatRequest) -> Vec<WireMessage> {
        let mut image_urls: Vec<String> = Vec::new();
        let mut text_fallback_paths: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for path in &request.attachments {
            let raw = path.display().to_string();
            let norm = raw.replace('\\', "/");
            if !seen.insert(norm.clone()) {
                continue;
            }
            if let Some(data_url) = encode_image_data_url(path) {
                image_urls.push(data_url);
                continue;
            }
            let already_present = request.messages.iter().any(|m| {
                let has_norm = norm != raw && m.content.contains(&norm);
                m.content.contains(&raw) || has_norm
            });
            if !already_present {
                text_fallback_paths.push(raw);
            }
        }

        let mut messages: Vec<ChatMessage> = request.messages.clone();
        if !text_fallback_paths.is_empty() {
            let mut header = String::from("[ATTACHMENTS]\n");
            for path in text_fallback_paths {
                header.push_str(&format!("- {path}\n"));
            }
            header.push('\n');
            if let Some(last_user) = messages
                .iter_mut()
                .rev()
                .find(|m| m.role == MessageRole::User)
            {
                last_user.content = format!("{header}{}", last_user.content);
            } else {
                messages.push(ChatMessage::user(header));
            }
        }

        let last_user_idx = messages.iter().rposition(|m| m.role == MessageRole::User);
        let mut wire: Vec<WireMessage> = messages
            .into_iter()
            .enumerate()
            .map(|(idx, msg)| {
                if !image_urls.is_empty() && Some(idx) == last_user_idx {
                    let mut parts = Vec::with_capacity(1 + image_urls.len());
                    parts.push(WireContentPart::Text { text: msg.content });
                    for url in &image_urls {
                        parts.push(WireContentPart::ImageUrl {
                            image_url: WireImageUrl { url: url.clone() },
                        });
                    }
                    WireMessage {
                        role: msg.role,
                        content: WireContent::Parts(parts),
                    }
                } else {
                    WireMessage {
                        role: msg.role,
                        content: WireContent::Text(msg.content),
                    }
                }
            })
            .collect();

        if !image_urls.is_empty() && last_user_idx.is_none() {
            let mut parts = Vec::with_capacity(image_urls.len());
            for url in image_urls {
                parts.push(WireContentPart::ImageUrl {
                    image_url: WireImageUrl { url },
                });
            }
            wire.push(WireMessage {
                role: MessageRole::User,
                content: WireContent::Parts(parts),
            });
        }

        wire
    }
}

impl ModelBackend for GeminiDirectApiBackend {
    fn name(&self) -> &str {
        "Gemini Official REST API"
    }

    fn kind(&self) -> BackendKind {
        BackendKind::GeminiCli
    }

    fn send_message(
        &self,
        mut request: ChatRequest,
        tx: mpsc::Sender<StreamEvent>,
        cancel: Arc<AtomicBool>,
    ) -> BackendFuture<'_> {
        Box::pin(async move {
            let api_key = self
                .effective_api_key(&request)
                .ok_or_else(|| {
                    BackendError::Process(
                        "GEMINI_API_KEY is missing. Set a valid Google AI Studio key in Settings."
                            .to_string(),
                    )
                })?
                .to_string();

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

            let prompt_tokens = ContextManager::estimate_messages_tokens(&request.messages);
            let wire_messages = Self::build_wire_messages(&request);
            let model_name = self.effective_model(&request);
            let payload = GeminiOpenAiPayload {
                model: model_name,
                messages: &wire_messages,
                stream: true,
            };

            let req_builder = self
                .client
                .post(&self.endpoint)
                .bearer_auth(&api_key)
                .json(&payload);

            let response = tokio::select! {
                biased;
                _ = wait_for_cancel(&cancel) => return Err(BackendError::Cancelled),
                res = req_builder.send() => res.map_err(|e| {
                    let msg = redact_key(&e.to_string(), &api_key);
                    BackendError::Process(format!("Gemini API request failed: {msg}"))
                })?,
            };

            let status = response.status();
            if !status.is_success() {
                let body = read_bounded_error_body(response, MAX_ERROR_BODY_BYTES).await;
                let detail = redact_key(&extract_http_error_message(&body), &api_key);
                let code = status.as_u16();
                let reason = status.canonical_reason().unwrap_or("Error");
                if code == 401 || code == 403 {
                    // Invalid, revoked or unauthorised key: return AuthFailed (never a Process
                    // error). `is_fallback_eligible()` is `false` for AuthFailed, so a quota
                    // heuristic in the error body (e.g. Google quoting "quota" or "429") can
                    // never misroute a bad API key into the local fallback chain.
                    let safe_detail = if detail.is_empty() {
                        format!("HTTP {code} {reason}")
                    } else {
                        format!("HTTP {code} {reason}: {detail}")
                    };
                    return Err(BackendError::AuthFailed {
                        status: code,
                        detail: safe_detail,
                    });
                }
                let msg = if detail.is_empty() {
                    format!("Gemini API HTTP {code} {reason}")
                } else {
                    format!("Gemini API HTTP {code} {reason}: {detail}")
                };
                return Err(BackendError::Process(msg));
            }

            stream_openai_sse_response(response, prompt_tokens, request.context_limit, tx, cancel)
                .await
        })
    }
}

/// Verifies a Google AI Studio `GEMINI_API_KEY` against the official Gemini REST API
/// (`GET /v1beta/models?pageSize=1`) with an 8-second timeout.
pub async fn probe_gemini_api_key(api_key: &str) -> Result<String, String> {
    probe_gemini_api_key_at(api_key, GEMINI_MODELS_PROBE_URL).await
}

async fn probe_gemini_api_key_at(api_key: &str, url: &str) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("API key is empty".to_string());
    }

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let response = client
        .get(url)
        .header("x-goog-api-key", key)
        .send()
        .await
        .map_err(|e| {
            let msg = redact_key(&e.to_string(), key);
            if e.is_timeout() {
                "Connection timed out (8s)".to_string()
            } else {
                format!("Request failed: {msg}")
            }
        })?;

    let status = response.status();
    let body = read_bounded_error_body(response, MAX_ERROR_BODY_BYTES).await;

    if status.is_success() {
        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&body) {
            if let Some(model_name) = json
                .get("models")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|m| m.get("name"))
                .and_then(|n| n.as_str())
            {
                let short = model_name.strip_prefix("models/").unwrap_or(model_name);
                return Ok(format!("Gemini API OK ({short})"));
            }
        }
        return Ok("Gemini API OK".to_string());
    }

    let detail = redact_key(&extract_http_error_message(&body), key);
    let code = status.as_u16();
    if detail.is_empty() {
        Err(format!(
            "HTTP {code} {}",
            status.canonical_reason().unwrap_or("Error")
        ))
    } else {
        Err(format!("HTTP {code}: {detail}"))
    }
}

fn image_mime_for_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

fn encode_image_data_url(path: &Path) -> Option<String> {
    let mime = image_mime_for_path(path)?;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_INLINE_IMAGE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let b64 = base64_encode(&bytes);
    Some(format!("data:{mime};base64,{b64}"))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn redact_key(text: &str, api_key: &str) -> String {
    if api_key.is_empty() {
        text.to_string()
    } else {
        text.replace(api_key, "[REDACTED]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn base64_encoder_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn build_wire_messages_encodes_images_and_falls_back_for_text_files() {
        let pid = std::process::id();
        let tmp = std::env::temp_dir().join(format!("gemini_dock_img_test_{pid}"));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let png_path = tmp.join("shot.png");
        std::fs::write(&png_path, b"\x89PNG\r\n\x1a\nfake").expect("write png");

        let req = ChatRequest {
            messages: vec![ChatMessage::user("Describe this image")],
            model: Some("gemini-2.5-flash".into()),
            working_dir: None,
            context_limit: 128_000,
            attachments: vec![png_path, PathBuf::from("src/main.rs")],
            auto_edit: false,
            gemini_api_key: Some("AIzaTest".into()),
        };

        let wire = GeminiDirectApiBackend::build_wire_messages(&req);
        let json = serde_json::to_value(&wire).expect("serialize wire");
        let parts = json[0]["content"].as_array().expect("multipart content");
        assert_eq!(parts.len(), 2);
        let text = parts[0]["text"].as_str().expect("text");
        assert!(text.contains("[ATTACHMENTS]\n- src/main.rs\n"));
        let url = parts[1]["image_url"]["url"].as_str().expect("image url");
        assert!(url.starts_with("data:image/png;base64,"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn effective_model_falls_back_from_non_gemini_placeholders() {
        let backend = GeminiDirectApiBackend::new("AIzaKey".into(), "gemini-2.5-pro".into());
        let mut req = ChatRequest::new(vec![ChatMessage::user("hi")], 128_000);
        assert_eq!(backend.effective_model(&req), "gemini-2.5-pro");

        req.model = Some("local".into());
        assert_eq!(backend.effective_model(&req), "gemini-2.5-pro");

        req.model = Some("gemini-2.5-flash".into());
        assert_eq!(backend.effective_model(&req), "gemini-2.5-flash");
    }

    #[tokio::test]
    async fn probe_rejects_empty_key_immediately() {
        let err = probe_gemini_api_key("   ").await.unwrap_err();
        assert!(err.contains("empty"));
    }

    #[tokio::test]
    async fn http_401_with_quota_words_is_auth_failed_and_not_fallback_eligible() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock Gemini endpoint");
        let addr = listener.local_addr().expect("mock addr");
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept mock request");
            let mut buf = [0u8; 4096];
            let _ = socket.read(&mut buf).await;
            let body = r#"{"error":{"message":"API key AIzaSecretKey not valid. quota exceeded (429 RESOURCE_EXHAUSTED)"}}"#;
            let resp = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
        });

        let backend = GeminiDirectApiBackend::with_endpoint(
            "AIzaSecretKey".into(),
            "gemini-2.5-flash".into(),
            format!("http://{addr}/v1beta/openai/chat/completions"),
        );
        let request = ChatRequest::new(vec![ChatMessage::user("hi")], 128_000);
        let (tx, _rx) = mpsc::channel(8);
        let cancel = Arc::new(AtomicBool::new(false));
        let err = backend
            .send_message(request, tx, cancel)
            .await
            .expect_err("HTTP 401 must fail");

        assert!(
            matches!(err, BackendError::AuthFailed { status: 401, .. }),
            "expected AuthFailed 401, got {err:?}"
        );
        assert!(
            !err.is_fallback_eligible(),
            "401 must not be eligible for quota fallback even when body mentions quota/429"
        );
        let msg = err.to_string();
        assert!(
            !msg.contains("AIzaSecretKey"),
            "API key must never leak into the error message: {msg}"
        );

        let _ = server.await;
    }

    #[tokio::test]
    async fn http_403_is_auth_failed_and_not_fallback_eligible() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock Gemini endpoint");
        let addr = listener.local_addr().expect("mock addr");
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept mock request");
            let mut buf = [0u8; 4096];
            let _ = socket.read(&mut buf).await;
            let body = r#"{"error":{"message":"PERMISSION_DENIED: quota policy 429"}}"#;
            let resp = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
        });

        let backend = GeminiDirectApiBackend::with_endpoint(
            "AIzaSecretKey".into(),
            "gemini-2.5-flash".into(),
            format!("http://{addr}/v1beta/openai/chat/completions"),
        );
        let request = ChatRequest::new(vec![ChatMessage::user("hi")], 128_000);
        let (tx, _rx) = mpsc::channel(8);
        let cancel = Arc::new(AtomicBool::new(false));
        let err = backend
            .send_message(request, tx, cancel)
            .await
            .expect_err("HTTP 403 must fail");

        assert!(
            matches!(err, BackendError::AuthFailed { status: 403, .. }),
            "expected AuthFailed 403, got {err:?}"
        );
        assert!(
            !err.is_fallback_eligible(),
            "403 must not be eligible for quota fallback even when body mentions quota/429"
        );

        let _ = server.await;
    }
}
