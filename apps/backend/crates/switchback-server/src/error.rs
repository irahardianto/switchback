//! RFC 7807 `application/problem+json` error types and validated JSON extractors.

use std::collections::BTreeMap;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, Request};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use validator::{Validate, ValidationErrors, ValidationErrorsKind};

/// Media type mandated for all Switchback HTTP error responses.
pub const PROBLEM_JSON_CONTENT_TYPE: &str = "application/problem+json";

/// Structured per-field validation failure entry inside [`ProblemDetails`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct FieldError {
    /// Request field or path parameter name.
    pub field: String,
    /// Stable machine-readable validation code.
    pub code: String,
    /// Human-readable error explanation.
    pub message: String,
}

impl FieldError {
    /// Creates a new [`FieldError`] from string-like values.
    #[must_use]
    pub fn new(
        field: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            field: field.into(),
            code: code.into(),
            message: message.into(),
        }
    }
}

/// RFC 7807 Problem Details payload returned for every `4xx` and `5xx` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ProblemDetails {
    /// Stable URN identifying the problem category.
    #[serde(rename = "type")]
    pub problem_type: String,
    /// Short human-readable summary.
    pub title: String,
    /// HTTP status code matching the response status.
    pub status: u16,
    /// Safe detail message (never includes stack traces, secrets, or DB paths).
    pub detail: String,
    /// Request URI path that produced the error.
    pub instance: String,
    /// Correlation ID matching the `x-correlation-id` response header.
    pub correlation_id: String,
    /// Structured field-level errors (`[]` when not applicable).
    pub errors: Vec<FieldError>,
}

/// Unified application error returned by Axum handlers and extractors.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Malformed request syntax or invalid query/path format (`400`).
    #[error("bad request: {0}")]
    BadRequest(String),
    /// Missing, invalid, or expired authentication credentials (`401`).
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    /// Authenticated principal lacks access (e.g., not allowlisted) (`403`).
    #[error("forbidden: {0}")]
    Forbidden(String),
    /// Resource does not exist or belongs to another user (`404`).
    #[error("not found: {0}")]
    NotFound(String),
    /// HTTP method is not allowed for the matched route (`405`).
    #[error("method not allowed: {0}")]
    MethodNotAllowed(String),
    /// Conflicting resource state (`409`).
    #[error("conflict: {0}")]
    Conflict(String),
    /// Request payload exceeded size limits (`413`).
    #[error("payload too large: {0}")]
    PayloadTooLarge(String),
    /// Unsupported request `Content-Type` (`415`).
    #[error("unsupported media type: {0}")]
    UnsupportedMediaType(String),
    /// Schema or semantic validation failed (`422`).
    #[error("validation failed")]
    Validation {
        /// Summary message describing validation failure.
        detail: String,
        /// Per-field validation diagnostics.
        errors: Vec<FieldError>,
    },
    /// Rate limit exceeded (`429`).
    #[error("rate limited")]
    RateLimited {
        /// Seconds to wait before retrying.
        retry_after_secs: u64,
    },
    /// Upstream external provider failure (`502`).
    #[error("upstream provider error: {0}")]
    BadGateway(String),
    /// Service readiness degraded or upstream temporarily unavailable (`503`).
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),
    /// Unexpected internal error (`500`, details logged only).
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl AppError {
    /// Builds an HTTP status code and RFC 7807 [`ProblemDetails`] payload.
    #[must_use]
    pub fn to_problem_details(
        &self,
        correlation_id: &str,
        instance: &str,
    ) -> (StatusCode, ProblemDetails) {
        let (status, problem_type, title, detail, errors) = self.describe();
        (
            status,
            ProblemDetails {
                problem_type: problem_type.to_owned(),
                title: title.to_owned(),
                status: status.as_u16(),
                detail,
                instance: instance.to_owned(),
                correlation_id: correlation_id.to_owned(),
                errors,
            },
        )
    }

    /// Constructs a single-field RFC 7807 validation error (`422`).
    #[must_use]
    pub fn validation_error(err: FieldError) -> Self {
        Self::Validation {
            detail: "One or more request fields failed validation.".to_owned(),
            errors: vec![err],
        }
    }

    /// Maps an [`AppError`] into `(status, type_urn, title, safe_detail, field_errors)`.
    fn describe(
        &self,
    ) -> (
        StatusCode,
        &'static str,
        &'static str,
        String,
        Vec<FieldError>,
    ) {
        match self {
            Self::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                "urn:switchback:problem:bad-request",
                "Bad Request",
                msg.clone(),
                Vec::new(),
            ),
            Self::Unauthorized(msg) => (
                StatusCode::UNAUTHORIZED,
                "urn:switchback:problem:unauthorized",
                "Unauthorized",
                msg.clone(),
                Vec::new(),
            ),
            Self::Forbidden(msg) => (
                StatusCode::FORBIDDEN,
                "urn:switchback:problem:forbidden",
                "Forbidden",
                msg.clone(),
                Vec::new(),
            ),
            Self::NotFound(msg) => (
                StatusCode::NOT_FOUND,
                "urn:switchback:problem:not-found",
                "Not Found",
                msg.clone(),
                Vec::new(),
            ),
            Self::MethodNotAllowed(msg) => (
                StatusCode::METHOD_NOT_ALLOWED,
                "urn:switchback:problem:method-not-allowed",
                "Method Not Allowed",
                msg.clone(),
                Vec::new(),
            ),
            Self::Conflict(msg) => (
                StatusCode::CONFLICT,
                "urn:switchback:problem:conflict",
                "Conflict",
                msg.clone(),
                Vec::new(),
            ),
            Self::PayloadTooLarge(msg) => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "urn:switchback:problem:payload-too-large",
                "Payload Too Large",
                msg.clone(),
                Vec::new(),
            ),
            Self::UnsupportedMediaType(msg) => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "urn:switchback:problem:unsupported-media-type",
                "Unsupported Media Type",
                msg.clone(),
                Vec::new(),
            ),
            Self::Validation { detail, errors } => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "urn:switchback:problem:validation-failed",
                "Validation Failed",
                detail.clone(),
                errors.clone(),
            ),
            Self::RateLimited { retry_after_secs } => (
                StatusCode::TOO_MANY_REQUESTS,
                "urn:switchback:problem:rate-limited",
                "Too Many Requests",
                format!("Rate limit exceeded. Retry after {retry_after_secs} seconds."),
                Vec::new(),
            ),
            Self::BadGateway(msg) => (
                StatusCode::BAD_GATEWAY,
                "urn:switchback:problem:bad-gateway",
                "Upstream Provider Error",
                msg.clone(),
                Vec::new(),
            ),
            Self::ServiceUnavailable(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "urn:switchback:problem:service-unavailable",
                "Service Unavailable",
                msg.clone(),
                Vec::new(),
            ),
            Self::Internal(err) => {
                tracing::error!(error = %format!("{err:#}"), "internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "urn:switchback:problem:internal-error",
                    "Internal Server Error",
                    "An unexpected internal error occurred.".to_owned(),
                    Vec::new(),
                )
            }
        }
    }

    /// Serializes an error into a `application/problem+json` HTTP response.
    #[must_use]
    pub fn into_problem_response(self, correlation_id: &str, instance: &str) -> Response {
        let retry_after = match &self {
            Self::RateLimited { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
        let (status, problem) = self.to_problem_details(correlation_id, instance);
        let body = serde_json::to_vec(&problem).unwrap_or_else(|_| {
            br#"{"type":"urn:switchback:problem:internal-error","title":"Internal Server Error","status":500,"detail":"An unexpected internal error occurred.","instance":"","correlation_id":"","errors":[]}"#.to_vec()
        });
        let mut response = (status, body).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static(PROBLEM_JSON_CONTENT_TYPE),
        );
        if let Some(secs) = retry_after
            && let Ok(value) = header::HeaderValue::from_str(&secs.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
    }
}

/// Optional request-scoped error metadata stored in response extensions so middleware
/// can stamp `correlation_id` and `instance` cleanly without re-parsing response bodies.
#[derive(Debug, Clone)]
pub struct PendingProblem {
    /// Original problem details waiting for request context enrichment.
    pub problem: ProblemDetails,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let retry_after = match &self {
            Self::RateLimited { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
        let (status, problem) = self.to_problem_details("", "");
        let body = serde_json::to_vec(&problem).unwrap_or_else(|_| {
            br#"{"type":"urn:switchback:problem:internal-error","title":"Internal Server Error","status":500,"detail":"An unexpected internal error occurred.","instance":"","correlation_id":"","errors":[]}"#.to_vec()
        });
        let mut response = (status, body).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static(PROBLEM_JSON_CONTENT_TYPE),
        );
        if let Some(secs) = retry_after
            && let Ok(value) = header::HeaderValue::from_str(&secs.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response.extensions_mut().insert(PendingProblem { problem });
        response
    }
}

/// Axum extractor that deserializes JSON (`400` on syntax/type error, `415` on bad media type)
/// and runs `validator::Validate` (`422` with structured `errors[]`).
#[derive(Debug, Clone)]
pub struct ValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(req, state)
            .await
            .map_err(map_json_rejection)?;
        validate_payload(&value)?;
        Ok(Self(value))
    }
}

/// Axum extractor accepting either an empty request body (`T::default()`) or validated JSON.
#[derive(Debug, Clone)]
pub struct OptionalValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for OptionalValidatedJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate + Default,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = Bytes::from_request(req, state).await.map_err(|err| {
            if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
                AppError::PayloadTooLarge(
                    "Request body exceeds the maximum allowed size.".to_owned(),
                )
            } else {
                AppError::BadRequest("Failed to read request body.".to_owned())
            }
        })?;
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Self(T::default()));
        }
        let value: T = serde_json::from_slice(&bytes)
            .map_err(|err| AppError::BadRequest(format!("Malformed JSON payload: {err}")))?;
        validate_payload(&value)?;
        Ok(Self(value))
    }
}

fn map_json_rejection(rejection: JsonRejection) -> AppError {
    match rejection {
        JsonRejection::MissingJsonContentType(_) => {
            AppError::UnsupportedMediaType("Expected Content-Type: application/json.".to_owned())
        }
        JsonRejection::BytesRejection(err) => {
            if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
                AppError::PayloadTooLarge(
                    "Request body exceeds the maximum allowed size.".to_owned(),
                )
            } else {
                AppError::BadRequest("Failed to read JSON request body.".to_owned())
            }
        }
        JsonRejection::JsonSyntaxError(err) => {
            AppError::BadRequest(format!("Malformed JSON syntax: {err}"))
        }
        JsonRejection::JsonDataError(err) => {
            AppError::BadRequest(format!("Invalid JSON payload: {err}"))
        }
        other => AppError::BadRequest(other.body_text()),
    }
}

fn validate_payload<T: Validate>(value: &T) -> Result<(), AppError> {
    value.validate().map_err(|errs| AppError::Validation {
        detail: "One or more request fields failed validation.".to_owned(),
        errors: flatten_validation_errors("", &errs),
    })
}

fn flatten_validation_errors(prefix: &str, errs: &ValidationErrors) -> Vec<FieldError> {
    let mut out = Vec::new();
    for (field, kind) in errs.errors() {
        let path = if prefix.is_empty() {
            field.to_string()
        } else {
            format!("{prefix}.{field}")
        };
        match kind {
            ValidationErrorsKind::Field(items) => {
                for item in items {
                    let message = item.message.as_ref().map_or_else(
                        || format!("Invalid value for '{path}'."),
                        ToString::to_string,
                    );
                    out.push(FieldError {
                        field: path.clone(),
                        code: item.code.to_string(),
                        message,
                    });
                }
            }
            ValidationErrorsKind::Struct(nested) => {
                out.extend(flatten_validation_errors(&path, nested));
            }
            ValidationErrorsKind::List(list) => {
                collect_list_errors(&path, list, &mut out);
            }
        }
    }
    out
}

fn collect_list_errors(
    path: &str,
    list: &BTreeMap<usize, Box<ValidationErrors>>,
    out: &mut Vec<FieldError>,
) {
    for (idx, nested) in list {
        let item_path = format!("{path}[{idx}]");
        out.extend(flatten_validation_errors(&item_path, nested));
    }
}

/// Generates a slice error enum with shared `Validation`, `NotFound`, `Storage`, and `Internal`
/// variants plus one slice-specific `String` variant mapped into [`AppError`].
macro_rules! define_slice_error {
    (
        $(#[$enum_meta:meta])*
        pub enum $name:ident {
            $(#[doc = $extra_doc:literal])*
            #[error($extra_fmt:literal)]
            $extra_variant:ident(String) => $app_variant:ident,
        }
    ) => {
        $(#[$enum_meta])*
        #[derive(Debug, thiserror::Error)]
        pub enum $name {
            /// A request field, header, or query parameter failed validation (`422`).
            #[error("validation error on '{}': {}", .0.field, .0.message)]
            Validation($crate::error::FieldError),
            /// Requested resource was not found or belongs to another user (`404`).
            #[error("not found: {0}")]
            NotFound(String),
            $(#[doc = $extra_doc])*
            #[error($extra_fmt)]
            $extra_variant(String),
            /// Firestore or persistence failure.
            #[error("storage error: {0}")]
            Storage(#[from] $crate::firestore::FirestoreError),
            /// Unexpected internal error.
            #[error(transparent)]
            Internal(#[from] anyhow::Error),
        }

        impl $name {
            /// Builds a single-field validation error (`422`).
            #[must_use]
            pub fn validation(
                field: impl Into<String>,
                code: impl Into<String>,
                message: impl Into<String>,
            ) -> Self {
                Self::Validation($crate::error::FieldError::new(field, code, message))
            }
        }

        impl From<$name> for $crate::error::AppError {
            fn from(err: $name) -> Self {
                match err {
                    $name::Validation(fe) => Self::validation_error(fe),
                    $name::NotFound(msg) => Self::NotFound(msg),
                    $name::$extra_variant(msg) => Self::$app_variant(msg),
                    $name::Storage(e) => Self::Internal(anyhow::anyhow!("storage failure: {e}")),
                    $name::Internal(e) => Self::Internal(e),
                }
            }
        }
    };
}

pub(crate) use define_slice_error;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use axum::routing::post;
    use serde::Deserialize;
    use tower::ServiceExt as _;

    #[derive(Debug, Default, Deserialize, Validate)]
    struct SamplePayload {
        #[validate(length(min = 3, max = 20))]
        name: String,
    }

    async fn echo_handler(ValidatedJson(body): ValidatedJson<SamplePayload>) -> String {
        body.name
    }

    #[test]
    fn test_internal_error_hides_details_from_client() {
        let err = AppError::Internal(anyhow::anyhow!("postgres password=secret failed"));
        let (status, problem) = err.to_problem_details("cid-123", "/api/v1/test");
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(problem.correlation_id, "cid-123");
        assert_eq!(problem.instance, "/api/v1/test");
        assert_eq!(problem.detail, "An unexpected internal error occurred.");
        assert!(!problem.detail.contains("secret"));
    }

    #[tokio::test]
    async fn test_validated_json_maps_parse_error_to_400_and_validation_to_422() {
        let app = Router::new().route("/sample", post(echo_handler));

        let bad_json = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/sample")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{broken"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_json.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            bad_json.headers().get(header::CONTENT_TYPE).unwrap(),
            PROBLEM_JSON_CONTENT_TYPE
        );

        let invalid_field = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/sample")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"name":"ab"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(invalid_field.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let bytes = to_bytes(invalid_field.into_body(), 4096).await.unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed["errors"][0]["field"], "name");

        let wrong_ct = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/sample")
                    .header(header::CONTENT_TYPE, "text/plain")
                    .body(Body::from("hi"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wrong_ct.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
}

#[cfg(test)]
#[path = "error_test.rs"]
mod extra_tests;
