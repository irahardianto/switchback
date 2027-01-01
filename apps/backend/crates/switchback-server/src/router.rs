//! Top-level Axum router assembly, infrastructure probes, `OpenAPI` endpoint, and middleware stack.

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, COOKIE, RETRY_AFTER};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router, middleware};
use serde::Serialize;
use tower::ServiceBuilder;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use tower_http::sensitive_headers::SetSensitiveRequestHeadersLayer;
use tower_http::timeout::TimeoutLayer;
use utoipa::OpenApi;

use crate::AppState;
use crate::error::AppError;
use crate::features::auth::{self, AuthApiDoc};
use crate::features::coach::{self, CoachApiDoc};
use crate::features::plans::{self, PlansApiDoc};
use crate::features::proposals::{self, ProposalsApiDoc};
use crate::features::readiness::{self, ReadinessApiDoc};
use crate::features::sync::{self, SyncApiDoc};
use crate::features::telemetry::{self, TelemetryApiDoc};
use crate::middleware::{
    X_CORRELATION_ID, X_RATELIMIT_LIMIT, X_RATELIMIT_REMAINING, X_RATELIMIT_RESET,
    trace_and_log_middleware,
};

const GLOBAL_JSON_BODY_LIMIT: usize = 1_048_576;
const COACH_SSE_TIMEOUT_SECS: u64 = 55;

/// Response body returned by `GET /health`.
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    /// Service health indicator (`"ok"`).
    pub status: &'static str,
    /// Service binary name.
    pub service: &'static str,
    /// Package version.
    pub version: &'static str,
    /// Active environment string.
    pub env: &'static str,
    /// Process uptime in whole seconds.
    pub uptime_seconds: u64,
}

/// Response body returned by `GET /ready`.
#[derive(Debug, Serialize)]
pub struct ReadyResponse {
    /// Overall readiness (`"ready"` or `"degraded"`).
    pub status: &'static str,
    /// Individual dependency check results.
    pub checks: BTreeMap<String, String>,
}

/// Composes the full Switchback HTTP router with all 7 vertical slices, cron sync, `OpenAPI`,
/// per-route timeout/body-limit overrides, and middleware stack.
pub fn build_router(state: Arc<AppState>) -> Router {
    let dev_login = state.config.dev_login_enabled();
    let rest_timeout = Duration::from_secs(state.config.request_timeout_secs);
    let sse_timeout = Duration::from_secs(COACH_SSE_TIMEOUT_SECS);
    let max_fit_upload_bytes = state.config.max_fit_upload_bytes;
    let cors = build_cors_layer(&state.config.cors_allowed_origins);

    let rest_api = Router::new()
        .route("/openapi.json", get(openapi_json))
        .merge(auth::routes(dev_login, Arc::clone(&state)))
        .merge(sync::routes())
        .merge(telemetry::routes(max_fit_upload_bytes))
        .merge(readiness::routes())
        .merge(plans::routes())
        .merge(proposals::routes())
        .merge(coach::rest_routes())
        .layer(
            ServiceBuilder::new()
                .layer(TimeoutLayer::with_status_code(
                    StatusCode::REQUEST_TIMEOUT,
                    rest_timeout,
                ))
                .layer(CompressionLayer::new()),
        );

    let sse_api = coach::sse_routes().layer(TimeoutLayer::with_status_code(
        StatusCode::REQUEST_TIMEOUT,
        sse_timeout,
    ));

    let infra_and_cron = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .merge(sync::cron_routes())
        .layer(
            ServiceBuilder::new()
                .layer(TimeoutLayer::with_status_code(
                    StatusCode::REQUEST_TIMEOUT,
                    rest_timeout,
                ))
                .layer(CompressionLayer::new()),
        );

    let sensitive_headers = [
        AUTHORIZATION,
        COOKIE,
        HeaderName::from_static("x-api-key"),
        HeaderName::from_static("x-goog-api-key"),
    ];

    infra_and_cron
        .nest("/api/v1", rest_api.merge(sse_api))
        .fallback(fallback_404)
        .layer(
            ServiceBuilder::new()
                .layer(middleware::from_fn(security_headers_middleware))
                .layer(SetSensitiveRequestHeadersLayer::new(sensitive_headers))
                .layer(middleware::from_fn(trace_and_log_middleware))
                .layer(CatchPanicLayer::custom(panic_to_problem))
                .layer(DefaultBodyLimit::max(GLOBAL_JSON_BODY_LIMIT))
                .layer(cors),
        )
        .with_state(state)
}

async fn security_headers_middleware(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        axum::http::header::X_FRAME_OPTIONS,
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        axum::http::header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        axum::http::header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=31536000; includeSubDomains"),
    );
    headers.insert(
        axum::http::header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
    );
    let cache_control = match headers
        .get(axum::http::header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
    {
        Some(existing) if existing.contains("no-store") => None,
        Some(existing) if existing.contains("no-cache") => {
            HeaderValue::from_str(&format!("{existing}, no-store")).ok()
        }
        _ => Some(HeaderValue::from_static("no-store")),
    };
    if let Some(value) = cache_control {
        headers.insert(axum::http::header::CACHE_CONTROL, value);
    }
    response
}

async fn health(State(state): State<Arc<AppState>>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "switchback-server",
        version: env!("CARGO_PKG_VERSION"),
        env: state.config.app_env.as_str(),
        uptime_seconds: state.started_at.elapsed().as_secs(),
    })
}

async fn ready(State(state): State<Arc<AppState>>) -> Response {
    let mut checks = BTreeMap::new();
    let storage_ok = state.readiness_probe.check_storage().await;
    let crypto_ok = state.readiness_probe.check_crypto(state.crypto.as_ref());
    checks.insert(
        "storage".to_owned(),
        if storage_ok { "ok" } else { "error" }.to_owned(),
    );
    checks.insert(
        "crypto".to_owned(),
        if crypto_ok { "ok" } else { "error" }.to_owned(),
    );
    checks.insert(
        "provider_mode".to_owned(),
        state.config.provider_mode.as_str().to_owned(),
    );
    checks.insert(
        "ai_mode".to_owned(),
        state.config.ai_mode.as_str().to_owned(),
    );

    if storage_ok && crypto_ok {
        (
            StatusCode::OK,
            Json(ReadyResponse {
                status: "ready",
                checks,
            }),
        )
            .into_response()
    } else {
        AppError::ServiceUnavailable("One or more readiness checks failed.".to_owned())
            .into_response()
    }
}

/// Builds the merged `OpenAPI` 3.1 document spanning all 7 vertical feature slices.
#[must_use]
pub fn merged_openapi() -> utoipa::openapi::OpenApi {
    let mut doc = AuthApiDoc::openapi();
    "Switchback API".clone_into(&mut doc.info.title);
    env!("CARGO_PKG_VERSION").clone_into(&mut doc.info.version);
    doc.merge(SyncApiDoc::openapi());
    doc.merge(TelemetryApiDoc::openapi());
    doc.merge(ReadinessApiDoc::openapi());
    doc.merge(PlansApiDoc::openapi());
    doc.merge(ProposalsApiDoc::openapi());
    doc.merge(CoachApiDoc::openapi());
    doc
}

async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(merged_openapi())
}

async fn fallback_404() -> AppError {
    AppError::NotFound("The requested endpoint does not exist.".to_owned())
}

fn panic_to_problem(_err: Box<dyn Any + Send + 'static>) -> Response {
    tracing::error!("panic intercepted by CatchPanicLayer");
    AppError::Internal(anyhow::anyhow!("handler panicked")).into_response()
}

fn build_cors_layer(allowed_origins: &[String]) -> CorsLayer {
    let origins: Vec<HeaderValue> = allowed_origins
        .iter()
        .filter_map(|origin| HeaderValue::try_from(origin).ok())
        .collect();
    if origins.is_empty() {
        return CorsLayer::new();
    }
    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            AUTHORIZATION,
            CONTENT_TYPE,
            ACCEPT,
            HeaderName::from_static("traceparent"),
            HeaderName::from_static("idempotency-key"),
            X_CORRELATION_ID.clone(),
        ])
        .expose_headers([
            X_CORRELATION_ID.clone(),
            X_RATELIMIT_LIMIT.clone(),
            X_RATELIMIT_REMAINING.clone(),
            X_RATELIMIT_RESET.clone(),
            RETRY_AFTER,
        ])
        .allow_credentials(true)
        .max_age(Duration::from_secs(3600))
}
