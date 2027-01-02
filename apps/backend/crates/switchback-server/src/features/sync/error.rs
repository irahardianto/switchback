//! Typed errors for the `sync` vertical slice mapped to RFC 7807 [`AppError`].

use switchback_providers::ProviderError;

use crate::error::{AppError, FieldError};
use crate::firestore::FirestoreError;

/// Errors returned by `sync` validation, lease locking, provider orchestration, and persistence.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    /// A sync lease is already active for this user (`409`).
    #[error("conflict: {0}")]
    Conflict(String),
    /// Requested sync job was not found (`404`).
    #[error("not found: {0}")]
    NotFound(String),
    /// Malformed request parameters (`400`).
    #[error("bad request: {0}")]
    BadRequest(String),
    /// Semantic field validation error (`422`).
    #[error("validation error on '{field}': {message}")]
    Validation {
        /// Failing field name.
        field: String,
        /// Stable machine-readable code.
        code: String,
        /// Human-readable message.
        message: String,
    },
    /// Upstream health provider rejected request or failed (`502`).
    #[error("upstream provider error: {0}")]
    BadGateway(String),
    /// Required upstream temporarily unavailable (`503`).
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),
    /// Health data provider adapter error (mapped safely without leaking secrets).
    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),
    /// Firestore or persistence failure.
    #[error("storage error: {0}")]
    Storage(#[from] FirestoreError),
    /// Unexpected internal error.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<SyncError> for AppError {
    fn from(err: SyncError) -> Self {
        match err {
            SyncError::Conflict(msg) => Self::Conflict(msg),
            SyncError::NotFound(msg) => Self::NotFound(msg),
            SyncError::BadRequest(msg) => Self::BadRequest(msg),
            SyncError::Validation {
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
            SyncError::BadGateway(msg) => Self::BadGateway(msg),
            SyncError::ServiceUnavailable(msg) => Self::ServiceUnavailable(msg),
            SyncError::Provider(prov) => match prov {
                ProviderError::InvalidDateRange { reason, .. } => Self::Validation {
                    detail: "Invalid sync date range.".to_owned(),
                    errors: vec![FieldError {
                        field: "date_range".to_owned(),
                        code: "invalid_range".to_owned(),
                        message: reason,
                    }],
                },
                ProviderError::RateLimited { retry_after_secs } => Self::RateLimited {
                    retry_after_secs: retry_after_secs.unwrap_or(60),
                },
                ProviderError::Unauthorized { .. } => {
                    Self::BadGateway("Upstream provider rejected authentication.".to_owned())
                }
                ProviderError::UpstreamStatus { status, .. } => {
                    Self::BadGateway(format!("Upstream provider returned HTTP {status}."))
                }
                ProviderError::NotFound { .. } => {
                    Self::BadGateway("Upstream provider resource was not found.".to_owned())
                }
                ProviderError::PayloadTooLarge { .. } => Self::BadGateway(
                    "Upstream provider response exceeded the allowed size limit.".to_owned(),
                ),
                ProviderError::Decode { .. } => {
                    Self::BadGateway("Upstream provider returned an invalid response.".to_owned())
                }
                ProviderError::Transport { .. } => {
                    Self::BadGateway("Unable to reach upstream provider.".to_owned())
                }
                ProviderError::InvalidConfig { .. } | ProviderError::SsrfRejected { .. } => {
                    Self::BadGateway("Upstream provider configuration was rejected.".to_owned())
                }
            },
            SyncError::Storage(e) => Self::Internal(anyhow::anyhow!("storage failure: {e}")),
            SyncError::Internal(e) => Self::Internal(e),
        }
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod tests;
