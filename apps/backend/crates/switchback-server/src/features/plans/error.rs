//! Typed errors for the `plans` vertical slice mapped to RFC 7807 [`AppError`].

use crate::error::{AppError, FieldError};
use crate::firestore::FirestoreError;

/// Errors returned by `plans` logic, repositories, ports, and service methods.
#[derive(Debug, thiserror::Error)]
pub enum PlansError {
    /// A request field or query parameter failed validation (`422`).
    #[error("validation error on '{field}': {message}")]
    Validation {
        /// Failing field name.
        field: String,
        /// Stable machine-readable validation code.
        code: String,
        /// Human-readable diagnostic.
        message: String,
    },
    /// Requested plan or session was not found or belongs to another user (`404`).
    #[error("not found: {0}")]
    NotFound(String),
    /// Conflicting state during plan or diff mutation (`409`).
    #[error("conflict: {0}")]
    Conflict(String),
    /// Upstream AI plan generation failed (`502`).
    #[error("upstream plan generator error: {0}")]
    Upstream(String),
    /// Firestore or persistence error.
    #[error("storage error: {0}")]
    Storage(#[from] FirestoreError),
    /// Unexpected internal error.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<PlansError> for AppError {
    fn from(err: PlansError) -> Self {
        match err {
            PlansError::Validation {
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
            PlansError::NotFound(msg) => Self::NotFound(msg),
            PlansError::Conflict(msg) => Self::Conflict(msg),
            PlansError::Upstream(msg) => Self::BadGateway(msg),
            PlansError::Storage(e) => Self::Internal(anyhow::anyhow!("storage failure: {e}")),
            PlansError::Internal(e) => Self::Internal(e),
        }
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod tests;
