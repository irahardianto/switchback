//! Typed errors for the `telemetry` vertical slice mapped to RFC 7807 [`AppError`].

use crate::error::{AppError, FieldError};
use crate::firestore::FirestoreError;

/// Errors returned by `telemetry` validation, parsing, repositories, and service methods.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    /// Malformed date, cursor, query parameter, or corrupt FIT/ZIP archive (`400`).
    #[error("bad request: {0}")]
    BadRequest(String),
    /// A single input field failed semantic validation (`422`).
    #[error("validation error on '{field}': {message}")]
    Validation {
        /// Failing field name.
        field: String,
        /// Stable machine-readable code.
        code: String,
        /// Human-readable message.
        message: String,
    },
    /// Requested telemetry record or activity was not found (`404`).
    #[error("not found: {0}")]
    NotFound(String),
    /// Uploaded FIT/ZIP payload exceeded maximum allowed size (`413`).
    #[error("payload too large: {0}")]
    PayloadTooLarge(String),
    /// Request media type or uploaded file magic bytes are not supported (`415`).
    #[error("unsupported media type: {0}")]
    UnsupportedMediaType(String),
    /// Per-user upload rate limit exceeded (`429`).
    #[error("rate limited")]
    RateLimited {
        /// Seconds to wait before retrying.
        retry_after_secs: u64,
    },
    /// Upstream external health provider failure (`502`).
    #[error("upstream provider error: {0}")]
    BadGateway(String),
    /// Bounded FIT parsing concurrency limit reached (`503`).
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),
    /// Firestore or persistence error.
    #[error("storage error: {0}")]
    Storage(#[from] FirestoreError),
    /// Unexpected internal error.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<TelemetryError> for AppError {
    fn from(err: TelemetryError) -> Self {
        match err {
            TelemetryError::BadRequest(msg) => Self::BadRequest(msg),
            TelemetryError::Validation {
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
            TelemetryError::NotFound(msg) => Self::NotFound(msg),
            TelemetryError::PayloadTooLarge(msg) => Self::PayloadTooLarge(msg),
            TelemetryError::UnsupportedMediaType(msg) => Self::UnsupportedMediaType(msg),
            TelemetryError::RateLimited { retry_after_secs } => {
                Self::RateLimited { retry_after_secs }
            }
            TelemetryError::BadGateway(msg) => Self::BadGateway(msg),
            TelemetryError::ServiceUnavailable(msg) => Self::ServiceUnavailable(msg),
            TelemetryError::Storage(e) => Self::Internal(anyhow::anyhow!("storage failure: {e}")),
            TelemetryError::Internal(e) => Self::Internal(e),
        }
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod tests;
