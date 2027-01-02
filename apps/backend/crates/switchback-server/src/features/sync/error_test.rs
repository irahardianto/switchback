use super::*;
use axum::http::StatusCode;

fn assert_status(err: SyncError, expected: StatusCode, needle: &str) {
    let app_err = AppError::from(err);
    let (status, problem) = app_err.to_problem_details("cid-sync", "/api/v1/sync");
    assert_eq!(status, expected);
    assert!(
        problem.detail.contains(needle),
        "expected '{}' in '{}'",
        needle,
        problem.detail
    );
}

#[test]
fn test_sync_error_direct_variants_map_to_problem_status() {
    assert_status(
        SyncError::Conflict("locked".into()),
        StatusCode::CONFLICT,
        "locked",
    );
    assert_status(
        SyncError::NotFound("job missing".into()),
        StatusCode::NOT_FOUND,
        "job missing",
    );
    assert_status(
        SyncError::BadRequest("bad cursor".into()),
        StatusCode::BAD_REQUEST,
        "bad cursor",
    );
    assert_status(
        SyncError::BadGateway("garmin down".into()),
        StatusCode::BAD_GATEWAY,
        "garmin down",
    );
    assert_status(
        SyncError::ServiceUnavailable("unavailable".into()),
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
    );
    let validation_app = AppError::from(SyncError::Validation {
        field: "start_date".into(),
        code: "invalid_date".into(),
        message: "bad format".into(),
    });
    let (st, prob) = validation_app.to_problem_details("cid-v", "/sync");
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(prob.errors[0].field, "start_date");
    assert_eq!(prob.errors[0].code, "invalid_date");

    assert_status(
        SyncError::Storage(FirestoreError::Codec("secret path users/u1".into())),
        StatusCode::INTERNAL_SERVER_ERROR,
        "unexpected internal error",
    );
    assert_status(
        SyncError::Internal(anyhow::anyhow!("internal boom")),
        StatusCode::INTERNAL_SERVER_ERROR,
        "unexpected internal error",
    );
}

#[test]
fn test_sync_error_provider_variants_map_safely() {
    let start = chrono::NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let invalid_range = AppError::from(SyncError::Provider(ProviderError::InvalidDateRange {
        start_date: start,
        end_date: end,
        reason: "end before start".into(),
    }));
    let (st, prob) = invalid_range.to_problem_details("cid-p", "/sync");
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(prob.errors[0].field, "date_range");
    assert_eq!(prob.errors[0].message, "end before start");

    assert_status(
        SyncError::Provider(ProviderError::RateLimited {
            retry_after_secs: None,
        }),
        StatusCode::TOO_MANY_REQUESTS,
        "60 seconds",
    );
    assert_status(
        SyncError::Provider(ProviderError::RateLimited {
            retry_after_secs: Some(15),
        }),
        StatusCode::TOO_MANY_REQUESTS,
        "15 seconds",
    );
    assert_status(
        SyncError::Provider(ProviderError::Unauthorized {
            message: "bad key".into(),
        }),
        StatusCode::BAD_GATEWAY,
        "authentication",
    );
    assert_status(
        SyncError::Provider(ProviderError::UpstreamStatus {
            status: 503,
            endpoint: "activities".into(),
            body_snippet: "secret".into(),
        }),
        StatusCode::BAD_GATEWAY,
        "HTTP 503",
    );
    assert_status(
        SyncError::Provider(ProviderError::NotFound {
            resource: "activities".into(),
        }),
        StatusCode::BAD_GATEWAY,
        "not found",
    );
    assert_status(
        SyncError::Provider(ProviderError::PayloadTooLarge {
            endpoint: "activities".into(),
            limit_bytes: 50,
        }),
        StatusCode::BAD_GATEWAY,
        "size limit",
    );
    assert_status(
        SyncError::Provider(ProviderError::Decode {
            endpoint: "activities".into(),
            message: "bad json".into(),
        }),
        StatusCode::BAD_GATEWAY,
        "invalid response",
    );
    assert_status(
        SyncError::Provider(ProviderError::Transport {
            message: "timeout".into(),
        }),
        StatusCode::BAD_GATEWAY,
        "Unable to reach",
    );
    assert_status(
        SyncError::Provider(ProviderError::InvalidConfig {
            reason: "bad url".into(),
        }),
        StatusCode::BAD_GATEWAY,
        "configuration was rejected",
    );
    assert_status(
        SyncError::Provider(ProviderError::SsrfRejected {
            reason: "metadata ip".into(),
        }),
        StatusCode::BAD_GATEWAY,
        "configuration was rejected",
    );
}
