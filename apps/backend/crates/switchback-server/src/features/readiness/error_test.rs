use super::*;
use crate::error::AppError;
use crate::firestore::FirestoreError;
use axum::http::StatusCode;

#[test]
fn test_readiness_error_all_variants_map_to_problem_status() {
    let cases = [
        (
            ReadinessError::validation("date", "invalid", "bad date"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            ReadinessError::NotFound("evt-1".into()),
            StatusCode::NOT_FOUND,
        ),
        (
            ReadinessError::Upstream("jev down".into()),
            StatusCode::BAD_GATEWAY,
        ),
        (
            ReadinessError::Storage(FirestoreError::Codec("bad".into())),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            ReadinessError::Internal(anyhow::anyhow!("boom")),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    for (err, expected) in cases {
        let (st, _) = AppError::from(err).to_problem_details("cid", "/readiness");
        assert_eq!(st, expected);
    }
}
