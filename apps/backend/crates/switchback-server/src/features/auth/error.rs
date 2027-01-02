//! Typed errors for the `auth` vertical slice mapped to RFC 7807 [`AppError`].

use crate::crypto::CryptoError;
use crate::error::{AppError, FieldError};
use crate::firestore::FirestoreError;

/// Errors returned by `auth` domain logic, repositories, and service methods.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// A single input field or path parameter failed validation (`422`).
    #[error("validation error on '{field}': {message}")]
    Validation {
        /// Failing field name.
        field: String,
        /// Stable machine-readable code.
        code: String,
        /// Human-readable message.
        message: String,
    },
    /// Requested user or BYOK secret slot was not found (`404`).
    #[error("not found: {0}")]
    NotFound(String),
    /// Envelope encryption or decryption failed.
    #[error("crypto error: {0}")]
    Crypto(#[from] CryptoError),
    /// Upstream provider verification check rejected the key or failed (`502`).
    #[error("upstream provider error: {0}")]
    BadGateway(String),
    /// Upstream provider verification check failed or not wired (`503`).
    #[error("verification unavailable: {0}")]
    VerificationUnavailable(String),
    /// Firestore or persistence error.
    #[error("storage error: {0}")]
    Storage(#[from] FirestoreError),
    /// Unexpected internal error.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<AuthError> for AppError {
    fn from(err: AuthError) -> Self {
        match err {
            AuthError::Validation {
                field,
                code,
                message,
            } => Self::Validation {
                detail: "One or more request fields failed validation.".to_owned(),
                errors: vec![FieldError {
                    field,
                    code,
                    message,
                }],
            },
            AuthError::NotFound(msg) => Self::NotFound(msg),
            AuthError::BadGateway(msg) => Self::BadGateway(msg),
            AuthError::VerificationUnavailable(msg) => Self::ServiceUnavailable(msg),
            AuthError::Crypto(e) => Self::Internal(anyhow::anyhow!("crypto failure: {e}")),
            AuthError::Storage(e) => Self::Internal(anyhow::anyhow!("storage failure: {e}")),
            AuthError::Internal(e) => Self::Internal(e),
        }
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod tests;
