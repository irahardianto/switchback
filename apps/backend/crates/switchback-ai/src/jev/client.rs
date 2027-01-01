//! `TypeSafe` Jev HTTP client and [`SystemOneClient`] trait abstraction.

use std::fmt;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::StatusCode;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue};
use switchback_domain::DecisionLayer;
use tracing::{debug, info, warn};
use url::Url;
use zeroize::Zeroizing;

use crate::error::AiError;
use crate::http::{
    build_http_client, join_url_path, map_reqwest_error, parse_retry_after_secs,
    read_bounded_bytes, sanitize_error_snippet, validate_api_key, validate_base_url,
};
use crate::jev::types::{
    DEFAULT_JEV_BASE_URL, DEFAULT_JEV_MODEL, JevModelsResponse, SystemOneRequest,
    SystemOneResponse, validate_system_one_request, validate_system_one_response,
};

/// Maximum permitted Jev JSON response body size (4 MiB).
const MAX_JEV_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// Object-safe trait isolating Layer 2 System One inference (`JevClient`, fallback, or mock).
#[async_trait]
pub trait SystemOneClient: Send + Sync {
    /// Evaluates one or more batched `noul`, `choice`, or `score` questions against `state`.
    ///
    /// # Errors
    /// Returns [`AiError`] on validation failure, auth failure, rate limiting, overload, or decode errors.
    async fn evaluate(&self, request: &SystemOneRequest) -> Result<SystemOneResponse, AiError>;

    /// Lists models available on the configured System One backend.
    ///
    /// # Errors
    /// Returns [`AiError`] on auth, transport, timeout, or decode errors.
    async fn list_models(&self) -> Result<JevModelsResponse, AiError>;

    /// Returns the decision layer attribution for responses emitted by this client.
    fn decision_layer(&self) -> DecisionLayer;
}

/// Configuration for [`JevClient`].
#[derive(Clone)]
pub struct JevClientConfig {
    /// Base URL (defaults to [`DEFAULT_JEV_BASE_URL`]).
    pub base_url: Url,
    /// Secret Bearer token zeroized on drop.
    pub api_key: Zeroizing<String>,
    /// Default model alias (defaults to `"jev-latest"`).
    pub model: String,
    /// Bounded per-attempt request timeout (defaults to `8s` per `api_contracts.md`).
    pub timeout: Duration,
    /// Maximum retry attempts after HTTP `429`/`529` responses (defaults to `3`).
    pub max_retries: u32,
    /// Initial exponential backoff delay when `Retry-After` is absent.
    pub base_backoff: Duration,
    /// Upper bound on wait duration per retry attempt.
    pub max_backoff: Duration,
    /// Explicitly allow `http://` loopback endpoints for local testing.
    pub allow_loopback_http: bool,
}

impl JevClientConfig {
    /// Builds a production HTTPS configuration targeting [`DEFAULT_JEV_BASE_URL`].
    ///
    /// # Errors
    /// Returns [`AiError::BadRequest`] if the default base URL cannot be parsed.
    pub fn new(api_key: impl Into<String>) -> Result<Self, AiError> {
        let base_url = Url::parse(DEFAULT_JEV_BASE_URL)
            .map_err(|err| AiError::BadRequest(format!("invalid default jev url: {err}")))?;
        Ok(Self {
            base_url,
            api_key: Zeroizing::new(api_key.into()),
            model: DEFAULT_JEV_MODEL.to_owned(),
            timeout: Duration::from_secs(8),
            max_retries: 3,
            base_backoff: Duration::from_millis(200),
            max_backoff: Duration::from_secs(4),
            allow_loopback_http: false,
        })
    }
}

impl fmt::Debug for JevClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JevClientConfig")
            .field("base_url", &self.base_url.as_str())
            .field("api_key", &"<redacted>")
            .field("model", &self.model)
            .field("timeout", &self.timeout)
            .field("max_retries", &self.max_retries)
            .field("base_backoff", &self.base_backoff)
            .field("max_backoff", &self.max_backoff)
            .field("allow_loopback_http", &self.allow_loopback_http)
            .finish()
    }
}

/// Production HTTP client for `TypeSafe` Jev (`POST /v1/systemone`, `GET /v1/models`).
pub struct JevClient {
    http: reqwest::Client,
    systemone_url: Url,
    models_url: Url,
    api_key: Zeroizing<String>,
    model: String,
    max_retries: u32,
    base_backoff: Duration,
    max_backoff: Duration,
}

impl fmt::Debug for JevClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JevClient")
            .field("systemone_url", &self.systemone_url.as_str())
            .field("api_key", &"<redacted>")
            .field("model", &self.model)
            .field("max_retries", &self.max_retries)
            .finish_non_exhaustive()
    }
}

impl JevClient {
    /// Constructs a validated [`JevClient`].
    ///
    /// # Errors
    /// Returns [`AiError::SsrfRejected`] if `base_url` violates HTTPS/SSRF policy,
    /// [`AiError::BadRequest`] if the API key or model name is invalid, or
    /// [`AiError::Transport`] if the HTTP client cannot be built.
    pub fn new(config: &JevClientConfig) -> Result<Self, AiError> {
        validate_base_url(&config.base_url, config.allow_loopback_http)?;
        let api_key = Zeroizing::new(validate_api_key(&config.api_key, "jev")?);
        let model = config.model.trim().to_owned();
        if model.is_empty() {
            return Err(AiError::BadRequest("jev model cannot be empty".to_owned()));
        }
        let systemone_url = join_url_path(&config.base_url, "v1/systemone")?;
        let models_url = join_url_path(&config.base_url, "v1/models")?;
        let http = build_http_client(config.timeout)?;
        Ok(Self {
            http,
            systemone_url,
            models_url,
            api_key,
            model,
            max_retries: config.max_retries,
            base_backoff: config.base_backoff,
            max_backoff: config.max_backoff,
        })
    }

    /// Returns the configured default model alias.
    #[must_use]
    pub fn default_model(&self) -> &str {
        &self.model
    }

    fn auth_headers(&self) -> Result<HeaderMap, AiError> {
        let mut headers = HeaderMap::new();
        let bearer = Zeroizing::new(format!("Bearer {}", self.api_key.as_str()));
        let mut value = HeaderValue::from_str(&bearer)
            .map_err(|_| AiError::BadRequest("jev api key is not valid header text".to_owned()))?;
        value.set_sensitive(true);
        headers.insert(AUTHORIZATION, value);
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        Ok(headers)
    }

    fn compute_retry_delay(&self, attempt: u32, retry_after_secs: Option<u64>) -> Option<Duration> {
        if let Some(secs) = retry_after_secs {
            let requested = Duration::from_secs(secs);
            // Fail fast instead of stalling inside a bounded Cloud Run request window.
            if requested > self.max_backoff {
                return None;
            }
            return Some(requested);
        }
        let multiplier = 1_u32.checked_shl(attempt).unwrap_or(u32::MAX);
        Some(
            self.base_backoff
                .saturating_mul(multiplier)
                .min(self.max_backoff),
        )
    }

    async fn execute_with_retry<T>(
        &self,
        operation: &'static str,
        build_request: impl Fn(&HeaderMap) -> reqwest::RequestBuilder,
        decode: impl Fn(&[u8]) -> Result<T, AiError>,
    ) -> Result<T, AiError> {
        let headers = self.auth_headers()?;
        let started = Instant::now();
        debug!(provider = "jev", operation, "ai request started");

        let mut attempt = 0_u32;
        loop {
            let response = build_request(&headers)
                .send()
                .await
                .map_err(map_reqwest_error)?;
            let status = response.status();
            if status.is_success() {
                let body = read_bounded_bytes(response, MAX_JEV_RESPONSE_BYTES).await?;
                let decoded = decode(&body)?;
                info!(
                    provider = "jev",
                    operation,
                    attempts = attempt + 1,
                    duration_ms = started.elapsed().as_millis(),
                    "ai request succeeded"
                );
                return Ok(decoded);
            }

            let retry_after_secs = parse_retry_after_secs(response.headers());
            let err = map_jev_http_error(status, retry_after_secs, response).await;
            let retryable_status =
                status == StatusCode::TOO_MANY_REQUESTS || status.as_u16() == 529;
            if retryable_status
                && attempt < self.max_retries
                && let Some(wait) = self.compute_retry_delay(attempt, retry_after_secs)
            {
                warn!(
                    provider = "jev",
                    operation,
                    status = status.as_u16(),
                    attempt = attempt + 1,
                    wait_ms = wait.as_millis(),
                    "jev transient response; retrying"
                );
                tokio::time::sleep(wait).await;
                attempt += 1;
                continue;
            }

            warn!(
                provider = "jev",
                operation,
                status = status.as_u16(),
                attempts = attempt + 1,
                duration_ms = started.elapsed().as_millis(),
                error = %err,
                "ai request failed"
            );
            return Err(err);
        }
    }
}

#[async_trait]
impl SystemOneClient for JevClient {
    async fn evaluate(&self, request: &SystemOneRequest) -> Result<SystemOneResponse, AiError> {
        validate_system_one_request(request)?;
        let body = serde_json::to_vec(request)
            .map_err(|err| AiError::BadRequest(format!("jev request encode failed: {err}")))?;
        self.execute_with_retry(
            "jev_systemone",
            |headers| {
                self.http
                    .post(self.systemone_url.clone())
                    .headers(headers.clone())
                    .body(body.clone())
            },
            |bytes| {
                let parsed: SystemOneResponse = serde_json::from_slice(bytes).map_err(|err| {
                    AiError::InvalidResponse(format!("jev response decode failed: {err}"))
                })?;
                validate_system_one_response(&parsed)?;
                Ok(parsed)
            },
        )
        .await
    }

    async fn list_models(&self) -> Result<JevModelsResponse, AiError> {
        self.execute_with_retry(
            "jev_list_models",
            |headers| {
                self.http
                    .get(self.models_url.clone())
                    .headers(headers.clone())
            },
            |bytes| {
                serde_json::from_slice(bytes).map_err(|err| {
                    AiError::InvalidResponse(format!("jev models decode failed: {err}"))
                })
            },
        )
        .await
    }

    fn decision_layer(&self) -> DecisionLayer {
        DecisionLayer::Jev
    }
}

async fn map_jev_http_error(
    status: StatusCode,
    retry_after_secs: Option<u64>,
    response: reqwest::Response,
) -> AiError {
    let snippet = read_bounded_bytes(response, 16 * 1024)
        .await
        .map(|bytes| sanitize_error_snippet(&bytes))
        .unwrap_or_default();
    tracing::debug!(
        provider = "jev",
        status = status.as_u16(),
        snippet = %snippet,
        "upstream AI error response body"
    );
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => AiError::Unauthorized(format!(
            "Upstream rejected the API key (HTTP {}).",
            status.as_u16()
        )),
        StatusCode::TOO_MANY_REQUESTS => AiError::RateLimited { retry_after_secs },
        StatusCode::SERVICE_UNAVAILABLE => AiError::Overloaded(format!(
            "Upstream service overloaded (HTTP {}).",
            status.as_u16()
        )),
        s if s.as_u16() == 529 => {
            AiError::Overloaded("Upstream service overloaded (HTTP 529).".to_owned())
        }
        StatusCode::BAD_REQUEST
        | StatusCode::PAYLOAD_TOO_LARGE
        | StatusCode::UNSUPPORTED_MEDIA_TYPE
        | StatusCode::UNPROCESSABLE_ENTITY => AiError::BadRequest(format!(
            "Upstream rejected the request (HTTP {}).",
            status.as_u16()
        )),
        _ => AiError::InvalidResponse(format!(
            "Upstream returned an unexpected error (HTTP {}).",
            status.as_u16()
        )),
    }
}
