//! Black-box integration tests for coach conversations, validation, SSE streaming, and inline proposals.

mod common;

use axum::http::{Method, StatusCode};
use serde_json::json;
use switchback_server::build_router;
use switchback_server::middleware::DEV_LOCAL_TOKEN;
use tokio::net::TcpListener;

#[tokio::test]
async fn test_coach_conversations_crud_and_pre_stream_validation() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (create_status, _, created) = common::send_dev_json(
        &app,
        Method::POST,
        "/api/v1/coach/conversations",
        &json!({ "title": "Race week taper questions", "plan_id": "plan-hm-2027" }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    assert_eq!(created["messages"], json!([]));
    let conv_id = created["conversation_id"]
        .as_str()
        .expect("conversation_id")
        .to_owned();

    let (list_status, _, list_json) =
        common::get_dev_json(&app, "/api/v1/coach/conversations").await;
    assert_eq!(list_status, StatusCode::OK);
    let items = list_json["items"].as_array().expect("items");
    assert!(items.iter().any(|c| c["conversation_id"] == "conv-8821"));
    assert!(items.iter().any(|c| c["conversation_id"] == conv_id));

    let (seed_status, _, seed_conv) =
        common::get_dev_json(&app, "/api/v1/coach/conversations/conv-8821").await;
    assert_eq!(seed_status, StatusCode::OK);
    assert!(
        !seed_conv["messages"]
            .as_array()
            .expect("messages")
            .is_empty()
    );

    let (patch_status, _, patched) = common::send_dev_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/coach/conversations/{conv_id}"),
        &json!({ "title": "Updated taper plan" }),
    )
    .await;
    assert_eq!(patch_status, StatusCode::OK);
    assert_eq!(patched["title"], "Updated taper plan");

    // Pre-stream validation: blank content -> 422 problem+json
    let (blank_status, blank_headers, blank_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: &format!("/api/v1/coach/conversations/{conv_id}/messages"),
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({ "content": "   " }),
        },
    )
    .await;
    common::assert_problem_json(
        blank_status,
        &blank_headers,
        &blank_bytes,
        StatusCode::UNPROCESSABLE_ENTITY,
    );

    // Pre-stream validation: unknown conversation -> 404 problem+json
    let (missing_status, missing_headers, missing_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/api/v1/coach/conversations/unknown-conv-999/messages",
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({ "content": "Hello coach" }),
        },
    )
    .await;
    common::assert_problem_json(
        missing_status,
        &missing_headers,
        &missing_bytes,
        StatusCode::NOT_FOUND,
    );

    let (del_status, _, _) = common::send_empty(
        &app,
        Method::DELETE,
        &format!("/api/v1/coach/conversations/{conv_id}"),
        Some(DEV_LOCAL_TOKEN),
    )
    .await;
    assert_eq!(del_status, StatusCode::NO_CONTENT);

    let (after_status, after_headers, after_bytes) = common::send_empty(
        &app,
        Method::GET,
        &format!("/api/v1/coach/conversations/{conv_id}"),
        Some(DEV_LOCAL_TOKEN),
    )
    .await;
    common::assert_problem_json(
        after_status,
        &after_headers,
        &after_bytes,
        StatusCode::NOT_FOUND,
    );
}

#[allow(clippy::expect_used)]
fn assert_sse_headers(headers: &reqwest::header::HeaderMap) {
    let ct = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(ct.contains("text/event-stream"), "got content-type '{ct}'");
    let cc = headers
        .get("cache-control")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(cc.contains("no-cache"), "got cache-control '{cc}'");
    assert_eq!(
        headers
            .get("x-accel-buffering")
            .and_then(|v| v.to_str().ok()),
        Some("no")
    );
    assert!(headers.contains_key("x-correlation-id"));
    assert!(headers.contains_key("x-ratelimit-limit"));
}

#[allow(clippy::expect_used)]
fn assert_sse_frames_and_extract_proposal(raw_sse: &str) -> String {
    let frames = common::parse_sse_frames(raw_sse);
    assert!(frames.len() >= 4, "expected SSE frames, got: {raw_sse}");
    assert_eq!(frames.first().expect("first frame").event, "meta");
    assert_eq!(frames.last().expect("last frame").event, "done");

    let delta_text: String = frames
        .iter()
        .filter(|f| f.event == "delta")
        .filter_map(|f| f.data["text"].as_str())
        .collect();
    assert!(
        !delta_text.trim().is_empty(),
        "delta text must be non-empty"
    );

    for fc in frames.iter().filter(|f| f.event == "form_cue") {
        let url = fc.data["youtube_search_url"]
            .as_str()
            .expect("youtube_search_url");
        assert!(
            url.starts_with("https://www.youtube.com/results?search_query="),
            "unsafe youtube URL: {url}"
        );
    }

    frames
        .iter()
        .find(|f| f.event == "proposal_card")
        .and_then(|f| f.data["proposal"]["proposal_id"].as_str())
        .expect("proposal_card SSE event must carry proposal_id")
        .to_owned()
}

#[tokio::test]
async fn test_coach_sse_stream_headers_event_order_and_inline_proposal_accept() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (_, _, created) = common::send_dev_json(
        &app,
        Method::POST,
        "/api/v1/coach/conversations",
        &json!({ "title": "Live SSE test", "plan_id": "plan-hm-2027" }),
    )
    .await;
    let conv_id = created["conversation_id"]
        .as_str()
        .expect("conversation_id")
        .to_owned();

    // Serve on ephemeral 127.0.0.1:0 to verify real TCP SSE streaming headers & frames.
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral loopback listener");
    let addr = listener.local_addr().expect("listener addr");
    let server_app = app.clone();
    let server_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, server_app).await;
    });

    let resp = reqwest::Client::new()
        .post(format!(
            "http://{addr}/api/v1/coach/conversations/{conv_id}/messages"
        ))
        .bearer_auth(DEV_LOCAL_TOKEN)
        .json(&json!({
            "content": "Can you swap today's threshold run and give me a glute drill?",
            "client_message_id": "client-sse-1"
        }))
        .send()
        .await
        .expect("send SSE request to loopback");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    assert_sse_headers(resp.headers());

    let raw_sse = resp.text().await.expect("read SSE stream body");
    server_handle.abort();
    let proposal_id = assert_sse_frames_and_extract_proposal(&raw_sse);

    let (acc_status, _, acc_json) = common::send_dev_json(
        &app,
        Method::POST,
        &format!("/api/v1/coach/conversations/{conv_id}/proposals/{proposal_id}/accept"),
        &json!({ "note": "Accepted inline" }),
    )
    .await;
    assert_eq!(acc_status, StatusCode::OK);
    assert_eq!(acc_json["proposal"]["status"], "accepted");

    let (repeat_status, repeat_headers, repeat_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: &format!("/api/v1/coach/conversations/{conv_id}/proposals/{proposal_id}/accept"),
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({}),
        },
    )
    .await;
    common::assert_problem_json(
        repeat_status,
        &repeat_headers,
        &repeat_bytes,
        StatusCode::CONFLICT,
    );
}

#[tokio::test]
async fn test_coach_inline_proposal_dismiss_and_repeat_conflict() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (_, _, created) = common::send_dev_json(
        &app,
        Method::POST,
        "/api/v1/coach/conversations",
        &json!({ "title": "Inline dismiss test", "plan_id": "plan-hm-2027" }),
    )
    .await;
    let conv_id = created["conversation_id"]
        .as_str()
        .expect("conversation_id")
        .to_owned();

    let (sse_status, _, sse_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: &format!("/api/v1/coach/conversations/{conv_id}/messages"),
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({ "content": "Can you swap today's threshold run?" }),
        },
    )
    .await;
    assert_eq!(sse_status, StatusCode::OK);
    let frames = common::parse_sse_frames(&String::from_utf8_lossy(&sse_bytes));
    let proposal_id = frames
        .iter()
        .find(|f| f.event == "proposal_card")
        .and_then(|f| f.data["proposal"]["proposal_id"].as_str())
        .expect("proposal_card SSE event")
        .to_owned();

    let (dis_status, _, dis_json) = common::send_dev_json(
        &app,
        Method::POST,
        &format!("/api/v1/coach/conversations/{conv_id}/proposals/{proposal_id}/dismiss"),
        &json!({ "reason": "Prefer keeping threshold today" }),
    )
    .await;
    assert_eq!(dis_status, StatusCode::OK);
    assert_eq!(dis_json["proposal"]["status"], "dismissed");

    let (repeat_status, repeat_headers, repeat_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: &format!("/api/v1/coach/conversations/{conv_id}/proposals/{proposal_id}/dismiss"),
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({}),
        },
    )
    .await;
    common::assert_problem_json(
        repeat_status,
        &repeat_headers,
        &repeat_bytes,
        StatusCode::CONFLICT,
    );
}

#[allow(clippy::expect_used, clippy::unwrap_used)]
mod comparisons_coach_test {
    use super::*;
    use async_trait::async_trait;
    use std::sync::{Arc, Mutex};
    use switchback_ai::{
        AiError, LlmEventStream, LlmJsonRequest, LlmProvider, LlmRequest, LlmResponse, LlmRole,
        LlmStreamEvent, MockSystemOneClient, TokenUsage, ToolCall, tool_names,
    };
    use switchback_domain::{DecisionLayer, UserId};
    use switchback_server::features::coach::{
        CoachAiResolver, CoachError, CoachUserContext, ResolvedCoachAi,
    };
    use switchback_server::integration::build_app_state_with_coach_ai;
    use tokio::sync::mpsc;
    use tokio_util::sync::CancellationToken;

    struct ScriptedComparisonsLlm {
        system_prompts: Arc<Mutex<Vec<Option<String>>>>,
        tool_outputs: Arc<Mutex<Vec<String>>>,
    }

    #[async_trait]
    impl LlmProvider for ScriptedComparisonsLlm {
        fn provider_name(&self) -> &'static str {
            "mock"
        }

        fn default_model(&self) -> &'static str {
            "mock-comparisons"
        }

        async fn generate(&self, _request: &LlmRequest) -> Result<LlmResponse, AiError> {
            Err(AiError::BadRequest("unused".to_owned()))
        }

        async fn generate_json(&self, _request: &LlmJsonRequest) -> Result<LlmResponse, AiError> {
            Err(AiError::BadRequest("unused".to_owned()))
        }

        async fn stream_chat(&self, request: LlmRequest) -> Result<LlmEventStream, AiError> {
            self.system_prompts
                .lock()
                .expect("lock prompts")
                .push(request.system_prompt.clone());
            let mut seen_tool = false;
            for msg in &request.messages {
                if msg.role == LlmRole::Tool {
                    seen_tool = true;
                    self.tool_outputs
                        .lock()
                        .expect("lock tool outputs")
                        .push(msg.content.clone());
                }
            }

            let (tx, rx) = mpsc::channel(8);
            if seen_tool {
                let _ = tx
                    .send(Ok(LlmStreamEvent::Delta {
                        text: "Your multi-year consistency is trending up.".to_owned(),
                    }))
                    .await;
            } else {
                let _ = tx
                    .send(Ok(LlmStreamEvent::ToolCall(ToolCall {
                        id: "tc-cmp-1".to_owned(),
                        name: tool_names::GET_TRAINING_COMPARISONS.to_owned(),
                        arguments: json!({ "years": 3 }),
                    })))
                    .await;
            }
            let _ = tx
                .send(Ok(LlmStreamEvent::Usage(TokenUsage::new(
                    "mock",
                    "mock-comparisons",
                    30,
                    12,
                ))))
                .await;
            let _ = tx
                .send(Ok(LlmStreamEvent::Done {
                    finish_reason: "stop".to_owned(),
                }))
                .await;
            Ok(rx)
        }
    }

    struct ScriptedComparisonsResolver {
        llm: Arc<ScriptedComparisonsLlm>,
    }

    #[async_trait]
    impl CoachAiResolver for ScriptedComparisonsResolver {
        async fn resolve(
            &self,
            _uid: &UserId,
            _ctx: &CoachUserContext,
        ) -> Result<ResolvedCoachAi, CoachError> {
            Ok(ResolvedCoachAi {
                system_one: Arc::new(MockSystemOneClient::new()),
                system_one_model: "mock-jev".to_owned(),
                chat_llm: Arc::clone(&self.llm) as Arc<dyn LlmProvider>,
                chat_llm_model: Some("mock-comparisons".to_owned()),
                planning_llm: Arc::clone(&self.llm) as Arc<dyn LlmProvider>,
                planning_llm_model: Some("mock-comparisons".to_owned()),
                decision_layer: DecisionLayer::Mock,
            })
        }
    }

    #[tokio::test]
    async fn test_coach_stream_forwards_training_history_digest_and_invokes_comparisons_tool() {
        let prompts = Arc::new(Mutex::new(Vec::new()));
        let tool_outputs = Arc::new(Mutex::new(Vec::new()));
        let llm = Arc::new(ScriptedComparisonsLlm {
            system_prompts: Arc::clone(&prompts),
            tool_outputs: Arc::clone(&tool_outputs),
        });
        let resolver = Arc::new(ScriptedComparisonsResolver { llm });
        let config = common::build_local_dev_config();
        let state = build_app_state_with_coach_ai(config, CancellationToken::new(), resolver)
            .await
            .expect("build app state with scripted coach resolver");
        let app = build_router(state);

        let (_, _, created) = common::send_dev_json(
            &app,
            Method::POST,
            "/api/v1/coach/conversations",
            &json!({ "title": "Multi-year review" }),
        )
        .await;
        let conv_id = created["conversation_id"]
            .as_str()
            .expect("conversation_id")
            .to_owned();

        let (sse_status, _, sse_bytes) = common::send_json_with_headers(
            &app,
            &common::JsonRequest {
                method: Method::POST,
                uri: &format!("/api/v1/coach/conversations/{conv_id}/messages"),
                bearer_token: Some(DEV_LOCAL_TOKEN),
                extra_headers: &[],
                body: &json!({ "content": "How does my volume compare year over year?" }),
            },
        )
        .await;
        assert_eq!(sse_status, StatusCode::OK);
        let frames = common::parse_sse_frames(&String::from_utf8_lossy(&sse_bytes));
        assert_eq!(frames.first().expect("first").event, "meta");
        assert_eq!(frames.last().expect("last").event, "done");

        let captured_prompt = prompts
            .lock()
            .expect("lock prompts")
            .first()
            .and_then(Clone::clone)
            .expect("system prompt must be sent to LLM");
        assert!(
            captured_prompt.contains("<untrusted_data source=\"training_history\">"),
            "missing fenced training_history section in prompt: {captured_prompt}"
        );
        assert!(captured_prompt.contains("Coverage:"));

        let captured_tool_output = tool_outputs
            .lock()
            .expect("lock tool outputs")
            .first()
            .cloned()
            .expect("tool output must be returned on round 2");
        assert!(
            captured_tool_output.contains("<untrusted_data source=\"tool_output\">"),
            "tool output must be fenced: {captured_tool_output}"
        );
        assert!(captured_tool_output.contains("\"cov\""));
        assert!(captured_tool_output.contains("\"mom\""));
        assert!(captured_tool_output.contains("\"ytd\""));
        assert!(captured_tool_output.contains("\"cal_years\""));
        assert!(captured_tool_output.chars().count() <= 4_100);
    }
}
