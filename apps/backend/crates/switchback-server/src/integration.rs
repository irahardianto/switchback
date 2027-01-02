//! Cross-slice dependency injection adapters and runtime `AppState` assembly.
//!
//! Bridges the 7 vertical feature slices exclusively through their public `mod.rs`
//! ports and canonical `switchback-domain` types, keeping feature slices acyclic.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde_json::json;
use switchback_ai::{
    DEFAULT_GEMINI_MODEL, DEFAULT_GEMINI_TRIAGE_MODEL, DEFAULT_JEV_MODEL,
    DEFAULT_OPENROUTER_CHAT_MODEL, DEFAULT_OPENROUTER_MODEL, DEFAULT_OPENROUTER_PLANNING_MODEL,
    DEFAULT_OPENROUTER_TRIAGE_MODEL, GeminiClient, GeminiClientConfig, JevClient, JevClientConfig,
    LlmFallbackSystemOne, LlmMessage, LlmProvider, LlmRequest, MockSystemOneClient,
    OpenRouterClient, OpenRouterClientConfig, SystemOneClient,
};
use switchback_domain::{
    Activity, BackfillState, Benchmark, Clock, ConversationId, DailyWellness, DecisionLayer,
    GarminRegion, LifeEvent, LlmProviderPreference, PlannedWorkout, Proposal, ProposalDiff,
    ProposalDiffOp, ProposalId, ProposalStatus, ProposalTrigger, ProviderId, RecommendedAction,
    RecoverySensitivity, SystemClock, User, UserId, WorkoutStatus,
};
use switchback_engine::WorkoutMatch;
use switchback_providers::{
    GarminClientConfig, GarminPersonalApiClient, GarminProviderFactory, HealthDataProvider as _,
    MockHealthDataProvider, MockProviderFactory, ProviderCredentials, ProviderError,
    ProviderFactory,
};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use crate::config::{AiMode, AppConfig, AppEnv, ProviderMode, StorageMode};
use crate::crypto::{AesGcmEnvelopeCrypto, EnvelopeCrypto, InMemoryKeySource};
use crate::error::AppError;
use crate::features::auth::firestore_repo::FirestoreAuthRepo;
use crate::features::auth::mock_repo::MockAuthRepo;
use crate::features::auth::{
    AuthError, AuthRepo, AuthService, AuthServiceDeps, LiveKeyProbe, LiveKeyProbeRequest,
};
use crate::features::coach::{
    CoachAiResolver, CoachError, CoachRepo, CoachService, CoachUserContext, FirestoreCoachRepo,
    MockCoachAiResolver, MockCoachRepo, ResolvedCoachAi, UsageDelta,
};
use crate::features::plans::{
    DeterministicPlanGeneratorPort, FirestorePlansRepo, MockPlansRepo, PlansError, PlansRepo,
    PlansService, PlansTelemetryPort,
};
use crate::features::proposals::{
    FirestoreProposalsRepo, MockProposalsRepo, ProposalEscalationPort, ProposalsError,
    ProposalsRepo, ProposalsService,
};
use crate::features::readiness::models::ReadinessOverviewResponse;
use crate::features::readiness::{
    FirestoreReadinessRepo, MockReadinessRepo, ReadinessError, ReadinessRepo, ReadinessService,
    ReadinessTelemetryPort, ReadinessTriagePort,
};
use crate::features::sync::firestore_repo::FirestoreSyncRepo;
use crate::features::sync::logic::CRON_TIME_BUDGET_MARGIN_SECS;
use crate::features::sync::mock_repo::MockSyncRepo;
use crate::features::sync::{
    SyncAiResolver, SyncError, SyncProposalSink, SyncReadinessPort, SyncRepo, SyncService,
    SyncServiceDeps, SyncUsageDelta, SyncUsageSink, SyncUserDirectory, SyncWorkoutsPort,
};
use crate::features::telemetry::firestore_repo::FirestoreTelemetryRepo;
use crate::features::telemetry::mock_repo::MockTelemetryRepo;
use crate::features::telemetry::{
    ActivityMatchUpdate, TelemetryError, TelemetryFitProviderPort, TelemetryRepo, TelemetryService,
    TelemetryUserTzPort,
};
use crate::firestore::FirestoreClient;
use crate::integration_coach::CoachToolsAdapter;
use crate::middleware::{
    CronOidcVerifier, DevBypassVerifier, FirebaseJwksVerifier, GoogleOidcVerifier, RateLimitConfig,
    RateLimiter, TokenVerifier,
};
use crate::seed::{SeedRepos, seed_dev_workspace};
use crate::{AppState, DefaultReadinessCheck, ReadinessCheck};

/// Fail-closed [`CronOidcVerifier`] used in local environments where OIDC vars are unset.
///
/// `/internal/cron/sync` never honors `DEV_AUTH_BYPASS`.
#[derive(Debug, Default)]
pub struct RejectAllCronVerifier;

#[async_trait]
impl CronOidcVerifier for RejectAllCronVerifier {
    async fn verify_cron_token(&self, _auth_header: Option<&str>) -> Result<String, AppError> {
        Err(AppError::Unauthorized(
            "Cron OIDC verification is not configured in this environment.".to_owned(),
        ))
    }
}

/// Live BYOK key verification adapter wired into [`AuthService::with_live_probe`].
pub struct LiveProviderKeyProbe {
    config: Arc<AppConfig>,
    clock: Arc<dyn Clock>,
}

impl LiveProviderKeyProbe {
    /// Creates a new live probe using validated startup URLs and SSRF policy.
    #[must_use]
    pub fn new(config: Arc<AppConfig>, clock: Arc<dyn Clock>) -> Self {
        Self { config, clock }
    }
}

#[async_trait]
impl LiveKeyProbe for LiveProviderKeyProbe {
    async fn verify(&self, req: LiveKeyProbeRequest<'_>) -> Result<String, AuthError> {
        let allow_loopback = self.config.app_env == AppEnv::Local;
        match req.provider {
            ProviderId::GarminPersonalApi => {
                self.verify_garmin(req.api_key, req.region, allow_loopback)
                    .await
            }
            ProviderId::TypesafeJev => self.verify_jev(req.api_key, allow_loopback).await,
            ProviderId::Gemini => self.verify_gemini(req.api_key, allow_loopback).await,
            ProviderId::Openrouter => self.verify_openrouter(req.api_key, allow_loopback).await,
        }
    }
}

impl LiveProviderKeyProbe {
    async fn verify_garmin(
        &self,
        api_key: &str,
        region: Option<GarminRegion>,
        allow_loopback: bool,
    ) -> Result<String, AuthError> {
        let region = region.unwrap_or(GarminRegion::Global);
        let base_override = if allow_loopback
            && self.config.garmin_base_url.as_str() != GarminRegion::Global.api_base_url()
        {
            Some(self.config.garmin_base_url.as_str().to_owned())
        } else {
            None
        };
        let client_cfg = GarminClientConfig {
            base_url: base_override,
            allow_loopback_http: allow_loopback,
            timeout: Duration::from_secs(12),
            ..GarminClientConfig::default()
        };
        let client =
            GarminPersonalApiClient::new(api_key, region, &client_cfg, Arc::clone(&self.clock))
                .map_err(|err| {
                    tracing::warn!(provider = "garmin", error = %err, "Garmin probe init failed");
                    AuthError::BadGateway("Garmin probe configuration is invalid.".to_owned())
                })?;
        client.verify_connection().await.map_err(|err| {
            tracing::warn!(provider = "garmin", error = %err, "Garmin key probe failed");
            map_provider_probe_error("Garmin", &err)
        })?;
        Ok("Garmin Personal API connection verified.".to_owned())
    }

    async fn verify_jev(&self, api_key: &str, allow_loopback: bool) -> Result<String, AuthError> {
        let mut cfg = JevClientConfig::new(api_key).map_err(|err| {
            tracing::warn!(provider = "jev", error = %err, "Jev probe key invalid");
            AuthError::BadGateway("TypeSafe Jev API key format is invalid.".to_owned())
        })?;
        cfg.base_url = self.config.jev_base_url.clone();
        DEFAULT_JEV_MODEL.clone_into(&mut cfg.model);
        cfg.timeout = Duration::from_secs(8);
        cfg.allow_loopback_http = allow_loopback;
        let client = JevClient::new(&cfg).map_err(|err| {
            tracing::warn!(provider = "jev", error = %err, "Jev probe init failed");
            AuthError::BadGateway("TypeSafe Jev probe configuration is invalid.".to_owned())
        })?;
        client.list_models().await.map_err(|err| {
            tracing::warn!(provider = "jev", error = %err, "Jev key probe failed");
            map_ai_probe_error("TypeSafe Jev", &err)
        })?;
        Ok("TypeSafe Jev API key verified.".to_owned())
    }

    async fn verify_gemini(
        &self,
        api_key: &str,
        allow_loopback: bool,
    ) -> Result<String, AuthError> {
        probe_llm_key!(
            self,
            api_key,
            allow_loopback,
            GeminiClientConfig,
            GeminiClient,
            gemini_base_url,
            "gemini",
            "Gemini",
            DEFAULT_GEMINI_TRIAGE_MODEL
        )
    }

    async fn verify_openrouter(
        &self,
        api_key: &str,
        allow_loopback: bool,
    ) -> Result<String, AuthError> {
        probe_llm_key!(
            self,
            api_key,
            allow_loopback,
            OpenRouterClientConfig,
            OpenRouterClient,
            openrouter_base_url,
            "openrouter",
            "OpenRouter",
            DEFAULT_OPENROUTER_MODEL
        )
    }
}

macro_rules! probe_llm_key {
    (
        $self:expr,
        $api_key:expr,
        $allow_loopback:expr,
        $cfg_ty:ty,
        $client_ty:ty,
        $url_field:ident,
        $slug:literal,
        $label:literal,
        $model:expr
    ) => {{
        let mut cfg = <$cfg_ty>::new($api_key)
            .map_err(|err| probe_key_error($slug, $label, "API key format is invalid.", &err))?;
        cfg.base_url = $self.config.$url_field.clone();
        cfg.allow_loopback_http = $allow_loopback;
        cfg.timeout = Duration::from_secs(12);
        let client = <$client_ty>::new(cfg).map_err(|err| {
            probe_key_error($slug, $label, "probe configuration is invalid.", &err)
        })?;
        ping_llm_probe($slug, $label, &client, $model).await
    }};
}
use probe_llm_key;

fn probe_key_error(
    provider_slug: &str,
    label: &str,
    detail: &str,
    err: &impl std::fmt::Display,
) -> AuthError {
    tracing::warn!(provider = provider_slug, error = %err, "{label} probe setup failed");
    AuthError::BadGateway(format!("{label} {detail}"))
}

async fn ping_llm_probe(
    provider_slug: &str,
    label: &str,
    client: &dyn LlmProvider,
    model: &str,
) -> Result<String, AuthError> {
    client
        .generate(&probe_ping_request(model))
        .await
        .map_err(|err| {
            tracing::warn!(provider = provider_slug, error = %err, "{label} key probe failed");
            map_ai_probe_error(label, &err)
        })?;
    Ok(format!("{label} API key verified."))
}

fn probe_ping_request(model: &str) -> LlmRequest {
    LlmRequest {
        model: Some(model.to_owned()),
        system_prompt: Some("Reply with ok.".to_owned()),
        messages: vec![LlmMessage::user("ping")],
        tools: Vec::new(),
        max_output_tokens: Some(8),
        temperature: Some(0.0),
    }
}

fn map_provider_probe_error(
    provider: &str,
    err: &switchback_providers::ProviderError,
) -> AuthError {
    use switchback_providers::ProviderError;
    let detail = match err {
        ProviderError::Unauthorized { .. } => {
            format!("{provider} rejected the API key (HTTP 401/403).")
        }
        ProviderError::RateLimited { .. } => {
            format!("{provider} rate limit exceeded (HTTP 429).")
        }
        ProviderError::UpstreamStatus { status, .. } => {
            format!("{provider} returned an upstream error (HTTP {status}).")
        }
        ProviderError::NotFound { .. } => {
            format!("{provider} verification endpoint was not found.")
        }
        ProviderError::Transport { .. } => format!("Unable to reach {provider}."),
        ProviderError::PayloadTooLarge { .. } => {
            format!("{provider} response exceeded the allowed size limit.")
        }
        ProviderError::Decode { .. } => format!("{provider} returned an unexpected response."),
        ProviderError::InvalidConfig { .. } | ProviderError::SsrfRejected { .. } => {
            format!("{provider} endpoint configuration was rejected.")
        }
        ProviderError::InvalidDateRange { .. } => {
            format!("{provider} rejected the probe parameters.")
        }
    };
    AuthError::BadGateway(detail)
}

fn map_ai_probe_error(provider: &str, err: &switchback_ai::AiError) -> AuthError {
    use switchback_ai::AiError;
    let detail = match err {
        AiError::Unauthorized(_) => format!("{provider} rejected the API key (HTTP 401/403)."),
        AiError::RateLimited { .. } => format!("{provider} rate limit exceeded (HTTP 429)."),
        AiError::Overloaded(_) => format!("{provider} is temporarily overloaded."),
        AiError::Timeout(_) => format!("{provider} verification request timed out."),
        AiError::Transport(_) => format!("Unable to reach {provider}."),
        AiError::BadRequest(_) => format!("{provider} rejected the verification request."),
        AiError::InvalidResponse(_) => format!("{provider} returned an unexpected response."),
        AiError::SsrfRejected(_) => format!("{provider} endpoint URL was rejected."),
        AiError::BudgetExceeded { .. } => {
            format!("{provider} usage budget has been exceeded.")
        }
    };
    AuthError::BadGateway(detail)
}

struct AuthTzAdapter {
    auth: Arc<AuthService>,
}

#[async_trait]
impl TelemetryUserTzPort for AuthTzAdapter {
    async fn user_timezone(&self, uid: &UserId) -> Tz {
        match self.auth.get_user_by_uid(uid).await {
            Ok(Some(user)) => user.profile.timezone.parse::<Tz>().unwrap_or(Tz::UTC),
            _ => Tz::UTC,
        }
    }
}

struct TelemetryFitProviderAdapter {
    auth: Arc<AuthService>,
    provider_factory: Arc<dyn ProviderFactory>,
    provider_mode: ProviderMode,
}

#[async_trait]
impl TelemetryFitProviderPort for TelemetryFitProviderAdapter {
    async fn download_activity_fit_zip(
        &self,
        uid: &UserId,
        activity: &Activity,
    ) -> Result<Vec<u8>, TelemetryError> {
        let default_region = match self.auth.get_user_by_uid(uid).await {
            Ok(Some(user)) => user.settings.garmin_region,
            Ok(None) => GarminRegion::Global,
            Err(err) => return Err(TelemetryError::Internal(err.into())),
        };
        let creds = match self.provider_mode {
            ProviderMode::Mock => ProviderCredentials::new("mock-local-token", default_region),
            ProviderMode::Garmin => {
                let decrypted = self
                    .auth
                    .decrypt_secret_plaintext(uid, ProviderId::GarminPersonalApi)
                    .await
                    .map_err(|err| TelemetryError::Internal(err.into()))?;
                let Some((api_key, stored_region)) = decrypted else {
                    return Err(TelemetryError::BadRequest(
                        "Garmin Personal API token is not configured in Settings.".to_owned(),
                    ));
                };
                ProviderCredentials::new(api_key.as_str(), stored_region.unwrap_or(default_region))
            }
        };
        let provider = self
            .provider_factory
            .create_provider(creds)
            .map_err(|err| map_fit_provider_error(&err))?;
        provider
            .download_activity_fit_zip(&activity.provider_activity_id)
            .await
            .map_err(|err| map_fit_provider_error(&err))
    }
}

fn map_fit_provider_error(err: &ProviderError) -> TelemetryError {
    match err {
        ProviderError::NotFound { .. } => TelemetryError::NotFound(
            "Activity FIT archive was not found on the provider.".to_owned(),
        ),
        ProviderError::Unauthorized { .. } => {
            TelemetryError::BadRequest("Health provider rejected credentials.".to_owned())
        }
        ProviderError::InvalidConfig { .. } => TelemetryError::BadRequest(
            "Health provider configuration or activity ID is invalid.".to_owned(),
        ),
        ProviderError::InvalidDateRange { .. } => TelemetryError::BadRequest(
            "Health provider rejected the request parameters.".to_owned(),
        ),
        ProviderError::RateLimited { retry_after_secs } => TelemetryError::RateLimited {
            retry_after_secs: retry_after_secs.unwrap_or(60).max(1),
        },
        ProviderError::SsrfRejected { .. } => {
            TelemetryError::BadGateway("Health provider endpoint URL was rejected.".to_owned())
        }
        ProviderError::Transport { .. } => {
            TelemetryError::BadGateway("Unable to reach health provider.".to_owned())
        }
        ProviderError::UpstreamStatus { status, .. } => {
            TelemetryError::BadGateway(format!("Health provider returned HTTP {status}."))
        }
        ProviderError::PayloadTooLarge { .. } => TelemetryError::BadGateway(
            "Health provider FIT archive exceeded the allowed size limit.".to_owned(),
        ),
        ProviderError::Decode { .. } => {
            TelemetryError::BadGateway("Health provider returned an invalid response.".to_owned())
        }
    }
}

struct SyncUserDirAdapter {
    auth: Arc<AuthService>,
}

#[async_trait]
impl SyncUserDirectory for SyncUserDirAdapter {
    async fn get_user(&self, uid: &UserId) -> Result<Option<User>, SyncError> {
        self.auth
            .get_user_by_uid(uid)
            .await
            .map_err(|err| SyncError::Internal(err.into()))
    }

    async fn update_cron_watermark(
        &self,
        uid: &UserId,
        slot: &str,
        synced_at: DateTime<Utc>,
    ) -> Result<(), SyncError> {
        let Some(mut user) = self.get_user(uid).await? else {
            return Ok(());
        };
        user.last_cron_slot = Some(slot.to_owned());
        user.last_cron_sync_at = Some(synced_at);
        user.updated_at = synced_at;
        self.auth
            .upsert_user_record(&user)
            .await
            .map_err(|err| SyncError::Internal(err.into()))
    }

    async fn update_backfill_state(
        &self,
        uid: &UserId,
        backfill: Option<&BackfillState>,
        updated_at: DateTime<Utc>,
    ) -> Result<(), SyncError> {
        self.auth
            .update_backfill_state(uid, backfill, updated_at)
            .await
            .map_err(|err| SyncError::Internal(err.into()))
    }

    async fn list_cron_enabled_users(&self) -> Result<Vec<User>, SyncError> {
        self.auth
            .list_cron_enabled_users()
            .await
            .map_err(|err| SyncError::Internal(err.into()))
    }

    async fn decrypt_key(
        &self,
        uid: &UserId,
        provider: ProviderId,
    ) -> Result<Option<(Zeroizing<String>, Option<GarminRegion>)>, SyncError> {
        self.auth
            .decrypt_secret_plaintext(uid, provider)
            .await
            .map_err(|err| SyncError::Internal(err.into()))
    }
}

struct SyncProposalSinkAdapter {
    proposals: Arc<ProposalsService>,
}

#[async_trait]
impl SyncProposalSink for SyncProposalSinkAdapter {
    async fn create_proposal(&self, uid: &UserId, proposal: &Proposal) -> Result<(), SyncError> {
        self.proposals
            .create_proposal(uid, proposal.clone())
            .await
            .map(|_| ())
            .map_err(|err| SyncError::Internal(err.into()))
    }
}

struct SyncUsageSinkAdapter {
    coach: Arc<CoachService>,
    clock: Arc<dyn Clock>,
}

#[async_trait]
impl SyncUsageSink for SyncUsageSinkAdapter {
    async fn record_sync_usage(
        &self,
        uid: &UserId,
        delta: SyncUsageDelta,
    ) -> Result<(), SyncError> {
        let month = self.clock.now_utc().format("%Y-%m").to_string();
        let usage = UsageDelta {
            provider: (delta.jev_requests > 0).then(|| "typesafe_jev".to_owned()),
            jev_requests: delta.jev_requests,
            jev_input_tokens: delta.jev_input_tokens,
            jev_output_tokens: delta.jev_output_tokens,
            jev_cost_micro_usd: delta.jev_cost_micro_usd,
            sync_manual_count: i64::from(!delta.is_cron),
            sync_cron_count: i64::from(delta.is_cron),
            sync_provider_requests: delta.provider_requests,
            fit_files_parsed: delta.fit_files_parsed,
            proposals_generated: delta.proposals_generated,
            ..UsageDelta::default()
        };
        self.coach
            .record_usage_delta(uid, &month, &usage)
            .await
            .map_err(|err| SyncError::Internal(err.into()))
    }
}

struct SyncWorkoutsAdapter {
    plans_repo: Arc<dyn PlansRepo>,
    telemetry_repo: Arc<dyn TelemetryRepo>,
    clock: Arc<dyn Clock>,
}

#[async_trait]
impl SyncWorkoutsPort for SyncWorkoutsAdapter {
    async fn list_workouts_in_range(
        &self,
        uid: &UserId,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<PlannedWorkout>, SyncError> {
        self.plans_repo
            .list_workouts_in_range(uid, start_date, end_date)
            .await
            .map_err(|err| SyncError::Internal(err.into()))
    }

    async fn apply_matches(&self, uid: &UserId, matches: &[WorkoutMatch]) -> Result<(), SyncError> {
        let now = self.clock.now_utc();
        for m in matches {
            if let Some(mut workout) = self
                .plans_repo
                .get_workout(uid, &m.workout_id)
                .await
                .map_err(|err| SyncError::Internal(err.into()))?
            {
                let activity = self
                    .telemetry_repo
                    .get_activity(uid, &m.activity_id)
                    .await
                    .map_err(|err| SyncError::Internal(err.into()))?;
                workout.matched_activity_id = Some(m.activity_id.clone());
                workout.adherence_score = Some(m.score);
                if let Some(ref act) = activity {
                    workout.actual_duration_sec = Some(act.duration_sec);
                    workout.actual_tss = act.training_load;
                }
                workout.status = WorkoutStatus::Completed;
                workout.updated_at = now;
                let plan_id = workout.plan_id.clone();
                self.plans_repo
                    .upsert_workout(uid, &workout)
                    .await
                    .map_err(|err| SyncError::Internal(err.into()))?;
                let _ = self
                    .telemetry_repo
                    .update_activity_match(
                        uid,
                        &ActivityMatchUpdate {
                            activity_id: m.activity_id.clone(),
                            plan_id,
                            workout_id: m.workout_id.clone(),
                            status: m.status,
                            score: m.score,
                            updated_at: now,
                        },
                    )
                    .await;
            }
        }
        Ok(())
    }
}

struct ReadinessTelemetryAdapter {
    auth: Arc<AuthService>,
    telemetry_repo: Arc<dyn TelemetryRepo>,
    proposals: Arc<ProposalsService>,
}

#[async_trait]
impl ReadinessTelemetryPort for ReadinessTelemetryAdapter {
    async fn get_user_timezone(&self, uid: &UserId) -> Result<Tz, ReadinessError> {
        let user = self
            .auth
            .get_user_by_uid(uid)
            .await
            .map_err(|err| ReadinessError::Internal(err.into()))?;
        Ok(user
            .and_then(|u| u.profile.timezone.parse::<Tz>().ok())
            .unwrap_or(Tz::UTC))
    }

    async fn get_recovery_sensitivity(
        &self,
        uid: &UserId,
    ) -> Result<RecoverySensitivity, ReadinessError> {
        let user = self
            .auth
            .get_user_by_uid(uid)
            .await
            .map_err(|err| ReadinessError::Internal(err.into()))?;
        Ok(user.map_or(RecoverySensitivity::Balanced, |u| {
            u.settings.recovery_sensitivity
        }))
    }

    async fn list_wellness(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<DailyWellness>, ReadinessError> {
        self.telemetry_repo
            .list_wellness(uid, start, end)
            .await
            .map_err(|err| ReadinessError::Internal(err.into()))
    }

    async fn list_activities(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<Activity>, ReadinessError> {
        self.telemetry_repo
            .list_all_activities_in_range(uid, start, end)
            .await
            .map_err(|err| ReadinessError::Internal(err.into()))
    }

    async fn count_pending_proposals(&self, uid: &UserId) -> Result<i64, ReadinessError> {
        self.proposals
            .count_pending(uid)
            .await
            .map_err(|err| ReadinessError::Internal(err.into()))
    }
}

struct ReadinessTriageAdapter {
    plans_repo: Arc<dyn PlansRepo>,
    proposals: Arc<ProposalsService>,
    ai_mode: AiMode,
    clock: Arc<dyn Clock>,
}

#[async_trait]
impl ReadinessTriagePort for ReadinessTriageAdapter {
    async fn evaluate_life_event(
        &self,
        uid: &UserId,
        event: &LifeEvent,
        overview: &ReadinessOverviewResponse,
    ) -> Result<Option<ProposalId>, ReadinessError> {
        let should_propose = matches!(
            event.severity,
            switchback_domain::LifeEventSeverity::Moderate
                | switchback_domain::LifeEventSeverity::High
        );
        if !should_propose {
            return Ok(None);
        }
        let workouts = self
            .plans_repo
            .list_workouts_in_range(uid, event.start_date, event.end_date)
            .await
            .unwrap_or_default();
        let Some(target) = workouts
            .into_iter()
            .find(|w| matches!(w.status, WorkoutStatus::Scheduled | WorkoutStatus::Planned))
        else {
            return Ok(None);
        };
        let now = self.clock.now_utc();
        let prop_id = ProposalId::generate();
        let reduced_load = (target.planned_tss * 0.5).round();
        let reduced_mins = (target.planned_duration_sec / 60).saturating_mul(2) / 3;
        let diff = ProposalDiff {
            diff_id: "diff-1".to_owned(),
            operation: ProposalDiffOp::ModifySession,
            plan_id: target.plan_id.clone(),
            plan_priority: target.plan_priority,
            session_id: Some(target.id.clone()),
            before: Some(
                json!({
                    "date": target.date.to_string(),
                    "title": target.title,
                    "intensity": target.intensity,
                    "planned_duration_min": target.planned_duration_sec / 60,
                    "planned_load": target.planned_tss
                })
                .to_string(),
            ),
            after: Some(
                json!({
                    "date": target.date.to_string(),
                    "title": "Easy Recovery Adjustment",
                    "intensity": "easy",
                    "planned_duration_min": reduced_mins.max(20),
                    "planned_load": reduced_load
                })
                .to_string(),
            ),
            summary: format!("Scale down '{}' due to {}", target.title, event.title),
        };
        let proposal = Proposal {
            id: prop_id.clone(),
            status: ProposalStatus::Pending,
            trigger: ProposalTrigger::LifeEvent,
            decision_layer: if self.ai_mode == AiMode::Mock {
                DecisionLayer::Mock
            } else {
                DecisionLayer::Deterministic
            },
            recommended_action: RecommendedAction::DowngradeToday,
            title: format!("Ease training around {}", event.title),
            situational_brief: format!(
                "Logged {:?} event '{}' ({}..{}). Current readiness score is {}.",
                event.severity, event.title, event.start_date, event.end_date, overview.score
            ),
            rationale:
                "Reducing strain around acute life stress protects recovery and long-term consistency."
                    .to_owned(),
            overtraining_risk: overview.triage.overtraining_risk.max(0.55),
            missed_key_session: 0.15,
            schedule_conflict: 0.25,
            confidence: 0.80,
            affected_plan_ids: vec![target.plan_id],
            diffs: vec![diff],
            sync_job_id: None,
            life_event_id: Some(event.id.clone()),
            conversation_id: None,
            idempotency_token: format!("evt-{}", event.id),
            decision_note: None,
            decided_at: None,
            expires_at: now + chrono::Duration::hours(48),
            version: 1,
            created_at: now,
            updated_at: now,
        };
        self.proposals
            .create_proposal(uid, proposal)
            .await
            .map_err(|err| ReadinessError::Internal(err.into()))?;
        Ok(Some(prop_id))
    }
}

struct PlansTelemetryAdapter {
    auth: Arc<AuthService>,
    telemetry_repo: Arc<dyn TelemetryRepo>,
    readiness_repo: Arc<dyn ReadinessRepo>,
}

#[async_trait]
impl PlansTelemetryPort for PlansTelemetryAdapter {
    async fn get_user_timezone(&self, uid: &UserId) -> Result<Tz, PlansError> {
        let user = self
            .auth
            .get_user_by_uid(uid)
            .await
            .map_err(|err| PlansError::Internal(err.into()))?;
        Ok(user
            .and_then(|u| u.profile.timezone.parse::<Tz>().ok())
            .unwrap_or(Tz::UTC))
    }

    async fn list_wellness(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<DailyWellness>, PlansError> {
        self.telemetry_repo
            .list_wellness(uid, start, end)
            .await
            .map_err(|err| PlansError::Internal(err.into()))
    }

    async fn list_activities(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<Activity>, PlansError> {
        self.telemetry_repo
            .list_all_activities_in_range(uid, start, end)
            .await
            .map_err(|err| PlansError::Internal(err.into()))
    }

    async fn get_latest_benchmarks(&self, uid: &UserId) -> Result<Vec<Benchmark>, PlansError> {
        self.telemetry_repo
            .list_benchmarks(uid, None, None)
            .await
            .map_err(|err| PlansError::Internal(err.into()))
    }

    async fn list_active_life_events(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<LifeEvent>, PlansError> {
        self.readiness_repo
            .list_life_events(uid, Some(start), Some(end), true)
            .await
            .map_err(|err| PlansError::Internal(err.into()))
    }
}

struct SyncReadinessAdapter {
    readiness_repo: Arc<dyn ReadinessRepo>,
}

#[async_trait]
impl SyncReadinessPort for SyncReadinessAdapter {
    async fn list_active_life_events(
        &self,
        uid: &UserId,
        date: NaiveDate,
    ) -> Result<Vec<LifeEvent>, SyncError> {
        self.readiness_repo
            .list_life_events(uid, Some(date), Some(date), true)
            .await
            .map_err(|err| SyncError::Internal(err.into()))
    }
}

struct ProposalEscalationAdapter {
    coach_slot: Arc<OnceLock<Arc<CoachService>>>,
}

#[async_trait]
impl ProposalEscalationPort for ProposalEscalationAdapter {
    async fn ensure_escalation_conversation(
        &self,
        uid: &UserId,
        proposal: &Proposal,
        initial_message: Option<&str>,
    ) -> Result<ConversationId, ProposalsError> {
        if let Some(existing) = &proposal.conversation_id {
            return Ok(existing.clone());
        }
        let coach = self.coach_slot.get().ok_or_else(|| {
            ProposalsError::Internal(anyhow::anyhow!("coach service not wired for escalation"))
        })?;
        coach
            .create_escalated_conversation(
                uid,
                crate::features::coach::EscalatedConversationInput {
                    proposal_id: &proposal.id,
                    title: proposal.title.clone(),
                    situational_brief: &proposal.situational_brief,
                    initial_message: initial_message.map(str::to_owned),
                },
            )
            .await
            .map_err(|err| ProposalsError::Internal(err.into()))
    }
}

/// Logical routing lane for Layer 2/3 LLM selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AiRoutingRole {
    /// Deep multi-step plan creation and schedule restructuring.
    Planning,
    /// Fast interactive Q&A, telemetry lookup, workout explanation, and form cues.
    Chat,
    /// Fast structured JSON-mode fallback replacing `TypeSafe` Jev System One.
    FallbackTriage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SelectedRoute {
    provider: ProviderId,
    model: String,
}

struct LlmRouteRequest<'a> {
    role: AiRoutingRole,
    has_gemini: bool,
    has_openrouter: bool,
    config: &'a AppConfig,
    user_pref: LlmProviderPreference,
    user_model_override: Option<&'a str>,
}

fn select_route_for_explicit_model(
    model: &str,
    has_gemini: bool,
    has_openrouter: bool,
    preferred_order: [ProviderId; 2],
) -> Result<SelectedRoute, &'static str> {
    if model.contains('/') {
        if has_openrouter {
            return Ok(SelectedRoute {
                provider: ProviderId::Openrouter,
                model: model.to_owned(),
            });
        }
        return Err("OpenRouter API key is required for vendor-prefixed model IDs.");
    }
    for candidate in preferred_order {
        let available = match candidate {
            ProviderId::Gemini => has_gemini,
            ProviderId::Openrouter => has_openrouter,
            _ => false,
        };
        if available {
            return Ok(SelectedRoute {
                provider: candidate,
                model: model.to_owned(),
            });
        }
    }
    Err("No Gemini or OpenRouter API key configured for live AI Coach.")
}

fn default_provider_order(
    role: AiRoutingRole,
    user_pref: LlmProviderPreference,
) -> [ProviderId; 2] {
    match (role, user_pref) {
        (_, LlmProviderPreference::Gemini)
        | (AiRoutingRole::Planning, LlmProviderPreference::Auto) => {
            [ProviderId::Gemini, ProviderId::Openrouter]
        }
        (_, LlmProviderPreference::Openrouter)
        | (AiRoutingRole::Chat | AiRoutingRole::FallbackTriage, LlmProviderPreference::Auto) => {
            [ProviderId::Openrouter, ProviderId::Gemini]
        }
    }
}

fn default_model_for_provider(role: AiRoutingRole, provider: ProviderId) -> &'static str {
    match (provider, role) {
        (ProviderId::Gemini, AiRoutingRole::FallbackTriage) => DEFAULT_GEMINI_TRIAGE_MODEL,
        (ProviderId::Gemini, _) => DEFAULT_GEMINI_MODEL,
        (ProviderId::Openrouter, AiRoutingRole::Planning) => DEFAULT_OPENROUTER_PLANNING_MODEL,
        (ProviderId::Openrouter, AiRoutingRole::Chat) => DEFAULT_OPENROUTER_CHAT_MODEL,
        (_, AiRoutingRole::FallbackTriage) => DEFAULT_OPENROUTER_TRIAGE_MODEL,
        _ => DEFAULT_OPENROUTER_MODEL,
    }
}

fn clean_model_override(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|m| !m.is_empty())
}

fn select_llm_route(req: &LlmRouteRequest<'_>) -> Result<SelectedRoute, &'static str> {
    if !req.has_gemini && !req.has_openrouter {
        return Err("No Gemini or OpenRouter API key configured for live AI Coach.");
    }

    // Explicit per-user model override applies to Planning and Chat (never inflates triage cost).
    if matches!(req.role, AiRoutingRole::Planning | AiRoutingRole::Chat)
        && let Some(model) = clean_model_override(req.user_model_override)
    {
        let order = match req.user_pref {
            LlmProviderPreference::Openrouter => [ProviderId::Openrouter, ProviderId::Gemini],
            LlmProviderPreference::Auto | LlmProviderPreference::Gemini => {
                [ProviderId::Gemini, ProviderId::Openrouter]
            }
        };
        return select_route_for_explicit_model(model, req.has_gemini, req.has_openrouter, order);
    }

    let env_override = match req.role {
        AiRoutingRole::Planning => req.config.ai_planning_model.as_deref(),
        AiRoutingRole::Chat => req.config.ai_chat_model.as_deref(),
        AiRoutingRole::FallbackTriage => req.config.ai_fallback_triage_model.as_deref(),
    };
    if let Some(model) = clean_model_override(env_override) {
        return select_route_for_explicit_model(
            model,
            req.has_gemini,
            req.has_openrouter,
            [ProviderId::Gemini, ProviderId::Openrouter],
        );
    }

    let order = default_provider_order(req.role, req.user_pref);
    order
        .into_iter()
        .find(|&p| {
            (p == ProviderId::Gemini && req.has_gemini)
                || (p == ProviderId::Openrouter && req.has_openrouter)
        })
        .map(|provider| SelectedRoute {
            provider,
            model: default_model_for_provider(req.role, provider).to_owned(),
        })
        .ok_or("No Gemini or OpenRouter API key configured for live AI Coach.")
}

fn build_llm_provider(
    config: &AppConfig,
    route: &SelectedRoute,
    gemini_key: Option<&Zeroizing<String>>,
    openrouter_key: Option<&Zeroizing<String>>,
) -> Result<Arc<dyn LlmProvider>, String> {
    let allow_loopback = config.app_env == AppEnv::Local;
    match route.provider {
        ProviderId::Gemini => {
            let api_key = gemini_key
                .ok_or_else(|| "Missing Gemini API key for selected route.".to_owned())?;
            let mut cfg = GeminiClientConfig::new(api_key.as_str()).map_err(|e| e.to_string())?;
            cfg.base_url = config.gemini_base_url.clone();
            cfg.allow_loopback_http = allow_loopback;
            route.model.clone_into(&mut cfg.default_model);
            let client = GeminiClient::new(cfg).map_err(|e| e.to_string())?;
            Ok(Arc::new(client))
        }
        ProviderId::Openrouter => {
            let api_key = openrouter_key
                .ok_or_else(|| "Missing OpenRouter API key for selected route.".to_owned())?;
            let mut cfg =
                OpenRouterClientConfig::new(api_key.as_str()).map_err(|e| e.to_string())?;
            cfg.base_url = config.openrouter_base_url.clone();
            cfg.allow_loopback_http = allow_loopback;
            route.model.clone_into(&mut cfg.default_model);
            let client = OpenRouterClient::new(cfg).map_err(|e| e.to_string())?;
            Ok(Arc::new(client))
        }
        _ => Err("Unsupported LLM provider.".to_owned()),
    }
}

struct LiveCoachAiResolver {
    config: Arc<AppConfig>,
    auth: Arc<AuthService>,
}

impl LiveCoachAiResolver {
    async fn resolve_key(
        &self,
        uid: &UserId,
        provider: ProviderId,
        env_fallback: Option<&Zeroizing<String>>,
    ) -> Option<Zeroizing<String>> {
        if let Ok(Some((secret, _))) = self.auth.decrypt_secret_plaintext(uid, provider).await {
            return Some(secret);
        }
        env_fallback.cloned()
    }
    async fn resolve_system_one(
        &self,
        triage: CoachTriageContext<'_>,
    ) -> Result<(Arc<dyn SystemOneClient>, String, DecisionLayer), CoachError> {
        if let Some(jev_key) = self
            .resolve_key(
                triage.uid,
                ProviderId::TypesafeJev,
                self.config.default_jev_api_key.as_ref(),
            )
            .await
        {
            let mut cfg = JevClientConfig::new(jev_key.as_str())
                .map_err(|err| CoachError::Upstream(err.to_string()))?;
            cfg.base_url = self.config.jev_base_url.clone();
            cfg.allow_loopback_http = self.config.app_env == AppEnv::Local;
            let client =
                JevClient::new(&cfg).map_err(|err| CoachError::Upstream(err.to_string()))?;
            return Ok((
                Arc::new(client),
                DEFAULT_JEV_MODEL.to_owned(),
                DecisionLayer::Jev,
            ));
        }

        let triage_route = select_llm_route(&LlmRouteRequest {
            role: AiRoutingRole::FallbackTriage,
            has_gemini: triage.gemini_key.is_some(),
            has_openrouter: triage.openrouter_key.is_some(),
            config: &self.config,
            user_pref: triage.ctx.llm_provider_preference,
            user_model_override: None,
        })
        .map_err(|msg| CoachError::Upstream(msg.to_owned()))?;
        let triage_llm = if triage_route.provider == triage.chat_provider {
            Arc::clone(triage.chat_llm)
        } else if triage_route.provider == triage.planning_provider {
            Arc::clone(triage.planning_llm)
        } else {
            build_llm_provider(
                &self.config,
                &triage_route,
                triage.gemini_key,
                triage.openrouter_key,
            )
            .map_err(CoachError::Upstream)?
        };
        let fallback = LlmFallbackSystemOne::new(triage_llm).with_model(triage_route.model.clone());
        Ok((
            Arc::new(fallback),
            triage_route.model,
            DecisionLayer::LlmFallback,
        ))
    }
}

struct CoachTriageContext<'a> {
    uid: &'a UserId,
    ctx: &'a CoachUserContext,
    gemini_key: Option<&'a Zeroizing<String>>,
    openrouter_key: Option<&'a Zeroizing<String>>,
    chat_llm: &'a Arc<dyn LlmProvider>,
    chat_provider: ProviderId,
    planning_llm: &'a Arc<dyn LlmProvider>,
    planning_provider: ProviderId,
}

#[async_trait]
impl CoachAiResolver for LiveCoachAiResolver {
    async fn resolve(
        &self,
        uid: &UserId,
        ctx: &CoachUserContext,
    ) -> Result<ResolvedCoachAi, CoachError> {
        let gemini_key = self
            .resolve_key(
                uid,
                ProviderId::Gemini,
                self.config.default_gemini_api_key.as_ref(),
            )
            .await;
        let openrouter_key = self
            .resolve_key(
                uid,
                ProviderId::Openrouter,
                self.config.default_openrouter_api_key.as_ref(),
            )
            .await;

        let planning_route = select_llm_route(&LlmRouteRequest {
            role: AiRoutingRole::Planning,
            has_gemini: gemini_key.is_some(),
            has_openrouter: openrouter_key.is_some(),
            config: &self.config,
            user_pref: ctx.llm_provider_preference,
            user_model_override: ctx.llm_model_override.as_deref(),
        })
        .map_err(|msg| CoachError::Upstream(msg.to_owned()))?;
        let chat_route = select_llm_route(&LlmRouteRequest {
            role: AiRoutingRole::Chat,
            has_gemini: gemini_key.is_some(),
            has_openrouter: openrouter_key.is_some(),
            config: &self.config,
            user_pref: ctx.llm_provider_preference,
            user_model_override: ctx.llm_model_override.as_deref(),
        })
        .map_err(|msg| CoachError::Upstream(msg.to_owned()))?;

        let planning_llm = build_llm_provider(
            &self.config,
            &planning_route,
            gemini_key.as_ref(),
            openrouter_key.as_ref(),
        )
        .map_err(CoachError::Upstream)?;
        let chat_llm = if chat_route == planning_route {
            Arc::clone(&planning_llm)
        } else {
            build_llm_provider(
                &self.config,
                &chat_route,
                gemini_key.as_ref(),
                openrouter_key.as_ref(),
            )
            .map_err(CoachError::Upstream)?
        };

        let (system_one, system_one_model, decision_layer) = self
            .resolve_system_one(CoachTriageContext {
                uid,
                ctx,
                gemini_key: gemini_key.as_ref(),
                openrouter_key: openrouter_key.as_ref(),
                chat_llm: &chat_llm,
                chat_provider: chat_route.provider,
                planning_llm: &planning_llm,
                planning_provider: planning_route.provider,
            })
            .await?;

        Ok(ResolvedCoachAi {
            system_one,
            system_one_model,
            chat_llm,
            chat_llm_model: Some(chat_route.model),
            planning_llm,
            planning_llm_model: Some(planning_route.model),
            decision_layer,
        })
    }
}

struct CoreServices {
    auth: Arc<AuthService>,
    sync: Arc<SyncService>,
    telemetry: Arc<TelemetryService>,
    readiness: Arc<ReadinessService>,
    plans: Arc<PlansService>,
    proposals: Arc<ProposalsService>,
    coach: Arc<CoachService>,
}

fn build_core_services(
    config: &Arc<AppConfig>,
    repos: &Repositories,
    crypto: &Arc<dyn EnvelopeCrypto>,
    clock: &Arc<dyn Clock>,
    coach_ai_override: Option<Arc<dyn CoachAiResolver>>,
) -> CoreServices {
    let auth = Arc::new(
        AuthService::new(AuthServiceDeps {
            repo: Arc::clone(&repos.auth),
            crypto: Arc::clone(crypto),
            clock: Arc::clone(clock),
            dev_bypass_enabled: config.dev_auth_bypass,
            firebase_project_id: config.firebase_project_id.clone(),
            provider_mode: config.provider_mode,
            ai_mode: config.ai_mode,
        })
        .with_live_probe(Arc::new(LiveProviderKeyProbe::new(
            Arc::clone(config),
            Arc::clone(clock),
        ))),
    );

    let provider_factory = build_provider_factory(config, clock);

    let telemetry = Arc::new(
        TelemetryService::new(Arc::clone(&repos.telemetry), Arc::clone(clock))
            .with_tz_port(Arc::new(AuthTzAdapter {
                auth: Arc::clone(&auth),
            }))
            .with_fit_provider(Arc::new(TelemetryFitProviderAdapter {
                auth: Arc::clone(&auth),
                provider_factory: Arc::clone(&provider_factory),
                provider_mode: config.provider_mode,
            }))
            .with_max_fit_upload_bytes(config.max_fit_upload_bytes),
    );

    let plans = Arc::new(PlansService::new(
        Arc::clone(&repos.plans),
        Arc::new(PlansTelemetryAdapter {
            auth: Arc::clone(&auth),
            telemetry_repo: Arc::clone(&repos.telemetry),
            readiness_repo: Arc::clone(&repos.readiness),
        }),
        Arc::new(DeterministicPlanGeneratorPort),
        Arc::clone(clock),
    ));

    let escalation_slot: Arc<OnceLock<Arc<CoachService>>> = Arc::new(OnceLock::new());
    let proposals = Arc::new(ProposalsService::new(
        Arc::clone(&repos.proposals),
        Arc::new(ProposalEscalationAdapter {
            coach_slot: Arc::clone(&escalation_slot),
        }),
        Arc::clone(clock),
    ));

    let readiness = Arc::new(ReadinessService::new(
        Arc::clone(&repos.readiness),
        Arc::new(ReadinessTelemetryAdapter {
            auth: Arc::clone(&auth),
            telemetry_repo: Arc::clone(&repos.telemetry),
            proposals: Arc::clone(&proposals),
        }),
        Arc::new(ReadinessTriageAdapter {
            plans_repo: Arc::clone(&repos.plans),
            proposals: Arc::clone(&proposals),
            ai_mode: config.ai_mode,
            clock: Arc::clone(clock),
        }),
        Arc::clone(clock),
    ));

    let coach = build_coach_service(&CoachBuildParams {
        config,
        repos,
        auth: &auth,
        readiness: &readiness,
        telemetry: &telemetry,
        plans: &plans,
        proposals: &proposals,
        clock,
        coach_ai_override,
    });
    let _ = escalation_slot.set(Arc::clone(&coach));

    let sync = Arc::new(build_sync_service(&SyncBuildParams {
        config,
        repos,
        auth_service: &auth,
        proposals_service: &proposals,
        coach_service: &coach,
        provider_factory: &provider_factory,
        clock,
    }));
    CoreServices {
        auth,
        sync,
        telemetry,
        readiness,
        plans,
        proposals,
        coach,
    }
}

struct CoachBuildParams<'a> {
    config: &'a Arc<AppConfig>,
    repos: &'a Repositories,
    auth: &'a Arc<AuthService>,
    readiness: &'a Arc<ReadinessService>,
    telemetry: &'a Arc<TelemetryService>,
    plans: &'a Arc<PlansService>,
    proposals: &'a Arc<ProposalsService>,
    clock: &'a Arc<dyn Clock>,
    coach_ai_override: Option<Arc<dyn CoachAiResolver>>,
}

fn build_coach_service(params: &CoachBuildParams<'_>) -> Arc<CoachService> {
    let resolver: Arc<dyn CoachAiResolver> =
        params
            .coach_ai_override
            .clone()
            .unwrap_or_else(|| match params.config.ai_mode {
                AiMode::Mock => Arc::new(MockCoachAiResolver::new()),
                AiMode::Live => Arc::new(LiveCoachAiResolver {
                    config: Arc::clone(params.config),
                    auth: Arc::clone(params.auth),
                }),
            });
    Arc::new(CoachService::new(
        Arc::clone(&params.repos.coach),
        Arc::new(CoachToolsAdapter {
            auth: Arc::clone(params.auth),
            readiness: Arc::clone(params.readiness),
            telemetry: Arc::clone(params.telemetry),
            plans: Arc::clone(params.plans),
            plans_repo: Arc::clone(&params.repos.plans),
            proposals: Arc::clone(params.proposals),
            clock: Arc::clone(params.clock),
        }),
        resolver,
        Arc::clone(params.clock),
    ))
}

/// Builds the full production or local-dev [`AppState`] wiring all 7 vertical slices.
///
/// # Errors
/// Returns an error if Firestore, identity verifiers, or dev seeding fail during bootstrap.
pub async fn build_app_state(
    config: Arc<AppConfig>,
    shutdown: CancellationToken,
) -> Result<Arc<AppState>, anyhow::Error> {
    build_app_state_inner(config, shutdown, None).await
}

/// Builds [`AppState`] with a caller-supplied [`CoachAiResolver`] while wiring all real
/// cross-slice adapters (including `CoachToolsAdapter` and `TelemetryFitProviderAdapter`).
///
/// # Errors
/// Returns an error if Firestore, identity verifiers, or dev seeding fail during bootstrap.
pub async fn build_app_state_with_coach_ai(
    config: Arc<AppConfig>,
    shutdown: CancellationToken,
    coach_ai_resolver: Arc<dyn CoachAiResolver>,
) -> Result<Arc<AppState>, anyhow::Error> {
    build_app_state_inner(config, shutdown, Some(coach_ai_resolver)).await
}

async fn build_app_state_inner(
    config: Arc<AppConfig>,
    shutdown: CancellationToken,
    coach_ai_override: Option<Arc<dyn CoachAiResolver>>,
) -> Result<Arc<AppState>, anyhow::Error> {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
    let mut key_source =
        InMemoryKeySource::single(config.master_kek_id.clone(), config.master_kek.clone());
    for (kek_id, key) in &config.previous_keks {
        key_source.add_key(kek_id.clone(), Zeroizing::new(**key));
    }
    let crypto: Arc<dyn EnvelopeCrypto> = Arc::new(AesGcmEnvelopeCrypto::new(Arc::new(key_source)));
    let repos = build_repositories(&config)?;
    let services = build_core_services(&config, &repos, &crypto, &clock, coach_ai_override);

    if config.storage_mode == StorageMode::Memory && config.dev_auth_bypass {
        seed_dev_workspace(
            &SeedRepos {
                auth: repos.auth.as_ref(),
                telemetry: repos.telemetry.as_ref(),
                readiness: repos.readiness.as_ref(),
                plans: repos.plans.as_ref(),
                proposals: repos.proposals.as_ref(),
                sync: repos.sync.as_ref(),
                coach: repos.coach.as_ref(),
            },
            clock.as_ref(),
        )
        .await
        .context("failed to seed local dev workspace")?;
    }

    let token_verifier = build_token_verifier(&config)?;
    let cron_oidc_verifier = build_cron_verifier(&config)?;

    Ok(Arc::new(AppState {
        rate_limiter: Arc::new(RateLimiter::new(
            RateLimitConfig::from(config.as_ref()),
            Arc::clone(&clock),
        )),
        config,
        clock,
        started_at: Instant::now(),
        shutdown,
        token_verifier,
        cron_oidc_verifier,
        crypto,
        auth_service: services.auth,
        sync_service: services.sync,
        telemetry_service: services.telemetry,
        readiness_service: services.readiness,
        plans_service: services.plans,
        proposals_service: services.proposals,
        coach_service: services.coach,
        readiness_probe: repos.readiness_probe,
    }))
}

struct Repositories {
    auth: Arc<dyn AuthRepo>,
    telemetry: Arc<dyn TelemetryRepo>,
    readiness: Arc<dyn ReadinessRepo>,
    plans: Arc<dyn PlansRepo>,
    proposals: Arc<dyn ProposalsRepo>,
    sync: Arc<dyn SyncRepo>,
    coach: Arc<dyn CoachRepo>,
    readiness_probe: Arc<dyn ReadinessCheck>,
}

fn build_repositories(config: &AppConfig) -> Result<Repositories, anyhow::Error> {
    match config.storage_mode {
        StorageMode::Memory => {
            let plans_repo: Arc<dyn PlansRepo> = Arc::new(MockPlansRepo::new());
            Ok(Repositories {
                auth: Arc::new(MockAuthRepo::new()),
                telemetry: Arc::new(MockTelemetryRepo::new()),
                readiness: Arc::new(MockReadinessRepo::new()),
                plans: Arc::clone(&plans_repo),
                proposals: Arc::new(MockProposalsRepo::new(plans_repo)),
                sync: Arc::new(MockSyncRepo::new()),
                coach: Arc::new(MockCoachRepo::new()),
                readiness_probe: Arc::new(DefaultReadinessCheck::new()),
            })
        }
        StorageMode::Firestore => {
            let project_id = config
                .gcp_project_id
                .as_deref()
                .context("GCP_PROJECT_ID required for STORAGE_MODE=firestore")?;
            let fs = Arc::new(
                FirestoreClient::from_config(project_id, config.firestore_emulator_host.as_deref())
                    .context("failed to construct Firestore REST client")?,
            );
            Ok(Repositories {
                auth: Arc::new(FirestoreAuthRepo::new(Arc::clone(&fs))),
                telemetry: Arc::new(FirestoreTelemetryRepo::new(Arc::clone(&fs))),
                readiness: Arc::new(FirestoreReadinessRepo::new(Arc::clone(&fs))),
                plans: Arc::new(FirestorePlansRepo::new(Arc::clone(&fs))),
                proposals: Arc::new(FirestoreProposalsRepo::new(Arc::clone(&fs))),
                sync: Arc::new(FirestoreSyncRepo::new(Arc::clone(&fs))),
                coach: Arc::new(FirestoreCoachRepo::new(Arc::clone(&fs))),
                readiness_probe: Arc::new(DefaultReadinessCheck::with_firestore(fs)),
            })
        }
    }
}

type SyncAiWiring = (
    Option<Arc<dyn SystemOneClient>>,
    Option<Arc<dyn SyncAiResolver>>,
);

struct SyncBuildParams<'a> {
    config: &'a AppConfig,
    repos: &'a Repositories,
    auth_service: &'a Arc<AuthService>,
    proposals_service: &'a Arc<ProposalsService>,
    coach_service: &'a Arc<CoachService>,
    provider_factory: &'a Arc<dyn ProviderFactory>,
    clock: &'a Arc<dyn Clock>,
}

fn build_provider_factory(config: &AppConfig, clock: &Arc<dyn Clock>) -> Arc<dyn ProviderFactory> {
    match config.provider_mode {
        ProviderMode::Mock => Arc::new(MockProviderFactory::new(Arc::new(
            MockHealthDataProvider::new(Arc::clone(clock)),
        ))),
        ProviderMode::Garmin => {
            let allow_loopback = config.app_env == AppEnv::Local;
            let base_url = if allow_loopback
                && config.garmin_base_url.as_str() != GarminRegion::Global.api_base_url()
            {
                Some(config.garmin_base_url.as_str().to_owned())
            } else {
                None
            };
            Arc::new(GarminProviderFactory::new(
                Arc::clone(clock),
                GarminClientConfig {
                    base_url,
                    allow_loopback_http: allow_loopback,
                    ..GarminClientConfig::default()
                },
            ))
        }
    }
}

fn build_sync_service(params: &SyncBuildParams<'_>) -> SyncService {
    let SyncBuildParams {
        config,
        repos,
        auth_service,
        proposals_service,
        coach_service,
        provider_factory,
        clock,
    } = *params;

    let (system_one, ai_resolver): SyncAiWiring = match config.ai_mode {
        AiMode::Mock => (Some(Arc::new(MockSystemOneClient::new())), None),
        AiMode::Live => (
            None,
            Some(Arc::new(LiveSyncAiResolver {
                config: Arc::new(config.clone()),
                auth: Arc::clone(auth_service),
            })),
        ),
    };

    let mut service = SyncService::new(SyncServiceDeps {
        repo: Arc::clone(&repos.sync),
        telemetry_repo: Arc::clone(&repos.telemetry),
        user_dir: Arc::new(SyncUserDirAdapter {
            auth: Arc::clone(auth_service),
        }),
        provider_factory: Arc::clone(provider_factory),
        provider_mode: config.provider_mode,
        ai_mode: config.ai_mode,
        system_one,
        clock: Arc::clone(clock),
    })
    .with_cron_time_budget(Duration::from_secs(
        config
            .request_timeout_secs
            .saturating_sub(CRON_TIME_BUDGET_MARGIN_SECS),
    ))
    .with_readiness_port(Arc::new(SyncReadinessAdapter {
        readiness_repo: Arc::clone(&repos.readiness),
    }))
    .with_proposal_sink(Arc::new(SyncProposalSinkAdapter {
        proposals: Arc::clone(proposals_service),
    }))
    .with_usage_sink(Arc::new(SyncUsageSinkAdapter {
        coach: Arc::clone(coach_service),
        clock: Arc::clone(clock),
    }))
    .with_workouts_port(Arc::new(SyncWorkoutsAdapter {
        plans_repo: Arc::clone(&repos.plans),
        telemetry_repo: Arc::clone(&repos.telemetry),
        clock: Arc::clone(clock),
    }));
    if let Some(resolver) = ai_resolver {
        service = service.with_ai_resolver(resolver);
    }
    service
}

struct LiveSyncAiResolver {
    config: Arc<AppConfig>,
    auth: Arc<AuthService>,
}

impl LiveSyncAiResolver {
    async fn resolve_key(
        &self,
        uid: &UserId,
        provider: ProviderId,
        env_fallback: Option<&Zeroizing<String>>,
    ) -> Option<Zeroizing<String>> {
        if let Ok(Some((secret, _))) = self.auth.decrypt_secret_plaintext(uid, provider).await {
            return Some(secret);
        }
        env_fallback.cloned()
    }
}

#[async_trait]
impl SyncAiResolver for LiveSyncAiResolver {
    async fn resolve_system_one(
        &self,
        uid: &UserId,
    ) -> Result<Option<(Arc<dyn SystemOneClient>, String)>, SyncError> {
        let allow_loopback = self.config.app_env == AppEnv::Local;
        if let Some(jev_key) = self
            .resolve_key(
                uid,
                ProviderId::TypesafeJev,
                self.config.default_jev_api_key.as_ref(),
            )
            .await
            && let Ok(mut cfg) = JevClientConfig::new(jev_key.as_str())
        {
            cfg.base_url = self.config.jev_base_url.clone();
            cfg.allow_loopback_http = allow_loopback;
            if let Ok(client) = JevClient::new(&cfg) {
                return Ok(Some((Arc::new(client), DEFAULT_JEV_MODEL.to_owned())));
            }
        }

        let user = self.auth.get_user_by_uid(uid).await.ok().flatten();
        let pref = user.as_ref().map_or(LlmProviderPreference::Auto, |u| {
            u.settings.llm_provider_preference
        });
        let gemini_key = self
            .resolve_key(
                uid,
                ProviderId::Gemini,
                self.config.default_gemini_api_key.as_ref(),
            )
            .await;
        let openrouter_key = self
            .resolve_key(
                uid,
                ProviderId::Openrouter,
                self.config.default_openrouter_api_key.as_ref(),
            )
            .await;

        let Ok(triage_route) = select_llm_route(&LlmRouteRequest {
            role: AiRoutingRole::FallbackTriage,
            has_gemini: gemini_key.is_some(),
            has_openrouter: openrouter_key.is_some(),
            config: &self.config,
            user_pref: pref,
            user_model_override: None,
        }) else {
            return Ok(None);
        };
        let Ok(llm) = build_llm_provider(
            &self.config,
            &triage_route,
            gemini_key.as_ref(),
            openrouter_key.as_ref(),
        ) else {
            return Ok(None);
        };
        let fallback = LlmFallbackSystemOne::new(llm).with_model(triage_route.model.clone());
        Ok(Some((Arc::new(fallback), triage_route.model)))
    }
}

fn build_token_verifier(config: &AppConfig) -> Result<Arc<dyn TokenVerifier>, anyhow::Error> {
    if config.dev_auth_bypass {
        Ok(Arc::new(DevBypassVerifier::new(
            config.app_env,
            config.dev_auth_bypass,
        )?))
    } else {
        let project_id = config
            .firebase_project_id
            .clone()
            .context("FIREBASE_PROJECT_ID required when DEV_AUTH_BYPASS=false")?;
        Ok(Arc::new(FirebaseJwksVerifier::new(
            config.app_env,
            project_id,
            config.allowed_emails.clone(),
            config.firebase_auth_emulator_host.as_deref(),
        )?))
    }
}

fn build_cron_verifier(config: &AppConfig) -> Result<Arc<dyn CronOidcVerifier>, anyhow::Error> {
    match (
        config.cron_oidc_audience.as_deref(),
        config.cron_service_account_email.as_deref(),
    ) {
        (Some(aud), Some(email)) => Ok(Arc::new(GoogleOidcVerifier::new(aud.to_owned(), email)?)),
        _ => Ok(Arc::new(RejectAllCronVerifier)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn test_live_config_with(
        gemini_key: Option<&str>,
        openrouter_key: Option<&str>,
        extras: &[(&str, &str)],
    ) -> Arc<AppConfig> {
        let mut vars = BTreeMap::new();
        vars.insert("APP_ENV".to_owned(), "local".to_owned());
        vars.insert("DEV_AUTH_BYPASS".to_owned(), "true".to_owned());
        vars.insert("AI_MODE".to_owned(), "live".to_owned());
        if let Some(key) = gemini_key {
            vars.insert("DEFAULT_GEMINI_API_KEY".to_owned(), key.to_owned());
        }
        if let Some(key) = openrouter_key {
            vars.insert("DEFAULT_OPENROUTER_API_KEY".to_owned(), key.to_owned());
        }
        for (k, v) in extras {
            vars.insert((*k).to_owned(), (*v).to_owned());
        }
        Arc::new(AppConfig::from_map(&vars).unwrap())
    }

    fn test_auth_service(config: &AppConfig) -> Arc<AuthService> {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
        let key_source =
            InMemoryKeySource::single(config.master_kek_id.clone(), config.master_kek.clone());
        let crypto: Arc<dyn EnvelopeCrypto> =
            Arc::new(AesGcmEnvelopeCrypto::new(Arc::new(key_source)));
        Arc::new(AuthService::new(AuthServiceDeps {
            repo: Arc::new(MockAuthRepo::new()),
            crypto,
            clock,
            dev_bypass_enabled: config.dev_auth_bypass,
            firebase_project_id: config.firebase_project_id.clone(),
            provider_mode: config.provider_mode,
            ai_mode: config.ai_mode,
        }))
    }

    #[tokio::test]
    async fn test_live_sync_resolver_returns_none_without_keys_never_mock() {
        let config = test_live_config_with(None, None, &[]);
        let auth = test_auth_service(&config);
        let resolver = LiveSyncAiResolver { config, auth };
        let uid = UserId::new("athlete-no-keys").unwrap();
        let client_opt = resolver.resolve_system_one(&uid).await.unwrap();
        assert!(client_opt.is_none());
    }

    #[tokio::test]
    async fn test_live_sync_resolver_falls_back_to_default_openrouter_key() {
        let config = test_live_config_with(None, Some("sk-or-test-key-123456"), &[]);
        let auth = test_auth_service(&config);
        let resolver = LiveSyncAiResolver { config, auth };
        let uid = UserId::new("athlete-or-fallback").unwrap();
        let (client, model) = resolver
            .resolve_system_one(&uid)
            .await
            .unwrap()
            .expect("expected OpenRouter fallback client");
        assert_eq!(client.decision_layer(), DecisionLayer::LlmFallback);
        assert_eq!(model, DEFAULT_OPENROUTER_MODEL);
    }

    #[tokio::test]
    async fn test_live_coach_resolver_dual_keys_routes_gemini_planning_and_deepseek_chat() {
        let config = test_live_config_with(
            Some("gm-test-key-123456"),
            Some("sk-or-test-key-123456"),
            &[],
        );
        let auth = test_auth_service(&config);
        let resolver = LiveCoachAiResolver { config, auth };
        let uid = UserId::new("athlete-dual").unwrap();
        let ai = resolver
            .resolve(&uid, &CoachUserContext::default())
            .await
            .unwrap();

        assert_eq!(ai.planning_llm.provider_name(), "gemini");
        assert_eq!(ai.planning_llm_model.as_deref(), Some(DEFAULT_GEMINI_MODEL));
        assert_eq!(ai.chat_llm.provider_name(), "openrouter");
        assert_eq!(
            ai.chat_llm_model.as_deref(),
            Some(DEFAULT_OPENROUTER_CHAT_MODEL)
        );
        assert_eq!(ai.decision_layer, DecisionLayer::LlmFallback);
        assert_eq!(ai.system_one_model, DEFAULT_OPENROUTER_TRIAGE_MODEL);
    }

    #[tokio::test]
    async fn test_live_coach_resolver_openrouter_only_uses_helium_plan_and_deepseek_chat() {
        let config = test_live_config_with(None, Some("sk-or-test-key-123456"), &[]);
        let auth = test_auth_service(&config);
        let resolver = LiveCoachAiResolver { config, auth };
        let uid = UserId::new("athlete-or-only").unwrap();
        let ai = resolver
            .resolve(&uid, &CoachUserContext::default())
            .await
            .unwrap();

        assert_eq!(ai.planning_llm.provider_name(), "openrouter");
        assert_eq!(
            ai.planning_llm_model.as_deref(),
            Some(DEFAULT_OPENROUTER_PLANNING_MODEL)
        );
        assert_eq!(ai.chat_llm.provider_name(), "openrouter");
        assert_eq!(
            ai.chat_llm_model.as_deref(),
            Some(DEFAULT_OPENROUTER_CHAT_MODEL)
        );
        assert_eq!(ai.system_one_model, DEFAULT_OPENROUTER_TRIAGE_MODEL);
    }

    #[tokio::test]
    async fn test_live_coach_resolver_gemini_only_uses_helium_and_flash_lite_triage() {
        let config = test_live_config_with(Some("gm-test-key-123456"), None, &[]);
        let auth = test_auth_service(&config);
        let resolver = LiveCoachAiResolver { config, auth };
        let uid = UserId::new("athlete-gm-only").unwrap();
        let ai = resolver
            .resolve(&uid, &CoachUserContext::default())
            .await
            .unwrap();

        assert_eq!(ai.planning_llm.provider_name(), "gemini");
        assert_eq!(ai.planning_llm_model.as_deref(), Some(DEFAULT_GEMINI_MODEL));
        assert_eq!(ai.chat_llm.provider_name(), "gemini");
        assert_eq!(ai.chat_llm_model.as_deref(), Some(DEFAULT_GEMINI_MODEL));
        assert_eq!(ai.decision_layer, DecisionLayer::LlmFallback);
        assert_eq!(ai.system_one_model, DEFAULT_GEMINI_TRIAGE_MODEL);
    }

    #[tokio::test]
    async fn test_live_resolvers_honor_role_env_overrides_and_user_override() {
        let config = test_live_config_with(
            Some("gm-test-key-123456"),
            Some("sk-or-test-key-123456"),
            &[
                ("AI_PLANNING_MODEL", "gemini-4-neon"),
                ("AI_CHAT_MODEL", "minimax/minimax-m3.1-flash"),
                ("AI_FALLBACK_TRIAGE_MODEL", "qwen/qwen4-35b"),
            ],
        );
        let auth = test_auth_service(&config);
        let coach_resolver = LiveCoachAiResolver {
            config: Arc::clone(&config),
            auth: Arc::clone(&auth),
        };
        let sync_resolver = LiveSyncAiResolver { config, auth };
        let uid = UserId::new("athlete-overrides").unwrap();

        let resolved = coach_resolver
            .resolve(&uid, &CoachUserContext::default())
            .await
            .unwrap();
        assert_eq!(resolved.planning_llm.provider_name(), "gemini");
        assert_eq!(
            resolved.planning_llm_model.as_deref(),
            Some("gemini-4-neon")
        );
        assert_eq!(resolved.chat_llm.provider_name(), "openrouter");
        assert_eq!(
            resolved.chat_llm_model.as_deref(),
            Some("minimax/minimax-m3.1-flash")
        );
        assert_eq!(resolved.system_one_model, "qwen/qwen4-35b");

        let (_, sync_model) = sync_resolver
            .resolve_system_one(&uid)
            .await
            .unwrap()
            .expect("expected sync fallback");
        assert_eq!(sync_model, "qwen/qwen4-35b");

        let user_override_ctx = CoachUserContext {
            llm_model_override: Some("anthropic/claude-haiku-5".to_owned()),
            ..CoachUserContext::default()
        };
        let user_resolved = coach_resolver
            .resolve(&uid, &user_override_ctx)
            .await
            .unwrap();
        assert_eq!(user_resolved.planning_llm.provider_name(), "openrouter");
        assert_eq!(
            user_resolved.planning_llm_model.as_deref(),
            Some("anthropic/claude-haiku-5")
        );
        assert_eq!(user_resolved.chat_llm.provider_name(), "openrouter");
        assert_eq!(
            user_resolved.chat_llm_model.as_deref(),
            Some("anthropic/claude-haiku-5")
        );
        assert_eq!(user_resolved.system_one_model, "qwen/qwen4-35b");
    }

    #[tokio::test]
    async fn test_live_coach_resolver_rejects_vendor_model_without_openrouter_key() {
        let config = test_live_config_with(
            Some("gm-test-key-123456"),
            None,
            &[("AI_CHAT_MODEL", "minimax/minimax-m3.1-flash")],
        );
        let auth = test_auth_service(&config);
        let resolver = LiveCoachAiResolver { config, auth };
        let uid = UserId::new("athlete-gm-only-bad-override").unwrap();
        let err = resolver
            .resolve(&uid, &CoachUserContext::default())
            .await
            .err()
            .expect("expected error when vendor-prefixed model has no OpenRouter key");
        assert!(matches!(err, CoachError::Upstream(_)));
    }
}

#[cfg(test)]
#[path = "integration_test.rs"]
mod extra_tests;
