//! Typed error definitions for the Switchback AI intelligence layer.

/// Errors returned by `TypeSafe` Jev, LLM providers, URL builders, and AI workflows.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AiError {
    /// Upstream rejected credentials or returned HTTP `401`/`403`.
    #[error("ai authentication failed: {0}")]
    Unauthorized(String),

    /// Upstream rate limit triggered (HTTP `429`).
    #[error("ai provider rate limited (retry after {retry_after_secs:?}s)")]
    RateLimited {
        /// Optional server-supplied wait duration in seconds.
        retry_after_secs: Option<u64>,
    },

    /// Upstream reported temporary overload (HTTP `529` or `503`).
    #[error("ai provider overloaded: {0}")]
    Overloaded(String),

    /// Upstream returned malformed JSON, missing fields, or invalid values.
    #[error("invalid ai provider response: {0}")]
    InvalidResponse(String),

    /// Network, TLS, or HTTP transport error occurred.
    #[error("ai transport error: {0}")]
    Transport(String),

    /// Outbound request or stream first-byte timeout elapsed.
    #[error("ai request timed out: {0}")]
    Timeout(String),

    /// Estimated request cost would exceed the configured spend budget.
    #[error(
        "ai budget exceeded: requested {requested_micro_usd} micro-USD, limit {limit_micro_usd} micro-USD"
    )]
    BudgetExceeded {
        /// Projected total cost including the attempted request (micro-USD).
        requested_micro_usd: i64,
        /// Enforced budget cap (micro-USD).
        limit_micro_usd: i64,
    },

    /// Caller supplied invalid input (e.g., `NaN`/`Infinity`, empty prompt, invalid model).
    #[error("invalid ai request: {0}")]
    BadRequest(String),

    /// Target URL failed SSRF or HTTPS allowlist validation.
    #[error("ai endpoint rejected by ssrf policy: {0}")]
    SsrfRejected(String),
}

impl AiError {
    /// Returns `true` when retrying the operation may succeed after backoff.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Overloaded(_) | Self::Timeout(_) | Self::Transport(_)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::AiError;

    #[test]
    fn test_is_retryable_classifies_transient_and_permanent_errors() {
        assert!(
            AiError::RateLimited {
                retry_after_secs: Some(2)
            }
            .is_retryable()
        );
        assert!(AiError::Overloaded("busy".to_owned()).is_retryable());
        assert!(AiError::Timeout("8s".to_owned()).is_retryable());
        assert!(AiError::Transport("reset".to_owned()).is_retryable());

        assert!(!AiError::Unauthorized("bad key".to_owned()).is_retryable());
        assert!(!AiError::InvalidResponse("bad json".to_owned()).is_retryable());
        assert!(!AiError::BadRequest("nan".to_owned()).is_retryable());
        assert!(!AiError::SsrfRejected("http".to_owned()).is_retryable());
        assert!(
            !AiError::BudgetExceeded {
                requested_micro_usd: 500,
                limit_micro_usd: 100,
            }
            .is_retryable()
        );
    }

    #[test]
    fn test_error_display_messages_include_context() {
        let err = AiError::RateLimited {
            retry_after_secs: Some(12),
        };
        assert!(err.to_string().contains("12"));

        let budget = AiError::BudgetExceeded {
            requested_micro_usd: 1_500,
            limit_micro_usd: 1_000,
        };
        assert!(budget.to_string().contains("1500"));
        assert!(budget.to_string().contains("1000"));
    }
}
