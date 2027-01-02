use super::*;
use axum::http::StatusCode;

#[test]
fn test_auth_error_all_variants_map_to_problem_status() {
    let cases = [
        (
            AuthError::Validation {
                field: "timezone".into(),
                code: "invalid".into(),
                message: "bad tz".into(),
            },
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (AuthError::NotFound("user".into()), StatusCode::NOT_FOUND),
        (
            AuthError::BadGateway("probe fail".into()),
            StatusCode::BAD_GATEWAY,
        ),
        (
            AuthError::VerificationUnavailable("no probe".into()),
            StatusCode::SERVICE_UNAVAILABLE,
        ),
        (
            AuthError::Crypto(CryptoError::DecryptFailed),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            AuthError::Storage(FirestoreError::Auth("no tok".into())),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            AuthError::Internal(anyhow::anyhow!("boom")),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    for (err, expected) in cases {
        let (st, _) = AppError::from(err).to_problem_details("cid", "/auth");
        assert_eq!(st, expected);
    }
}
