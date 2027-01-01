//! Typed error hierarchy for health data provider adapters.

use chrono::NaiveDate;

/// Errors returned by [`crate::HealthDataProvider`] implementations and auth helpers.
///
/// No variant ever stores raw API tokens, exchanged JWTs, or `Authorization` headers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    /// Upstream rejected credentials or API token exchange failed with `401`/`403`.
    #[error("provider authentication failed: {message}")]
    Unauthorized {
        /// Sanitized authentication failure summary.
        message: String,
    },

    /// Upstream throttled requests with HTTP `429 Too Many Requests`.
    #[error("provider rate limit exceeded (retry_after_secs={retry_after_secs:?})")]
    RateLimited {
        /// Parsed `Retry-After` delay in seconds, if supplied by the server.
        retry_after_secs: Option<u64>,
    },

    /// Requested upstream resource did not exist (`404 Not Found`).
    #[error("provider resource not found: {resource}")]
    NotFound {
        /// Logical resource description (no credentials).
        resource: String,
    },

    /// Invalid client configuration or input parameter.
    #[error("invalid provider configuration: {reason}")]
    InvalidConfig {
        /// Explanation of the invalid configuration or argument.
        reason: String,
    },

    /// Upstream returned an unexpected non-2xx HTTP status code.
    #[error("upstream HTTP {status} from {endpoint}")]
    UpstreamStatus {
        /// HTTP status code.
        status: u16,
        /// Logical endpoint name or route template.
        endpoint: String,
        /// Scrubbed snippet retained only for internal debug diagnostics (empty in production errors).
        body_snippet: String,
    },

    /// HTTP transport failure, timeout, or connection error.
    #[error("provider transport error: {message}")]
    Transport {
        /// Sanitized transport failure description.
        message: String,
    },

    /// Upstream response exceeded the enforced body size limit.
    #[error("provider payload from {endpoint} exceeded {limit_bytes} bytes")]
    PayloadTooLarge {
        /// Logical endpoint name or route template.
        endpoint: String,
        /// Maximum permitted response size in bytes.
        limit_bytes: usize,
    },

    /// Failed to decode a JSON payload, UTF-8 body, or JWT payload segment.
    #[error("failed to decode response from {endpoint}: {message}")]
    Decode {
        /// Logical endpoint name or route template.
        endpoint: String,
        /// Sanitized decoding failure details.
        message: String,
    },

    /// Supplied date range was invalid (e.g., `start_date > end_date`).
    #[error("invalid date range {start_date}..={end_date}: {reason}")]
    InvalidDateRange {
        /// Requested inclusive start date.
        start_date: NaiveDate,
        /// Requested inclusive end date.
        end_date: NaiveDate,
        /// Validation error reason.
        reason: String,
    },

    /// Target URL or redirect violated SSRF safety policy.
    #[error("URL rejected by SSRF guard: {reason}")]
    SsrfRejected {
        /// Reason the URL or redirect was denied.
        reason: String,
    },
}

impl ProviderError {
    /// Returns `true` when the error represents a transient condition safe to retry later.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        match self {
            Self::RateLimited { .. } | Self::Transport { .. } => true,
            Self::UpstreamStatus { status, .. } => *status >= 500,
            Self::Unauthorized { .. }
            | Self::NotFound { .. }
            | Self::InvalidConfig { .. }
            | Self::PayloadTooLarge { .. }
            | Self::Decode { .. }
            | Self::InvalidDateRange { .. }
            | Self::SsrfRejected { .. } => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ProviderError;
    use chrono::NaiveDate;

    #[test]
    fn test_is_retryable_classifies_transient_and_permanent_variants() {
        assert!(
            ProviderError::RateLimited {
                retry_after_secs: Some(30)
            }
            .is_retryable()
        );
        assert!(
            ProviderError::Transport {
                message: "timed out".to_owned()
            }
            .is_retryable()
        );
        assert!(
            ProviderError::UpstreamStatus {
                status: 503,
                endpoint: "sleep".to_owned(),
                body_snippet: String::new(),
            }
            .is_retryable()
        );
        assert!(
            !ProviderError::UpstreamStatus {
                status: 400,
                endpoint: "stress".to_owned(),
                body_snippet: String::new(),
            }
            .is_retryable()
        );
        assert!(
            !ProviderError::Unauthorized {
                message: "bad key".to_owned()
            }
            .is_retryable()
        );
        assert!(
            !ProviderError::SsrfRejected {
                reason: "metadata ip".to_owned()
            }
            .is_retryable()
        );
        assert!(
            !ProviderError::InvalidDateRange {
                start_date: NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(),
                end_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
                reason: "inverted".to_owned(),
            }
            .is_retryable()
        );
    }
}
