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
