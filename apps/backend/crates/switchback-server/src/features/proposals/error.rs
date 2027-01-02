//! Typed errors for the `proposals` vertical slice mapped to RFC 7807 [`AppError`].

use crate::error::{FieldError, define_slice_error};
use crate::features::plans::PlansError;

define_slice_error! {
    /// Errors returned by `proposals` logic, repositories, ports, and service methods.
    pub enum ProposalsError {
        /// Proposal transition rejected due to resolved/expired state or contention (`409`).
        #[error("conflict: {0}")]
        Conflict(String) => Conflict,
    }
}

impl From<PlansError> for ProposalsError {
    fn from(err: PlansError) -> Self {
        match err {
            PlansError::Validation {
                field,
                code,
                message,
            } => Self::Validation(FieldError::new(field, code, message)),
            PlansError::NotFound(msg) => Self::NotFound(msg),
            PlansError::Conflict(msg) => Self::Conflict(msg),
            PlansError::Storage(e) => Self::Storage(e),
            PlansError::Upstream(msg) => Self::Internal(anyhow::anyhow!("upstream failure: {msg}")),
            PlansError::Internal(e) => Self::Internal(e),
        }
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod tests;
