//! Cross-cutting Tower middleware, rate limiting, tracing, correlation IDs, and auth verifiers.

use std::collections::{BTreeSet, HashMap};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::extract::{FromRequestParts, MatchedPath, Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;
use switchback_domain::{AuthMode, Clock, UserId};
use tokio::sync::{Mutex as AsyncMutex, RwLock};
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use uuid::Uuid;

use crate::AppState;
use crate::config::{AppConfig, AppEnv};
use crate::error::{AppError, PROBLEM_JSON_CONTENT_TYPE, PendingProblem};
use crate::telemetry::{
    generate_trace_context, parse_traceparent, record_http_request, remote_parent_context,
};

/// Correlation ID header echoed on every response.
pub static X_CORRELATION_ID: HeaderName = HeaderName::from_static("x-correlation-id");
/// Rate limit ceiling header.
pub static X_RATELIMIT_LIMIT: HeaderName = HeaderName::from_static("x-ratelimit-limit");
/// Rate limit remaining budget header.
pub static X_RATELIMIT_REMAINING: HeaderName = HeaderName::from_static("x-ratelimit-remaining");
/// Rate limit reset epoch seconds header.
pub static X_RATELIMIT_RESET: HeaderName = HeaderName::from_static("x-ratelimit-reset");
/// Hardcoded bearer token accepted only when `APP_ENV=local && DEV_AUTH_BYPASS=true`.
pub const DEV_LOCAL_TOKEN: &str = "dev-local-token";
/// Default seeded athlete UID in local dev bypass mode.
pub const DEV_ATHLETE_UID: &str = "dev-athlete-001";
/// Default seeded athlete email in local dev bypass mode.
pub const DEV_ATHLETE_EMAIL: &str = "athlete@switchback.local";
/// Default seeded athlete display name in local dev bypass mode.
pub const DEV_ATHLETE_NAME: &str = "Alex Mercer";

const MAX_RATE_LIMIT_KEYS: usize = 10_000;
const FIREBASE_JWKS_URL: &str =
    "https://www.googleapis.com/service_accounts/v1/jwk/securetoken@system.gserviceaccount.com";
const GOOGLE_OIDC_JWKS_URL: &str = "https://www.googleapis.com/oauth2/v3/certs";

/// Rate limit tiers defined in `api_contracts.md` §1.6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RateLimitTier {
    /// General authenticated `/api/v1/**` routes (per `uid`, default `120 / 60s`).
    General,
    /// `POST /api/v1/sync` (per `uid`, default `12 / 3600s`).
    Sync,
    /// Coach SSE stream messages (per `uid`, default `20 / 60s`).
    CoachStream,
    /// FIT/ZIP activity upload (per `uid`, default `10 / 60s`).
    FitUpload,
    /// Public auth bootstrap endpoints (per client IP, default `60 / 60s`).
    Public,
}

/// Configurable rate limits extracted from [`AppConfig`].
#[derive(Debug, Clone, Copy)]
pub struct RateLimitConfig {
    /// Requests per 60s window for general authenticated routes.
    pub general_per_min: u32,
    /// Requests per 3600s window for manual sync routes.
    pub sync_per_hour: u32,
    /// Requests per 60s window for coach SSE streaming.
    pub coach_per_min: u32,
    /// Requests per 60s window for FIT uploads.
    pub fit_upload_per_min: u32,
    /// Requests per 60s window for public auth config/login endpoints.
    pub public_per_min: u32,
}

impl From<&AppConfig> for RateLimitConfig {
    fn from(cfg: &AppConfig) -> Self {
        Self {
            general_per_min: cfg.rate_limit_general_per_min,
            sync_per_hour: cfg.rate_limit_sync_per_hour,
            coach_per_min: cfg.rate_limit_coach_per_min,
            fit_upload_per_min: 10,
            public_per_min: 60,
        }
    }
}

impl RateLimitConfig {
    const fn policy(self, tier: RateLimitTier) -> (u32, i64) {
        match tier {
            RateLimitTier::General => (self.general_per_min, 60),
            RateLimitTier::Sync => (self.sync_per_hour, 3600),
            RateLimitTier::CoachStream => (self.coach_per_min, 60),
            RateLimitTier::FitUpload => (self.fit_upload_per_min, 60),
            RateLimitTier::Public => (self.public_per_min, 60),
        }
    }
}

/// Outcome of a rate limit check emitted into HTTP response headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitDecision {
    /// Whether the request is allowed to proceed.
    pub allowed: bool,
    /// Ceiling for the active window.
    pub limit: u32,
    /// Remaining requests allowed in the active window.
    pub remaining: u32,
    /// Unix epoch seconds when the active window resets.
    pub reset_epoch_secs: u64,
    /// Seconds to wait before retrying (populated when `!allowed`).
    pub retry_after_secs: u64,
}

struct WindowBucket {
    count: u32,
    window_start_epoch: i64,
    window_secs: i64,
}

/// Bounded in-memory per-key rate limiter backed by [`Clock`] for deterministic tests.
pub struct RateLimiter {
    config: RateLimitConfig,
    clock: Arc<dyn Clock>,
    buckets: Mutex<HashMap<(RateLimitTier, String), WindowBucket>>,
}

impl RateLimiter {
    /// Creates a new bounded rate limiter.
    #[must_use]
    pub fn new(config: RateLimitConfig, clock: Arc<dyn Clock>) -> Self {
        Self {
            config,
            clock,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Evaluates and consumes one token for `(tier, key)`.
    #[must_use]
    pub fn check(&self, tier: RateLimitTier, key: &str) -> RateLimitDecision {
        let (limit, window_secs) = self.config.policy(tier);
        let now_epoch = self.clock.now_utc().timestamp();

        let Ok(mut map) = self.buckets.lock() else {
            // Fail closed if mutex is poisoned.
            return RateLimitDecision {
                allowed: false,
                limit,
                remaining: 0,
                reset_epoch_secs: u64::try_from(now_epoch.saturating_add(window_secs)).unwrap_or(0),
                retry_after_secs: u64::try_from(window_secs).unwrap_or(60),
            };
        };

        if map.len() >= MAX_RATE_LIMIT_KEYS {
            map.retain(|_, bucket| {
                now_epoch < bucket.window_start_epoch.saturating_add(bucket.window_secs)
            });
            if map.len() >= MAX_RATE_LIMIT_KEYS
                && let Some(oldest_key) = map
                    .iter()
                    .min_by_key(|(_, b)| b.window_start_epoch.saturating_add(b.window_secs))
                    .map(|(k, _)| k.clone())
            {
                map.remove(&oldest_key);
            }
        }

        let bucket_key = (tier, key.to_owned());
        let entry = map.entry(bucket_key).or_insert(WindowBucket {
            count: 0,
            window_start_epoch: now_epoch,
            window_secs,
        });

        let reset_at = entry.window_start_epoch.saturating_add(entry.window_secs);
        if now_epoch >= reset_at {
            entry.count = 0;
            entry.window_start_epoch = now_epoch;
            entry.window_secs = window_secs;
        }

        let active_reset = entry.window_start_epoch.saturating_add(entry.window_secs);
        let reset_epoch_secs = u64::try_from(active_reset).unwrap_or(0);
        if entry.count < limit {
            entry.count += 1;
            let remaining = limit.saturating_sub(entry.count);
            RateLimitDecision {
                allowed: true,
                limit,
                remaining,
                reset_epoch_secs,
                retry_after_secs: 0,
            }
        } else {
            let retry_after_secs =
                u64::try_from(active_reset.saturating_sub(now_epoch).max(1)).unwrap_or(1);
            RateLimitDecision {
                allowed: false,
                limit,
                remaining: 0,
                reset_epoch_secs,
                retry_after_secs,
            }
        }
    }
}

/// Request-scoped observability context shared between middleware and extractors.
#[derive(Debug, Clone)]
pub struct RequestMeta {
    /// Correlation identifier echoed on every response.
    pub correlation_id: String,
    /// W3C trace ID (32 lowercase hex chars).
    pub trace_id: String,
    /// W3C span ID (16 lowercase hex chars).
    pub span_id: String,
    /// Authenticated user ID recorded once auth succeeds.
    pub user_id: Arc<Mutex<Option<String>>>,
    /// Latest rate limit decision recorded for header attachment.
    pub rate_limit: Arc<Mutex<Option<RateLimitDecision>>>,
}

impl RequestMeta {
    /// Records the authenticated `uid` for completion log enrichment.
    pub fn record_user(&self, uid: &str) {
        if let Ok(mut guard) = self.user_id.lock() {
            *guard = Some(uid.to_owned());
        }
    }

    /// Records the active rate limit decision so middleware emits standard headers.
    pub fn record_rate_limit(&self, decision: RateLimitDecision) {
        if let Ok(mut guard) = self.rate_limit.lock() {
            *guard = Some(decision);
        }
    }

    fn current_user(&self) -> Option<String> {
        self.user_id.lock().ok().and_then(|g| g.clone())
    }

    fn current_rate_limit(&self) -> Option<RateLimitDecision> {
        self.rate_limit.lock().ok().and_then(|g| *g)
    }
}

/// Sanitizes an incoming `x-correlation-id` header (`1..=64` chars in `[A-Za-z0-9._-]`)
/// or generates a fresh UUID v4.
#[must_use]
pub fn sanitize_correlation_id(raw: Option<&str>) -> String {
    if let Some(candidate) = raw.map(str::trim)
        && !candidate.is_empty()
        && candidate.len() <= 64
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return candidate.to_owned();
    }
    Uuid::new_v4().to_string()
}

/// Tower middleware providing W3C `traceparent`, `x-correlation-id`, 3-point logging,
/// RFC 7807 error stamping, and rate-limit header attachment.
pub async fn trace_and_log_middleware(mut request: Request, next: Next) -> Response {
    let start = Instant::now();
    let incoming_cid = request
        .headers()
        .get(&X_CORRELATION_ID)
        .and_then(|v| v.to_str().ok());
    let correlation_id = sanitize_correlation_id(incoming_cid);

    let trace_ctx = request
        .headers()
        .get("traceparent")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_traceparent)
        .unwrap_or_else(generate_trace_context);

    let method = request.method().clone();
    let instance_path = request.uri().path().to_owned();
    let operation_path = request.extensions().get::<MatchedPath>().map_or_else(
        || sanitize_logged_path(&instance_path),
        |p| p.as_str().to_owned(),
    );
    let operation = format!("{method} {operation_path}");

    let meta = RequestMeta {
        correlation_id: correlation_id.clone(),
        trace_id: trace_ctx.trace_id.clone(),
        span_id: trace_ctx.span_id.clone(),
        user_id: Arc::new(Mutex::new(None)),
        rate_limit: Arc::new(Mutex::new(None)),
    };
    request.extensions_mut().insert(meta.clone());

    let span = tracing::info_span!(
        "http_operation",
        correlationId = %correlation_id,
        operation = %operation,
        traceId = %trace_ctx.trace_id,
        spanId = %trace_ctx.span_id,
        userId = tracing::field::Empty,
    );
    let _ = span.set_parent(remote_parent_context(&trace_ctx));

    let mut response = async {
        tracing::info!(
            correlationId = %correlation_id,
            operation = %operation,
            traceId = %trace_ctx.trace_id,
            spanId = %trace_ctx.span_id,
            "operation started"
        );
        next.run(request).await
    }
    .instrument(span)
    .await;

    let elapsed = start.elapsed();
    let duration_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    let duration_ms_f64 = elapsed.as_secs_f64() * 1_000.0;
    let user_id = meta.current_user();
    if let Some(decision) = meta.current_rate_limit() {
        apply_rate_limit_headers(response.headers_mut(), decision);
    }
    if let Ok(cid_val) = HeaderValue::from_str(&correlation_id) {
        response.headers_mut().insert(&X_CORRELATION_ID, cid_val);
    }

    let status = response.status();
    if status.is_client_error() || status.is_server_error() {
        response = normalize_error_response(response, &correlation_id, &instance_path);
    }
    log_http_completion(&HttpLogContext {
        correlation_id: &correlation_id,
        operation: &operation,
        method: &method,
        operation_path: &operation_path,
        trace_ctx: &trace_ctx,
        duration_ms,
        duration_ms_f64,
        status: response.status(),
        user_id: user_id.as_deref().unwrap_or(""),
    });
    response
}

struct HttpLogContext<'a> {
    correlation_id: &'a str,
    operation: &'a str,
    method: &'a axum::http::Method,
    operation_path: &'a str,
    trace_ctx: &'a crate::telemetry::TraceContext,
    duration_ms: u64,
    duration_ms_f64: f64,
    status: StatusCode,
    user_id: &'a str,
}

fn log_http_completion(ctx: &HttpLogContext<'_>) {
    let status_code = ctx.status.as_u16();
    record_http_request(
        ctx.method.as_str(),
        ctx.operation_path,
        status_code,
        ctx.duration_ms_f64,
    );
    if ctx.status.is_server_error() {
        log_http_error(ctx, status_code, true);
    } else if ctx.status.is_client_error() {
        log_http_error(ctx, status_code, false);
    } else {
        log_http_success(ctx, status_code);
    }
}

fn log_http_error(ctx: &HttpLogContext<'_>, status_code: u16, is_server: bool) {
    let err_label = format!("HTTP {status_code}");
    if is_server {
        tracing::error!(
            correlationId = %ctx.correlation_id,
            operation = %ctx.operation,
            traceId = %ctx.trace_ctx.trace_id,
            spanId = %ctx.trace_ctx.span_id,
            durationMs = ctx.duration_ms,
            status = status_code,
            userId = ctx.user_id,
            error = %err_label,
            "operation failed"
        );
    } else {
        tracing::warn!(
            correlationId = %ctx.correlation_id,
            operation = %ctx.operation,
            traceId = %ctx.trace_ctx.trace_id,
            spanId = %ctx.trace_ctx.span_id,
            durationMs = ctx.duration_ms,
            status = status_code,
            userId = ctx.user_id,
            error = %err_label,
            "operation failed"
        );
    }
}

fn log_http_success(ctx: &HttpLogContext<'_>, status_code: u16) {
    tracing::info!(
        correlationId = %ctx.correlation_id,
        operation = %ctx.operation,
        traceId = %ctx.trace_ctx.trace_id,
        spanId = %ctx.trace_ctx.span_id,
        durationMs = ctx.duration_ms,
        status = status_code,
        userId = ctx.user_id,
        "operation succeeded"
    );
}

fn sanitize_logged_path(path: &str) -> String {
    if path.starts_with("/api/v1/auth/api-keys/") {
        "/api/v1/auth/api-keys/{provider}".to_owned()
    } else {
        path.to_owned()
    }
}

fn normalize_error_response(response: Response, correlation_id: &str, instance: &str) -> Response {
    let status = response.status();
    let existing_rate_headers = extract_rate_headers(response.headers());
    let existing_retry_after = response.headers().get(header::RETRY_AFTER).cloned();
    let pending = response.extensions().get::<PendingProblem>().cloned();

    let mut out = if let Some(pending_problem) = pending {
        let mut problem = pending_problem.problem;
        correlation_id.clone_into(&mut problem.correlation_id);
        instance.clone_into(&mut problem.instance);
        let body = serde_json::to_vec(&problem).unwrap_or_default();
        let mut built = (status, body).into_response();
        built.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static(PROBLEM_JSON_CONTENT_TYPE),
        );
        built
    } else if response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.starts_with(PROBLEM_JSON_CONTENT_TYPE))
    {
        response
    } else {
        let err = match status {
            StatusCode::NOT_FOUND => AppError::NotFound("Resource not found.".to_owned()),
            StatusCode::METHOD_NOT_ALLOWED => {
                AppError::MethodNotAllowed("HTTP method not allowed for this route.".to_owned())
            }
            StatusCode::PAYLOAD_TOO_LARGE => {
                AppError::PayloadTooLarge("Request payload exceeds allowed limit.".to_owned())
            }
            StatusCode::REQUEST_TIMEOUT => {
                AppError::ServiceUnavailable("Request timed out.".to_owned())
            }
            StatusCode::UNSUPPORTED_MEDIA_TYPE => {
                AppError::UnsupportedMediaType("Unsupported media type.".to_owned())
            }
            _ if status.is_server_error() => AppError::Internal(anyhow::anyhow!(
                "unexpected server error response ({status})"
            )),
            _ => AppError::BadRequest("Request could not be processed.".to_owned()),
        };
        let (_, problem) = err.to_problem_details(correlation_id, instance);
        let body = serde_json::to_vec(&problem).unwrap_or_default();
        let mut built = (status, body).into_response();
        built.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static(PROBLEM_JSON_CONTENT_TYPE),
        );
        built
    };

    if let Ok(cid_val) = HeaderValue::from_str(correlation_id) {
        out.headers_mut().insert(&X_CORRELATION_ID, cid_val);
    }
    for (name, val) in existing_rate_headers {
        out.headers_mut().insert(name, val);
    }
    if let Some(retry) = existing_retry_after {
        out.headers_mut().insert(header::RETRY_AFTER, retry);
    }
    out
}

fn extract_rate_headers(
    headers: &axum::http::HeaderMap,
) -> Vec<(&'static HeaderName, HeaderValue)> {
    let mut out = Vec::new();
    for name in [
        &X_RATELIMIT_LIMIT,
        &X_RATELIMIT_REMAINING,
        &X_RATELIMIT_RESET,
    ] {
        if let Some(val) = headers.get(name) {
            out.push((name, val.clone()));
        }
    }
    out
}

fn apply_rate_limit_headers(headers: &mut axum::http::HeaderMap, decision: RateLimitDecision) {
    if let Ok(v) = HeaderValue::from_str(&decision.limit.to_string()) {
        headers.insert(&X_RATELIMIT_LIMIT, v);
    }
    if let Ok(v) = HeaderValue::from_str(&decision.remaining.to_string()) {
        headers.insert(&X_RATELIMIT_REMAINING, v);
    }
    if let Ok(v) = HeaderValue::from_str(&decision.reset_epoch_secs.to_string()) {
        headers.insert(&X_RATELIMIT_RESET, v);
    }
    if !decision.allowed
        && let Ok(v) = HeaderValue::from_str(&decision.retry_after_secs.to_string())
    {
        headers.insert(header::RETRY_AFTER, v);
    }
}

/// Extracts the client IP from the rightmost proxy-appended `X-Forwarded-For` entry.
///
/// On Cloud Run / Google Frontend (GFE), clients can prepend arbitrary spoofed values on the
/// left, while the trusted load balancer appends the observed connecting IP at the right.
/// Malformed or oversized values cleanly fall back to `"unknown"`.
fn extract_client_ip(headers: &axum::http::HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next_back())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .and_then(|s| s.parse::<IpAddr>().ok())
        .map_or_else(|| "unknown".to_owned(), |ip| ip.to_string())
}

/// Applies the `public` IP-keyed rate limit tier to unauthenticated auth bootstrap endpoints.
///
/// # Errors
/// Returns a `429 Too Many Requests` RFC 7807 response when the client IP exceeds the limit.
pub async fn public_rate_limit_middleware(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Result<Response, Response> {
    let client_ip = extract_client_ip(request.headers());
    let decision = state.rate_limiter.check(RateLimitTier::Public, &client_ip);
    if let Some(meta) = request.extensions().get::<RequestMeta>() {
        meta.record_rate_limit(decision);
    }
    if !decision.allowed {
        let mut resp = AppError::RateLimited {
            retry_after_secs: decision.retry_after_secs,
        }
        .into_response();
        apply_rate_limit_headers(resp.headers_mut(), decision);
        return Err(resp);
    }
    let mut response = next.run(request).await;
    apply_rate_limit_headers(response.headers_mut(), decision);
    Ok(response)
}

/// Verified identity claims returned by a [`TokenVerifier`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedClaims {
    /// Authenticated Firebase Auth UID.
    pub uid: UserId,
    /// Lowercased, trimmed verified email address.
    pub email: String,
    /// Whether the token asserts `email_verified == true`.
    pub email_verified: bool,
    /// Optional user display name from identity provider claims.
    pub display_name: Option<String>,
    /// Optional avatar URL from identity provider claims.
    pub photo_url: Option<String>,
    /// Authentication mode that produced these claims.
    pub auth_mode: AuthMode,
}

/// Abstraction for verifying user bearer tokens (Firebase JWKS or local dev bypass).
#[async_trait]
pub trait TokenVerifier: Send + Sync {
    /// Verifies the raw `Authorization` header (if present) and enforces email allowlist checks.
    ///
    /// # Errors
    /// Returns [`AppError::Unauthorized`] for invalid/missing tokens or [`AppError::Forbidden`]
    /// for unverified or non-allowlisted emails.
    async fn verify_user_token(
        &self,
        auth_header: Option<&str>,
    ) -> Result<VerifiedClaims, AppError>;
}

/// Local-only development auth bypass verifier.
///
/// Accepts either no `Authorization` header or exact `Bearer dev-local-token`.
/// Rejects unrecognized bearer tokens with `401 Unauthorized` so negative tests stay meaningful.
#[derive(Debug, Clone)]
pub struct DevBypassVerifier {
    uid: UserId,
}

impl DevBypassVerifier {
    /// Constructs a [`DevBypassVerifier`] ONLY when `app_env == Local && dev_auth_bypass == true`.
    ///
    /// # Errors
    /// Returns an error if constructed outside local dev bypass posture.
    pub fn new(app_env: AppEnv, dev_auth_bypass: bool) -> Result<Self, anyhow::Error> {
        if app_env != AppEnv::Local || !dev_auth_bypass {
            anyhow::bail!(
                "DevBypassVerifier is forbidden unless APP_ENV=local and DEV_AUTH_BYPASS=true"
            );
        }
        let uid = UserId::new(DEV_ATHLETE_UID)?;
        Ok(Self { uid })
    }
}

#[async_trait]
impl TokenVerifier for DevBypassVerifier {
    async fn verify_user_token(
        &self,
        auth_header: Option<&str>,
    ) -> Result<VerifiedClaims, AppError> {
        if let Some(raw) = auth_header {
            let trimmed = raw.trim();
            if trimmed != format!("Bearer {DEV_LOCAL_TOKEN}") {
                return Err(AppError::Unauthorized(
                    "Invalid bearer token for local dev bypass mode.".to_owned(),
                ));
            }
        }
        Ok(VerifiedClaims {
            uid: self.uid.clone(),
            email: DEV_ATHLETE_EMAIL.to_owned(),
            email_verified: true,
            display_name: Some(DEV_ATHLETE_NAME.to_owned()),
            photo_url: None,
            auth_mode: AuthMode::DevBypass,
        })
    }
}

#[derive(Debug, Deserialize)]
struct JwksResponse {
    keys: Vec<JwkEntry>,
}

#[derive(Debug, Deserialize)]
struct JwkEntry {
    kid: String,
    n: String,
    e: String,
}

const JWKS_REFRESH_COOLDOWN: Duration = Duration::from_secs(30);

struct CachedJwks {
    keys: HashMap<String, DecodingKey>,
    expires_at: Instant,
    last_fetched_at: Instant,
}

/// Thread-safe Google JWKS cache honoring `Cache-Control: max-age` and refresh cooldown.
pub struct JwksCache {
    client: reqwest::Client,
    url: String,
    cooldown: Duration,
    cache: RwLock<Option<CachedJwks>>,
    refresh_lock: AsyncMutex<()>,
}

impl JwksCache {
    /// Creates a new JWKS cache pointing at `url` with the default 30s refresh cooldown.
    #[must_use]
    pub fn new(client: reqwest::Client, url: impl Into<String>) -> Self {
        Self {
            client,
            url: url.into(),
            cooldown: JWKS_REFRESH_COOLDOWN,
            cache: RwLock::new(None),
            refresh_lock: AsyncMutex::new(()),
        }
    }

    /// Returns the RSA decoding key matching `kid`, serializing refreshes and enforcing cooldown.
    async fn get_key(&self, kid: &str) -> Result<DecodingKey, AppError> {
        if let Some(key) = self.cached_key(kid).await {
            return Ok(key);
        }

        let _refresh_guard = self.refresh_lock.lock().await;
        // Re-check under the singleflight mutex so concurrent requests share one refresh.
        {
            let guard = self.cache.read().await;
            if let Some(cached) = guard.as_ref()
                && Instant::now() < cached.expires_at
            {
                if let Some(key) = cached.keys.get(kid) {
                    return Ok(key.clone());
                }
                if cached.last_fetched_at.elapsed() < self.cooldown {
                    return Err(AppError::Unauthorized(
                        "Unknown JWT signing key id.".to_owned(),
                    ));
                }
            }
        }

        let response = self.client.get(&self.url).send().await.map_err(|_| {
            AppError::ServiceUnavailable("Unable to reach identity JWKS endpoint.".to_owned())
        })?;
        if !response.status().is_success() {
            return Err(AppError::ServiceUnavailable(
                "Identity JWKS endpoint returned an error.".to_owned(),
            ));
        }

        let max_age = parse_cache_max_age(
            response
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
        );
        let jwks: JwksResponse = response.json().await.map_err(|_| {
            AppError::ServiceUnavailable("Malformed identity JWKS response.".to_owned())
        })?;

        let mut keys = HashMap::with_capacity(jwks.keys.len());
        for entry in jwks.keys {
            if let Ok(decoding) = DecodingKey::from_rsa_components(&entry.n, &entry.e) {
                keys.insert(entry.kid, decoding);
            }
        }
        let now = Instant::now();
        let found = keys.get(kid).cloned();
        let mut guard = self.cache.write().await;
        *guard = Some(CachedJwks {
            keys,
            expires_at: now + Duration::from_secs(max_age),
            last_fetched_at: now,
        });
        found.ok_or_else(|| AppError::Unauthorized("Unknown JWT signing key id.".to_owned()))
    }

    async fn cached_key(&self, kid: &str) -> Option<DecodingKey> {
        let guard = self.cache.read().await;
        let cached = guard.as_ref()?;
        if Instant::now() < cached.expires_at {
            cached.keys.get(kid).cloned()
        } else {
            None
        }
    }
}

fn parse_cache_max_age(header_val: Option<&str>) -> u64 {
    header_val
        .and_then(|h| {
            h.split(',')
                .map(str::trim)
                .find_map(|part| part.strip_prefix("max-age="))
                .and_then(|n| n.parse::<u64>().ok())
        })
        .unwrap_or(300)
        .clamp(60, 86_400)
}

#[derive(Debug, Deserialize)]
struct FirebaseJwtClaims {
    sub: String,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: bool,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    picture: Option<String>,
    #[serde(default)]
    aud: Option<String>,
    #[serde(default)]
    iss: Option<String>,
}

/// Production/staging Firebase ID token verifier using Google `SecureToken` RS256 JWKS.
pub struct FirebaseJwksVerifier {
    project_id: String,
    allowed_emails: BTreeSet<String>,
    jwks: JwksCache,
    allow_emulator_unsigned: bool,
}

impl FirebaseJwksVerifier {
    /// Creates a new Firebase verifier configured from application settings.
    ///
    /// # Errors
    /// Returns an error if `reqwest` client construction fails.
    pub fn new(
        app_env: AppEnv,
        project_id: String,
        allowed_emails: BTreeSet<String>,
        emulator_host: Option<&str>,
    ) -> Result<Self, anyhow::Error> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            project_id,
            allowed_emails,
            jwks: JwksCache::new(client, FIREBASE_JWKS_URL),
            allow_emulator_unsigned: app_env == AppEnv::Local && emulator_host.is_some(),
        })
    }

    fn enforce_claims(&self, claims: FirebaseJwtClaims) -> Result<VerifiedClaims, AppError> {
        let uid = UserId::new(claims.sub).map_err(|_| {
            AppError::Unauthorized("Token contains invalid subject claim.".to_owned())
        })?;
        if !claims.email_verified {
            return Err(AppError::Forbidden(
                "Email address must be verified.".to_owned(),
            ));
        }
        let email = claims
            .email
            .map(|e| e.trim().to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .ok_or_else(|| {
                AppError::Forbidden("Token is missing verified email claim.".to_owned())
            })?;
        if self.allowed_emails.is_empty() || !self.allowed_emails.contains(&email) {
            return Err(AppError::Forbidden(
                "Authenticated account is not in the allowlist.".to_owned(),
            ));
        }
        Ok(VerifiedClaims {
            uid,
            email,
            email_verified: true,
            display_name: claims.name,
            photo_url: claims.picture,
            auth_mode: AuthMode::Firebase,
        })
    }

    fn verify_emulator_token(&self, token: &str) -> Result<VerifiedClaims, AppError> {
        let mut parts = token.split('.');
        let _header = parts.next();
        let payload_b64 = parts
            .next()
            .ok_or_else(|| AppError::Unauthorized("Malformed emulator JWT.".to_owned()))?;
        let payload_bytes = URL_SAFE_NO_PAD
            .decode(payload_b64.as_bytes())
            .map_err(|_| AppError::Unauthorized("Malformed emulator JWT payload.".to_owned()))?;
        let claims: FirebaseJwtClaims = serde_json::from_slice(&payload_bytes)
            .map_err(|_| AppError::Unauthorized("Invalid emulator JWT claims.".to_owned()))?;
        let expected_iss = format!("https://securetoken.google.com/{}", self.project_id);
        if claims.aud.as_deref() != Some(&self.project_id)
            || claims.iss.as_deref() != Some(expected_iss.as_str())
        {
            return Err(AppError::Unauthorized(
                "Emulator JWT issuer/audience mismatch.".to_owned(),
            ));
        }
        self.enforce_claims(claims)
    }
}

#[async_trait]
impl TokenVerifier for FirebaseJwksVerifier {
    async fn verify_user_token(
        &self,
        auth_header: Option<&str>,
    ) -> Result<VerifiedClaims, AppError> {
        let token = extract_bearer(auth_header)?;
        if self.allow_emulator_unsigned {
            return self.verify_emulator_token(token);
        }

        let header = decode_header(token)
            .map_err(|_| AppError::Unauthorized("Invalid JWT header.".to_owned()))?;
        if header.alg != Algorithm::RS256 {
            return Err(AppError::Unauthorized(
                "Unsupported JWT signing algorithm.".to_owned(),
            ));
        }
        let kid = header
            .kid
            .ok_or_else(|| AppError::Unauthorized("Missing JWT key id.".to_owned()))?;
        let decoding_key = self.jwks.get_key(&kid).await?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[self.project_id.as_str()]);
        validation.set_issuer(&[format!(
            "https://securetoken.google.com/{}",
            self.project_id
        )]);
        validation.set_required_spec_claims(&["exp", "iat", "aud", "iss", "sub"]);

        let data =
            decode::<FirebaseJwtClaims>(token, &decoding_key, &validation).map_err(|_| {
                AppError::Unauthorized("Invalid or expired Firebase ID token.".to_owned())
            })?;
        self.enforce_claims(data.claims)
    }
}

#[derive(Debug, Deserialize)]
struct CronOidcClaims {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: bool,
}

/// Abstraction for verifying Cloud Scheduler Google OIDC tokens on `/internal/cron/sync`.
///
/// Never honors `DEV_AUTH_BYPASS`.
#[async_trait]
pub trait CronOidcVerifier: Send + Sync {
    /// Verifies the bearer OIDC JWT and returns the authenticated service account email.
    ///
    /// # Errors
    /// Returns [`AppError::Unauthorized`] or [`AppError::Forbidden`] on verification failure.
    async fn verify_cron_token(&self, auth_header: Option<&str>) -> Result<String, AppError>;
}

/// Production Google OIDC verifier validating against `https://www.googleapis.com/oauth2/v3/certs`.
pub struct GoogleOidcVerifier {
    expected_audience: String,
    expected_email: String,
    jwks: JwksCache,
}

impl GoogleOidcVerifier {
    /// Creates a new Google OIDC verifier.
    ///
    /// # Errors
    /// Returns an error if HTTP client creation fails.
    pub fn new(expected_audience: String, expected_email: &str) -> Result<Self, anyhow::Error> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            expected_audience,
            expected_email: expected_email.trim().to_ascii_lowercase(),
            jwks: JwksCache::new(client, GOOGLE_OIDC_JWKS_URL),
        })
    }
}

#[async_trait]
impl CronOidcVerifier for GoogleOidcVerifier {
    async fn verify_cron_token(&self, auth_header: Option<&str>) -> Result<String, AppError> {
        let token = extract_bearer(auth_header)?;
        let header = decode_header(token)
            .map_err(|_| AppError::Unauthorized("Invalid OIDC token header.".to_owned()))?;
        if header.alg != Algorithm::RS256 {
            return Err(AppError::Unauthorized(
                "Unsupported OIDC signing algorithm.".to_owned(),
            ));
        }
        let kid = header
            .kid
            .ok_or_else(|| AppError::Unauthorized("Missing OIDC key id.".to_owned()))?;
        let decoding_key = self.jwks.get_key(&kid).await?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[self.expected_audience.as_str()]);
        validation.set_issuer(&["https://accounts.google.com", "accounts.google.com"]);
        validation.set_required_spec_claims(&["exp", "iat", "aud", "iss"]);

        let data = decode::<CronOidcClaims>(token, &decoding_key, &validation)
            .map_err(|_| AppError::Unauthorized("Invalid or expired OIDC token.".to_owned()))?;
        if !data.claims.email_verified {
            return Err(AppError::Forbidden(
                "Cron service account email is not verified.".to_owned(),
            ));
        }
        let email = data
            .claims
            .email
            .map(|e| e.trim().to_ascii_lowercase())
            .ok_or_else(|| {
                AppError::Forbidden("Cron OIDC token missing email claim.".to_owned())
            })?;
        if email != self.expected_email {
            return Err(AppError::Forbidden(
                "Cron service account email mismatch.".to_owned(),
            ));
        }
        Ok(email)
    }
}

fn extract_bearer(auth_header: Option<&str>) -> Result<&str, AppError> {
    let raw = auth_header
        .ok_or_else(|| AppError::Unauthorized("Missing Authorization header.".to_owned()))?;
    raw.trim()
        .strip_prefix("Bearer ")
        .filter(|tok| !tok.is_empty())
        .ok_or_else(|| AppError::Unauthorized("Expected Authorization: Bearer <token>.".to_owned()))
}

/// Authenticated user extractor injected into protected Axum handlers.
///
/// Fails closed if token verification fails, email is not allowlisted, or the `general`
/// rate limit tier is exceeded.
#[derive(Debug, Clone)]
pub struct AuthUser {
    /// Verified user identifier.
    pub uid: UserId,
    /// Full verified claims for first-time user provisioning.
    pub claims: VerifiedClaims,
}

impl FromRequestParts<Arc<AppState>> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        let claims = state.token_verifier.verify_user_token(auth_header).await?;

        let decision = state
            .rate_limiter
            .check(RateLimitTier::General, claims.uid.as_str());
        if let Some(meta) = parts.extensions.get::<RequestMeta>() {
            meta.record_user(claims.uid.as_str());
            meta.record_rate_limit(decision);
        }
        tracing::Span::current().record("userId", claims.uid.as_str());
        if !decision.allowed {
            return Err(AppError::RateLimited {
                retry_after_secs: decision.retry_after_secs,
            });
        }
        Ok(Self {
            uid: claims.uid.clone(),
            claims,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use switchback_domain::FixedClock;

    #[test]
    fn test_sanitize_correlation_id_preserves_safe_and_replaces_unsafe() {
        assert_eq!(
            sanitize_correlation_id(Some("req-123_abc.4")),
            "req-123_abc.4"
        );
        let generated = sanitize_correlation_id(Some("bad header\r\nInject: 1"));
        assert!(Uuid::parse_str(&generated).is_ok());
        let too_long = "a".repeat(65);
        assert!(Uuid::parse_str(&sanitize_correlation_id(Some(&too_long))).is_ok());
    }

    #[test]
    fn test_rate_limiter_enforces_window_and_resets() {
        let start = Utc.with_ymd_and_hms(2026, 12, 31, 4, 0, 0).unwrap();
        let cfg = RateLimitConfig {
            general_per_min: 2,
            sync_per_hour: 1,
            coach_per_min: 1,
            fit_upload_per_min: 1,
            public_per_min: 2,
        };
        let limiter = RateLimiter::new(cfg, Arc::new(FixedClock::new(start)));
        let first = limiter.check(RateLimitTier::General, "u1");
        let second = limiter.check(RateLimitTier::General, "u1");
        let third = limiter.check(RateLimitTier::General, "u1");

        assert!(first.allowed);
        assert_eq!(first.remaining, 1);
        assert!(second.allowed);
        assert_eq!(second.remaining, 0);
        assert!(!third.allowed);
        assert!(third.retry_after_secs >= 1);
    }

    #[tokio::test]
    async fn test_dev_bypass_verifier_forbids_non_local_and_rejects_bad_tokens() {
        assert!(DevBypassVerifier::new(AppEnv::Production, true).is_err());
        assert!(DevBypassVerifier::new(AppEnv::Local, false).is_err());

        let verifier = DevBypassVerifier::new(AppEnv::Local, true).unwrap();
        let ok_missing = verifier.verify_user_token(None).await.unwrap();
        assert_eq!(ok_missing.uid.as_str(), DEV_ATHLETE_UID);

        let ok_token = verifier
            .verify_user_token(Some("Bearer dev-local-token"))
            .await
            .unwrap();
        assert_eq!(ok_token.email, DEV_ATHLETE_EMAIL);

        let err = verifier
            .verify_user_token(Some("Bearer invalid-token"))
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Unauthorized(_)));
    }

    #[test]
    fn test_firebase_allowlist_and_email_verified_enforcement() {
        let mut allowed = BTreeSet::new();
        allowed.insert("owner@example.com".to_owned());
        let verifier = FirebaseJwksVerifier::new(
            AppEnv::Production,
            "switchback-prod".to_owned(),
            allowed,
            None,
        )
        .unwrap();

        let unverified = FirebaseJwtClaims {
            sub: "uid-1".to_owned(),
            email: Some("owner@example.com".to_owned()),
            email_verified: false,
            name: None,
            picture: None,
            aud: None,
            iss: None,
        };
        assert!(matches!(
            verifier.enforce_claims(unverified),
            Err(AppError::Forbidden(_))
        ));

        let stranger = FirebaseJwtClaims {
            sub: "uid-2".to_owned(),
            email: Some("stranger@example.com".to_owned()),
            email_verified: true,
            name: None,
            picture: None,
            aud: None,
            iss: None,
        };
        assert!(matches!(
            verifier.enforce_claims(stranger),
            Err(AppError::Forbidden(_))
        ));

        let owner = FirebaseJwtClaims {
            sub: "uid-3".to_owned(),
            email: Some("Owner@Example.com".to_owned()),
            email_verified: true,
            name: Some("Alex".to_owned()),
            picture: None,
            aud: None,
            iss: None,
        };
        let claims_out = verifier.enforce_claims(owner).unwrap();
        assert_eq!(claims_out.email, "owner@example.com");
    }

    #[test]
    fn test_parse_cache_max_age_clamps_bounds() {
        assert_eq!(parse_cache_max_age(Some("public, max-age=1800")), 1800);
        assert_eq!(parse_cache_max_age(Some("max-age=5")), 60);
        assert_eq!(parse_cache_max_age(None), 300);
    }

    #[test]
    fn test_extract_client_ip_uses_rightmost_valid_ip_and_rejects_malformed() {
        let mut headers = axum::http::HeaderMap::new();
        assert_eq!(extract_client_ip(&headers), "unknown");

        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.1.1.1, 203.0.113.42"),
        );
        assert_eq!(extract_client_ip(&headers), "203.0.113.42");

        headers.insert("x-forwarded-for", HeaderValue::from_static("198.51.100.7"));
        assert_eq!(extract_client_ip(&headers), "198.51.100.7");

        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.1.1.1, 2001:db8::9 "),
        );
        assert_eq!(extract_client_ip(&headers), "2001:db8::9");

        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.1.1.1, not-an-ip"),
        );
        assert_eq!(extract_client_ip(&headers), "unknown");
    }

    #[tokio::test]
    async fn test_jwks_cache_cooldown_and_singleflight_prevent_refetch_storms() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&hits);
        let server = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                hits_clone.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let body = r#"{"keys":[]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: max-age=300\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let cache = Arc::new(JwksCache::new(client, format!("http://{addr}/jwks")));

        let mut handles = Vec::new();
        for idx in 0..5 {
            let c = Arc::clone(&cache);
            handles.push(tokio::spawn(async move {
                c.get_key(&format!("random-kid-{idx}")).await
            }));
        }
        for handle in handles {
            assert!(matches!(
                handle.await.unwrap(),
                Err(AppError::Unauthorized(_))
            ));
        }

        // Subsequent unknown kid within the 30s cooldown must not refetch.
        assert!(matches!(
            cache.get_key("another-unknown-kid").await,
            Err(AppError::Unauthorized(_))
        ));
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        server.abort();
    }

    #[tokio::test]
    async fn test_normalize_error_response_405_returns_status_405() {
        let raw = (StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed").into_response();
        let normalized = normalize_error_response(raw, "cid-405", "/api/v1/auth/api-keys/bad");
        assert_eq!(normalized.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(
            normalized.headers().get(CONTENT_TYPE).unwrap(),
            PROBLEM_JSON_CONTENT_TYPE
        );
        let bytes = axum::body::to_bytes(normalized.into_body(), 4096)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["status"], 405);
        assert_eq!(body["type"], "urn:switchback:problem:method-not-allowed");
        assert_eq!(body["correlation_id"], "cid-405");
    }
}
