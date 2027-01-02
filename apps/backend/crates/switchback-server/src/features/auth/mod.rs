//! Public API and route registration for the `auth` vertical slice.

pub mod error;
pub mod firestore_repo;
pub mod handler;
pub mod logic;
pub mod mock_repo;
pub mod models;
pub mod repo;
pub mod service;

use std::sync::Arc;

use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, patch, post, put};

use crate::AppState;
use crate::middleware::public_rate_limit_middleware;

pub use error::AuthError;
pub use handler::AuthApiDoc;
pub use repo::{AuthRepo, LiveKeyProbe, LiveKeyProbeRequest};
pub use service::{AuthService, AuthServiceDeps};

/// Registers `/auth/**` routes (mounted under `/api/v1` in `router.rs`).
///
/// `POST /auth/dev-login` is mounted **only** when `dev_login_enabled` is `true`
/// (`APP_ENV=local && DEV_AUTH_BYPASS=true`).
pub fn routes(dev_login_enabled: bool, state: Arc<AppState>) -> Router<Arc<AppState>> {
    let mut public = Router::new().route("/auth/config", get(handler::get_auth_config));
    if dev_login_enabled {
        public = public.route("/auth/dev-login", post(handler::dev_login));
    }
    let public = public.route_layer(from_fn_with_state(state, public_rate_limit_middleware));

    let protected = Router::new()
        .route("/auth/me", get(handler::get_me))
        .route("/auth/profile", patch(handler::update_profile))
        .route(
            "/auth/settings",
            get(handler::get_settings).patch(handler::update_settings),
        )
        .route(
            "/auth/toggles",
            get(handler::get_toggles).put(handler::put_toggles),
        )
        .route("/auth/api-keys", get(handler::list_api_keys))
        .route(
            "/auth/api-keys/{provider}",
            put(handler::upsert_api_key).delete(handler::delete_api_key),
        )
        .route(
            "/auth/api-keys/{provider}/verify",
            post(handler::verify_api_key),
        );

    public.merge(protected)
}
