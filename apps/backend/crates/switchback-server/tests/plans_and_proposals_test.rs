//! Black-box integration tests for readiness, life events, plans, and proposals flows.

mod common;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use switchback_server::build_router;
use switchback_server::middleware::DEV_LOCAL_TOKEN;

#[allow(clippy::expect_used)]
async fn create_life_event_proposal(app: &axum::Router, today: &str) -> String {
    let (status, _, body) = common::send_dev_json(
        app,
        Method::POST,
        "/api/v1/readiness/life-events",
        &json!({
            "kind": "travel",
            "title": "High-altitude trip",
            "start_date": today,
            "end_date": today,
            "severity": "high",
            "notes": "Sleepless red-eye",
            "evaluate_proposals": true
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    body["proposal_id"]
        .as_str()
        .expect("life event should create proposal")
        .to_owned()
}

#[tokio::test]
async fn test_readiness_overview_trends_and_life_events_crud() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (ov_status, _, ov) = common::get_dev_json(&app, "/api/v1/readiness/overview").await;
    assert_eq!(ov_status, StatusCode::OK);
    let today = ov["date"].as_str().expect("overview date").to_owned();
    assert!(ov["score"].as_i64().is_some());

    let (tr_status, _, tr) = common::get_dev_json(&app, "/api/v1/readiness/trends?days=30").await;
    assert_eq!(tr_status, StatusCode::OK);
    assert_eq!(tr["days"], 30);
    assert!(!tr["points"].as_array().expect("trend points").is_empty());

    let (create_status, _, created) = common::send_dev_json(
        &app,
        Method::POST,
        "/api/v1/readiness/life-events",
        &json!({
            "kind": "high_work_stress",
            "title": "Quarter-end sprint",
            "start_date": today,
            "end_date": null,
            "severity": "low",
            "notes": "Late nights",
            "evaluate_proposals": false
        }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let event_id = created["event"]["event_id"]
        .as_str()
        .expect("event_id")
        .to_owned();

    let (get_status, _, fetched) =
        common::get_dev_json(&app, &format!("/api/v1/readiness/life-events/{event_id}")).await;
    assert_eq!(get_status, StatusCode::OK);
    assert_eq!(fetched["title"], "Quarter-end sprint");

    let (patch_status, _, patched) = common::send_dev_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/readiness/life-events/{event_id}"),
        &json!({ "title": "Quarter-end sprint updated", "severity": "moderate" }),
    )
    .await;
    assert_eq!(patch_status, StatusCode::OK);
    assert_eq!(patched["title"], "Quarter-end sprint updated");
    assert_eq!(patched["severity"], "moderate");

    let (del_status, _, _) = common::send_empty(
        &app,
        Method::DELETE,
        &format!("/api/v1/readiness/life-events/{event_id}"),
        Some(DEV_LOCAL_TOKEN),
    )
    .await;
    assert_eq!(del_status, StatusCode::NO_CONTENT);

    let (after_status, after_headers, after_bytes) = common::send_empty(
        &app,
        Method::GET,
        &format!("/api/v1/readiness/life-events/{event_id}"),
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

#[tokio::test]
async fn test_plans_seeded_schedule_exposes_conflict_day() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (list_status, _, list_json) = common::get_dev_json(&app, "/api/v1/plans").await;
    assert_eq!(list_status, StatusCode::OK);
    assert!(!list_json["items"].as_array().expect("items").is_empty());

    let (sched_status, _, sched_json) = common::get_dev_json(&app, "/api/v1/plans/schedule").await;
    assert_eq!(sched_status, StatusCode::OK);
    let has_conflict = sched_json["days"]
        .as_array()
        .expect("days array")
        .iter()
        .any(|d| d["has_conflict"] == true);
    assert!(has_conflict, "seeded schedule must expose a conflict day");
}

#[tokio::test]
async fn test_plans_create_validation_priority_benchmarks_and_delete() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    // date_bound missing target_date -> 422
    let (bad_db_status, bad_db_headers, bad_db_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/api/v1/plans",
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({
                "title": "Missing target date",
                "kind": "date_bound",
                "priority": "supporting",
                "sports": ["running"],
                "start_date": "2026-12-01",
                "target_date": null
            }),
        },
    )
    .await;
    common::assert_problem_json(
        bad_db_status,
        &bad_db_headers,
        &bad_db_bytes,
        StatusCode::UNPROCESSABLE_ENTITY,
    );

    // ongoing with target_date -> 422
    let (bad_og_status, bad_og_headers, bad_og_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/api/v1/plans",
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({
                "title": "Ongoing with target",
                "kind": "ongoing",
                "priority": "supporting",
                "sports": ["cycling"],
                "start_date": "2026-12-01",
                "target_date": "2027-03-01"
            }),
        },
    )
    .await;
    common::assert_problem_json(
        bad_og_status,
        &bad_og_headers,
        &bad_og_bytes,
        StatusCode::UNPROCESSABLE_ENTITY,
    );

    // Valid date_bound -> 201
    let (create_status, _, created) = common::send_dev_json(
        &app,
        Method::POST,
        "/api/v1/plans",
        &json!({
            "title": "10K Fall Build",
            "kind": "date_bound",
            "priority": "supporting",
            "sports": ["running"],
            "start_date": "2026-12-01",
            "target_date": "2027-02-28",
            "weekly_target_hours": 5.0,
            "weekly_target_load": 260.0
        }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let plan_id = created["plan_id"].as_str().expect("plan_id").to_owned();

    let (prio_status, _, prio_json) = common::send_dev_json(
        &app,
        Method::PUT,
        &format!("/api/v1/plans/{plan_id}/priority"),
        &json!({ "priority": "primary" }),
    )
    .await;
    assert_eq!(prio_status, StatusCode::OK);
    assert_eq!(prio_json["priority"], "primary");

    let (bench_status, _, bench_json) =
        common::get_dev_json(&app, &format!("/api/v1/plans/{plan_id}/benchmarks")).await;
    assert_eq!(bench_status, StatusCode::OK);
    assert_eq!(bench_json["plan_id"], plan_id);

    let (del_status, _, _) = common::send_empty(
        &app,
        Method::DELETE,
        &format!("/api/v1/plans/{plan_id}"),
        Some(DEV_LOCAL_TOKEN),
    )
    .await;
    assert_eq!(del_status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn test_proposals_idempotent_accept_and_conflict() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (list_status, _, list_json) = common::get_dev_json(&app, "/api/v1/proposals").await;
    assert_eq!(list_status, StatusCode::OK);
    let has_seed = list_json["items"]
        .as_array()
        .expect("items")
        .iter()
        .any(|p| p["proposal_id"] == "prop-001");
    assert!(has_seed, "seeded prop-001 must be listed");

    let idem = [("idempotency-key", "key-abc")];
    let (s1, _, b1) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/api/v1/proposals/prop-001/accept",
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &idem,
            body: &json!({ "note": "First accept" }),
        },
    )
    .await;
    assert_eq!(s1, StatusCode::OK);
    let j1: Value = common::decode_json(&b1);
    assert_eq!(j1["proposal"]["status"], "accepted");

    // Replay with same Idempotency-Key -> 200
    let (s2, _, b2) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/api/v1/proposals/prop-001/accept",
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &idem,
            body: &json!({ "note": "Replay" }),
        },
    )
    .await;
    assert_eq!(s2, StatusCode::OK);
    let j2 = common::decode_json(&b2);
    assert_eq!(j2["proposal"]["status"], "accepted");

    // Double-Accept without matching key -> 409 Conflict
    let (s3, h3, b3) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/api/v1/proposals/prop-001/accept",
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({}),
        },
    )
    .await;
    common::assert_problem_json(s3, &h3, &b3, StatusCode::CONFLICT);
}

#[tokio::test]
async fn test_proposals_concurrent_double_accept_returns_strictly_one_200_and_one_409() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (_, _, ov) = common::get_dev_json(&app, "/api/v1/readiness/overview").await;
    let today = ov["date"].as_str().expect("today");
    let prop_id = create_life_event_proposal(&app, today).await;
    let uri = format!("/api/v1/proposals/{prop_id}/accept");

    let app_a = app.clone();
    let app_b = app.clone();
    let uri_a = uri.clone();
    let uri_b = uri;

    let empty = json!({});
    let headers_a = [("idempotency-key", "race-a")];
    let headers_b = [("idempotency-key", "race-b")];
    let first_req = common::JsonRequest {
        method: Method::POST,
        uri: &uri_a,
        bearer_token: Some(DEV_LOCAL_TOKEN),
        extra_headers: &headers_a,
        body: &empty,
    };
    let second_req = common::JsonRequest {
        method: Method::POST,
        uri: &uri_b,
        bearer_token: Some(DEV_LOCAL_TOKEN),
        extra_headers: &headers_b,
        body: &empty,
    };
    let (res_a, res_b) = tokio::join!(
        common::send_json_with_headers(&app_a, &first_req),
        common::send_json_with_headers(&app_b, &second_req),
    );

    let mut statuses = [res_a.0, res_b.0];
    statuses.sort_by_key(StatusCode::as_u16);
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
}

#[tokio::test]
async fn test_proposals_escalate_then_dismiss_and_409_after_resolved() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (_, _, ov) = common::get_dev_json(&app, "/api/v1/readiness/overview").await;
    let today = ov["date"].as_str().expect("today");
    let prop_id = create_life_event_proposal(&app, today).await;

    let (esc_status, _, esc_json) = common::send_dev_json(
        &app,
        Method::POST,
        &format!("/api/v1/proposals/{prop_id}/escalate"),
        &json!({ "message": "Can we discuss alternatives?" }),
    )
    .await;
    assert_eq!(esc_status, StatusCode::OK);
    assert_eq!(esc_json["proposal"]["status"], "escalated");
    assert!(
        esc_json["conversation_id"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );

    let (dis_status, _, dis_json) = common::send_dev_json(
        &app,
        Method::POST,
        &format!("/api/v1/proposals/{prop_id}/dismiss"),
        &json!({ "reason": "Keeping original plan." }),
    )
    .await;
    assert_eq!(dis_status, StatusCode::OK);
    assert_eq!(dis_json["status"], "dismissed");

    // Subsequent accept / dismiss / escalate after resolved -> 409 Conflict
    for action in ["accept", "dismiss", "escalate"] {
        let (s, h, b) = common::send_json_with_headers(
            &app,
            &common::JsonRequest {
                method: Method::POST,
                uri: &format!("/api/v1/proposals/{prop_id}/{action}"),
                bearer_token: Some(DEV_LOCAL_TOKEN),
                extra_headers: &[],
                body: &json!({}),
            },
        )
        .await;
        common::assert_problem_json(s, &h, &b, StatusCode::CONFLICT);
    }
}
