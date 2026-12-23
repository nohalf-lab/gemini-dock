//! End-to-end tests for the OpenAI-compatible backend and quota fallback chain against an
//! in-process mock OpenAI-compatible HTTP server (loopback `127.0.0.1:<ephemeral>` only).
//!
//! Covered:
//! 1. Keyless local server (`http://127.0.0.1:<port>` and `.../v1`) streams SSE and completes.
//! 2. API-key protected server accepts `Authorization: Bearer <key>` and rejects a bad key (401)
//!    with an actionable, redacted error that is NOT silently retried/swallowed.
//! 3. 429 responses keep the provider detail, surface `Retry-After`, and are fallback-eligible.
//! 4. `QuotaFallbackChain` emits `FallbackNotice` and switches to the local OpenAI-compatible
//!    mock server when the primary CLI is unavailable.
//! 5. A local/OpenAI-compatible primary never falls back upward to cloud backends on 401.

use dock_backend::{
    resolved_gemini_path, BackendError, BackendKind, ChatMessage, ChatRequest, FallbackRoute,
    ModelBackend, OpenAiCompatBackend, OpenAiCompatConfig, QuotaFallbackChain, StreamEvent,
};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

#[derive(Debug, Clone)]
struct MockReply {
    status: &'static str,
    content_type: &'static str,
    extra_headers: Vec<(&'static str, String)>,
    body: String,
}

impl MockReply {
    fn sse(body: impl Into<String>) -> Self {
        Self {
            status: "200 OK",
            content_type: "text/event-stream",
            extra_headers: Vec::new(),
            body: body.into(),
        }
    }

    fn json(status: &'static str, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: "application/json",
            extra_headers: Vec::new(),
            body: body.into(),
        }
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

async fn read_http_request(socket: &mut TcpStream) -> Option<RecordedRequest> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            break pos;
        }
        let n = socket.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = socket.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    Some(RecordedRequest {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).to_string(),
    })
}

type Handler = Arc<dyn Fn(&RecordedRequest) -> MockReply + Send + Sync + 'static>;

async fn start_mock_server(
    handler: Handler,
) -> (
    String,
    Arc<Mutex<Vec<RecordedRequest>>>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral loopback port");
    let port = listener.local_addr().expect("local addr").port();
    let recorded: Arc<Mutex<Vec<RecordedRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let recorded_srv = Arc::clone(&recorded);
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let Some(req) = read_http_request(&mut socket).await else {
                continue;
            };
            recorded_srv.lock().unwrap().push(req.clone());
            let reply = handler(&req);
            let mut head = format!(
                "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                reply.status,
                reply.content_type,
                reply.body.len()
            );
            for (k, v) in &reply.extra_headers {
                head.push_str(&format!("{k}: {v}\r\n"));
            }
            head.push_str("\r\n");
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(reply.body.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });
    (format!("http://127.0.0.1:{port}"), recorded, handle)
}

fn sse_two_chunks() -> String {
    [
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\" from mock\"}}],\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":3}}\n\n",
        "data: [DONE]\n\n",
    ]
    .concat()
}

async fn collect_events(mut rx: mpsc::Receiver<StreamEvent>) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    // Safety timeout so a regression cannot hang CI forever.
    let deadline = tokio::time::sleep(Duration::from_secs(10));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            maybe = rx.recv() => match maybe {
                Some(ev) => {
                    let is_done = matches!(ev, StreamEvent::Done);
                    events.push(ev);
                    if is_done {
                        break;
                    }
                }
                None => break,
            }
        }
    }
    rx.close();
    events
}

fn text_deltas(events: &[StreamEvent]) -> String {
    let mut out = String::new();
    for ev in events {
        if let StreamEvent::TextDelta(t) = ev {
            out.push_str(t);
        }
    }
    out
}

fn base_request() -> ChatRequest {
    let mut req = ChatRequest::new(vec![ChatMessage::user("ping")], 32_000);
    req.model = Some("local-model".to_string());
    req
}

#[tokio::test]
async fn keyless_local_server_streams_directly_and_with_v1_suffix() {
    for base_suffix in ["", "/v1"] {
        let (base, recorded, server) =
            start_mock_server(Arc::new(|_req| MockReply::sse(sse_two_chunks()))).await;

        let backend = OpenAiCompatBackend::new(OpenAiCompatConfig {
            base_url: format!("{base}{base_suffix}"),
            model: "local-model".to_string(),
            api_key: None,
        });
        let (tx, rx) = mpsc::channel(64);
        let collector = tokio::spawn(collect_events(rx));
        let cancel = Arc::new(AtomicBool::new(false));
        backend
            .send_message(base_request(), tx, cancel)
            .await
            .expect("keyless local server must succeed without an API key");
        let events = collector.await.expect("collector task");

        assert_eq!(text_deltas(&events), "Hello from mock");
        assert!(
            events.iter().any(|e| matches!(
                e,
                StreamEvent::TokenUsage {
                    input_tokens: 7,
                    output_tokens: 3,
                    ..
                }
            )),
            "usage chunk should be reported: {events:?}"
        );
        assert!(matches!(events.last(), Some(StreamEvent::Done)));

        let reqs = recorded.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].method, "POST");
        assert_eq!(
            reqs[0].path, "/v1/chat/completions",
            "base_url '{base}{base_suffix}' should resolve to /v1/chat/completions"
        );
        assert!(
            !reqs[0].headers.contains_key("authorization"),
            "no Authorization header may be sent when no API key is configured"
        );
        let payload: serde_json::Value =
            serde_json::from_str(&reqs[0].body).expect("JSON request body");
        assert_eq!(payload["stream"], true);
        assert_eq!(payload["model"], "local-model");
        assert_eq!(payload["messages"][0]["content"], "ping");
        server.abort();
    }
}

#[tokio::test]
async fn api_key_server_accepts_valid_bearer_and_rejects_bad_key_with_401() {
    let good_key = "sk-test-good-key-123";
    let (base, recorded, server) = start_mock_server(Arc::new(move |req| {
        match req.headers.get("authorization").map(String::as_str) {
            Some(v) if v == format!("Bearer {good_key}") => MockReply::sse(sse_two_chunks()),
            Some(_) => MockReply::json(
                "401 Unauthorized",
                r#"{"error":{"message":"Invalid API key provided: sk-tes...","type":"invalid_request_error"}}"#,
            ),
            None => MockReply::json("401 Unauthorized", r#"{"error":{"message":"missing api key"}}"#),
        }
    }))
    .await;

    // 1) Correct key succeeds.
    let backend = OpenAiCompatBackend::new(OpenAiCompatConfig {
        base_url: format!("{base}/v1"),
        model: "gpt-free".to_string(),
        api_key: Some(good_key.to_string()),
    });
    let (tx, rx) = mpsc::channel(64);
    let collector = tokio::spawn(collect_events(rx));
    backend
        .send_message(base_request(), tx, Arc::new(AtomicBool::new(false)))
        .await
        .expect("valid API key should succeed");
    let events = collector.await.unwrap();
    assert_eq!(text_deltas(&events), "Hello from mock");
    {
        let reqs = recorded.lock().unwrap();
        assert_eq!(
            reqs[0].headers.get("authorization").map(String::as_str),
            Some(format!("Bearer {good_key}").as_str())
        );
    }

    // 2) Bad key -> AuthFailed (401) that mentions how to fix it, never leaks the configured key.
    let bad_key = "sk-bad-key-should-not-appear-999";
    let bad_backend = OpenAiCompatBackend::new(OpenAiCompatConfig {
        base_url: format!("{base}/v1"),
        model: "gpt-free".to_string(),
        api_key: Some(bad_key.to_string()),
    });
    let (tx, rx) = mpsc::channel(64);
    let collector = tokio::spawn(collect_events(rx));
    let err = bad_backend
        .send_message(base_request(), tx, Arc::new(AtomicBool::new(false)))
        .await
        .expect_err("bad API key must fail");
    let _ = collector.await.unwrap();
    assert!(
        matches!(err, BackendError::AuthFailed { status: 401, .. }),
        "expected AuthFailed 401, got {err:?}"
    );
    let msg = err.to_string();
    assert!(msg.contains("401"), "message must show HTTP status: {msg}");
    assert!(
        msg.contains("Check the API key"),
        "message must tell the user what to fix: {msg}"
    );
    assert!(
        !msg.contains(bad_key),
        "configured API key must never appear in error text: {msg}"
    );
    assert!(
        !err.is_fallback_eligible(),
        "401 must not silently trigger another provider route"
    );
    server.abort();
}

#[tokio::test]
async fn rate_limit_429_keeps_detail_and_is_fallback_eligible() {
    let (base, _recorded, server) = start_mock_server(Arc::new(|_req| {
        let mut reply = MockReply::json(
            "429 Too Many Requests",
            r#"{"error":{"message":"Quota exceeded for quota metric 'GenerateContent requests'"}}"#,
        );
        reply.extra_headers.push(("Retry-After", "12".to_string()));
        reply
    }))
    .await;

    let backend = OpenAiCompatBackend::new(OpenAiCompatConfig {
        base_url: format!("{base}/v1"),
        model: "free-tier".to_string(),
        api_key: Some("sk-free-tier-key".to_string()),
    });
    let (tx, _rx) = mpsc::channel(64);
    let err = backend
        .send_message(base_request(), tx, Arc::new(AtomicBool::new(false)))
        .await
        .expect_err("429 must surface as an error");
    let msg = err.to_string();
    assert!(msg.contains("429"), "status code must be visible: {msg}");
    assert!(
        msg.contains("Quota exceeded"),
        "provider quota detail must be preserved: {msg}"
    );
    assert!(
        msg.contains("12000 ms"),
        "Retry-After seconds should be surfaced in ms: {msg}"
    );
    assert!(
        err.is_fallback_eligible(),
        "429 must trigger the next fallback route"
    );
    server.abort();
}

#[tokio::test]
async fn fallback_chain_switches_to_local_mock_when_primary_cli_is_missing() {
    if resolved_gemini_path().is_some() {
        // A real Gemini CLI is installed in this environment; skip the "missing CLI" premise.
        return;
    }
    let (base, recorded, server) =
        start_mock_server(Arc::new(|_req| MockReply::sse(sse_two_chunks()))).await;

    let chain = QuotaFallbackChain {
        enabled: true,
        allow_local_fallback: true,
        gemini_api_key: None,
        routes: vec![FallbackRoute {
            kind: BackendKind::LocalOpenAi,
            model: "local-model".into(),
            label: "Local OpenAI mock".into(),
        }],
    };
    let local_cfg = OpenAiCompatConfig {
        base_url: format!("{base}/v1"),
        model: "local-model".to_string(),
        api_key: None,
    };
    let (tx, rx) = mpsc::channel(64);
    let collector = tokio::spawn(collect_events(rx));
    let res = chain
        .send_with_fallback(
            BackendKind::GeminiCli,
            "gemini-2.5-pro".to_string(),
            local_cfg,
            base_request(),
            tx,
            Arc::new(AtomicBool::new(false)),
        )
        .await;
    assert!(
        res.is_ok(),
        "chain should recover through the local fallback: {res:?}"
    );
    let events = collector.await.unwrap();
    assert!(
        events.iter().any(|e| matches!(
            e,
            StreamEvent::FallbackNotice { to, .. } if to == "Local OpenAI mock"
        )),
        "UI must receive a FallbackNotice: {events:?}"
    );
    assert_eq!(text_deltas(&events), "Hello from mock");
    assert!(matches!(events.last(), Some(StreamEvent::Done)));
    assert_eq!(recorded.lock().unwrap().len(), 1);
    server.abort();
}

#[tokio::test]
async fn local_primary_401_never_falls_back_upward_to_cloud() {
    let (base, recorded, server) = start_mock_server(Arc::new(|_req| {
        MockReply::json("401 Unauthorized", r#"{"error":{"message":"bad key"}}"#)
    }))
    .await;

    let chain = QuotaFallbackChain {
        enabled: true,
        allow_local_fallback: true,
        gemini_api_key: Some("AIza-should-not-be-used".to_string()),
        routes: vec![
            FallbackRoute {
                kind: BackendKind::GeminiCli,
                model: "gemini-2.5-pro".into(),
                label: "Gemini Pro".into(),
            },
            FallbackRoute {
                kind: BackendKind::AntigravityCli,
                model: "agy-default".into(),
                label: "Antigravity".into(),
            },
            FallbackRoute {
                kind: BackendKind::LocalOpenAi,
                model: "local-model".into(),
                label: "Local OpenAI mock".into(),
            },
        ],
    };
    let local_cfg = OpenAiCompatConfig {
        base_url: format!("{base}/v1"),
        model: "local-model".to_string(),
        api_key: Some("wrong-local-key".to_string()),
    };
    let (tx, rx) = mpsc::channel(64);
    let collector = tokio::spawn(collect_events(rx));
    let err = chain
        .send_with_fallback(
            BackendKind::LocalOpenAi,
            "local-model".to_string(),
            local_cfg,
            base_request(),
            tx,
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .expect_err("401 local primary should stop with an auth error");
    let events = collector.await.unwrap();
    assert!(matches!(err, BackendError::AuthFailed { status: 401, .. }));
    assert!(
        events
            .iter()
            .all(|e| !matches!(e, StreamEvent::FallbackNotice { .. })),
        "local primary must never fall back upward: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::Error(msg) if msg.contains("401"))),
        "UI should receive the auth error message: {events:?}"
    );
    assert_eq!(recorded.lock().unwrap().len(), 1);
    server.abort();
}

#[tokio::test]
async fn api_key_fallback_route_401_reports_clean_error_without_further_routes() {
    if resolved_gemini_path().is_some() {
        return;
    }
    let (base, recorded, server) = start_mock_server(Arc::new(|_req| {
        MockReply::json(
            "401 Unauthorized",
            r#"{"error":{"message":"Incorrect API key provided"}}"#,
        )
    }))
    .await;

    let chain = QuotaFallbackChain {
        enabled: true,
        allow_local_fallback: true,
        gemini_api_key: None,
        routes: vec![FallbackRoute {
            kind: BackendKind::LocalOpenAi,
            model: "free-model".into(),
            label: "External OpenAI-compatible (API key)".into(),
        }],
    };
    let local_cfg = OpenAiCompatConfig {
        base_url: format!("{base}/v1"),
        model: "free-model".to_string(),
        api_key: Some("sk-wrong".to_string()),
    };
    let (tx, rx) = mpsc::channel(64);
    let collector = tokio::spawn(collect_events(rx));
    let err = chain
        .send_with_fallback(
            BackendKind::GeminiCli,
            "gemini-2.5-pro".to_string(),
            local_cfg,
            base_request(),
            tx,
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .expect_err("fallback route with bad key must fail cleanly");
    let events = collector.await.unwrap();
    assert!(matches!(err, BackendError::AuthFailed { status: 401, .. }));
    assert!(events
        .iter()
        .any(|e| matches!(e, StreamEvent::Error(msg) if msg.contains("Check the API key"))));
    assert_eq!(recorded.lock().unwrap().len(), 1);
    server.abort();
}
