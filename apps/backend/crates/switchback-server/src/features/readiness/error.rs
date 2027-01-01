//! Typed errors for the `readiness` vertical slice mapped to RFC 7807 [`AppError`].

use crate::error::{AppError, FieldError};
use crate::firestore::FirestoreError;

/// Errors returned by `readiness` logic, repositories, ports, and service methods.
#[derive(Debug, thiserror::Error)]
pub enum ReadinessError {
    /// A single field or query parameter failed validation (`422`).
    #[error("validation error on '{field}': {message}")]
    Validation {
        /// Failing field or parameter name.
        field: String,
        /// Stable machine-readable code.
        code: String,
        /// Human-readable message.
        message: String,
    },
    /// Requested life event was not found or belongs to another user (`404`).
    #[error("not found: {0}")]
    NotFound(String),
    /// Upstream triage provider failed (`502`).
    #[error("upstream triage error: {0}")]
    Upstream(String),
    /// Firestore or persistence error.
    #[error("storage error: {0}")]
    Storage(#[from] FirestoreError),
    /// Unexpected internal error.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<ReadinessError> for AppError {
    fn from(err: ReadinessError) -> Self {
        match err {
            ReadinessError::Validation {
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
            ReadinessError::NotFound(msg) => Self::NotFound(msg),
            ReadinessError::Upstream(msg) => Self::BadGateway(msg),
            ReadinessError::Storage(e) => Self::Internal(anyhow::anyhow!("storage failure: {e}")),
            ReadinessError::Internal(e) => Self::Internal(e),
        }
    }
}
