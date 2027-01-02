//! Thin Axum HTTP handlers and `OpenAPI` documentation for `/api/v1/telemetry/**`.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, Multipart, Path, Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode};
use switchback_engine::MAX_COMPRESSED_BYTES;
use utoipa::OpenApi;

use crate::AppState;
use crate::error::{AppError, FieldError, ProblemDetails};
use crate::features::telemetry::models::{
    ActivitiesPageResponse, ActivitiesQuery, ActivityDetailResponse, ActivityStreamsResponse,
    ActivitySummaryDto, BenchmarksResponse, BiometricsResponse, ComparisonsQuery,
    CyclingBenchmarksDto, DailyWellnessItem, FitUploadFormSchema, GeneralHealthBenchmarksDto,
    HistoryCoverageDto, HrZoneDto, LapDto, MetricDeltaDto, MomComparisonDto, PeriodBenchmarksDto,
    PeriodDeltasDto, PeriodLoadMetricsDto, PeriodSnapshotDto, PeriodWellnessAveragesDto,
    PowerCurvePointDto, RacePredictionDto, RunningBenchmarksDto, SportVolumeSummaryDto,
    StreamsQuery, SwimmingBenchmarksDto, TrainingComparisonsResponse, WellnessAverages,
    WellnessListResponse, WellnessQuery, YtdComparisonDto,
};
use crate::middleware::{AuthUser, RateLimitTier, RequestMeta};

const MAX_NAME_FIELD_BYTES: usize = 512;

/// `OpenAPI` 3.1 schema fragment for the `telemetry` feature slice.
#[derive(OpenApi)]
#[openapi(
    paths(
        get_wellness,
        get_wellness_day,
        get_biometrics,
        get_comparisons,
        list_activities,
        get_activity_detail,
        parse_activity_fit,
        get_activity_streams,
        get_benchmarks,
        upload_fit,
    ),
    components(schemas(
        WellnessQuery,
        DailyWellnessItem,
        WellnessAverages,
        WellnessListResponse,
        HrZoneDto,
        BiometricsResponse,
        ComparisonsQuery,
        HistoryCoverageDto,
        SportVolumeSummaryDto,
        PeriodLoadMetricsDto,
        PeriodWellnessAveragesDto,
        PeriodBenchmarksDto,
        PeriodSnapshotDto,
        MetricDeltaDto,
        PeriodDeltasDto,
        MomComparisonDto,
        YtdComparisonDto,
        TrainingComparisonsResponse,
        ActivitiesQuery,
        ActivitySummaryDto,
        ActivitiesPageResponse,
        LapDto,
        ActivityDetailResponse,
        StreamsQuery,
        ActivityStreamsResponse,
        RacePredictionDto,
        RunningBenchmarksDto,
        PowerCurvePointDto,
        CyclingBenchmarksDto,
        SwimmingBenchmarksDto,
        GeneralHealthBenchmarksDto,
        BenchmarksResponse,
        FitUploadFormSchema,
        ProblemDetails,
        FieldError,
    )),
    tags((name = "telemetry", description = "Wellness, biometrics, comparisons, activities, streams, benchmarks, and FIT uploads"))
)]
pub struct TelemetryApiDoc;

/// Returns daily wellness records and range averages.
///
/// # Errors
/// Returns [`AppError`] on auth failure, bad date range (`400`), or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/telemetry/wellness",
    tag = "telemetry",
    params(WellnessQuery),
    responses(
        (status = 200, description = "Wellness range and averages", body = WellnessListResponse),
        (status = 400, description = "Invalid date range", body = ProblemDetails),
    )
)]
pub async fn get_wellness(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<WellnessQuery>,
) -> Result<Json<WellnessListResponse>, AppError> {
    let res = state
        .telemetry_service
        .get_wellness_range(&user.uid, &query)
        .await?;
    Ok(Json(res))
}

/// Returns a single day's wellness record.
///
/// # Errors
/// Returns [`AppError`] on bad date (`400`), missing record (`404`), or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/telemetry/wellness/{date}",
    tag = "telemetry",
    params(("date" = String, Path, description = "Calendar date YYYY-MM-DD")),
    responses(
        (status = 200, description = "Single-day wellness record", body = DailyWellnessItem),
        (status = 400, description = "Invalid date format", body = ProblemDetails),
        (status = 404, description = "Wellness record not found", body = ProblemDetails),
    )
)]
pub async fn get_wellness_day(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(date): Path<String>,
) -> Result<Json<DailyWellnessItem>, AppError> {
    let res = state
        .telemetry_service
        .get_wellness_day(&user.uid, &date)
        .await?;
    Ok(Json(res))
}

/// Returns current biometrics, physiological zones, and rolling baselines.
///
/// # Errors
/// Returns [`AppError`] on auth failure or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/telemetry/biometrics",
    tag = "telemetry",
    responses((status = 200, description = "Biometrics and zones snapshot", body = BiometricsResponse))
)]
pub async fn get_biometrics(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
) -> Result<Json<BiometricsResponse>, AppError> {
    let res = state.telemetry_service.get_biometrics(&user.uid).await?;
    Ok(Json(res))
}

/// Returns paginated activity summaries matching optional date, sport, and search filters.
///
/// # Errors
/// Returns [`AppError`] on bad query parameters (`400`) or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/telemetry/activities",
    tag = "telemetry",
    params(ActivitiesQuery),
    responses(
        (status = 200, description = "Paginated activity summaries", body = ActivitiesPageResponse),
        (status = 400, description = "Invalid filter or cursor", body = ProblemDetails),
    )
)]
pub async fn list_activities(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<ActivitiesQuery>,
) -> Result<Json<ActivitiesPageResponse>, AppError> {
    let res = state
        .telemetry_service
        .list_activities(&user.uid, &query)
        .await?;
    Ok(Json(res))
}

/// Returns full details for a single activity owned by the authenticated user.
///
/// # Errors
/// Returns [`AppError::NotFound`] if missing or owned by another user.
#[utoipa::path(
    get,
    path = "/api/v1/telemetry/activities/{activity_id}",
    tag = "telemetry",
    params(("activity_id" = String, Path, description = "Canonical activity ID")),
    responses(
        (status = 200, description = "Activity detail", body = ActivityDetailResponse),
        (status = 404, description = "Activity not found", body = ProblemDetails),
    )
)]
pub async fn get_activity_detail(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(activity_id): Path<String>,
) -> Result<Json<ActivityDetailResponse>, AppError> {
    let res = state
        .telemetry_service
        .get_activity_detail(&user.uid, &activity_id)
        .await?;
    Ok(Json(res))
}

/// Returns downsampled equal-length columnar time-series streams for an activity.
///
/// # Errors
/// Returns [`AppError::NotFound`] if missing or owned by another user.
#[utoipa::path(
    get,
    path = "/api/v1/telemetry/activities/{activity_id}/streams",
    tag = "telemetry",
    params(
        ("activity_id" = String, Path, description = "Canonical activity ID"),
        StreamsQuery
    ),
    responses(
        (status = 200, description = "Columnar telemetry streams", body = ActivityStreamsResponse),
        (status = 404, description = "Activity not found", body = ProblemDetails),
    )
)]
pub async fn get_activity_streams(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(activity_id): Path<String>,
    Query(query): Query<StreamsQuery>,
) -> Result<Json<ActivityStreamsResponse>, AppError> {
    let res = state
        .telemetry_service
        .get_activity_streams(&user.uid, &activity_id, &query)
        .await?;
    Ok(Json(res))
}

/// Returns deterministic multi-sport performance benchmarks.
///
/// # Errors
/// Returns [`AppError`] on auth failure or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/telemetry/benchmarks",
    tag = "telemetry",
    responses((status = 200, description = "Deterministic performance benchmarks", body = BenchmarksResponse))
)]
pub async fn get_benchmarks(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
) -> Result<Json<BenchmarksResponse>, AppError> {
    let res = state.telemetry_service.get_benchmarks(&user.uid).await?;
    Ok(Json(res))
}

/// Returns deterministic `YoY`, `MoM`, `YTD`, and calendar-year training comparisons.
///
/// # Errors
/// Returns [`AppError`] on auth failure, invalid query params (`400`), or storage error.
#[utoipa::path(
    get,
    path = "/api/v1/telemetry/comparisons",
    tag = "telemetry",
    params(ComparisonsQuery),
    responses(
        (status = 200, description = "Deterministic multi-year comparisons", body = TrainingComparisonsResponse),
        (status = 400, description = "Invalid date, years, or sport filter", body = ProblemDetails),
    )
)]
pub async fn get_comparisons(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<ComparisonsQuery>,
) -> Result<Json<TrainingComparisonsResponse>, AppError> {
    let res = state
        .telemetry_service
        .get_comparisons(&user.uid, &query)
        .await?;
    Ok(Json(res))
}

/// Lazily downloads and parses raw FIT/ZIP telemetry for an existing provider-backed activity.
///
/// # Errors
/// Returns `400` on invalid ID, manual activity, or corrupt archive; `404` if missing;
/// `413`/`415` on archive violations; `429` when `fit_upload` rate limit is exceeded;
/// `502`/`503` on upstream or parser concurrency failures.
#[utoipa::path(
    post,
    path = "/api/v1/telemetry/activities/{activity_id}/parse-fit",
    tag = "telemetry",
    params(("activity_id" = String, Path, description = "Canonical activity ID")),
    responses(
        (status = 200, description = "Activity detail with parsed FIT streams", body = ActivityDetailResponse),
        (status = 400, description = "Invalid activity ID, manual activity, or corrupt FIT/ZIP", body = ProblemDetails),
        (status = 404, description = "Activity or provider archive not found", body = ProblemDetails),
        (status = 413, description = "Archive too large", body = ProblemDetails),
        (status = 415, description = "Unsupported archive format", body = ProblemDetails),
        (status = 429, description = "Rate limit exceeded", body = ProblemDetails),
        (status = 502, description = "Upstream provider failure", body = ProblemDetails),
        (status = 503, description = "FIT parser busy or provider unconfigured", body = ProblemDetails),
    )
)]
pub async fn parse_activity_fit(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    req_meta: Option<Extension<RequestMeta>>,
    Path(activity_id): Path<String>,
) -> Result<Json<ActivityDetailResponse>, AppError> {
    check_fit_rate_limit(&state, user.uid.as_str(), req_meta.as_ref())?;
    let detail = state
        .telemetry_service
        .parse_activity_fit(&user.uid, &activity_id)
        .await?;
    Ok(Json(detail))
}

/// Parses and imports a binary `.fit` file or deflate `.zip` archive containing one `.fit` entry.
///
/// # Errors
/// Returns `400` on corrupt/bomb/traversal archives, `413` on oversize payload, `415` on wrong
/// content type or magic bytes, or `429` when the `fit_upload` rate limit is exceeded.
#[utoipa::path(
    post,
    path = "/api/v1/telemetry/activities/upload-fit",
    tag = "telemetry",
    request_body(content = FitUploadFormSchema, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "FIT activity imported", body = ActivityDetailResponse),
        (status = 400, description = "Corrupt FIT/ZIP or rejected archive", body = ProblemDetails),
        (status = 413, description = "Upload too large", body = ProblemDetails),
        (status = 415, description = "Unsupported media type", body = ProblemDetails),
        (status = 429, description = "Rate limit exceeded", body = ProblemDetails),
    )
)]
pub async fn upload_fit(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    headers: HeaderMap,
    req_meta: Option<Extension<RequestMeta>>,
    multipart: Result<Multipart, axum::extract::multipart::MultipartRejection>,
) -> Result<(StatusCode, Json<ActivityDetailResponse>), AppError> {
    check_fit_rate_limit(&state, user.uid.as_str(), req_meta.as_ref())?;

    let is_multipart = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("multipart/form-data"));
    if !is_multipart {
        return Err(AppError::UnsupportedMediaType(
            "Expected Content-Type: multipart/form-data.".to_owned(),
        ));
    }

    let mut mp = multipart.map_err(|err| {
        if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
            AppError::PayloadTooLarge("Upload exceeds maximum allowed size.".to_owned())
        } else if err.status() == StatusCode::UNSUPPORTED_MEDIA_TYPE {
            AppError::UnsupportedMediaType("Expected multipart/form-data upload.".to_owned())
        } else {
            AppError::BadRequest(format!("Invalid multipart payload: {}", err.body_text()))
        }
    })?;

    let max_bytes = state
        .telemetry_service
        .max_fit_upload_bytes()
        .min(MAX_COMPRESSED_BYTES);
    let (file_bytes, name_override) = read_fit_multipart(&mut mp, max_bytes).await?;
    let detail = state
        .telemetry_service
        .upload_fit(&user.uid, file_bytes, name_override)
        .await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

async fn read_fit_multipart(
    mp: &mut Multipart,
    max_bytes: usize,
) -> Result<(Vec<u8>, Option<String>), AppError> {
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut name_override: Option<String> = None;

    while let Some(mut field) = mp
        .next_field()
        .await
        .map_err(|err| map_multipart_err(&err))?
    {
        let field_name = field.name().unwrap_or_default().to_owned();
        if field_name == "file" {
            let mut buf = Vec::new();
            while let Some(chunk) = field.chunk().await.map_err(|err| map_multipart_err(&err))? {
                if buf.len().saturating_add(chunk.len()) > max_bytes {
                    return Err(AppError::PayloadTooLarge(format!(
                        "Uploaded file exceeds maximum allowed size of {max_bytes} bytes."
                    )));
                }
                buf.extend_from_slice(&chunk);
            }
            file_bytes = Some(buf);
        } else if field_name == "name" {
            let text_bytes = field.bytes().await.map_err(|err| map_multipart_err(&err))?;
            if text_bytes.len() <= MAX_NAME_FIELD_BYTES {
                name_override = String::from_utf8(text_bytes.to_vec()).ok();
            }
        }
    }

    let bytes = file_bytes.ok_or_else(|| {
        AppError::BadRequest("Missing required multipart field 'file'.".to_owned())
    })?;
    Ok((bytes, name_override))
}

fn check_fit_rate_limit(
    state: &AppState,
    uid: &str,
    req_meta: Option<&Extension<RequestMeta>>,
) -> Result<(), AppError> {
    let decision = state.rate_limiter.check(RateLimitTier::FitUpload, uid);
    if let Some(Extension(meta)) = req_meta {
        meta.record_rate_limit(decision);
    }
    if !decision.allowed {
        return Err(AppError::RateLimited {
            retry_after_secs: decision.retry_after_secs,
        });
    }
    Ok(())
}

fn map_multipart_err(err: &axum::extract::multipart::MultipartError) -> AppError {
    if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::PayloadTooLarge("Upload exceeds maximum allowed size.".to_owned())
    } else {
        AppError::BadRequest(format!("Malformed multipart upload: {}", err.body_text()))
    }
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
    use crate::features::sync::SyncService;
    use crate::features::sync::mock_repo::MockSyncRepo;
    use crate::features::telemetry::mock_repo::MockTelemetryRepo;
    use crate::features::telemetry::routes;
    use crate::features::telemetry::service::TelemetryService;
    use crate::middleware::{
        CronOidcVerifier, DEV_LOCAL_TOKEN, DevBypassVerifier, RateLimitConfig, RateLimiter,
        trace_and_log_middleware,
    };
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use axum::middleware;
    use chrono::{TimeZone, Utc};
    use std::collections::BTreeMap;
    use std::time::Instant;
    use switchback_ai::MockSystemOneClient;
    use switchback_domain::FixedClock;
    use switchback_providers::{MockHealthDataProvider, MockProviderFactory};
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt as _;
    use zeroize::Zeroizing;

    struct DummyCronVerifier;

    #[async_trait::async_trait]
    impl CronOidcVerifier for DummyCronVerifier {
        async fn verify_cron_token(&self, _auth_header: Option<&str>) -> Result<String, AppError> {
            Err(AppError::Unauthorized("not configured".to_owned()))
        }
    }

    struct DummyUserDir;

    #[async_trait::async_trait]
    impl crate::features::sync::repo::SyncUserDirectory for DummyUserDir {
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
            _synced_at: chrono::DateTime<Utc>,
        ) -> Result<(), crate::features::sync::SyncError> {
            Ok(())
        }
        async fn list_cron_enabled_users(
            &self,
        ) -> Result<Vec<switchback_domain::User>, crate::features::sync::SyncError> {
            Ok(Vec::new())
        }
        async fn update_backfill_state(
            &self,
            _uid: &switchback_domain::UserId,
            _backfill: Option<&switchback_domain::BackfillState>,
            _updated_at: chrono::DateTime<Utc>,
        ) -> Result<(), crate::features::sync::SyncError> {
            Ok(())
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

    fn test_app(fit_limit_per_min: u32, max_fit_bytes: usize) -> Router {
        let mut vars = BTreeMap::new();
        vars.insert(env_keys::APP_ENV.to_owned(), "local".to_owned());
        vars.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
        let config = Arc::new(AppConfig::from_map(&vars).unwrap());
        let clock = Arc::new(FixedClock::new(
            Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap(),
        ));
        let ks = InMemoryKeySource::single("kek-v1", Zeroizing::new([7u8; KEY_LEN]));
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
        let tel_repo = Arc::new(MockTelemetryRepo::new());
        let telemetry_service = Arc::new(
            TelemetryService::new(tel_repo.clone(), clock.clone())
                .with_max_fit_upload_bytes(max_fit_bytes),
        );
        let sync_service = Arc::new(SyncService::new(crate::features::sync::SyncServiceDeps {
            repo: Arc::new(MockSyncRepo::new()),
            telemetry_repo: tel_repo,
            user_dir: Arc::new(DummyUserDir),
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
            config,
            clock: clock.clone(),
            started_at: Instant::now(),
            shutdown: CancellationToken::new(),
            rate_limiter: Arc::new(RateLimiter::new(
                RateLimitConfig {
                    general_per_min: 120,
                    sync_per_hour: 12,
                    coach_per_min: 20,
                    fit_upload_per_min: fit_limit_per_min,
                    public_per_min: 60,
                },
                clock.clone(),
            )),
            token_verifier: Arc::new(DevBypassVerifier::new(AppEnv::Local, true).unwrap()),
            cron_oidc_verifier: Arc::new(DummyCronVerifier),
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
            .nest("/api/v1", routes(max_fit_bytes))
            .layer(middleware::from_fn(trace_and_log_middleware))
            .with_state(state)
    }

    #[tokio::test]
    async fn test_telemetry_endpoints_and_upload_fit_error_codes() {
        let app = test_app(1, 1024);
        let wellness = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/telemetry/wellness")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wellness.status(), StatusCode::OK);

        let bad_date = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/telemetry/wellness/bad-date")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_date.status(), StatusCode::BAD_REQUEST);

        // Wrong content type -> 415.
        let wrong_ct = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/telemetry/activities/upload-fit")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wrong_ct.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

        // Second upload within window -> 429.
        let limited = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/telemetry/activities/upload-fit")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .header("content-type", "multipart/form-data; boundary=B")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);

        // Verify OpenAPI compiles and contains telemetry paths.
        let spec = serde_json::to_string(&TelemetryApiDoc::openapi()).unwrap();
        assert!(spec.contains("/api/v1/telemetry/activities/upload-fit"));
        let _ = to_bytes(wellness.into_body(), 8192).await.unwrap();
    }

    #[tokio::test]
    async fn test_comparisons_and_parse_fit_routes_and_openapi() {
        let app = test_app(1, 1024);

        let cmp_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/telemetry/comparisons?years=2&sport=running")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cmp_ok.status(), StatusCode::OK);

        let cmp_bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/telemetry/comparisons?years=9")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cmp_bad.status(), StatusCode::BAD_REQUEST);

        let missing = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/telemetry/activities/mock__missing/parse-fit")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let limited = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/telemetry/activities/mock__missing/parse-fit")
                    .header("authorization", format!("Bearer {DEV_LOCAL_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);

        let spec_val = serde_json::to_value(TelemetryApiDoc::openapi()).unwrap();
        let spec = spec_val.to_string();
        assert!(spec.contains("/api/v1/telemetry/comparisons"));
        assert!(spec.contains("/api/v1/telemetry/activities/{activity_id}/parse-fit"));
        assert!(spec.contains("\"fit_parsed\""));
        let schemas = spec_val["components"]["schemas"].as_object().unwrap();
        for required in [
            "HistoryCoverageDto",
            "SportVolumeSummaryDto",
            "PeriodLoadMetricsDto",
            "PeriodWellnessAveragesDto",
            "PeriodBenchmarksDto",
            "PeriodSnapshotDto",
            "MetricDeltaDto",
            "PeriodDeltasDto",
            "MomComparisonDto",
            "YtdComparisonDto",
            "TrainingComparisonsResponse",
        ] {
            assert!(
                schemas.contains_key(required),
                "missing OpenAPI schema {required}"
            );
        }
        assert!(
            !spec.contains("#/components/schemas/SportCategory")
                || schemas.contains_key("SportCategory"),
            "dangling SportCategory ref in OpenAPI spec"
        );
    }
}
