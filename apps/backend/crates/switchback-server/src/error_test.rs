use super::*;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::DefaultBodyLimit;
use axum::http::Request;
use axum::routing::post;
use serde::Deserialize;
use tower::ServiceExt as _;

#[derive(Debug, Default, Deserialize, Validate)]
struct NestedItem {
    #[validate(length(min = 2))]
    code: String,
}

#[derive(Debug, Default, Deserialize, Validate)]
struct ComplexPayload {
    #[validate(nested)]
    nested: NestedItem,
    #[validate(nested)]
    items: Vec<NestedItem>,
}

async fn optional_handler(
    OptionalValidatedJson(body): OptionalValidatedJson<ComplexPayload>,
) -> String {
    body.nested.code
}

async fn complex_handler(ValidatedJson(body): ValidatedJson<ComplexPayload>) -> String {
    body.nested.code
}

fn assert_problem_case(
    err: &AppError,
    expected_status: StatusCode,
    expected_type: &str,
    expected_title: &str,
    expected_detail: &str,
) {
    let (status, problem) = err.to_problem_details("corr-1", "/api/v1/resource");
    assert_eq!(status, expected_status);
    assert_eq!(problem.status, expected_status.as_u16());
    assert_eq!(problem.problem_type, expected_type);
    assert_eq!(problem.title, expected_title);
    assert_eq!(problem.detail, expected_detail);
    assert_eq!(problem.instance, "/api/v1/resource");
    assert_eq!(problem.correlation_id, "corr-1");
}

#[test]
fn test_app_error_to_problem_details_all_variants() {
    let field_err = FieldError::new("email", "invalid", "Email is invalid");
    assert_problem_case(
        &AppError::BadRequest("bad".into()),
        StatusCode::BAD_REQUEST,
        "urn:switchback:problem:bad-request",
        "Bad Request",
        "bad",
    );
    assert_problem_case(
        &AppError::Unauthorized("unauth".into()),
        StatusCode::UNAUTHORIZED,
        "urn:switchback:problem:unauthorized",
        "Unauthorized",
        "unauth",
    );
    assert_problem_case(
        &AppError::Forbidden("denied".into()),
        StatusCode::FORBIDDEN,
        "urn:switchback:problem:forbidden",
        "Forbidden",
        "denied",
    );
    assert_problem_case(
        &AppError::NotFound("missing".into()),
        StatusCode::NOT_FOUND,
        "urn:switchback:problem:not-found",
        "Not Found",
        "missing",
    );
    assert_problem_case(
        &AppError::MethodNotAllowed("no post".into()),
        StatusCode::METHOD_NOT_ALLOWED,
        "urn:switchback:problem:method-not-allowed",
        "Method Not Allowed",
        "no post",
    );
    assert_problem_case(
        &AppError::Conflict("dup".into()),
        StatusCode::CONFLICT,
        "urn:switchback:problem:conflict",
        "Conflict",
        "dup",
    );
    assert_problem_case(
        &AppError::PayloadTooLarge("big".into()),
        StatusCode::PAYLOAD_TOO_LARGE,
        "urn:switchback:problem:payload-too-large",
        "Payload Too Large",
        "big",
    );
    assert_problem_case(
        &AppError::UnsupportedMediaType("xml".into()),
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "urn:switchback:problem:unsupported-media-type",
        "Unsupported Media Type",
        "xml",
    );
    assert_problem_case(
        &AppError::validation_error(field_err),
        StatusCode::UNPROCESSABLE_ENTITY,
        "urn:switchback:problem:validation-failed",
        "Validation Failed",
        "One or more request fields failed validation.",
    );
    assert_problem_case(
        &AppError::RateLimited {
            retry_after_secs: 42,
        },
        StatusCode::TOO_MANY_REQUESTS,
        "urn:switchback:problem:rate-limited",
        "Too Many Requests",
        "Rate limit exceeded. Retry after 42 seconds.",
    );
    assert_problem_case(
        &AppError::BadGateway("upstream".into()),
        StatusCode::BAD_GATEWAY,
        "urn:switchback:problem:bad-gateway",
        "Upstream Provider Error",
        "upstream",
    );
    assert_problem_case(
        &AppError::ServiceUnavailable("down".into()),
        StatusCode::SERVICE_UNAVAILABLE,
        "urn:switchback:problem:service-unavailable",
        "Service Unavailable",
        "down",
    );
}

#[tokio::test]
async fn test_into_problem_response_and_into_response_headers() {
    let resp = AppError::RateLimited {
        retry_after_secs: 15,
    }
    .into_problem_response("cid-rl", "/test");
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        resp.headers().get(header::CONTENT_TYPE).unwrap(),
        PROBLEM_JSON_CONTENT_TYPE
    );
    assert_eq!(resp.headers().get(header::RETRY_AFTER).unwrap(), "15");
    let body = to_bytes(resp.into_body(), 4096).await.unwrap();
    let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["correlation_id"], "cid-rl");
    assert_eq!(val["instance"], "/test");

    let non_rl = AppError::NotFound("nope".into()).into_problem_response("cid-nf", "/items");
    assert_eq!(non_rl.status(), StatusCode::NOT_FOUND);
    assert!(non_rl.headers().get(header::RETRY_AFTER).is_none());

    let axum_resp = AppError::RateLimited {
        retry_after_secs: 9,
    }
    .into_response();
    assert_eq!(axum_resp.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(axum_resp.headers().get(header::RETRY_AFTER).unwrap(), "9");
    let pending = axum_resp.extensions().get::<PendingProblem>().unwrap();
    assert_eq!(pending.problem.status, 429);

    let axum_conflict = AppError::Conflict("busy".into()).into_response();
    assert_eq!(axum_conflict.status(), StatusCode::CONFLICT);
    assert!(axum_conflict.headers().get(header::RETRY_AFTER).is_none());
}

#[tokio::test]
async fn test_optional_validated_json_covers_empty_valid_bad_and_limit() {
    let app = Router::new()
        .route("/opt", post(optional_handler))
        .layer(DefaultBodyLimit::max(64));

    let empty = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/opt")
                .body(Body::from("   "))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(empty.status(), StatusCode::OK);

    let valid = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/opt")
                .body(Body::from(r#"{"nested":{"code":"ok"},"items":[]}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(valid.status(), StatusCode::OK);
    assert_eq!(to_bytes(valid.into_body(), 1024).await.unwrap(), "ok");

    let bad_json = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/opt")
                .body(Body::from("{invalid"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_json.status(), StatusCode::BAD_REQUEST);

    let too_big = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/opt")
                .body(Body::from("x".repeat(128)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(too_big.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn test_validated_json_nested_struct_list_data_error_and_body_limit() {
    let app = Router::new()
        .route("/complex", post(complex_handler))
        .layer(DefaultBodyLimit::max(96));

    let invalid = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/complex")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"nested":{"code":"a"},"items":[{"code":"b"}]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = to_bytes(invalid.into_body(), 4096).await.unwrap();
    let json_text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(json_text.contains("nested.code"));
    assert!(json_text.contains("items[0].code"));

    let data_err = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/complex")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"nested":123,"items":[]}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(data_err.status(), StatusCode::BAD_REQUEST);

    let too_big = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/complex")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(r#"{{"pad":"{}"}}"#, "x".repeat(128))))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(too_big.status(), StatusCode::PAYLOAD_TOO_LARGE);
}
