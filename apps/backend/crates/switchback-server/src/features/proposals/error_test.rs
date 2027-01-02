use super::*;
use crate::error::AppError;
use crate::firestore::FirestoreError;
use axum::http::StatusCode;

#[test]
fn test_proposals_error_and_from_plans_error_mapping() {
    let cases = [
        (
            ProposalsError::validation("note", "too_long", "max 500"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (ProposalsError::NotFound("p1".into()), StatusCode::NOT_FOUND),
        (
            ProposalsError::Conflict("decided".into()),
            StatusCode::CONFLICT,
        ),
        (
            ProposalsError::Storage(FirestoreError::Codec("bad".into())),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            ProposalsError::Internal(anyhow::anyhow!("boom")),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    for (err, expected) in cases {
        let (st, _) = AppError::from(err).to_problem_details("cid", "/proposals");
        assert_eq!(st, expected);
    }

    let from_plans = [
        (
            PlansError::Validation {
                field: "date".into(),
                code: "bad".into(),
                message: "invalid".into(),
            },
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (PlansError::NotFound("w1".into()), StatusCode::NOT_FOUND),
        (
            PlansError::Conflict("mismatch".into()),
            StatusCode::CONFLICT,
        ),
        (
            PlansError::Storage(FirestoreError::Auth("no tok".into())),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            PlansError::Upstream("gen fail".into()),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            PlansError::Internal(anyhow::anyhow!("boom")),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    for (err, expected) in from_plans {
        let prop_err = ProposalsError::from(err);
        let (st, _) = AppError::from(prop_err).to_problem_details("cid", "/proposals");
        assert_eq!(st, expected);
    }
}
