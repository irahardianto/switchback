//! Black-box integration tests for infra probes, `OpenAPI`, auth, config matrix, BYOK, trace, and CORS.

mod common;

use std::collections::BTreeMap;

use axum::body::Body;
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_EXPOSE_HEADERS, ACCESS_CONTROL_REQUEST_HEADERS,
    ACCESS_CONTROL_REQUEST_METHOD, ORIGIN,
};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use switchback_server::build_router;
use switchback_server::config::{AppConfig, ConfigError, env_keys};
use switchback_server::middleware::DEV_LOCAL_TOKEN;

fn valid_prod_env_map() -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    vars.insert(env_keys::APP_ENV.to_owned(), "production".to_owned());
    vars.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "false".to_owned());
    vars.insert(env_keys::STORAGE_MODE.to_owned(), "firestore".to_owned());
    vars.insert(env_keys::PROVIDER_MODE.to_owned(), "garmin".to_owned());
    vars.insert(env_keys::AI_MODE.to_owned(), "live".to_owned());
    vars.insert(
        env_keys::ALLOWED_EMAILS.to_owned(),
        "athlete@example.com".to_owned(),
    );
    vars.insert(env_keys::GCP_PROJECT_ID.to_owned(), "sb-prod".to_owned());
    vars.insert(
        env_keys::FIREBASE_PROJECT_ID.to_owned(),
        "sb-prod".to_owned(),
    );
    vars.insert(
        env_keys::CRON_OIDC_AUDIENCE.to_owned(),
        "https://switchback.run.app/internal/cron/sync".to_owned(),
    );
    vars.insert(
        env_keys::CRON_SERVICE_ACCOUNT_EMAIL.to_owned(),
        "cron@sb-prod.iam.gserviceaccount.com".to_owned(),
    );
    vars.insert(
        env_keys::MASTER_KEK_BASE64.to_owned(),
        common::TEST_KEK_BASE64.to_owned(),
    );
    vars.insert(
        env_keys::CORS_ALLOWED_ORIGINS.to_owned(),
        "https://switchback.web.app".to_owned(),
    );
    vars
}

#[tokio::test]
async fn test_health_ready_and_openapi_include_all_seven_slices() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (health_status, _, health) = common::get_dev_json(&app, "/health").await;
    assert_eq!(health_status, StatusCode::OK);
    assert_eq!(health["status"], "ok");
    assert_eq!(health["service"], "switchback-server");

    let (ready_status, _, ready) = common::get_dev_json(&app, "/ready").await;
    assert_eq!(ready_status, StatusCode::OK);
    assert_eq!(ready["status"], "ready");
    assert_eq!(ready["checks"]["storage"], "ok");
    assert_eq!(ready["checks"]["crypto"], "ok");

    let (spec_status, _, spec) = common::get_dev_json(&app, "/api/v1/openapi.json").await;
    assert_eq!(spec_status, StatusCode::OK);
    let paths = spec["paths"].as_object().expect("openapi paths object");
    for required_path in [
        "/api/v1/auth/me",
        "/api/v1/sync",
        "/api/v1/telemetry/wellness",
        "/api/v1/readiness/overview",
        "/api/v1/plans/schedule",
        "/api/v1/proposals",
        "/api/v1/coach/conversations/{conversation_id}/messages",
    ] {
        assert!(
            paths.contains_key(required_path),
            "missing OpenAPI path {required_path}"
        );
    }
}

#[tokio::test]
async fn test_auth_config_dev_login_and_auth_failures() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let (cfg_status, _, cfg) = common::get_dev_json(&app, "/api/v1/auth/config").await;
    assert_eq!(cfg_status, StatusCode::OK);
    assert_eq!(cfg["auth_mode"], "dev_bypass");
    assert_eq!(cfg["dev_login_enabled"], true);

    let (login_status, _, login) =
        common::send_dev_json(&app, Method::POST, "/api/v1/auth/dev-login", &json!({})).await;
    assert_eq!(login_status, StatusCode::OK);
    assert_eq!(login["access_token"], DEV_LOCAL_TOKEN);
    assert_eq!(login["user"]["uid"], "dev-athlete-001");

    let (bad_status, bad_headers, bad_bytes) =
        common::send_empty(&app, Method::GET, "/api/v1/auth/me", Some("bad-token")).await;
    common::assert_problem_json(
        bad_status,
        &bad_headers,
        &bad_bytes,
        StatusCode::UNAUTHORIZED,
    );

    let forbidden_app = build_router(common::build_custom_verifier_state().await);
    let (forbid_status, forbid_headers, forbid_bytes) =
        common::send_empty(&forbidden_app, Method::GET, "/api/v1/auth/me", Some("any")).await;
    common::assert_problem_json(
        forbid_status,
        &forbid_headers,
        &forbid_bytes,
        StatusCode::FORBIDDEN,
    );
}

#[test]
fn test_app_config_prod_fail_closed_matrix() {
    let base = valid_prod_env_map();
    assert!(AppConfig::from_map(&base).is_ok());

    let cases: [(&str, Option<&str>, &str); 9] = [
        (
            env_keys::DEV_AUTH_BYPASS,
            Some("true"),
            env_keys::DEV_AUTH_BYPASS,
        ),
        (
            env_keys::STORAGE_MODE,
            Some("memory"),
            env_keys::STORAGE_MODE,
        ),
        (
            env_keys::PROVIDER_MODE,
            Some("mock"),
            env_keys::PROVIDER_MODE,
        ),
        (env_keys::AI_MODE, Some("mock"), env_keys::AI_MODE),
        (env_keys::ALLOWED_EMAILS, Some(""), env_keys::ALLOWED_EMAILS),
        (
            env_keys::MASTER_KEK_BASE64,
            None,
            env_keys::MASTER_KEK_BASE64,
        ),
        (
            env_keys::CORS_ALLOWED_ORIGINS,
            Some("*"),
            env_keys::CORS_ALLOWED_ORIGINS,
        ),
        (
            env_keys::CRON_OIDC_AUDIENCE,
            None,
            env_keys::CRON_OIDC_AUDIENCE,
        ),
        (
            env_keys::CRON_SERVICE_ACCOUNT_EMAIL,
            None,
            env_keys::CRON_SERVICE_ACCOUNT_EMAIL,
        ),
    ];

    for (var_key, replacement, expected_err_key) in cases {
        let mut vars = base.clone();
        match replacement {
            Some(val) => {
                vars.insert(var_key.to_owned(), val.to_owned());
            }
            None => {
                vars.remove(var_key);
            }
        }
        let err = AppConfig::from_map(&vars).expect_err("prod guard must reject invalid config");
        match err {
            ConfigError::Invalid { key, .. } => assert_eq!(key, expected_err_key),
        }
    }
}

#[tokio::test]
async fn test_byok_zero_leakage_upsert_list_verify_and_delete() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);
    let secret = "AIzaSySwitchbackSecret9876";

    let (put_status, _, put_bytes) = common::send_json_with_headers(
        &app,
        &common::JsonRequest {
            method: Method::PUT,
            uri: "/api/v1/auth/api-keys/gemini",
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body: &json!({ "api_key": secret, "label": "Primary Gemini" }),
        },
    )
    .await;
    assert_eq!(put_status, StatusCode::OK);
    let put_raw = String::from_utf8_lossy(&put_bytes);
    assert_no_secret_leakage(&put_raw, secret);
    let put_json: Value = common::decode_json(&put_bytes);
    assert_eq!(put_json["configured"], true);
    assert_eq!(put_json["masked_suffix"], "9876");

    let (list_status, _, list_bytes) = common::send_empty(
        &app,
        Method::GET,
        "/api/v1/auth/api-keys",
        Some(DEV_LOCAL_TOKEN),
    )
    .await;
    assert_eq!(list_status, StatusCode::OK);
    let list_raw = String::from_utf8_lossy(&list_bytes);
    assert_no_secret_leakage(&list_raw, secret);
    let list_json = common::decode_json(&list_bytes);
    let gemini = list_json["keys"]
        .as_array()
        .expect("keys array")
        .iter()
        .find(|k| k["provider"] == "gemini")
        .expect("gemini slot");
    assert_eq!(gemini["configured"], true);
    assert_eq!(gemini["masked_suffix"], "9876");

    let (verify_status, _, verify_json) = common::send_dev_json(
        &app,
        Method::POST,
        "/api/v1/auth/api-keys/gemini/verify",
        &json!({}),
    )
    .await;
    assert_eq!(verify_status, StatusCode::OK);
    assert_eq!(verify_json["valid"], true);
    assert_eq!(verify_json["mode"], "mock");

    let (del_status, _, _) = common::send_empty(
        &app,
        Method::DELETE,
        "/api/v1/auth/api-keys/gemini",
        Some(DEV_LOCAL_TOKEN),
    )
    .await;
    assert_eq!(del_status, StatusCode::NO_CONTENT);

    let (_, _, after_del) = common::get_dev_json(&app, "/api/v1/auth/api-keys").await;
    let gemini_after = after_del["keys"]
        .as_array()
        .expect("keys array")
        .iter()
        .find(|k| k["provider"] == "gemini")
        .expect("gemini slot");
    assert_eq!(gemini_after["configured"], false);
    assert!(gemini_after["masked_suffix"].is_null());
}

fn assert_no_secret_leakage(raw_body: &str, secret: &str) {
    assert!(!raw_body.contains(secret), "plaintext secret leaked");
    assert!(!raw_body.contains("ciphertext"), "ciphertext field leaked");
    assert!(!raw_body.contains("wrapped_dek"), "wrapped_dek leaked");
    assert!(!raw_body.contains("nonce"), "nonce field leaked");
}

#[tokio::test]
async fn test_trace_correlation_echo_and_cors_headers() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);
    let custom_cid = "corr-trace-integration-001";
    let traceparent = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";

    let preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/v1/auth/me")
        .header(ORIGIN, "http://localhost:5173")
        .header(ACCESS_CONTROL_REQUEST_METHOD, "GET")
        .header(
            ACCESS_CONTROL_REQUEST_HEADERS,
            "authorization,content-type,traceparent",
        )
        .body(Body::empty())
        .expect("build preflight");
    let (opt_status, opt_headers, _) = common::request_bytes(&app, preflight).await;
    assert!(opt_status.is_success());
    assert_eq!(
        opt_headers
            .get(ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("http://localhost:5173")
    );
    assert_eq!(
        opt_headers
            .get(ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .and_then(|v| v.to_str().ok()),
        Some("true")
    );
    assert!(opt_headers.contains_key(ACCESS_CONTROL_ALLOW_METHODS));
    assert!(opt_headers.contains_key(ACCESS_CONTROL_ALLOW_HEADERS));

    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/auth/me")
        .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
        .header(ORIGIN, "http://localhost:5173")
        .header("traceparent", traceparent)
        .header("x-correlation-id", custom_cid)
        .body(Body::empty())
        .expect("build traced request");
    let (status, headers, _) = common::request_bytes(&app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("x-correlation-id")
            .and_then(|v| v.to_str().ok()),
        Some(custom_cid)
    );
    let exposed = headers
        .get(ACCESS_CONTROL_EXPOSE_HEADERS)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    for expected in [
        "x-correlation-id",
        "x-ratelimit-limit",
        "x-ratelimit-remaining",
        "x-ratelimit-reset",
        "retry-after",
    ] {
        assert!(
            exposed.contains(expected),
            "missing '{expected}' in access-control-expose-headers: '{exposed}'"
        );
    }
}

#[tokio::test]
async fn test_security_headers_and_405_problem_details() {
    let state = common::build_local_dev_state().await;
    let app = build_router(state);

    let expected_headers = [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "strict-origin-when-cross-origin"),
        (
            "strict-transport-security",
            "max-age=31536000; includeSubDomains",
        ),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
        ("cache-control", "no-store"),
    ];

    for uri in ["/health", "/api/v1/auth/me"] {
        let req = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
            .body(Body::empty())
            .expect("build request");
        let (status, headers, _) = common::request_bytes(&app, req).await;
        assert_eq!(status, StatusCode::OK, "unexpected status for {uri}");
        for (name, value) in expected_headers {
            assert_eq!(
                headers.get(name).and_then(|v| v.to_str().ok()),
                Some(value),
                "header mismatch for {name} on {uri}"
            );
        }
    }

    let req = Request::builder()
        .method(Method::DELETE)
        .uri("/health")
        .body(Body::empty())
        .expect("build 405 request");
    let (status, headers, body) = common::request_bytes(&app, req).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    for (name, value) in expected_headers {
        assert_eq!(
            headers.get(name).and_then(|v| v.to_str().ok()),
            Some(value),
            "header mismatch for {name} on 405 response"
        );
    }
    let problem: Value = serde_json::from_slice(&body).expect("405 problem json");
    assert_eq!(problem["status"], 405);
    assert_eq!(problem["type"], "urn:switchback:problem:method-not-allowed");
}
