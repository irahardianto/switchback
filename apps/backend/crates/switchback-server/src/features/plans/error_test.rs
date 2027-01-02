use super::*;
use axum::http::StatusCode;

#[test]
fn test_plans_error_all_variants_map_to_problem_status() {
    let cases = [
        (
            PlansError::Validation {
                field: "kind".into(),
                code: "invalid".into(),
                message: "bad kind".into(),
            },
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (PlansError::NotFound("plan-1".into()), StatusCode::NOT_FOUND),
        (PlansError::Conflict("dup".into()), StatusCode::CONFLICT),
        (
            PlansError::Upstream("llm error".into()),
            StatusCode::BAD_GATEWAY,
        ),
        (
            PlansError::Storage(FirestoreError::Codec("bad".into())),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            PlansError::Internal(anyhow::anyhow!("boom")),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    for (err, expected) in cases {
        let (st, _) = AppError::from(err).to_problem_details("cid", "/plans");
        assert_eq!(st, expected);
    }
}
