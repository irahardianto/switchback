//! Thin Axum HTTP handlers and `OpenAPI` documentation for `/api/v1/auth/**`.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use switchback_domain::UserId;
use utoipa::OpenApi;

use crate::AppState;
use crate::error::{AppError, FieldError, OptionalValidatedJson, ProblemDetails, ValidatedJson};
use crate::features::auth::models::{
    ApiKeyStatusResponse, ApiKeysListResponse, AuthConfigResponse, AuthMeResponse, DevLoginRequest,
    DevLoginResponse, UpdateProfileRequest, UpdateSettingsRequest, UpdateTogglesRequest,
    UpsertApiKeyRequest, UserSettingsResponse, UserTogglesResponse, VerifyApiKeyResponse,
};
use crate::middleware::{AuthUser, DEV_ATHLETE_EMAIL, DEV_ATHLETE_NAME, DEV_ATHLETE_UID};

/// `OpenAPI` 3.1 schema fragment for the `auth` feature slice.
#[derive(OpenApi)]
#[openapi(
    paths(
        get_auth_config,
        dev_login,
        get_me,
        update_profile,
        get_settings,
        update_settings,
        get_toggles,
        put_toggles,
        list_api_keys,
        upsert_api_key,
        delete_api_key,
        verify_api_key,
    ),
    components(schemas(
        AuthConfigResponse,
        DevLoginRequest,
        DevLoginResponse,
        AuthMeResponse,
        UpdateProfileRequest,
        UserSettingsResponse,
        UpdateSettingsRequest,
        UserTogglesResponse,
        UpdateTogglesRequest,
        ApiKeyStatusResponse,
        ApiKeysListResponse,
        UpsertApiKeyRequest,
        VerifyApiKeyResponse,
        ProblemDetails,
        FieldError,
    )),
    tags((name = "auth", description = "Authentication, profile, settings, toggles, and BYOK keys"))
)]
pub struct AuthApiDoc;

/// Returns public authentication mode configuration.
#[utoipa::path(
    get,
    path = "/api/v1/auth/config",
    tag = "auth",
    responses((status = 200, description = "Active auth configuration", body = AuthConfigResponse))
)]
pub async fn get_auth_config(State(state): State<Arc<AppState>>) -> Json<AuthConfigResponse> {
    Json(state.auth_service.auth_config())
}

/// Issues a local development bypass token (mounted ONLY when `APP_ENV=local && DEV_AUTH_BYPASS=true`).
///
/// # Errors
/// Returns [`AppError`] if local dev bypass is disabled or storage fails.
#[utoipa::path(
    post,
    path = "/api/v1/auth/dev-login",
    tag = "auth",
    request_body = Option<DevLoginRequest>,
    responses(
        (status = 200, description = "Local dev token issued", body = DevLoginResponse),
        (status = 404, description = "Disabled outside local dev bypass", body = ProblemDetails),
    )
)]
pub async fn dev_login(
    State(state): State<Arc<AppState>>,
    OptionalValidatedJson(_body): OptionalValidatedJson<DevLoginRequest>,
) -> Result<Json<DevLoginResponse>, AppError> {
    let uid = UserId::new(DEV_ATHLETE_UID)
        .map_err(|err| AppError::Internal(anyhow::anyhow!("invalid dev uid: {err}")))?;
    let resp = state
        .auth_service
        .dev_login(&uid, DEV_ATHLETE_EMAIL, DEV_ATHLETE_NAME)
        .await?;
    Ok(Json(resp))
}

/// Returns the authenticated user's profile.
///
/// # Errors
/// Returns [`AppError`] on auth failure or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/auth/me",
    tag = "auth",
    responses(
        (status = 200, description = "Current athlete profile", body = AuthMeResponse),
        (status = 401, description = "Unauthorized", body = ProblemDetails),
        (status = 403, description = "Forbidden", body = ProblemDetails),
    )
)]
pub async fn get_me(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
) -> Result<Json<AuthMeResponse>, AppError> {
    let me = state.auth_service.get_me(&user.claims).await?;
    Ok(Json(me))
}

/// Updates editable fields on the authenticated user's profile.
///
/// # Errors
/// Returns [`AppError`] on validation failure, auth failure, or storage error.
#[utoipa::path(
    patch,
    path = "/api/v1/auth/profile",
    tag = "auth",
    request_body = UpdateProfileRequest,
    responses(
        (status = 200, description = "Updated athlete profile", body = AuthMeResponse),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn update_profile(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    ValidatedJson(body): ValidatedJson<UpdateProfileRequest>,
) -> Result<Json<AuthMeResponse>, AppError> {
    let updated = state
        .auth_service
        .update_profile(&user.claims, body)
        .await?;
    Ok(Json(updated))
}

/// Returns the authenticated user's settings.
///
/// # Errors
/// Returns [`AppError`] on auth failure or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/auth/settings",
    tag = "auth",
    responses((status = 200, description = "User settings", body = UserSettingsResponse))
)]
pub async fn get_settings(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
) -> Result<Json<UserSettingsResponse>, AppError> {
    let settings = state.auth_service.get_settings(&user.claims).await?;
    Ok(Json(settings))
}

/// Updates partial fields of the authenticated user's settings.
///
/// # Errors
/// Returns [`AppError`] on validation failure, auth failure, or storage error.
#[utoipa::path(
    patch,
    path = "/api/v1/auth/settings",
    tag = "auth",
    request_body = UpdateSettingsRequest,
    responses(
        (status = 200, description = "Updated user settings", body = UserSettingsResponse),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn update_settings(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    ValidatedJson(body): ValidatedJson<UpdateSettingsRequest>,
) -> Result<Json<UserSettingsResponse>, AppError> {
    let updated = state
        .auth_service
        .update_settings(&user.claims, body)
        .await?;
    Ok(Json(updated))
}

/// Returns sport and metric visibility toggles.
///
/// # Errors
/// Returns [`AppError`] on auth failure or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/auth/toggles",
    tag = "auth",
    responses((status = 200, description = "User toggles", body = UserTogglesResponse))
)]
pub async fn get_toggles(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
) -> Result<Json<UserTogglesResponse>, AppError> {
    let toggles = state.auth_service.get_toggles(&user.claims).await?;
    Ok(Json(toggles))
}

/// Replaces sport and metric visibility toggles in full.
///
/// # Errors
/// Returns [`AppError`] on auth failure, validation error, or storage error.
#[utoipa::path(
    put,
    path = "/api/v1/auth/toggles",
    tag = "auth",
    request_body = UpdateTogglesRequest,
    responses((status = 200, description = "Updated user toggles", body = UserTogglesResponse))
)]
pub async fn put_toggles(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    ValidatedJson(body): ValidatedJson<UpdateTogglesRequest>,
) -> Result<Json<UserTogglesResponse>, AppError> {
    let updated = state
        .auth_service
        .replace_toggles(&user.claims, body)
        .await?;
    Ok(Json(updated))
}

/// Lists all 4 BYOK provider slots with masked metadata only.
///
/// # Errors
/// Returns [`AppError`] on auth failure or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/auth/api-keys",
    tag = "auth",
    responses((status = 200, description = "Masked BYOK metadata slots", body = ApiKeysListResponse))
)]
pub async fn list_api_keys(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
) -> Result<Json<ApiKeysListResponse>, AppError> {
    let keys = state.auth_service.list_api_keys(&user.claims).await?;
    Ok(Json(keys))
}

/// Envelope-encrypts and stores a write-only BYOK API key for `{provider}`.
///
/// # Errors
/// Returns [`AppError`] on invalid provider, validation error, crypto error, or storage error.
#[utoipa::path(
    put,
    path = "/api/v1/auth/api-keys/{provider}",
    tag = "auth",
    params(("provider" = String, Path, description = "garmin_personal_api | typesafe_jev | gemini | openrouter")),
    request_body = UpsertApiKeyRequest,
    responses(
        (status = 200, description = "Masked BYOK metadata", body = ApiKeyStatusResponse),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn upsert_api_key(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(provider): Path<String>,
    ValidatedJson(body): ValidatedJson<UpsertApiKeyRequest>,
) -> Result<Json<ApiKeyStatusResponse>, AppError> {
    let status = state
        .auth_service
        .upsert_api_key(&user.claims, &provider, body)
        .await?;
    Ok(Json(status))
}

/// Deletes the BYOK secret stored under `{provider}` idempotently.
///
/// # Errors
/// Returns [`AppError`] on invalid provider or storage failure.
#[utoipa::path(
    delete,
    path = "/api/v1/auth/api-keys/{provider}",
    tag = "auth",
    params(("provider" = String, Path, description = "BYOK provider slot")),
    responses((status = 204, description = "Secret removed (idempotent)"))
)]
pub async fn delete_api_key(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(provider): Path<String>,
) -> Result<StatusCode, AppError> {
    state
        .auth_service
        .delete_api_key(&user.uid, &provider)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Verifies connectivity for a configured BYOK provider slot.
///
/// # Errors
/// Returns [`AppError`] on invalid provider, missing key (`404`), or upstream failure.
#[utoipa::path(
    post,
    path = "/api/v1/auth/api-keys/{provider}/verify",
    tag = "auth",
    params(("provider" = String, Path, description = "BYOK provider slot")),
    responses(
        (status = 200, description = "Verification result", body = VerifyApiKeyResponse),
        (status = 404, description = "Key not configured", body = ProblemDetails),
        (status = 422, description = "Invalid provider", body = ProblemDetails),
        (status = 502, description = "Upstream provider failure", body = ProblemDetails),
    )
)]
pub async fn verify_api_key(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(provider): Path<String>,
) -> Result<Json<VerifyApiKeyResponse>, AppError> {
    let result = state
        .auth_service
        .verify_api_key(&user.uid, &provider)
        .await?;
    Ok(Json(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AiMode, AppConfig, AppEnv, ProviderMode, env_keys};
    use crate::crypto::{AesGcmEnvelopeCrypto, InMemoryKeySource, KEY_LEN};
    use crate::features::auth::mock_repo::MockAuthRepo;
    use crate::features::auth::service::AuthService;
    use crate::middleware::{
        DEV_LOCAL_TOKEN, DevBypassVerifier, RateLimitConfig, RateLimiter, X_CORRELATION_ID,
    };
    use crate::seed::seed_dev_athlete;
    use crate::{DefaultReadinessCheck, build_router};
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, header};
    use chrono::{TimeZone, Utc};
    use std::collections::BTreeMap;
    use std::time::Instant;
    use switchback_domain::FixedClock;
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt as _;
    use zeroize::Zeroizing;

    fn build_verifier(dev_bypass: bool) -> Arc<dyn crate::middleware::TokenVerifier> {
        if dev_bypass {
            Arc::new(DevBypassVerifier::new(AppEnv::Local, true).unwrap())
        } else {
            Arc::new(
                crate::middleware::FirebaseJwksVerifier::new(
                    AppEnv::Local,
                    "test-proj".to_owned(),
                    std::collections::BTreeSet::new(),
                    None,
                )
                .unwrap(),
            )
        }
    }

    fn build_sync_and_telemetry(
        clock: &Arc<FixedClock>,
    ) -> (
        Arc<crate::features::sync::SyncService>,
        Arc<crate::features::telemetry::TelemetryService>,
    ) {
        let tel_repo = Arc::new(crate::features::telemetry::mock_repo::MockTelemetryRepo::new());
        let telemetry_service = Arc::new(crate::features::telemetry::TelemetryService::new(
            tel_repo.clone(),
            clock.clone(),
        ));
        let sync_service = Arc::new(crate::features::sync::SyncService::new(
            crate::features::sync::SyncServiceDeps {
                repo: Arc::new(crate::features::sync::mock_repo::MockSyncRepo::new()),
                telemetry_repo: tel_repo,
                user_dir: Arc::new(DummyAuthSyncDir),
                provider_factory: Arc::new(switchback_providers::MockProviderFactory::new(
                    Arc::new(switchback_providers::MockHealthDataProvider::new(
                        clock.clone(),
                    )),
                )),
                provider_mode: ProviderMode::Mock,
                ai_mode: AiMode::Mock,
                system_one: Some(Arc::new(switchback_ai::MockSystemOneClient::new())),
                clock: clock.clone(),
            },
        ));
        (sync_service, telemetry_service)
    }

    async fn test_state(dev_bypass: bool) -> Arc<AppState> {
        let mut vars = BTreeMap::new();
        vars.insert(env_keys::APP_ENV.to_owned(), "local".to_owned());
        vars.insert(
            env_keys::DEV_AUTH_BYPASS.to_owned(),
            if dev_bypass { "true" } else { "false" }.to_owned(),
        );
        if !dev_bypass {
            vars.insert(
                env_keys::FIREBASE_PROJECT_ID.to_owned(),
                "test-proj".to_owned(),
            );
        }
        let config = Arc::new(AppConfig::from_map(&vars).unwrap());
        let clock = Arc::new(FixedClock::new(
            Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap(),
        ));
        let repo = Arc::new(MockAuthRepo::new());
        if dev_bypass {
            seed_dev_athlete(repo.as_ref(), clock.as_ref())
                .await
                .unwrap();
        }
        let ks = InMemoryKeySource::single("kek-v1", Zeroizing::new([3u8; KEY_LEN]));
        let crypto: Arc<dyn crate::crypto::EnvelopeCrypto> =
            Arc::new(AesGcmEnvelopeCrypto::new(Arc::new(ks)));
        let auth_service = Arc::new(AuthService::new(crate::features::auth::AuthServiceDeps {
            repo,
            crypto: crypto.clone(),
            clock: clock.clone(),
            dev_bypass_enabled: dev_bypass,
            firebase_project_id: config.firebase_project_id.clone(),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
        }));
        let (sync_service, telemetry_service) = build_sync_and_telemetry(&clock);
        let plans_repo = Arc::new(crate::features::plans::MockPlansRepo::new());
        Arc::new(AppState {
            rate_limiter: Arc::new(RateLimiter::new(
                RateLimitConfig::from(config.as_ref()),
                clock.clone(),
            )),
            config,
            clock: clock.clone(),
            started_at: Instant::now(),
            shutdown: CancellationToken::new(),
            token_verifier: build_verifier(dev_bypass),
            cron_oidc_verifier: Arc::new(DummyCronVerifier),
            crypto,
            auth_service,
            sync_service,
            telemetry_service,
            readiness_service: Arc::new(crate::features::readiness::ReadinessService::new(
                Arc::new(crate::features::readiness::MockReadinessRepo::new()),
                Arc::new(crate::features::readiness::EmptyReadinessTelemetryPort),
                Arc::new(crate::features::readiness::NoopTriagePort),
                clock.clone(),
            )),
            plans_service: Arc::new(crate::features::plans::PlansService::new(
                plans_repo.clone(),
                Arc::new(crate::features::plans::EmptyPlansTelemetryPort),
                Arc::new(crate::features::plans::DeterministicPlanGeneratorPort),
                clock.clone(),
            )),
            proposals_service: Arc::new(crate::features::proposals::ProposalsService::new(
                Arc::new(crate::features::proposals::MockProposalsRepo::new(
                    plans_repo,
                )),
                Arc::new(crate::features::proposals::UuidEscalationPort),
                clock.clone(),
            )),
            coach_service: Arc::new(crate::features::coach::CoachService::new(
                Arc::new(crate::features::coach::MockCoachRepo::new()),
                Arc::new(crate::features::coach::MockCoachToolsPort::new(
                    clock.clone(),
                )),
                Arc::new(crate::features::coach::MockCoachAiResolver::new()),
                clock,
            )),
            readiness_probe: Arc::new(DefaultReadinessCheck::new()),
        })
    }

    struct DummyCronVerifier;

    #[async_trait::async_trait]
    impl crate::middleware::CronOidcVerifier for DummyCronVerifier {
        async fn verify_cron_token(&self, _auth_header: Option<&str>) -> Result<String, AppError> {
            Err(AppError::Unauthorized("not configured".to_owned()))
        }
    }

    struct DummyAuthSyncDir;

    #[async_trait::async_trait]
    impl crate::features::sync::SyncUserDirectory for DummyAuthSyncDir {
        async fn get_user(
            &self,
            _uid: &switchback_domain::UserId,
        ) -> Result<Option<switchback_domain::User>, crate::features::sync::SyncError> {
            Ok(None)
        }
        async fn update_cron_watermark(
            &self,
            _uid: &switchback_domain::UserId,
            _slot: &str,
            _synced_at: chrono::DateTime<chrono::Utc>,
        ) -> Result<(), crate::features::sync::SyncError> {
            Ok(())
        }
        async fn update_backfill_state(
            &self,
            _uid: &switchback_domain::UserId,
            _backfill: Option<&switchback_domain::BackfillState>,
            _updated_at: chrono::DateTime<chrono::Utc>,
        ) -> Result<(), crate::features::sync::SyncError> {
            Ok(())
        }
        async fn list_cron_enabled_users(
            &self,
        ) -> Result<Vec<switchback_domain::User>, crate::features::sync::SyncError> {
            Ok(Vec::new())
        }
        async fn decrypt_key(
            &self,
            _uid: &switchback_domain::UserId,
            _provider: switchback_domain::ProviderId,
        ) -> Result<
            Option<(Zeroizing<String>, Option<switchback_domain::GarminRegion>)>,
            crate::features::sync::SyncError,
        > {
            Ok(None)
        }
    }

    #[tokio::test]
    async fn test_auth_handlers_put_get_never_echoes_secret_and_rejects_invalid_provider() {
        let app = build_router(test_state(true).await);
        let secret_val = "fake-0000-0000-9f2A";

        let put_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/auth/api-keys/gemini")
                    .header(header::AUTHORIZATION, format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(format!(
                        r#"{{"api_key":"{secret_val}","label":"Main"}}"#
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(put_resp.status(), StatusCode::OK);
        assert!(put_resp.headers().contains_key(&X_CORRELATION_ID));
        let put_body =
            String::from_utf8(to_bytes(put_resp.into_body(), 8192).await.unwrap().to_vec())
                .unwrap();
        assert!(!put_body.contains(secret_val));
        assert!(put_body.contains("\"masked_suffix\":\"9f2A\""));

        let get_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v1/auth/api-keys")
                    .header(header::AUTHORIZATION, format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_resp.status(), StatusCode::OK);
        let get_body =
            String::from_utf8(to_bytes(get_resp.into_body(), 8192).await.unwrap().to_vec())
                .unwrap();
        assert!(!get_body.contains(secret_val));

        let bad_provider = app
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/auth/api-keys/unknown_vendor")
                    .header(header::AUTHORIZATION, format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"api_key":"fake-0000-0000-1234"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_provider.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_dev_login_absent_when_disabled_and_bad_token_returns_401() {
        let app_bypass_off = build_router(test_state(false).await);
        let dev_login = app_bypass_off
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/dev-login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dev_login.status(), StatusCode::NOT_FOUND);

        let no_auth = app_bypass_off
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v1/auth/me")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(no_auth.status(), StatusCode::UNAUTHORIZED);

        let app_bypass_on = build_router(test_state(true).await);
        let bad_token = app_bypass_on
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v1/auth/me")
                    .header(header::AUTHORIZATION, "Bearer wrong-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_token.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_probes_openapi_dev_login_delete_and_forbidden_403() {
        let app = build_router(test_state(true).await);

        let health = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health.status(), StatusCode::OK);

        let ready = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/ready")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let spec = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/openapi.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(spec.status(), StatusCode::OK);
        let spec_body = String::from_utf8(
            to_bytes(spec.into_body(), 1_048_576)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(spec_body.contains("/api/v1/auth/api-keys/{provider}"));

        let login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/dev-login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login.status(), StatusCode::OK);

        let deleted = app
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/api/v1/auth/api-keys/gemini")
                    .header(header::AUTHORIZATION, format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    }

    struct DenyAllowlistVerifier;

    #[async_trait::async_trait]
    impl crate::middleware::TokenVerifier for DenyAllowlistVerifier {
        async fn verify_user_token(
            &self,
            _auth_header: Option<&str>,
        ) -> Result<crate::middleware::VerifiedClaims, AppError> {
            Err(AppError::Forbidden(
                "Authenticated account is not in the allowlist.".to_owned(),
            ))
        }
    }

    #[tokio::test]
    async fn test_non_allowlisted_user_returns_403_problem_json() {
        let mut state = Arc::try_unwrap(test_state(false).await).ok().unwrap();
        state.token_verifier = Arc::new(DenyAllowlistVerifier);
        let forbidden = build_router(Arc::new(state))
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/me")
                    .header(header::AUTHORIZATION, "Bearer valid-non-allowlisted")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            forbidden.headers().get(header::CONTENT_TYPE).unwrap(),
            crate::error::PROBLEM_JSON_CONTENT_TYPE
        );
    }
}
