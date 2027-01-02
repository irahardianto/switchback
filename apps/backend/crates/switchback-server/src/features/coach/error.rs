//! Typed errors for the `coach` vertical slice mapped to RFC 7807 [`AppError`] and SSE errors.

use switchback_ai::AiError;

use crate::error::{AppError, FieldError};
use crate::features::coach::models::SseErrorEvent;
use crate::firestore::FirestoreError;

/// Errors returned by `coach` domain logic, repositories, ports, and service methods.
#[derive(Debug, thiserror::Error)]
pub enum CoachError {
    /// A single input field or parameter failed validation (`422`).
    #[error("validation error on '{field}': {message}")]
    Validation {
        /// Failing field name.
        field: String,
        /// Stable machine-readable code.
        code: String,
        /// Human-readable message.
        message: String,
    },
    /// Malformed request input (`400`).
    #[error("bad request: {0}")]
    BadRequest(String),
    /// Requested conversation or proposal was not found or belongs to another user (`404`).
    #[error("not found: {0}")]
    NotFound(String),
    /// Conflicting resource state (e.g., proposal already decided) (`409`).
    #[error("conflict: {0}")]
    Conflict(String),
    /// Rate limit or budget exceeded (`429`).
    #[error("rate limited")]
    RateLimited {
        /// Seconds to wait before retrying.
        retry_after_secs: u64,
    },
    /// Upstream AI provider failure (`502`).
    #[error("upstream error: {0}")]
    Upstream(String),
    /// Temporarily unavailable upstream or dependency (`503`).
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),
    /// Firestore or persistence failure.
    #[error("storage error: {0}")]
    Storage(#[from] FirestoreError),
    /// AI adapter error from `switchback-ai`.
    #[error("ai error: {0}")]
    Ai(#[from] AiError),
    /// Unexpected internal error.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl CoachError {
    /// Builds a sanitized SSE `error` event payload suitable for emission after headers are sent.
    #[must_use]
    pub fn to_sse_error_event(&self, correlation_id: &str) -> SseErrorEvent {
        let (code, message, retryable) = match self {
            Self::Validation { message, .. } => ("validation_failed", message.clone(), false),
            Self::BadRequest(msg) => ("bad_request", msg.clone(), false),
            Self::NotFound(msg) => ("not_found", msg.clone(), false),
            Self::Conflict(msg) => ("conflict", msg.clone(), false),
            Self::RateLimited { .. } => (
                "rate_limited",
                "Rate limit exceeded. Please wait before retrying.".to_owned(),
                true,
            ),
            Self::Ai(ai_err) => map_ai_err_to_sse(ai_err),
            Self::Upstream(_) => (
                "upstream_error",
                "The AI provider interrupted the response. Please retry.".to_owned(),
                true,
            ),
            Self::ServiceUnavailable(_) => (
                "service_unavailable",
                "The coaching service is temporarily unavailable. Please retry.".to_owned(),
                true,
            ),
            Self::Storage(_) | Self::Internal(_) => (
                "internal_error",
                "An unexpected internal error occurred while generating the response.".to_owned(),
                false,
            ),
        };
        SseErrorEvent {
            code: code.to_owned(),
            message,
            correlation_id: correlation_id.to_owned(),
            retryable,
        }
    }
}

fn map_ai_err_to_sse(err: &AiError) -> (&'static str, String, bool) {
    match err {
        AiError::RateLimited { .. } => (
            "rate_limited",
            "The AI provider rate limit was reached. Please retry shortly.".to_owned(),
            true,
        ),
        AiError::BudgetExceeded { .. } => (
            "budget_exceeded",
            "The configured AI usage budget limit was reached.".to_owned(),
            false,
        ),
        AiError::Overloaded(_) => (
            "upstream_overloaded",
            "The AI provider is temporarily overloaded. Please retry.".to_owned(),
            true,
        ),
        AiError::Timeout(_) => (
            "upstream_timeout",
            "The AI provider timed out. Please retry.".to_owned(),
            true,
        ),
        AiError::Unauthorized(_) => (
            "provider_auth_failed",
            "The configured AI provider credentials were rejected.".to_owned(),
            false,
        ),
        AiError::BadRequest(_) | AiError::SsrfRejected(_) => (
            "invalid_ai_request",
            "The coaching request could not be processed by the AI provider.".to_owned(),
            false,
        ),
        AiError::InvalidResponse(_) | AiError::Transport(_) => (
            "upstream_error",
            "The AI provider interrupted the response. Please retry.".to_owned(),
            true,
        ),
    }
}

impl From<CoachError> for AppError {
    fn from(err: CoachError) -> Self {
        match err {
            CoachError::Validation {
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
            CoachError::BadRequest(msg) => Self::BadRequest(msg),
            CoachError::NotFound(msg) => Self::NotFound(msg),
            CoachError::Conflict(msg) => Self::Conflict(msg),
            CoachError::RateLimited { retry_after_secs } => Self::RateLimited { retry_after_secs },
            CoachError::Upstream(msg) => Self::BadGateway(msg),
            CoachError::ServiceUnavailable(msg) => Self::ServiceUnavailable(msg),
            CoachError::Storage(e) => Self::Internal(anyhow::anyhow!("storage failure: {e}")),
            CoachError::Ai(e) => map_ai_error_to_app_error(e),
            CoachError::Internal(e) => Self::Internal(e),
        }
    }
}

fn map_ai_error_to_app_error(err: AiError) -> AppError {
    match err {
        AiError::RateLimited { retry_after_secs } => AppError::RateLimited {
            retry_after_secs: retry_after_secs.unwrap_or(60).max(1),
        },
        AiError::BudgetExceeded { .. } => AppError::RateLimited {
            retry_after_secs: 60,
        },
        AiError::Overloaded(_) => {
            AppError::ServiceUnavailable("The AI provider is temporarily overloaded.".to_owned())
        }
        AiError::Timeout(_) => {
            AppError::ServiceUnavailable("The AI provider request timed out.".to_owned())
        }
        AiError::BadRequest(msg) => AppError::Validation {
            detail: "One or more request fields failed validation.".to_owned(),
            errors: vec![FieldError {
                field: "content".to_owned(),
                code: "invalid_ai_input".to_owned(),
                message: msg,
            }],
        },
        AiError::SsrfRejected(_) => {
            AppError::BadRequest("Rejected unsafe upstream AI endpoint configuration.".to_owned())
        }
        AiError::Unauthorized(_) => {
            AppError::BadGateway("The AI provider rejected the configured credentials.".to_owned())
        }
        AiError::InvalidResponse(_) | AiError::Transport(_) => {
            AppError::BadGateway("The AI provider returned an invalid response.".to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_coach_error_maps_to_problem_status_and_sanitizes_internal_details() {
        let storage_err =
            CoachError::Storage(FirestoreError::Codec("internal path users/x".into()));
        let app_err = AppError::from(storage_err);
        let (_, problem) = app_err.to_problem_details("cid-1", "/api/v1/coach/conversations");
        assert_eq!(problem.status, 500);
        assert!(!problem.detail.contains("users/x"));

        let sse =
            CoachError::Internal(anyhow::anyhow!("secret=sk-live")).to_sse_error_event("cid-2");
        assert_eq!(sse.code, "internal_error");
        assert_eq!(sse.correlation_id, "cid-2");
        assert!(!sse.retryable);
        assert!(!sse.message.contains("sk-live"));

        let rl_sse = CoachError::Ai(AiError::RateLimited {
            retry_after_secs: Some(10),
        })
        .to_sse_error_event("cid-3");
        assert_eq!(rl_sse.code, "rate_limited");
        assert!(rl_sse.retryable);
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod extra_tests;
