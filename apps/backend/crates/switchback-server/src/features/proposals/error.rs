//! Typed errors for the `proposals` vertical slice mapped to RFC 7807 [`AppError`].

use crate::error::{AppError, FieldError};
use crate::features::plans::PlansError;
use crate::firestore::FirestoreError;

/// Errors returned by `proposals` logic, repositories, ports, and service methods.
#[derive(Debug, thiserror::Error)]
pub enum ProposalsError {
    /// A request field, header, or query parameter failed validation (`422`).
    #[error("validation error on '{field}': {message}")]
    Validation {
        /// Failing field name.
        field: String,
        /// Stable machine-readable validation code.
        code: String,
        /// Human-readable explanation.
        message: String,
    },
    /// Requested proposal or referenced plan/session was not found (`404`).
    #[error("not found: {0}")]
    NotFound(String),
    /// Proposal transition rejected due to resolved/expired state or contention (`409`).
    #[error("conflict: {0}")]
    Conflict(String),
    /// Firestore or persistence failure.
    #[error("storage error: {0}")]
    Storage(#[from] FirestoreError),
    /// Unexpected internal error.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<PlansError> for ProposalsError {
    fn from(err: PlansError) -> Self {
        match err {
            PlansError::Validation {
                field,
                code,
                message,
            } => Self::Validation {
                field,
                code,
                message,
            },
            PlansError::NotFound(msg) => Self::NotFound(msg),
            PlansError::Conflict(msg) => Self::Conflict(msg),
            PlansError::Storage(e) => Self::Storage(e),
            PlansError::Upstream(msg) => Self::Internal(anyhow::anyhow!("upstream failure: {msg}")),
            PlansError::Internal(e) => Self::Internal(e),
        }
    }
}

impl From<ProposalsError> for AppError {
    fn from(err: ProposalsError) -> Self {
        match err {
            ProposalsError::Validation {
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
            ProposalsError::NotFound(msg) => Self::NotFound(msg),
            ProposalsError::Conflict(msg) => Self::Conflict(msg),
            ProposalsError::Storage(e) => Self::Internal(anyhow::anyhow!("storage failure: {e}")),
            ProposalsError::Internal(e) => Self::Internal(e),
        }
    }
}
