//! Typed errors for the `readiness` vertical slice mapped to RFC 7807 [`AppError`].

use crate::error::define_slice_error;

define_slice_error! {
    /// Errors returned by `readiness` logic, repositories, ports, and service methods.
    pub enum ReadinessError {
        /// Upstream triage provider failed (`502`).
        #[error("upstream triage error: {0}")]
        Upstream(String) => BadGateway,
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod tests;
