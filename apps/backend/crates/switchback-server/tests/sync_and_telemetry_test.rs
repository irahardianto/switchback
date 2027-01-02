//! Black-box integration tests for manual sync, cron OIDC sync, telemetry reads, and FIT/ZIP uploads.

mod common;

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{Method, Request, StatusCode};
use serde_json::json;
use switchback_server::build_router;
use switchback_server::middleware::DEV_LOCAL_TOKEN;

#[tokio::test]
async fn test_manual_sync_lifecycle_status_history_and_404() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (sync_status, _, sync_json) =
        common::send_dev_json(&app, Method::POST, "/api/v1/sync", &json!({})).await;
    assert_eq!(sync_status, StatusCode::OK);
    let job_id = sync_json["job_id"].as_str().expect("job_id").to_owned();
    assert!(
        matches!(sync_json["status"].as_str(), Some("completed" | "partial")),
        "unexpected sync status: {}",
        sync_json["status"]
    );

    let (no_fit_status, _, no_fit_json) = common::send_dev_json(
        &app,
        Method::POST,
        "/api/v1/sync",
        &json!({ "include_fit_streams": false }),
    )
    .await;
    assert_eq!(no_fit_status, StatusCode::OK);
    assert_eq!(no_fit_json["status"], "completed");

    let (st_status, _, st_json) = common::get_dev_json(&app, "/api/v1/sync/status").await;
    assert_eq!(st_status, StatusCode::OK);
    assert_eq!(st_json["provider_mode"], "mock");
    assert_eq!(st_json["last_job"]["job_id"], no_fit_json["job_id"]);

    let (hist_status, _, hist_json) = common::get_dev_json(&app, "/api/v1/sync/history").await;
    assert_eq!(hist_status, StatusCode::OK);
    let found = hist_json["items"]
        .as_array()
        .expect("items array")
        .iter()
        .any(|item| item["job_id"] == job_id);
    assert!(found, "sync job must appear in history");

    let (job_status, _, job_json) =
        common::get_dev_json(&app, &format!("/api/v1/sync/jobs/{job_id}")).await;
    assert_eq!(job_status, StatusCode::OK);
    assert_eq!(job_json["job_id"], job_id);

    let (missing_status, missing_headers, missing_bytes) = common::send_empty(
        &app,
        Method::GET,
        "/api/v1/sync/jobs/nonexistent-job-999",
        Some(DEV_LOCAL_TOKEN),
    )
    .await;
    common::assert_problem_json(
        missing_status,
        &missing_headers,
        &missing_bytes,
        StatusCode::NOT_FOUND,
    );
}

#[tokio::test]
async fn test_internal_cron_sync_requires_oidc_and_rejects_dev_token() {
    let state = common::build_state_with_cron_verifier().await;
    let app = build_router(state);
    let body = json!({
        "slot": "manual_batch",
        "triggered_at": "2026-12-31T11:00:00Z",
        "target_uids": null
    });

    let (missing_status, missing_headers, missing_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/internal/cron/sync",
            bearer_token: None,
            extra_headers: &[],
            body: &body,
        },
    )
    .await;
    common::assert_problem_json(
        missing_status,
        &missing_headers,
        &missing_bytes,
        StatusCode::UNAUTHORIZED,
    );

    let (dev_status, dev_headers, dev_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/internal/cron/sync",
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &body,
        },
    )
    .await;
    common::assert_problem_json(
        dev_status,
        &dev_headers,
        &dev_bytes,
        StatusCode::UNAUTHORIZED,
    );

    let (ok_status, _, ok_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::POST,
            uri: "/internal/cron/sync",
            bearer_token: Some(common::VALID_CRON_OIDC_TOKEN),
            extra_headers: &[],
            body: &body,
        },
    )
    .await;
    assert_eq!(ok_status, StatusCode::OK);
    let ok_json = common::decode_json(&ok_bytes);
    assert_eq!(ok_json["slot"], "manual_batch");
    assert!(ok_json["processed_users"].as_u64().unwrap_or(0) >= 1);
    let completed_or_partial =
        ok_json["succeeded"].as_u64().unwrap_or(0) + ok_json["partial"].as_u64().unwrap_or(0);
    assert!(completed_or_partial >= 1);
}

#[tokio::test]
async fn test_telemetry_seeded_reads_and_equal_columnar_streams() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (w_status, _, w_json) = common::get_dev_json(&app, "/api/v1/telemetry/wellness").await;
    assert_eq!(w_status, StatusCode::OK);
    assert!(!w_json["items"].as_array().expect("items").is_empty());

    let (bad_status, bad_headers, bad_bytes) = common::send_empty(
        &app,
        Method::GET,
        "/api/v1/telemetry/wellness/not-a-date",
        Some(DEV_LOCAL_TOKEN),
    )
    .await;
    common::assert_problem_json(
        bad_status,
        &bad_headers,
        &bad_bytes,
        StatusCode::BAD_REQUEST,
    );

    let (bio_status, _, _) = common::get_dev_json(&app, "/api/v1/telemetry/biometrics").await;
    assert_eq!(bio_status, StatusCode::OK);

    let (list_status, _, list_json) =
        common::get_dev_json(&app, "/api/v1/telemetry/activities").await;
    assert_eq!(list_status, StatusCode::OK);
    assert!(!list_json["items"].as_array().expect("items").is_empty());

    let (detail_status, _, detail_json) =
        common::get_dev_json(&app, "/api/v1/telemetry/activities/17823400123").await;
    assert_eq!(detail_status, StatusCode::OK);
    assert_eq!(detail_json["activity_id"], "17823400123");

    let (str_status, _, str_json) = common::get_dev_json(
        &app,
        "/api/v1/telemetry/activities/17823400123/streams?downsample_max_points=50",
    )
    .await;
    assert_eq!(str_status, StatusCode::OK);
    let sample_count =
        usize::try_from(str_json["sample_count"].as_u64().expect("sample_count")).expect("usize");
    assert!(sample_count > 0 && sample_count <= 50);
    for col in [
        "timestamps_sec",
        "heart_rate_bpm",
        "power_watts",
        "cadence",
        "speed_mps",
        "altitude_m",
        "lat",
        "lon",
        "temperature_c",
    ] {
        assert_eq!(
            str_json[col].as_array().expect("column array").len(),
            sample_count,
            "column {col} length mismatch"
        );
    }

    let (bench_status, _, bench_json) =
        common::get_dev_json(&app, "/api/v1/telemetry/benchmarks").await;
    assert_eq!(bench_status, StatusCode::OK);
    assert!(bench_json["running"]["vdot"].as_f64().is_some());
}

#[allow(clippy::expect_used)]
async fn upload_fit_multipart(
    app: &axum::Router,
    filename: &str,
    payload: &[u8],
    name_override: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let boundary = "----switchbackFitBoundary123";
    let body = common::build_multipart_upload(boundary, filename, payload, name_override);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/telemetry/activities/upload-fit")
        .header(AUTHORIZATION, format!("Bearer {DEV_LOCAL_TOKEN}"))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("build multipart request");
    common::request_bytes(app, req).await
}

#[tokio::test]
async fn test_upload_fit_valid_binary_creates_activity_and_streams() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);
    let fit_bytes = common::build_synthetic_fit(30);

    let (status, _, bytes) =
        upload_fit_multipart(&app, "morning.fit", &fit_bytes, Some("Integration FIT Run")).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "body: {}",
        String::from_utf8_lossy(&bytes)
    );
    let created = common::decode_json(&bytes);
    assert_eq!(created["name"], "Integration FIT Run");
    let activity_id = created["activity_id"].as_str().expect("activity_id");

    let (streams_status, _, streams) = common::get_dev_json(
        &app,
        &format!("/api/v1/telemetry/activities/{activity_id}/streams"),
    )
    .await;
    assert_eq!(streams_status, StatusCode::OK);
    assert_eq!(streams["activity_id"], activity_id);
    assert_eq!(streams["sample_count"], 30);
}

#[tokio::test]
async fn test_upload_fit_security_gates_and_body_limit_override() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);
    let fit_bytes = common::build_synthetic_fit(10);

    // Path traversal in ZIP entry -> 400
    let traversal_zip = common::build_stored_zip("../evil.fit", &fit_bytes);
    let (trav_status, trav_headers, trav_bytes) =
        upload_fit_multipart(&app, "evil.zip", &traversal_zip, None).await;
    common::assert_problem_json(
        trav_status,
        &trav_headers,
        &trav_bytes,
        StatusCode::BAD_REQUEST,
    );

    // High-ratio deflated ZIP bomb (>100x, >64 KiB) -> 400
    let bomb_zip = common::build_deflated_zip_bomb("bomb.fit", 1000);
    let (bomb_status, bomb_headers, bomb_bytes) =
        upload_fit_multipart(&app, "bomb.zip", &bomb_zip, None).await;
    common::assert_problem_json(
        bomb_status,
        &bomb_headers,
        &bomb_bytes,
        StatusCode::BAD_REQUEST,
    );

    // Invalid magic bytes -> 415
    let (magic_status, magic_headers, magic_bytes) =
        upload_fit_multipart(&app, "plain.fit", b"plain text not fit", None).await;
    common::assert_problem_json(
        magic_status,
        &magic_headers,
        &magic_bytes,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
    );

    // > 1 MiB payload (1.2 MiB with PK header) must bypass outer 1 MiB limit (not 413!)
    let mut over_1mib = vec![0_u8; 1_258_291];
    over_1mib[..4].copy_from_slice(b"PK\x03\x04");
    let (big_status, big_headers, big_bytes) =
        upload_fit_multipart(&app, "oversize-check.zip", &over_1mib, None).await;
    assert_ne!(big_status, StatusCode::PAYLOAD_TOO_LARGE);
    common::assert_problem_json(
        big_status,
        &big_headers,
        &big_bytes,
        StatusCode::BAD_REQUEST,
    );
}
