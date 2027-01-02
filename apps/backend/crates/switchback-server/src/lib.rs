//! Switchback HTTP server library exposing [`AppState`] and [`build_router`] for tests.

pub mod config;
pub mod crypto;
pub mod error;
pub mod features;
pub mod firestore;
pub mod integration;
mod integration_coach;
pub mod middleware;
pub mod router;
pub mod seed;
pub mod telemetry;

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use switchback_domain::Clock;
use tokio_util::sync::CancellationToken;

use crate::config::AppConfig;
use crate::crypto::EnvelopeCrypto;
use crate::features::auth::AuthService;
use crate::features::coach::CoachService;
use crate::features::plans::PlansService;
use crate::features::proposals::ProposalsService;
use crate::features::readiness::ReadinessService;
use crate::features::sync::SyncService;
use crate::features::telemetry::TelemetryService;
use crate::firestore::FirestoreClient;
use crate::middleware::{CronOidcVerifier, RateLimiter, TokenVerifier};

pub use router::build_router;

/// Dependency health check hook evaluated by `GET /ready`.
#[async_trait]
pub trait ReadinessCheck: Send + Sync {
    /// Returns `true` when persistence is reachable and healthy.
    async fn check_storage(&self) -> bool;

    /// Returns `true` when envelope encryption roundtrips cleanly.
    fn check_crypto(&self, crypto: &dyn EnvelopeCrypto) -> bool {
        let probe = b"switchback-ready-probe";
        crypto
            .encrypt("ready-probe", "gemini", probe)
            .and_then(|env| crypto.decrypt("ready-probe", "gemini", &env))
            .is_ok_and(|pt| pt.as_slice() == probe)
    }
}

/// Default readiness probe supporting both in-memory mode and Firestore REST health checks.
#[derive(Clone)]
pub struct DefaultReadinessCheck {
    firestore: Option<Arc<FirestoreClient>>,
}

impl DefaultReadinessCheck {
    /// Creates a readiness probe for in-memory mode (storage always ready).
    #[must_use]
    pub const fn new() -> Self {
        Self { firestore: None }
    }

    /// Creates a readiness probe checking the supplied [`FirestoreClient`].
    #[must_use]
    pub fn with_firestore(firestore: Arc<FirestoreClient>) -> Self {
        Self {
            firestore: Some(firestore),
        }
    }
}

impl Default for DefaultReadinessCheck {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ReadinessCheck for DefaultReadinessCheck {
    async fn check_storage(&self) -> bool {
        match &self.firestore {
            Some(client) => client.health_check().await.is_ok(),
            None => true,
        }
    }
}

/// Shared immutable application state wrapped in `Arc<AppState>` and injected via Axum `State`.
#[derive(Clone)]
pub struct AppState {
    /// Validated startup configuration.
    pub config: Arc<AppConfig>,
    /// Deterministic or system UTC clock.
    pub clock: Arc<dyn Clock>,
    /// Process start instant for `/health` uptime calculation.
    pub started_at: Instant,
    /// Cooperative shutdown token triggered on SIGINT/SIGTERM.
    pub shutdown: CancellationToken,
    /// Bounded in-memory per-key rate limiter.
    pub rate_limiter: Arc<RateLimiter>,
    /// Firebase JWKS or local dev bypass token verifier.
    pub token_verifier: Arc<dyn TokenVerifier>,
    /// Google OIDC verifier for `/internal/cron/sync` (never uses dev bypass).
    pub cron_oidc_verifier: Arc<dyn CronOidcVerifier>,
    /// AES-256-GCM envelope encryption adapter.
    pub crypto: Arc<dyn EnvelopeCrypto>,
    /// Authentication, profile, settings, toggles, and BYOK secrets service.
    pub auth_service: Arc<AuthService>,
    /// Manual and scheduled Garmin sync orchestration service.
    pub sync_service: Arc<SyncService>,
    /// Telemetry, wellness, biometrics, activities, streams, benchmarks, and FIT upload service.
    pub telemetry_service: Arc<TelemetryService>,
    /// Readiness overview, trends, and life events service.
    pub readiness_service: Arc<ReadinessService>,
    /// Parallel training plans and unified schedule merger service.
    pub plans_service: Arc<PlansService>,
    /// Adaptive proposals listing, accept, dismiss, and escalation service.
    pub proposals_service: Arc<ProposalsService>,
    /// AI Coach conversations, SSE streaming, tool-calling, and usage accounting service.
    pub coach_service: Arc<CoachService>,
    /// Readiness probe executed by `GET /ready`.
    pub readiness_probe: Arc<dyn ReadinessCheck>,
}
