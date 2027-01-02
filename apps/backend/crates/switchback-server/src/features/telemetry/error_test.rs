use super::*;
use axum::http::StatusCode;

#[test]
fn test_telemetry_error_all_variants_map_to_problem_status() {
    let cases = [
        (
            TelemetryError::BadRequest("bad".into()),
            StatusCode::BAD_REQUEST,
            "bad",
        ),
        (
            TelemetryError::NotFound("act-1".into()),
            StatusCode::NOT_FOUND,
            "act-1",
        ),
        (
            TelemetryError::PayloadTooLarge("too big".into()),
            StatusCode::PAYLOAD_TOO_LARGE,
            "too big",
        ),
        (
            TelemetryError::UnsupportedMediaType("bad mime".into()),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "bad mime",
        ),
        (
            TelemetryError::RateLimited {
                retry_after_secs: 20,
            },
            StatusCode::TOO_MANY_REQUESTS,
            "20 seconds",
        ),
        (
            TelemetryError::BadGateway("upstream down".into()),
            StatusCode::BAD_GATEWAY,
            "upstream down",
        ),
        (
            TelemetryError::ServiceUnavailable("busy".into()),
            StatusCode::SERVICE_UNAVAILABLE,
            "busy",
        ),
        (
            TelemetryError::Storage(FirestoreError::Codec("internal".into())),
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected internal error",
        ),
        (
            TelemetryError::Internal(anyhow::anyhow!("boom")),
            StatusCode::INTERNAL_SERVER_ERROR,
            "unexpected internal error",
        ),
    ];

    for (err, expected, needle) in cases {
        let (status, problem) =
            AppError::from(err).to_problem_details("cid-tel", "/api/v1/telemetry");
        assert_eq!(status, expected);
        assert!(problem.detail.contains(needle));
    }

    let (status, problem) = AppError::from(TelemetryError::Validation {
        field: "date".into(),
        code: "invalid_date".into(),
        message: "bad date".into(),
    })
    .to_problem_details("cid-val", "/api/v1/telemetry");
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(problem.errors[0].field, "date");
    assert_eq!(problem.errors[0].code, "invalid_date");
}
