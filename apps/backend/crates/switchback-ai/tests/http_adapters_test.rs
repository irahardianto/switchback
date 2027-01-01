//! Zero-network loopback HTTP integration tests for Jev, Gemini, and `OpenRouter` adapters.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use switchback_ai::{
    AiError, GeminiClient, GeminiClientConfig, JevClient, JevClientConfig, LlmFallbackSystemOne,
    LlmJsonRequest, LlmMessage, LlmProvider, LlmRequest, LlmStreamEvent, OpenRouterClient,
    OpenRouterClientConfig, Question, SyncTriageInput, SystemOneClient, SystemOneRequest,
    coach_tool_definitions, evaluate_sync_triage,
};
use switchback_domain::{DecisionLayer, RecommendedAction, RecoverySensitivity};
use url::Url;
use zeroize::Zeroizing;

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
    body: String,
}

#[derive(Debug, Clone)]
struct CannedHttpResponse {
    status: u16,
    reason: &'static str,
    headers: Vec<(String, String)>,
    body: String,
}

impl CannedHttpResponse {
    fn json(status: u16, reason: &'static str, body: &Value) -> Self {
        Self {
            status,
            reason,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: body.to_string(),
        }
    }

    fn sse(body: String) -> Self {
        Self {
            status: 200,
            reason: "OK",
            headers: vec![("content-type".to_owned(), "text/event-stream".to_owned())],
            body,
        }
    }

    fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }
}

struct MockHttpServer {
    base_url: Url,
    recorded: Arc<Mutex<Vec<RecordedRequest>>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl MockHttpServer {
    fn start(responses: Vec<CannedHttpResponse>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = Url::parse(&format!("http://{addr}")).unwrap();
        let queue = Arc::new(Mutex::new(VecDeque::from(responses)));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let recorded_clone = Arc::clone(&recorded);
        let expected_count = queue.lock().unwrap().len();

        let handle = thread::spawn(move || {
            for _ in 0..expected_count {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let req = read_http_request(&mut stream);
                recorded_clone.lock().unwrap().push(req);
                let resp = queue.lock().unwrap().pop_front().unwrap_or_else(|| {
                    CannedHttpResponse::json(500, "Error", &json!({"error": "no canned response"}))
                });
                write_http_response(&mut stream, &resp);
            }
        });

        Self {
            base_url,
            recorded,
            handle: Some(handle),
        }
    }

    fn recorded(&self) -> Vec<RecordedRequest> {
        self.recorded.lock().unwrap().clone()
    }
}

impl Drop for MockHttpServer {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn read_http_request(stream: &mut std::net::TcpStream) -> RecordedRequest {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut tmp = [0_u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).unwrap();
        assert!(n > 0, "unexpected EOF reading request headers");
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }
    let header_text = String::from_utf8_lossy(&buf[..header_end - 4]).into_owned();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap().to_owned();
    let target = parts.next().unwrap().to_owned();
    let mut headers = BTreeMap::new();
    let mut content_length = 0_usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_owned();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }
    while buf.len() < header_end + content_length {
        let n = stream.read(&mut tmp).unwrap();
        assert!(n > 0, "unexpected EOF reading request body");
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = String::from_utf8_lossy(&buf[header_end..header_end + content_length]).into_owned();
    RecordedRequest {
        method,
        target,
        headers,
        body,
    }
}

fn write_http_response(stream: &mut std::net::TcpStream, resp: &CannedHttpResponse) {
    let mut out = format!(
        "HTTP/1.1 {} {}\r\ncontent-length: {}\r\nconnection: close\r\n",
        resp.status,
        resp.reason,
        resp.body.len()
    );
    for (k, v) in &resp.headers {
        let _ = write!(out, "{k}: {v}\r\n");
    }
    out.push_str("\r\n");
    out.push_str(&resp.body);
    stream.write_all(out.as_bytes()).unwrap();
    stream.flush().unwrap();
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

async fn collect_stream(
    mut rx: switchback_ai::LlmEventStream,
) -> (
    String,
    Vec<switchback_ai::ToolCall>,
    Option<switchback_ai::TokenUsage>,
    Option<String>,
) {
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    let mut usage = None;
    let mut done_reason = None;
    while let Some(item) = rx.recv().await {
        match item.unwrap() {
            LlmStreamEvent::Delta { text: chunk } => text.push_str(&chunk),
            LlmStreamEvent::ToolCall(tc) => tool_calls.push(tc),
            LlmStreamEvent::Usage(u) => usage = Some(u),
            LlmStreamEvent::Done { finish_reason } => done_reason = Some(finish_reason),
        }
    }
    (text, tool_calls, usage, done_reason)
}

#[tokio::test]
async fn test_jev_client_retries_429_and_529_honoring_retry_after_and_list_models() {
    let server = MockHttpServer::start(vec![
        CannedHttpResponse::json(429, "Too Many Requests", &json!({"detail": "slow down"}))
            .with_header("retry-after", "0"),
        CannedHttpResponse::json(529, "Overloaded", &json!({"detail": "busy"})),
        CannedHttpResponse::json(
            200,
            "OK",
            &json!({
                "model": "jev-1.14.0",
                "answers": {
                    "risk": { "type": "noul", "noul": 0.77 }
                },
                "usage": { "input_tokens": 120, "output_tokens": 15 }
            }),
        ),
        CannedHttpResponse::json(
            200,
            "OK",
            &json!({
                "models": [
                    { "name": "jev-latest", "description": "Rolling alias", "release_date": "2026-11-01" }
                ]
            }),
        ),
    ]);

    let cfg = JevClientConfig {
        base_url: server.base_url.clone(),
        api_key: Zeroizing::new("jev-super-secret-key".to_owned()),
        model: "jev-latest".to_owned(),
        timeout: Duration::from_secs(5),
        max_retries: 3,
        base_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_secs(2),
        allow_loopback_http: true,
    };
    assert!(!format!("{cfg:?}").contains("jev-super-secret-key"));
    let client = JevClient::new(&cfg).unwrap();
    assert!(!format!("{client:?}").contains("jev-super-secret-key"));
    assert_eq!(client.decision_layer(), DecisionLayer::Jev);

    let mut questions = BTreeMap::new();
    questions.insert("risk".to_owned(), Question::noul("Is risk high?"));
    let req = SystemOneRequest {
        model: "jev-latest".to_owned(),
        state: json!({"hrv_delta_pct": -18.5}),
        questions,
    };
    let resp = client.evaluate(&req).await.unwrap();
    assert_eq!(resp.model, "jev-1.14.0");
    assert_eq!(resp.answers["risk"].as_noul(), Some(0.77));

    let models = client.list_models().await.unwrap();
    assert_eq!(models.models.len(), 1);
    assert_eq!(models.models[0].name, "jev-latest");

    let recorded = server.recorded();
    assert_eq!(recorded.len(), 4);
    assert_eq!(recorded[0].method, "POST");
    assert_eq!(recorded[0].target, "/v1/systemone");
    assert_eq!(
        recorded[0].headers.get("authorization").map(String::as_str),
        Some("Bearer jev-super-secret-key")
    );
    assert_eq!(recorded[3].method, "GET");
    assert_eq!(recorded[3].target, "/v1/models");
}

#[tokio::test]
async fn test_jev_client_fails_fast_on_large_retry_after_and_unauthorized() {
    let server = MockHttpServer::start(vec![
        CannedHttpResponse::json(429, "Too Many Requests", &json!({"detail": "wait"}))
            .with_header("retry-after", "120"),
        CannedHttpResponse::json(401, "Unauthorized", &json!({"detail": "invalid token"})),
    ]);
    let client = JevClient::new(&JevClientConfig {
        base_url: server.base_url.clone(),
        api_key: Zeroizing::new("bad-key-123456".to_owned()),
        model: "jev-latest".to_owned(),
        timeout: Duration::from_secs(5),
        max_retries: 3,
        base_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_secs(1),
        allow_loopback_http: true,
    })
    .unwrap();

    let mut questions = BTreeMap::new();
    questions.insert("q".to_owned(), Question::noul("ok?"));
    let req = SystemOneRequest {
        model: "jev-latest".to_owned(),
        state: json!({}),
        questions,
    };

    let err = client.evaluate(&req).await.unwrap_err();
    assert_eq!(
        err,
        AiError::RateLimited {
            retry_after_secs: Some(120)
        }
    );
    let auth_err = client.evaluate(&req).await.unwrap_err();
    assert!(matches!(auth_err, AiError::Unauthorized(_)));
}

#[tokio::test]
async fn test_evaluate_sync_triage_rejects_nan_before_network_send() {
    let server = MockHttpServer::start(Vec::new());
    let client = JevClient::new(&JevClientConfig {
        base_url: server.base_url.clone(),
        api_key: Zeroizing::new("jev-test-key-123".to_owned()),
        model: "jev-latest".to_owned(),
        timeout: Duration::from_secs(5),
        max_retries: 0,
        base_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_secs(1),
        allow_loopback_http: true,
    })
    .unwrap();

    let input = SyncTriageInput {
        date: "2026-12-31".to_owned(),
        readiness_score: f64::NAN,
        hrv_ms: Some(50.0),
        hrv_delta_pct: Some(-10.0),
        resting_hr_bpm: Some(52.0),
        resting_hr_delta_bpm: Some(1.0),
        sleep_duration_min: Some(420.0),
        sleep_debt_hours_7d: Some(0.5),
        ctl: 55.0,
        atl: 60.0,
        tsb: -5.0,
        acwr: Some(1.09),
        stress_avg: Some(28),
        body_battery_morning: Some(74),
        recovery_sensitivity: RecoverySensitivity::Balanced,
        missed_key_sessions_7d: 0,
        planned_sessions_today: Vec::new(),
        active_life_events: Vec::new(),
    };
    let err = evaluate_sync_triage(&client, "jev-latest", &input)
        .await
        .unwrap_err();
    assert!(matches!(err, AiError::BadRequest(_)));
    assert!(server.recorded().is_empty());
}

#[tokio::test]
async fn test_gemini_client_uses_header_key_never_query_param_and_parses_sse() {
    let sse_body = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Easy \"}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Zone 2\"},{\"functionCall\":{\"id\":\"fc-1\",\"name\":\"lookup_form_cues\",\"args\":{\"exercise\":\"Glute Bridge\",\"cues\":[\"Brace\"],\"search_query\":\"glute bridge form\"}}}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":200,\"candidatesTokenCount\":40}}\n\n"
    )
    .to_owned();

    let server = MockHttpServer::start(vec![
        CannedHttpResponse::json(
            200,
            "OK",
            &json!({
                "candidates": [{
                    "content": { "parts": [{ "text": "{\"answers\":{\"risk\":{\"type\":\"noul\",\"noul\":0.2}}}" }] },
                    "finishReason": "STOP"
                }],
                "usageMetadata": { "promptTokenCount": 90, "candidatesTokenCount": 20 }
            }),
        ),
        CannedHttpResponse::sse(sse_body),
    ]);

    let cfg = GeminiClientConfig {
        base_url: server.base_url.clone(),
        api_key: Zeroizing::new("gemini-secret-header-only".to_owned()),
        default_model: "gemini-3.5-flash-lite".to_owned(),
        timeout: Duration::from_secs(5),
        stream_first_byte_timeout: Duration::from_secs(5),
        allow_loopback_http: true,
    };
    assert!(!format!("{cfg:?}").contains("gemini-secret-header-only"));
    let client = GeminiClient::new(cfg).unwrap();
    assert!(!format!("{client:?}").contains("gemini-secret-header-only"));

    let json_resp = client
        .generate_json(&LlmJsonRequest {
            model: None,
            system_prompt: Some("Return JSON".to_owned()),
            messages: vec![LlmMessage::user("Evaluate")],
            json_schema: Some(json!({ "type": "object" })),
            schema_name: Some("test".to_owned()),
            temperature: Some(0.0),
            max_output_tokens: Some(256),
        })
        .await
        .unwrap();
    assert_eq!(json_resp.usage.input_tokens, 90);
    assert_eq!(json_resp.usage.output_tokens, 20);

    let rx = client
        .stream_chat(LlmRequest {
            model: None,
            system_prompt: Some("Coach".to_owned()),
            messages: vec![LlmMessage::user("Give me a glute drill")],
            tools: coach_tool_definitions(),
            temperature: Some(0.3),
            max_output_tokens: Some(256),
        })
        .await
        .unwrap();

    let (text, tool_calls, usage, done_reason) = collect_stream(rx).await;
    assert_eq!(text, "Easy Zone 2");
    assert_eq!(tool_calls.len(), 1);
    assert_eq!(tool_calls[0].name, "lookup_form_cues");
    let usage = usage.unwrap();
    assert_eq!((usage.input_tokens, usage.output_tokens), (200, 40));
    assert_eq!(done_reason.as_deref(), Some("stop"));

    let recorded = server.recorded();
    for req in &recorded {
        assert!(!req.target.contains("key="));
        assert!(!req.target.contains("gemini-secret-header-only"));
        assert_eq!(
            req.headers.get("x-goog-api-key").map(String::as_str),
            Some("gemini-secret-header-only")
        );
    }
    assert_eq!(
        recorded[0].target,
        "/v1beta/models/gemini-3.5-flash-lite:generateContent"
    );
    assert_eq!(
        recorded[1].target,
        "/v1beta/models/gemini-3.5-flash-lite:streamGenerateContent?alt=sse"
    );
    let sent_json: Value = serde_json::from_str(&recorded[0].body).unwrap();
    assert_eq!(
        sent_json.pointer("/generationConfig/responseMimeType"),
        Some(&json!("application/json"))
    );
}

#[tokio::test]
async fn test_openrouter_client_handles_api_prefix_json_mode_and_streamed_tool_calls() {
    let sse_body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Swap \"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"today.\",\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"propose_schedule_adjustment\",\"arguments\":\"{\\\"title\\\":\"}}]}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"Easy Z2\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":150,\"completion_tokens\":35}}\n\n",
        "data: [DONE]\n\n"
    )
    .to_owned();

    let server = MockHttpServer::start(vec![
        CannedHttpResponse::json(
            200,
            "OK",
            &json!({
                "choices": [{
                    "message": { "role": "assistant", "content": "{\"ok\":true}" },
                    "finish_reason": "stop"
                }],
                "usage": { "prompt_tokens": 50, "completion_tokens": 10 }
            }),
        ),
        CannedHttpResponse::sse(sse_body),
    ]);

    let api_base = Url::parse(&format!(
        "{}/api",
        server.base_url.as_str().trim_end_matches('/')
    ))
    .unwrap();
    let client = OpenRouterClient::new(OpenRouterClientConfig {
        base_url: api_base,
        api_key: Zeroizing::new("or-secret-token-xyz".to_owned()),
        default_model: "google/gemini-3.5-flash-lite".to_owned(),
        app_referer: Some("https://switchback.local".to_owned()),
        app_title: Some("Switchback".to_owned()),
        timeout: Duration::from_secs(5),
        stream_first_byte_timeout: Duration::from_secs(5),
        allow_loopback_http: true,
    })
    .unwrap();
    assert!(!format!("{client:?}").contains("or-secret-token-xyz"));

    let json_resp = client
        .generate_json(&LlmJsonRequest {
            model: None,
            system_prompt: Some("JSON only".to_owned()),
            messages: vec![LlmMessage::user("Status?")],
            json_schema: None,
            schema_name: None,
            temperature: Some(0.0),
            max_output_tokens: Some(100),
        })
        .await
        .unwrap();
    assert_eq!(json_resp.content, "{\"ok\":true}");

    let rx = client
        .stream_chat(LlmRequest {
            model: None,
            system_prompt: Some("Coach".to_owned()),
            messages: vec![LlmMessage::user("Swap today")],
            tools: coach_tool_definitions(),
            temperature: Some(0.2),
            max_output_tokens: Some(256),
        })
        .await
        .unwrap();

    let (text, tool_calls, usage, done_reason) = collect_stream(rx).await;
    assert_eq!(text, "Swap today.");
    assert_eq!(tool_calls.len(), 1);
    assert_eq!(tool_calls[0].id, "call_1");
    assert_eq!(tool_calls[0].name, "propose_schedule_adjustment");
    assert_eq!(tool_calls[0].arguments, json!({"title": "Easy Z2"}));
    let usage = usage.unwrap();
    assert_eq!((usage.input_tokens, usage.output_tokens), (150, 35));
    assert_eq!(done_reason.as_deref(), Some("tool_calls"));

    let recorded = server.recorded();
    assert_eq!(recorded[0].target, "/api/v1/chat/completions");
    assert_eq!(
        recorded[0].headers.get("authorization").map(String::as_str),
        Some("Bearer or-secret-token-xyz")
    );
    assert_eq!(
        recorded[0].headers.get("http-referer").map(String::as_str),
        Some("https://switchback.local")
    );
    assert_eq!(
        recorded[0].headers.get("x-title").map(String::as_str),
        Some("Switchback")
    );
    let body0: Value = serde_json::from_str(&recorded[0].body).unwrap();
    assert_eq!(
        body0.pointer("/response_format/type"),
        Some(&json!("json_object"))
    );
}

#[tokio::test]
async fn test_fallback_system_one_over_gemini_loopback_json_mode() {
    let server = MockHttpServer::start(vec![CannedHttpResponse::json(
        200,
        "OK",
        &json!({
            "candidates": [{
                "content": {
                    "parts": [{
                        "text": "```json\n{\"answers\":{\"overtraining_risk\":{\"type\":\"noul\",\"noul\":0.81},\"missed_key_session\":{\"type\":\"noul\",\"noul\":0.15},\"schedule_conflict\":{\"type\":\"noul\",\"noul\":0.6},\"action_triage\":{\"type\":\"choice\",\"choice\":\"downgrade_today\",\"confidence\":0.88,\"probabilities\":{\"keep_plan\":0.05,\"downgrade_today\":0.88,\"swap_rest\":0.05,\"restructure_week\":0.02}},\"session_readiness_fit\":{\"type\":\"score\",\"score\":1.2,\"confidence\":0.75,\"legend\":{\"0\":\"unsafe\",\"1\":\"poor\"},\"probabilities\":{\"0\":0.1,\"1\":0.7,\"2\":0.2}}}}\n```"
                    }]
                },
                "finishReason": "STOP"
            }],
            "usageMetadata": { "promptTokenCount": 300, "candidatesTokenCount": 120 }
        }),
    )]);

    let gemini: Arc<dyn LlmProvider> = Arc::new(
        GeminiClient::new(GeminiClientConfig {
            base_url: server.base_url.clone(),
            api_key: Zeroizing::new("gemini-fallback-key".to_owned()),
            default_model: "gemini-3.5-flash-lite".to_owned(),
            timeout: Duration::from_secs(5),
            stream_first_byte_timeout: Duration::from_secs(5),
            allow_loopback_http: true,
        })
        .unwrap(),
    );
    let fallback = LlmFallbackSystemOne::new(gemini);
    let res = evaluate_sync_triage(
        &fallback,
        "gemini-3.5-flash-lite",
        &SyncTriageInput {
            date: "2026-12-31".to_owned(),
            readiness_score: 50.0,
            hrv_ms: Some(46.0),
            hrv_delta_pct: Some(-20.0),
            resting_hr_bpm: Some(56.0),
            resting_hr_delta_bpm: Some(5.0),
            sleep_duration_min: Some(310.0),
            sleep_debt_hours_7d: Some(5.0),
            ctl: 58.0,
            atl: 84.0,
            tsb: -26.0,
            acwr: Some(1.45),
            stress_avg: Some(45),
            body_battery_morning: Some(52),
            recovery_sensitivity: RecoverySensitivity::Balanced,
            missed_key_sessions_7d: 0,
            planned_sessions_today: Vec::new(),
            active_life_events: Vec::new(),
        },
    )
    .await
    .unwrap();

    assert_eq!(res.decision_layer, DecisionLayer::LlmFallback);
    assert_eq!(res.recommended_action, RecommendedAction::DowngradeToday);
    assert!((res.overtraining_risk - 0.81).abs() < 1e-6);
    assert_eq!(res.usage.provider, "llm_fallback");
}

#[tokio::test]
async fn test_clients_reject_ssrf_and_model_path_traversal() {
    let ssrf_err = JevClient::new(&JevClientConfig {
        base_url: Url::parse("http://api.typesafe.ai").unwrap(),
        api_key: Zeroizing::new("jev-key-123456".to_owned()),
        model: "jev-latest".to_owned(),
        timeout: Duration::from_secs(5),
        max_retries: 0,
        base_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_secs(1),
        allow_loopback_http: true,
    })
    .unwrap_err();
    assert!(matches!(ssrf_err, AiError::SsrfRejected(_)));

    let server = MockHttpServer::start(Vec::new());
    let gemini = GeminiClient::new(GeminiClientConfig {
        base_url: server.base_url.clone(),
        api_key: Zeroizing::new("gemini-key-123456".to_owned()),
        default_model: "gemini-3.5-flash-lite".to_owned(),
        timeout: Duration::from_secs(5),
        stream_first_byte_timeout: Duration::from_secs(5),
        allow_loopback_http: true,
    })
    .unwrap();
    let traversal = gemini
        .generate(&LlmRequest {
            model: Some("../admin".to_owned()),
            system_prompt: None,
            messages: vec![LlmMessage::user("hi")],
            tools: Vec::new(),
            temperature: None,
            max_output_tokens: None,
        })
        .await
        .unwrap_err();
    assert!(matches!(traversal, AiError::BadRequest(_)));
    assert!(server.recorded().is_empty());
}

#[tokio::test]
async fn test_openrouter_root_base_url_posts_to_chat_completions() {
    let server = MockHttpServer::start(vec![CannedHttpResponse::json(
        200,
        "OK",
        &json!({
            "choices": [{
                "message": { "role": "assistant", "content": "Steady Z2 today." },
                "finish_reason": "stop"
            }],
            "usage": { "prompt_tokens": 20, "completion_tokens": 6 }
        }),
    )]);
    let client = OpenRouterClient::new(OpenRouterClientConfig {
        base_url: server.base_url.clone(),
        api_key: Zeroizing::new("or-key-123456".to_owned()),
        default_model: "google/gemini-3.5-flash-lite".to_owned(),
        app_referer: None,
        app_title: None,
        timeout: Duration::from_secs(5),
        stream_first_byte_timeout: Duration::from_secs(5),
        allow_loopback_http: true,
    })
    .unwrap();
    let resp = client
        .generate(&LlmRequest {
            model: None,
            system_prompt: None,
            messages: vec![LlmMessage::user("Brief?")],
            tools: Vec::new(),
            temperature: Some(0.2),
            max_output_tokens: Some(64),
        })
        .await
        .unwrap();
    assert_eq!(resp.content, "Steady Z2 today.");
    assert_eq!(server.recorded()[0].target, "/chat/completions");
}
