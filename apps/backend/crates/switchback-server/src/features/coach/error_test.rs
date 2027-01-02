use super::*;
use axum::http::StatusCode;

#[test]
fn test_coach_error_sse_events_cover_all_variants() {
    let cases = [
        (
            CoachError::Validation {
                field: "content".into(),
                code: "empty".into(),
                message: "blank".into(),
            },
            "validation_failed",
            false,
        ),
        (CoachError::BadRequest("bad".into()), "bad_request", false),
        (CoachError::NotFound("missing".into()), "not_found", false),
        (CoachError::Conflict("busy".into()), "conflict", false),
        (
            CoachError::RateLimited {
                retry_after_secs: 5,
            },
            "rate_limited",
            true,
        ),
        (CoachError::Upstream("drop".into()), "upstream_error", true),
        (
            CoachError::ServiceUnavailable("down".into()),
            "service_unavailable",
            true,
        ),
        (
            CoachError::Storage(FirestoreError::Codec("leak".into())),
            "internal_error",
            false,
        ),
    ];
    for (err, expected_code, expected_retry) in cases {
        let ev = err.to_sse_error_event("cid-sse");
        assert_eq!(ev.code, expected_code);
        assert_eq!(ev.retryable, expected_retry);
        assert_eq!(ev.correlation_id, "cid-sse");
    }

    let ai_sse_cases = [
        (
            AiError::BudgetExceeded {
                requested_micro_usd: 100,
                limit_micro_usd: 50,
            },
            "budget_exceeded",
            false,
        ),
        (
            AiError::Overloaded("busy".into()),
            "upstream_overloaded",
            true,
        ),
        (AiError::Timeout("slow".into()), "upstream_timeout", true),
        (
            AiError::Unauthorized("bad key".into()),
            "provider_auth_failed",
            false,
        ),
        (
            AiError::BadRequest("bad prompt".into()),
            "invalid_ai_request",
            false,
        ),
        (
            AiError::SsrfRejected("blocked".into()),
            "invalid_ai_request",
            false,
        ),
        (
            AiError::InvalidResponse("malformed".into()),
            "upstream_error",
            true,
        ),
        (AiError::Transport("reset".into()), "upstream_error", true),
    ];
    for (err, expected_code, expected_retry) in ai_sse_cases {
        let ev = CoachError::Ai(err).to_sse_error_event("cid-ai");
        assert_eq!(ev.code, expected_code);
        assert_eq!(ev.retryable, expected_retry);
    }
}

#[test]
fn test_coach_error_app_error_mapping_covers_all_variants() {
    let direct = [
        (
            CoachError::BadRequest("bad".into()),
            StatusCode::BAD_REQUEST,
        ),
        (CoachError::NotFound("miss".into()), StatusCode::NOT_FOUND),
        (CoachError::Conflict("dup".into()), StatusCode::CONFLICT),
        (
            CoachError::RateLimited {
                retry_after_secs: 12,
            },
            StatusCode::TOO_MANY_REQUESTS,
        ),
        (CoachError::Upstream("up".into()), StatusCode::BAD_GATEWAY),
        (
            CoachError::ServiceUnavailable("down".into()),
            StatusCode::SERVICE_UNAVAILABLE,
        ),
        (
            CoachError::Internal(anyhow::anyhow!("boom")),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    for (err, expected) in direct {
        let (st, _) = AppError::from(err).to_problem_details("cid", "/coach");
        assert_eq!(st, expected);
    }

    let (st, prob) = AppError::from(CoachError::Validation {
        field: "title".into(),
        code: "too_long".into(),
        message: "max 100".into(),
    })
    .to_problem_details("cid", "/coach");
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(prob.errors[0].field, "title");

    let ai_cases = [
        (
            AiError::RateLimited {
                retry_after_secs: Some(0),
            },
            StatusCode::TOO_MANY_REQUESTS,
        ),
        (
            AiError::BudgetExceeded {
                requested_micro_usd: 10,
                limit_micro_usd: 5,
            },
            StatusCode::TOO_MANY_REQUESTS,
        ),
        (
            AiError::Overloaded("busy".into()),
            StatusCode::SERVICE_UNAVAILABLE,
        ),
        (
            AiError::Timeout("late".into()),
            StatusCode::SERVICE_UNAVAILABLE,
        ),
        (
            AiError::BadRequest("bad".into()),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            AiError::SsrfRejected("ssrf".into()),
            StatusCode::BAD_REQUEST,
        ),
        (AiError::Unauthorized("401".into()), StatusCode::BAD_GATEWAY),
        (
            AiError::InvalidResponse("bad".into()),
            StatusCode::BAD_GATEWAY,
        ),
        (AiError::Transport("net".into()), StatusCode::BAD_GATEWAY),
    ];
    for (err, expected) in ai_cases {
        let (st, _) = AppError::from(CoachError::Ai(err)).to_problem_details("cid", "/coach");
        assert_eq!(st, expected);
    }
}
