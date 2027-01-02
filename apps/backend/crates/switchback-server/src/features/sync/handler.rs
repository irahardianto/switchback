//! Thin Axum HTTP handlers and `OpenAPI` documentation for `/api/v1/sync/**` and `/internal/cron/sync`.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, FromRequestParts, Path, Query, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use utoipa::OpenApi;

use crate::AppState;
use crate::error::{AppError, FieldError, OptionalValidatedJson, ProblemDetails, ValidatedJson};
use crate::features::sync::models::{
    BackfillAction, BackfillStateDto, ConfigureBackfillRequest, CronSyncRequest, CronSyncResponse,
    CronUserResultDto, SyncCountsDto, SyncDateRangeDto, SyncHistoryQuery, SyncHistoryResponse,
    SyncJobResponse, SyncJobSummary, SyncStatusResponse, SyncTriageSummaryDto, TriggerSyncRequest,
    UpdateBackfillRequest,
};
use crate::middleware::{AuthUser, RateLimitTier, RequestMeta};

/// `OpenAPI` 3.1 schema fragment for the `sync` feature slice.
#[derive(OpenApi)]
#[openapi(
    paths(
        trigger_sync,
        configure_backfill,
        update_backfill,
        get_sync_status,
        get_sync_history,
        get_sync_job,
    ),
    components(schemas(
        TriggerSyncRequest,
        BackfillStateDto,
        ConfigureBackfillRequest,
        BackfillAction,
        UpdateBackfillRequest,
        SyncDateRangeDto,
        SyncCountsDto,
        SyncTriageSummaryDto,
        SyncJobResponse,
        SyncJobSummary,
        SyncStatusResponse,
        SyncHistoryQuery,
        SyncHistoryResponse,
        CronSyncRequest,
        CronUserResultDto,
        CronSyncResponse,
        ProblemDetails,
        FieldError,
    )),
    tags((name = "sync", description = "Manual and scheduled health provider synchronization"))
)]
pub struct SyncApiDoc;

fn correlation_id_from_meta(req_meta: Option<Extension<RequestMeta>>) -> String {
    req_meta.map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |Extension(meta)| meta.correlation_id,
    )
}

/// Authenticated user pre-checked against [`RateLimitTier::Sync`] (after `AuthUser`).
pub struct SyncCaller {
    uid: switchback_domain::UserId,
    cid: String,
}

impl FromRequestParts<Arc<AppState>> for SyncCaller {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        let req_meta = parts.extensions.get::<RequestMeta>();
        let decision = state
            .rate_limiter
            .check(RateLimitTier::Sync, user.uid.as_str());
        let cid = if let Some(meta) = req_meta {
            meta.record_rate_limit(decision);
            meta.correlation_id.clone()
        } else {
            uuid::Uuid::new_v4().to_string()
        };
        if !decision.allowed {
            return Err(AppError::RateLimited {
                retry_after_secs: decision.retry_after_secs,
            });
        }
        Ok(Self { uid: user.uid, cid })
    }
}

/// Triggers a bounded synchronous manual sync for the authenticated user.
///
/// # Errors
/// Returns `409` if another sync is running, `422` on invalid range, `429` on rate limit,
/// or `502` on upstream provider errors.
#[utoipa::path(
    post,
    path = "/api/v1/sync",
    tag = "sync",
    request_body = Option<TriggerSyncRequest>,
    responses(
        (status = 200, description = "Sync job finished", body = SyncJobResponse),
        (status = 409, description = "Sync already running", body = ProblemDetails),
        (status = 422, description = "Validation failed", body = ProblemDetails),
        (status = 429, description = "Rate limit exceeded", body = ProblemDetails),
        (status = 502, description = "Upstream provider error", body = ProblemDetails),
    )
)]
pub async fn trigger_sync(
    State(state): State<Arc<AppState>>,
    caller: SyncCaller,
    OptionalValidatedJson(body): OptionalValidatedJson<TriggerSyncRequest>,
) -> Result<Json<SyncJobResponse>, AppError> {
    let resp = state
        .sync_service
        .trigger_manual_sync(&caller.uid, &body, &caller.cid)
        .await?;
    Ok(Json(resp))
}

/// Configures, starts, or extends the athlete's progressive multi-year backfill horizon.
///
/// # Errors
/// Returns `400` on unsupported horizon presets, `404` if the user profile is missing,
/// or `429` on rate limit.
#[utoipa::path(
    post,
    path = "/api/v1/sync/backfill",
    tag = "sync",
    request_body = ConfigureBackfillRequest,
    responses(
        (status = 200, description = "Backfill state configured", body = BackfillStateDto),
        (status = 400, description = "Invalid horizon preset", body = ProblemDetails),
        (status = 404, description = "User profile not found", body = ProblemDetails),
        (status = 429, description = "Rate limit exceeded", body = ProblemDetails),
    )
)]
pub async fn configure_backfill(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    req_meta: Option<Extension<RequestMeta>>,
    ValidatedJson(body): ValidatedJson<ConfigureBackfillRequest>,
) -> Result<Json<BackfillStateDto>, AppError> {
    let correlation_id = correlation_id_from_meta(req_meta);
    let resp = state
        .sync_service
        .configure_backfill(&user.uid, &body, &correlation_id)
        .await?;
    Ok(Json(resp))
}

/// Pauses, resumes, cancels, or updates background assist on an existing backfill state.
///
/// # Errors
/// Returns `400` when no fields are set, `404` if no backfill state exists, `409` on invalid
/// lifecycle transitions, or `429` on rate limit.
#[utoipa::path(
    patch,
    path = "/api/v1/sync/backfill",
    tag = "sync",
    request_body = UpdateBackfillRequest,
    responses(
        (status = 200, description = "Backfill state updated", body = BackfillStateDto),
        (status = 400, description = "Empty update payload", body = ProblemDetails),
        (status = 404, description = "Backfill configuration not found", body = ProblemDetails),
        (status = 409, description = "Invalid backfill state transition", body = ProblemDetails),
        (status = 429, description = "Rate limit exceeded", body = ProblemDetails),
    )
)]
pub async fn update_backfill(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    req_meta: Option<Extension<RequestMeta>>,
    ValidatedJson(body): ValidatedJson<UpdateBackfillRequest>,
) -> Result<Json<BackfillStateDto>, AppError> {
    let correlation_id = correlation_id_from_meta(req_meta);
    let resp = state
        .sync_service
        .update_backfill(&user.uid, &body, &correlation_id)
        .await?;
    Ok(Json(resp))
}

/// Returns current sync lease state, latest job summary, and scheduled sync instants.
///
/// # Errors
/// Returns [`AppError`] on auth failure or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/sync/status",
    tag = "sync",
    responses((status = 200, description = "Current sync status", body = SyncStatusResponse))
)]
pub async fn get_sync_status(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
) -> Result<Json<SyncStatusResponse>, AppError> {
    let resp = state.sync_service.get_status(&user.uid).await?;
    Ok(Json(resp))
}

/// Returns paginated sync job history ordered newest first.
///
/// # Errors
/// Returns [`AppError`] on bad cursor (`400`) or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/sync/history",
    tag = "sync",
    params(SyncHistoryQuery),
    responses((status = 200, description = "Paginated sync history", body = SyncHistoryResponse))
)]
pub async fn get_sync_history(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<SyncHistoryQuery>,
) -> Result<Json<SyncHistoryResponse>, AppError> {
    let resp = state.sync_service.get_history(&user.uid, &query).await?;
    Ok(Json(resp))
}

/// Returns full detail for a single sync job owned by the authenticated user.
///
/// # Errors
/// Returns [`AppError::NotFound`] if missing or owned by another user.
#[utoipa::path(
    get,
    path = "/api/v1/sync/jobs/{job_id}",
    tag = "sync",
    params(("job_id" = String, Path, description = "Sync job UUID")),
    responses(
        (status = 200, description = "Sync job detail", body = SyncJobResponse),
        (status = 404, description = "Sync job not found", body = ProblemDetails),
    )
)]
pub async fn get_sync_job(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(job_id): Path<String>,
) -> Result<Json<SyncJobResponse>, AppError> {
    let resp = state.sync_service.get_job(&user.uid, &job_id).await?;
    Ok(Json(resp))
}

/// Authenticated Cloud Scheduler OIDC extractor verified before reading request body bytes.
///
/// **NEVER** honors `DEV_AUTH_BYPASS`.
#[derive(Debug, Clone)]
pub struct CronAuth {
    /// Verified Cloud Scheduler service account email.
    pub service_account: String,
}

impl FromRequestParts<Arc<AppState>> for CronAuth {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        let service_account = state
            .cron_oidc_verifier
            .verify_cron_token(auth_header)
            .await?;
        Ok(Self { service_account })
    }
}

/// Cloud Scheduler OIDC-authenticated batch sync endpoint (`POST /internal/cron/sync`).
///
/// **NEVER** uses `AuthUser` or `DEV_AUTH_BYPASS`.
///
/// # Errors
/// Returns `401`/`403` on OIDC failure (before reading body bytes) or `422` on invalid slot.
pub async fn cron_sync(
    State(state): State<Arc<AppState>>,
    _cron_auth: CronAuth,
    req_meta: Option<Extension<RequestMeta>>,
    ValidatedJson(body): ValidatedJson<CronSyncRequest>,
) -> Result<Json<CronSyncResponse>, AppError> {
    let correlation_id = correlation_id_from_meta(req_meta);
    let resp = state
        .sync_service
        .run_cron_sync(&body, &correlation_id)
        .await?;
    Ok(Json(resp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DefaultReadinessCheck;
    use crate::config::{AiMode, AppConfig, AppEnv, ProviderMode, env_keys};
    use crate::crypto::{AesGcmEnvelopeCrypto, InMemoryKeySource, KEY_LEN};
    use crate::features::auth::AuthService;
    use crate::features::auth::mock_repo::MockAuthRepo;
    use crate::features::coach::CoachService;
    use crate::features::plans::PlansService;
    use crate::features::proposals::ProposalsService;
    use crate::features::readiness::ReadinessService;
    use crate::features::sync::mock_repo::MockSyncRepo;
    use crate::features::sync::repo::SyncUserDirectory;
    use crate::features::sync::service::SyncService;
    use crate::features::sync::{SyncError, cron_routes, routes};
    use crate::features::telemetry::TelemetryService;
    use crate::features::telemetry::mock_repo::MockTelemetryRepo;
    use crate::middleware::{
        CronOidcVerifier, DEV_LOCAL_TOKEN, DevBypassVerifier, RateLimitConfig, RateLimiter,
        trace_and_log_middleware,
    };
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use axum::middleware;
    use chrono::{DateTime, TimeZone, Utc};
    use std::collections::BTreeMap;
    use std::time::Instant;
    use switchback_ai::MockSystemOneClient;
    use switchback_domain::{FixedClock, GarminRegion, ProviderId, User, UserId};
    use switchback_providers::{MockHealthDataProvider, MockProviderFactory};
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt as _;
    use zeroize::Zeroizing;

    struct StrictCronVerifier;

    #[async_trait::async_trait]
    impl CronOidcVerifier for StrictCronVerifier {
        async fn verify_cron_token(&self, auth_header: Option<&str>) -> Result<String, AppError> {
            if auth_header == Some("Bearer valid-cron-oidc") {
                Ok("cron@switchback.iam.gserviceaccount.com".to_owned())
            } else {
                Err(AppError::Unauthorized("Invalid OIDC token.".to_owned()))
            }
        }
    }

    struct EmptyUserDir;

    #[async_trait::async_trait]
    impl SyncUserDirectory for EmptyUserDir {
        async fn get_user(&self, _uid: &UserId) -> Result<Option<User>, SyncError> {
            Ok(None)
        }
        async fn update_cron_watermark(
            &self,
            _uid: &UserId,
            _slot: &str,
            _synced_at: DateTime<Utc>,
        ) -> Result<(), SyncError> {
            Ok(())
        }
        async fn update_backfill_state(
            &self,
            _uid: &UserId,
            _backfill: Option<&switchback_domain::BackfillState>,
            _updated_at: DateTime<Utc>,
        ) -> Result<(), SyncError> {
            Ok(())
        }
        async fn list_cron_enabled_users(&self) -> Result<Vec<User>, SyncError> {
            Ok(Vec::new())
        }
        async fn decrypt_key(
            &self,
            _uid: &UserId,
            _provider: ProviderId,
        ) -> Result<Option<(Zeroizing<String>, Option<GarminRegion>)>, SyncError> {
            Ok(None)
        }
    }

    fn test_app() -> Router {
        let mut vars = BTreeMap::new();
        vars.insert(env_keys::APP_ENV.to_owned(), "local".to_owned());
        vars.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
        let config = Arc::new(AppConfig::from_map(&vars).unwrap());
        let clock = Arc::new(FixedClock::new(
            Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap(),
        ));
        let ks = InMemoryKeySource::single("kek-v1", Zeroizing::new([9u8; KEY_LEN]));
        let crypto = Arc::new(AesGcmEnvelopeCrypto::new(Arc::new(ks)));
        let auth_service = Arc::new(AuthService::new(crate::features::auth::AuthServiceDeps {
            repo: Arc::new(MockAuthRepo::new()),
            crypto: crypto.clone(),
            clock: clock.clone(),
            dev_bypass_enabled: true,
            firebase_project_id: None,
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
        }));
        build_sync_test_router(config, &clock, crypto, auth_service, Arc::new(EmptyUserDir))
    }

    fn build_sync_test_router(
        config: Arc<AppConfig>,
        clock: &Arc<FixedClock>,
        crypto: Arc<AesGcmEnvelopeCrypto>,
        auth_service: Arc<AuthService>,
        user_dir: Arc<dyn SyncUserDirectory>,
    ) -> Router {
        let tel_repo = Arc::new(MockTelemetryRepo::new());
        let telemetry_service = Arc::new(TelemetryService::new(tel_repo.clone(), clock.clone()));
        let sync_service = Arc::new(SyncService::new(crate::features::sync::SyncServiceDeps {
            repo: Arc::new(MockSyncRepo::new()),
            telemetry_repo: tel_repo,
            user_dir,
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock: clock.clone(),
        }));
        let plans_repo = Arc::new(crate::features::plans::MockPlansRepo::new());
        let state = Arc::new(AppState {
            rate_limiter: Arc::new(RateLimiter::new(
                RateLimitConfig::from(config.as_ref()),
                clock.clone(),
            )),
            config,
            clock: clock.clone(),
            started_at: Instant::now(),
            shutdown: CancellationToken::new(),
            token_verifier: Arc::new(DevBypassVerifier::new(AppEnv::Local, true).unwrap()),
            cron_oidc_verifier: Arc::new(StrictCronVerifier),
            crypto,
            auth_service,
            sync_service,
            telemetry_service,
            readiness_service: Arc::new(ReadinessService::new(
                Arc::new(crate::features::readiness::MockReadinessRepo::new()),
                Arc::new(crate::features::readiness::EmptyReadinessTelemetryPort),
                Arc::new(crate::features::readiness::NoopTriagePort),
                clock.clone(),
            )),
            plans_service: Arc::new(PlansService::new(
                plans_repo.clone(),
                Arc::new(crate::features::plans::EmptyPlansTelemetryPort),
                Arc::new(crate::features::plans::DeterministicPlanGeneratorPort),
                clock.clone(),
            )),
            proposals_service: Arc::new(ProposalsService::new(
                Arc::new(crate::features::proposals::MockProposalsRepo::new(
                    plans_repo,
                )),
                Arc::new(crate::features::proposals::UuidEscalationPort),
                clock.clone(),
            )),
            coach_service: Arc::new(CoachService::new(
                Arc::new(crate::features::coach::MockCoachRepo::new()),
                Arc::new(crate::features::coach::MockCoachToolsPort::new(
                    clock.clone(),
                )),
                Arc::new(crate::features::coach::MockCoachAiResolver::new()),
                clock.clone(),
            )),
            readiness_probe: Arc::new(DefaultReadinessCheck::new()),
        });
        Router::new()
            .nest("/api/v1", routes())
            .merge(cron_routes())
            .layer(middleware::from_fn(trace_and_log_middleware))
            .with_state(state)
    }

    async fn post_cron_sync(
        app: &Router,
        auth_header: Option<&str>,
        body: &'static str,
    ) -> axum::response::Response {
        let mut req = Request::builder()
            .method("POST")
            .uri("/internal/cron/sync")
            .header("content-type", "application/json");
        if let Some(auth) = auth_header {
            req = req.header("authorization", auth);
        }
        app.clone()
            .oneshot(req.body(Body::from(body)).unwrap())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn test_sync_routes_and_cron_oidc_never_uses_dev_bypass() {
        let app = test_app();

        // Missing OIDC token fails 401 even when DEV_AUTH_BYPASS=true.
        let cron_unauth = post_cron_sync(
            &app,
            None,
            r#"{"slot":"morning","triggered_at":"2026-12-31T11:00:00Z","target_uids":null}"#,
        )
        .await;
        assert_eq!(cron_unauth.status(), StatusCode::UNAUTHORIZED);

        // Unauthenticated malformed JSON must still return 401 (never 400/422 from body parsing).
        let cron_unauth_bad_json = post_cron_sync(&app, None, "{not-valid-json").await;
        assert_eq!(cron_unauth_bad_json.status(), StatusCode::UNAUTHORIZED);

        let cron_ok = post_cron_sync(
            &app,
            Some("Bearer valid-cron-oidc"),
            r#"{"slot":"morning","triggered_at":"2026-12-31T11:00:00Z","target_uids":null}"#,
        )
        .await;
        assert_eq!(cron_ok.status(), StatusCode::OK);

        let manual = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/sync")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(manual.status(), StatusCode::OK);

        let status = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/sync/status")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(status.status(), StatusCode::OK);

        let missing = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/sync/jobs/nonexistent")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let spec_val = serde_json::to_value(SyncApiDoc::openapi()).unwrap();
        let spec = spec_val.to_string();
        assert!(spec.contains("/api/v1/sync/history"));
        assert!(spec.contains("/api/v1/sync/backfill"));
        let schemas = spec_val["components"]["schemas"].as_object().unwrap();
        assert!(schemas.contains_key("BackfillStateDto"));
        assert!(
            !spec.contains("#/components/schemas/BackfillStatus")
                || schemas.contains_key("BackfillStatus"),
            "dangling BackfillStatus ref in OpenAPI spec"
        );
    }

    struct StaticUsersDir {
        users: std::sync::Mutex<Vec<User>>,
    }

    #[async_trait::async_trait]
    impl SyncUserDirectory for StaticUsersDir {
        async fn get_user(&self, uid: &UserId) -> Result<Option<User>, SyncError> {
            Ok(self
                .users
                .lock()
                .unwrap()
                .iter()
                .find(|u| &u.uid == uid)
                .cloned())
        }
        async fn update_cron_watermark(
            &self,
            _uid: &UserId,
            _slot: &str,
            _synced_at: DateTime<Utc>,
        ) -> Result<(), SyncError> {
            Ok(())
        }
        async fn update_backfill_state(
            &self,
            uid: &UserId,
            backfill: Option<&switchback_domain::BackfillState>,
            updated_at: DateTime<Utc>,
        ) -> Result<(), SyncError> {
            if let Some(u) = self
                .users
                .lock()
                .unwrap()
                .iter_mut()
                .find(|u| &u.uid == uid)
            {
                u.backfill = backfill.cloned();
                u.updated_at = updated_at;
            }
            Ok(())
        }
        async fn list_cron_enabled_users(&self) -> Result<Vec<User>, SyncError> {
            Ok(self
                .users
                .lock()
                .unwrap()
                .iter()
                .filter(|u| u.settings.auto_sync_enabled)
                .cloned()
                .collect())
        }
        async fn decrypt_key(
            &self,
            _uid: &UserId,
            _provider: ProviderId,
        ) -> Result<Option<(Zeroizing<String>, Option<GarminRegion>)>, SyncError> {
            Ok(None)
        }
    }

    fn test_app_with_users(now: DateTime<Utc>, users: Vec<User>) -> Router {
        let mut vars = BTreeMap::new();
        vars.insert(env_keys::APP_ENV.to_owned(), "local".to_owned());
        vars.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
        let config = Arc::new(AppConfig::from_map(&vars).unwrap());
        let clock = Arc::new(FixedClock::new(now));
        let ks = InMemoryKeySource::single("kek-v1", Zeroizing::new([9u8; KEY_LEN]));
        let crypto = Arc::new(AesGcmEnvelopeCrypto::new(Arc::new(ks)));
        let auth_service = Arc::new(AuthService::new(crate::features::auth::AuthServiceDeps {
            repo: Arc::new(MockAuthRepo::new()),
            crypto: crypto.clone(),
            clock: clock.clone(),
            dev_bypass_enabled: true,
            firebase_project_id: None,
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
        }));
        build_sync_test_router(
            config,
            &clock,
            crypto,
            auth_service,
            Arc::new(StaticUsersDir {
                users: std::sync::Mutex::new(users),
            }),
        )
    }

    async fn authed_json_req(
        app: &Router,
        method: &str,
        uri: &str,
        body: &'static str,
    ) -> axum::response::Response {
        app.clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn test_backfill_endpoints_configure_patch_and_status() {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 12, 0, 0).unwrap();
        let dev_user = User::new_with_defaults(
            UserId::new(crate::middleware::DEV_ATHLETE_UID).unwrap(),
            crate::middleware::DEV_ATHLETE_EMAIL,
            crate::middleware::DEV_ATHLETE_NAME.to_owned(),
            switchback_domain::AuthMode::DevBypass,
            now,
        );
        let app = test_app_with_users(now, vec![dev_user]);

        assert_eq!(
            authed_json_req(&app, "PATCH", "/api/v1/sync/backfill", "{}")
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            authed_json_req(
                &app,
                "PATCH",
                "/api/v1/sync/backfill",
                r#"{"action":"pause"}"#
            )
            .await
            .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            authed_json_req(
                &app,
                "POST",
                "/api/v1/sync/backfill",
                r#"{"horizon_days":120}"#
            )
            .await
            .status(),
            StatusCode::BAD_REQUEST
        );

        let cfg_resp = authed_json_req(
            &app,
            "POST",
            "/api/v1/sync/backfill",
            r#"{"horizon_days":365,"background_assist":true}"#,
        )
        .await;
        assert_eq!(cfg_resp.status(), StatusCode::OK);
        let cfg_bytes = axum::body::to_bytes(cfg_resp.into_body(), 1024 * 64)
            .await
            .unwrap();
        let cfg_dto: BackfillStateDto = serde_json::from_slice(&cfg_bytes).unwrap();
        assert_eq!(
            cfg_dto.status,
            switchback_domain::BackfillStatus::InProgress
        );
        assert_eq!(cfg_dto.chunks_total, 6);

        let pause_resp = authed_json_req(
            &app,
            "PATCH",
            "/api/v1/sync/backfill",
            r#"{"action":"pause","background_assist":false}"#,
        )
        .await;
        assert_eq!(pause_resp.status(), StatusCode::OK);

        let status_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/sync/status")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(status_resp.status(), StatusCode::OK);
        let status_bytes = axum::body::to_bytes(status_resp.into_body(), 1024 * 64)
            .await
            .unwrap();
        let status_dto: SyncStatusResponse = serde_json::from_slice(&status_bytes).unwrap();
        let bf = status_dto.backfill.unwrap();
        assert_eq!(bf.status, switchback_domain::BackfillStatus::Paused);
        assert!(!bf.background_assist);
    }

    #[tokio::test]
    async fn test_cron_sync_accepts_omitted_triggered_at_and_dispatches_auto_slot() {
        // 21:00 UTC == 04:00 Asia/Jakarta (due morning) and 14:00 America/Denver (not due).
        let now = Utc.with_ymd_and_hms(2027, 1, 1, 21, 0, 0).unwrap();
        let mut due_user = User::new_with_defaults(
            UserId::new("u-jakarta").unwrap(),
            "jkt@switchback.local",
            "Jkt".to_owned(),
            switchback_domain::AuthMode::Firebase,
            now,
        );
        due_user.profile.timezone = "Asia/Jakarta".to_owned();
        due_user.settings.morning_sync_time = "04:00".to_owned();
        due_user.settings.evening_sync_time = "20:00".to_owned();
        due_user.settings.auto_sync_enabled = true;

        let mut skipped_user = due_user.clone();
        skipped_user.uid = UserId::new("u-denver").unwrap();
        skipped_user.profile.timezone = "America/Denver".to_owned();

        let app = test_app_with_users(now, vec![due_user, skipped_user]);

        let morning_resp = post_cron_sync(
            &app,
            Some("Bearer valid-cron-oidc"),
            r#"{"slot":"morning"}"#,
        )
        .await;
        assert_eq!(morning_resp.status(), StatusCode::OK);
        let morning_bytes = axum::body::to_bytes(morning_resp.into_body(), 1024 * 64)
            .await
            .unwrap();
        let morning_json: CronSyncResponse = serde_json::from_slice(&morning_bytes).unwrap();
        assert_eq!(morning_json.processed_users, 2);
        assert_eq!(morning_json.succeeded + morning_json.partial, 1);
        assert_eq!(morning_json.skipped, 1);

        let auto_resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/internal/cron/sync")
                    .header("authorization", "Bearer valid-cron-oidc")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"slot":"auto"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(auto_resp.status(), StatusCode::OK);
        let auto_bytes = axum::body::to_bytes(auto_resp.into_body(), 1024 * 64)
            .await
            .unwrap();
        let auto_json: CronSyncResponse = serde_json::from_slice(&auto_bytes).unwrap();
        assert_eq!(auto_json.slot, "auto");
        assert_eq!(auto_json.processed_users, 2);
        assert_eq!(auto_json.succeeded + auto_json.partial, 1);
        assert_eq!(auto_json.skipped, 1);
        assert!(
            auto_json
                .results
                .iter()
                .any(|r| r.uid == "u-jakarta" && r.status != "skipped")
        );
        assert!(
            auto_json
                .results
                .iter()
                .any(|r| r.uid == "u-denver" && r.status == "skipped")
        );
    }

    #[tokio::test]
    async fn test_backfill_endpoints_consume_single_general_rate_limit_token() {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 12, 0, 0).unwrap();
        let dev_user = User::new_with_defaults(
            UserId::new(crate::middleware::DEV_ATHLETE_UID).unwrap(),
            crate::middleware::DEV_ATHLETE_EMAIL,
            crate::middleware::DEV_ATHLETE_NAME.to_owned(),
            switchback_domain::AuthMode::DevBypass,
            now,
        );
        let app = test_app_with_users(now, vec![dev_user]);

        let first = authed_json_req(
            &app,
            "POST",
            "/api/v1/sync/backfill",
            r#"{"horizon_days":90,"background_assist":true}"#,
        )
        .await;
        assert_eq!(first.status(), StatusCode::OK);
        let rem1: u64 = first
            .headers()
            .get("x-ratelimit-remaining")
            .unwrap()
            .to_str()
            .unwrap()
            .parse()
            .unwrap();

        let second = authed_json_req(
            &app,
            "PATCH",
            "/api/v1/sync/backfill",
            r#"{"action":"pause"}"#,
        )
        .await;
        assert_eq!(second.status(), StatusCode::OK);
        let rem2: u64 = second
            .headers()
            .get("x-ratelimit-remaining")
            .unwrap()
            .to_str()
            .unwrap()
            .parse()
            .unwrap();

        assert_eq!(rem1 - rem2, 1);
    }
}
