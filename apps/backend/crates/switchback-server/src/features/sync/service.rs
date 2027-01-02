//! Synchronous bounded sync orchestration service for manual and scheduled runs.
//!
//! Executes strictly inside the HTTP request lifecycle (Cloud Run `min=0` safety — zero detached
//! post-response `tokio::spawn` tasks).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use switchback_ai::{SystemOneClient, evaluate_sync_triage};
use switchback_domain::{
    Clock, GarminRegion, PhysioZones, PlannedWorkout, ProviderId, RecommendedAction,
    RecoverySensitivity, SyncCounts, SyncJob, SyncJobId, SyncStatus, SyncTrigger, UserId,
};
use switchback_engine::{
    DailyLoadPoint, FitImportContext, MatchConfig, ReadinessEvaluation, ReadinessInput,
    build_benchmark_snapshots, build_readiness_snapshot, compute_load_series, default_hr_zones,
    default_power_zones, derive_cycling_benchmarks, derive_general_health_benchmarks,
    derive_running_benchmarks, derive_swimming_benchmarks, evaluate_readiness,
    match_activities_to_workouts, parse_fit_or_zip,
};
use switchback_providers::{
    ActivitySearchQuery, HealthDataProvider, ProviderCredentials, ProviderFactory,
};
use uuid::Uuid;

use crate::config::{AiMode, ProviderMode};
use crate::features::sync::error::SyncError;
use crate::features::sync::logic;
use crate::features::sync::models::{
    SyncHistoryQuery, SyncHistoryResponse, SyncJobResponse, SyncJobSummary, SyncStatusResponse,
    SyncTriageSummaryDto, TriggerSyncRequest,
};
use crate::features::sync::repo::{
    NoopProposalSink, NoopSyncReadinessPort, NoopUsageSink, NoopWorkoutsPort, SyncAiResolver,
    SyncProposalSink, SyncReadinessPort, SyncRepo, SyncUsageDelta, SyncUsageSink,
    SyncUserDirectory, SyncWorkoutsPort,
};
use crate::features::telemetry::TelemetryRepo;

const MAX_SYNC_ACTIVITIES: usize = 300;
const MAX_FIT_PARSES_PER_SYNC: usize = 10;
const DEFAULT_CRON_TIME_BUDGET_SECS: u64 = 30;

/// Core constructor dependencies for [`SyncService`].
pub struct SyncServiceDeps {
    /// Sync lock and job audit repository.
    pub repo: Arc<dyn SyncRepo>,
    /// Telemetry repository for wellness, activities, streams, zones, and benchmarks.
    pub telemetry_repo: Arc<dyn TelemetryRepo>,
    /// User directory port for timezone, cron watermarks, and secret decryption.
    pub user_dir: Arc<dyn SyncUserDirectory>,
    /// Health provider factory (`mock` or live Garmin).
    pub provider_factory: Arc<dyn ProviderFactory>,
    /// Active health provider execution mode.
    pub provider_mode: ProviderMode,
    /// Active AI mode (`mock` or `live`).
    pub ai_mode: AiMode,
    /// Optional static Layer 2 System One triage client (used in mock mode or unit tests).
    pub system_one: Option<Arc<dyn SystemOneClient>>,
    /// Deterministic or system UTC clock.
    pub clock: Arc<dyn Clock>,
}

/// Constructor-injected sync orchestrator owning lease locking, provider fetches,
/// deterministic engine recomputation, Layer 2 triage, and proposal emission.
pub struct SyncService {
    repo: Arc<dyn SyncRepo>,
    pub(super) telemetry_repo: Arc<dyn TelemetryRepo>,
    pub(super) user_dir: Arc<dyn SyncUserDirectory>,
    provider_factory: Arc<dyn ProviderFactory>,
    provider_mode: ProviderMode,
    ai_mode: AiMode,
    system_one: Option<Arc<dyn SystemOneClient>>,
    ai_resolver: Option<Arc<dyn SyncAiResolver>>,
    readiness_port: Arc<dyn SyncReadinessPort>,
    pub(super) clock: Arc<dyn Clock>,
    proposal_sink: Arc<dyn SyncProposalSink>,
    usage_sink: Arc<dyn SyncUsageSink>,
    workouts_port: Arc<dyn SyncWorkoutsPort>,
    pub(super) cron_time_budget: std::time::Duration,
}

pub(super) struct SyncPipelineContext {
    pub(super) uid: UserId,
    pub(super) job: SyncJob,
    include_fit_streams: bool,
    pub(super) is_historical: bool,
    sensitivity: RecoverySensitivity,
    region: GarminRegion,
    warnings: Vec<String>,
    usage: SyncUsageDelta,
    triage: Option<SyncTriageSummaryDto>,
}

struct IngestActivitiesInput<'a> {
    provider: &'a dyn HealthDataProvider,
    start_date: NaiveDate,
    end_date: NaiveDate,
    zones: Option<&'a PhysioZones>,
}

struct TriageEmitInput<'a> {
    end_date: NaiveDate,
    eval: &'a ReadinessEvaluation,
    event_penalty: f64,
    today_workouts: &'a [PlannedWorkout],
}

struct TriageCallParams<'a> {
    system_one: &'a dyn SystemOneClient,
    model: &'a str,
    triage_in: &'a switchback_ai::SyncTriageInput,
    eval: &'a ReadinessEvaluation,
}

struct MatchWorkoutsParams<'a> {
    start_date: NaiveDate,
    end_date: NaiveDate,
    activities_hist: &'a [switchback_domain::Activity],
    now: DateTime<Utc>,
}

fn record_sync_jev_usage(ctx: &mut SyncPipelineContext, res: &switchback_ai::SyncTriageResult) {
    ctx.usage.jev_requests += 1;
    ctx.usage.jev_input_tokens += i64::try_from(res.usage.input_tokens).unwrap_or(0);
    ctx.usage.jev_output_tokens += i64::try_from(res.usage.output_tokens).unwrap_or(0);
    let pricing = switchback_ai::pricing_for_model(&res.usage.provider, &res.model);
    ctx.usage.jev_cost_micro_usd += switchback_ai::estimate_cost_micro_usd(
        res.usage.input_tokens,
        res.usage.output_tokens,
        pricing,
    );
    crate::telemetry::record_llm_tokens(
        &res.usage.provider,
        &res.model,
        res.usage.input_tokens,
        res.usage.output_tokens,
    );
}

struct PersistZonesInput<'a> {
    end_date: NaiveDate,
    now: DateTime<Utc>,
    bio_zones: Option<PhysioZones>,
    eval: &'a ReadinessEvaluation,
    wellness: &'a [switchback_domain::DailyWellness],
    activities: &'a [switchback_domain::Activity],
    ctl_delta_28d: Option<f64>,
}

impl SyncService {
    /// Constructs a new [`SyncService`] with no-op proposal, usage, and workout sinks by default.
    #[must_use]
    pub fn new(deps: SyncServiceDeps) -> Self {
        Self {
            repo: deps.repo,
            telemetry_repo: deps.telemetry_repo,
            user_dir: deps.user_dir,
            provider_factory: deps.provider_factory,
            provider_mode: deps.provider_mode,
            ai_mode: deps.ai_mode,
            system_one: deps.system_one,
            ai_resolver: None,
            readiness_port: Arc::new(NoopSyncReadinessPort),
            clock: deps.clock,
            proposal_sink: Arc::new(NoopProposalSink),
            usage_sink: Arc::new(NoopUsageSink),
            workouts_port: Arc::new(NoopWorkoutsPort),
            cron_time_budget: std::time::Duration::from_secs(DEFAULT_CRON_TIME_BUDGET_SECS),
        }
    }

    /// Injects a per-user Layer 2 System One resolver (used in `AI_MODE=live`).
    #[must_use]
    pub fn with_ai_resolver(mut self, resolver: Arc<dyn SyncAiResolver>) -> Self {
        self.ai_resolver = Some(resolver);
        self
    }

    /// Injects the readiness port returning active life events for consistent scoring.
    #[must_use]
    pub fn with_readiness_port(mut self, port: Arc<dyn SyncReadinessPort>) -> Self {
        self.readiness_port = port;
        self
    }

    /// Injects the proposal sink used to emit adaptive plan proposals.
    #[must_use]
    pub fn with_proposal_sink(mut self, sink: Arc<dyn SyncProposalSink>) -> Self {
        self.proposal_sink = sink;
        self
    }

    /// Injects the usage sink recording atomic monthly token and sync counters.
    #[must_use]
    pub fn with_usage_sink(mut self, sink: Arc<dyn SyncUsageSink>) -> Self {
        self.usage_sink = sink;
        self
    }

    /// Injects the workouts port used for activity matching and triage diffs.
    #[must_use]
    pub fn with_workouts_port(mut self, port: Arc<dyn SyncWorkoutsPort>) -> Self {
        self.workouts_port = port;
        self
    }

    /// Overrides the sequential wall-clock budget reserved for cron backfill chip-away chunks.
    #[must_use]
    pub fn with_cron_time_budget(mut self, budget: std::time::Duration) -> Self {
        self.cron_time_budget = budget;
        self
    }

    /// Runs a manual user-triggered sync synchronously inside the request lifecycle.
    ///
    /// # Errors
    /// Returns [`SyncError::Conflict`] if an active lease exists, [`SyncError::Validation`] on
    /// invalid date bounds, or provider/storage errors.
    pub async fn trigger_manual_sync(
        &self,
        uid: &UserId,
        req: &TriggerSyncRequest,
        correlation_id: &str,
    ) -> Result<SyncJobResponse, SyncError> {
        self.run_sync_internal(uid, SyncTrigger::Manual, req, correlation_id)
            .await
    }

    /// Returns current sync lease state, latest job summary, and next scheduled sync instants.
    ///
    /// # Errors
    /// Returns [`SyncError::Storage`] on persistence failure.
    pub async fn get_status(&self, uid: &UserId) -> Result<SyncStatusResponse, SyncError> {
        let now = self.clock.now_utc();
        let user = self.user_dir.get_user(uid).await?;
        let tz_str = user.as_ref().map_or("UTC", |u| u.profile.timezone.as_str());
        let tz = logic::parse_user_tz(tz_str);
        let morning = user
            .as_ref()
            .map_or("04:00", |u| u.settings.morning_sync_time.as_str());
        let evening = user
            .as_ref()
            .map_or("20:00", |u| u.settings.evening_sync_time.as_str());
        let (next_morning_sync_at, next_evening_sync_at) =
            logic::next_sync_instants(now, tz, morning, evening);

        let lock = self.repo.get_lock(uid).await?;
        let is_running = lock.is_some_and(|l| l.lease_expires_at > now);
        let (latest_jobs, _, _, _) = self.repo.list_jobs(uid, 50, None).await?;
        let last_job = latest_jobs.first().map(SyncJobSummary::from);
        let last_ok = self.repo.get_last_successful_job(uid).await?;
        let last_synced_date = resolve_last_synced_date(&latest_jobs, last_ok.as_ref());
        let provider_connected = match self.provider_mode {
            ProviderMode::Mock => true,
            ProviderMode::Garmin => user.as_ref().is_some_and(|u| {
                u.providers
                    .get(&ProviderId::GarminPersonalApi)
                    .is_some_and(|m| m.configured)
            }),
        };

        Ok(SyncStatusResponse {
            is_running,
            provider: self.provider_name().to_owned(),
            provider_mode: self.provider_mode.as_str().to_owned(),
            provider_connected,
            last_job,
            last_successful_sync_at: last_ok.as_ref().and_then(|j| j.completed_at),
            last_synced_date,
            next_morning_sync_at,
            next_evening_sync_at,
            timezone: tz.name().to_owned(),
            backfill: user.and_then(|u| u.backfill),
        })
    }

    /// Returns paginated sync job history ordered newest first.
    ///
    /// # Errors
    /// Returns [`SyncError::BadRequest`] on invalid cursor or storage error.
    pub async fn get_history(
        &self,
        uid: &UserId,
        query: &SyncHistoryQuery,
    ) -> Result<SyncHistoryResponse, SyncError> {
        let limit = usize::try_from(query.limit.unwrap_or(20))
            .unwrap_or(20)
            .clamp(1, 100);
        let cursor = query
            .cursor
            .as_deref()
            .map(logic::decode_job_cursor)
            .transpose()?;
        let (jobs, next_cur, has_more, total_count) =
            self.repo.list_jobs(uid, limit, cursor.as_ref()).await?;
        Ok(SyncHistoryResponse {
            items: jobs.iter().map(SyncJobSummary::from).collect(),
            next_cursor: next_cur.as_ref().map(logic::encode_job_cursor),
            has_more,
            total_count,
        })
    }

    /// Returns full detail for a single sync job owned by `uid`.
    ///
    /// # Errors
    /// Returns [`SyncError::NotFound`] if missing or owned by another user.
    pub async fn get_job(
        &self,
        uid: &UserId,
        raw_job_id: &str,
    ) -> Result<SyncJobResponse, SyncError> {
        let job_id = SyncJobId::new(raw_job_id)
            .map_err(|_| SyncError::NotFound("Sync job not found.".to_owned()))?;
        let (job, triage) = self
            .repo
            .get_job(uid, &job_id)
            .await?
            .ok_or_else(|| SyncError::NotFound("Sync job not found.".to_owned()))?;
        Ok(SyncJobResponse::from_job(&job, triage))
    }

    async fn resolve_manual_backfill_days(
        &self,
        uid: &UserId,
        today: NaiveDate,
        correlation_id: &str,
    ) -> u32 {
        let lookback_start =
            today - Duration::days(i64::from(logic::INITIAL_SYNC_BACKFILL_DAYS) - 1);
        match self
            .telemetry_repo
            .list_wellness(uid, lookback_start, today)
            .await
        {
            Ok(days) if days.len() < logic::MIN_BASELINE_WELLNESS_DAYS => {
                tracing::info!(
                    uid = %uid,
                    correlationId = %correlation_id,
                    existing_wellness_days = days.len(),
                    backfill_days = logic::INITIAL_SYNC_BACKFILL_DAYS,
                    "expanding initial manual sync backfill to build 28d baseline"
                );
                logic::INITIAL_SYNC_BACKFILL_DAYS
            }
            Ok(_) => logic::DEFAULT_SYNC_BACKFILL_DAYS,
            Err(err) => {
                tracing::warn!(
                    uid = %uid,
                    correlationId = %correlation_id,
                    error = %err,
                    "failed checking wellness baseline depth; falling back to default 7d backfill"
                );
                logic::DEFAULT_SYNC_BACKFILL_DAYS
            }
        }
    }

    pub(super) async fn run_sync_internal(
        &self,
        uid: &UserId,
        trigger: SyncTrigger,
        req: &TriggerSyncRequest,
        correlation_id: &str,
    ) -> Result<SyncJobResponse, SyncError> {
        let timer = Instant::now();
        let now = self.clock.now_utc();
        let user = self.user_dir.get_user(uid).await?;
        let tz = user.as_ref().map_or(chrono_tz::Tz::UTC, |u| {
            logic::parse_user_tz(&u.profile.timezone)
        });
        let sensitivity = user.as_ref().map_or(RecoverySensitivity::Balanced, |u| {
            u.settings.recovery_sensitivity
        });
        let region = user
            .as_ref()
            .map_or(GarminRegion::Global, |u| u.settings.garmin_region);
        let today = self.clock.today_in_tz(tz);
        let (start_date, end_date) = self
            .resolve_sync_window(&SyncWindowParams {
                uid,
                trigger,
                req,
                today,
                correlation_id,
            })
            .await?;
        let is_historical = logic::is_historical_sync(req.historical_backfill, end_date, today);
        let include_fit_streams = logic::effective_include_fit_streams(
            req.include_fit_streams,
            is_historical,
            end_date,
            today,
        );

        let job_id = SyncJobId::new(Uuid::new_v4().to_string())
            .map_err(|err| SyncError::Internal(anyhow::anyhow!("invalid job id: {err}")))?;
        tracing::info!(
            uid = %uid,
            job_id = %job_id,
            correlationId = %correlation_id,
            operation = "sync",
            trigger = trigger_metric_label(trigger),
            start_date = %start_date,
            end_date = %end_date,
            is_historical,
            include_fit_streams,
            "starting sync job"
        );
        let job = SyncJob {
            id: job_id,
            trigger,
            provider: self.provider_name().to_owned(),
            status: SyncStatus::Running,
            started_at: now,
            completed_at: None,
            duration_ms: None,
            start_date,
            end_date,
            counts: SyncCounts::default(),
            warnings: Vec::new(),
            error_message: None,
            correlation_id: correlation_id.to_owned(),
        };

        let acquired = self
            .repo
            .acquire_lease_and_start_job(uid, &job, logic::LEASE_TTL_SECS)
            .await?;
        if !acquired {
            return Err(SyncError::Conflict(
                "A sync job is already running for this user.".to_owned(),
            ));
        }

        let mut ctx = SyncPipelineContext {
            uid: uid.clone(),
            job,
            include_fit_streams,
            is_historical,
            sensitivity,
            region,
            warnings: Vec::new(),
            usage: SyncUsageDelta {
                is_cron: trigger != SyncTrigger::Manual,
                ..SyncUsageDelta::default()
            },
            triage: None,
        };

        let outcome = self.execute_pipeline(&mut ctx).await;
        ctx.job.completed_at = Some(self.clock.now_utc());
        ctx.job.duration_ms = Some(i64::try_from(timer.elapsed().as_millis()).unwrap_or(i64::MAX));
        ctx.job.warnings = std::mem::take(&mut ctx.warnings);
        self.finalize_sync_job(ctx, trigger, outcome).await
    }

    async fn resolve_sync_window(
        &self,
        params: &SyncWindowParams<'_>,
    ) -> Result<(NaiveDate, NaiveDate), SyncError> {
        let needs_auto_backfill = params.trigger == SyncTrigger::Manual
            && params.req.start_date.is_none()
            && params.req.end_date.is_none()
            && params.req.backfill_days.is_none();
        if needs_auto_backfill {
            let backfill_days = self
                .resolve_manual_backfill_days(params.uid, params.today, params.correlation_id)
                .await;
            let expanded = TriggerSyncRequest {
                backfill_days: Some(backfill_days),
                ..params.req.clone()
            };
            logic::resolve_sync_date_range(&expanded, params.today)
        } else {
            logic::resolve_sync_date_range(params.req, params.today)
        }
    }

    async fn finalize_sync_job(
        &self,
        ctx: SyncPipelineContext,
        trigger: SyncTrigger,
        outcome: Result<(), SyncError>,
    ) -> Result<SyncJobResponse, SyncError> {
        match outcome {
            Ok(()) => self.finalize_sync_ok(ctx, trigger).await,
            Err(err) => self.finalize_sync_err(ctx, trigger, err).await,
        }
    }

    async fn finalize_sync_ok(
        &self,
        mut ctx: SyncPipelineContext,
        trigger: SyncTrigger,
    ) -> Result<SyncJobResponse, SyncError> {
        ctx.job.status = if ctx.job.warnings.is_empty() {
            SyncStatus::Completed
        } else {
            SyncStatus::Partial
        };
        let status_label = sync_status_label(ctx.job.status);
        crate::telemetry::record_sync_job(
            trigger_metric_label(trigger),
            status_label,
            self.provider_mode.as_str(),
        );
        if let Err(err) = self.usage_sink.record_sync_usage(&ctx.uid, ctx.usage).await {
            tracing::warn!(uid = %ctx.uid, error = %err, "failed recording sync usage");
        }
        let completed_at = ctx.job.completed_at.unwrap_or_else(|| self.clock.now_utc());
        self.maybe_advance_backfill_state(&ctx, completed_at).await;
        self.repo
            .release_lease_and_finalize_job(&ctx.uid, &ctx.job, ctx.triage.as_ref())
            .await?;
        log_sync_finished(&ctx, status_label);
        Ok(SyncJobResponse::from_job(&ctx.job, ctx.triage))
    }

    async fn finalize_sync_err(
        &self,
        mut ctx: SyncPipelineContext,
        trigger: SyncTrigger,
        err: SyncError,
    ) -> Result<SyncJobResponse, SyncError> {
        ctx.job.status = SyncStatus::Failed;
        ctx.job.error_message = Some(sanitize_error_summary(&err));
        crate::telemetry::record_sync_job(
            trigger_metric_label(trigger),
            "failed",
            self.provider_mode.as_str(),
        );
        tracing::warn!(
            uid = %ctx.uid,
            job_id = %ctx.job.id,
            correlationId = %ctx.job.correlation_id,
            operation = "sync",
            duration_ms = ctx.job.duration_ms.unwrap_or(0),
            error = %err,
            "sync job failed"
        );
        let _ = self
            .repo
            .release_lease_and_finalize_job(&ctx.uid, &ctx.job, ctx.triage.as_ref())
            .await;
        Err(err)
    }

    async fn execute_pipeline(&self, ctx: &mut SyncPipelineContext) -> Result<(), SyncError> {
        let provider = self.build_provider(&ctx.uid, ctx.region).await?;
        let start_date = ctx.job.start_date;
        let end_date = ctx.job.end_date;

        self.ingest_wellness(ctx, provider.as_ref(), start_date, end_date)
            .await?;
        let bio_zones = if ctx.is_historical {
            if ctx.include_fit_streams {
                self.telemetry_repo
                    .get_physio_zones(&ctx.uid)
                    .await
                    .ok()
                    .flatten()
            } else {
                None
            }
        } else {
            self.ingest_biometrics(ctx, provider.as_ref(), end_date)
                .await
        };
        self.ingest_activities_and_streams(
            ctx,
            &IngestActivitiesInput {
                provider: provider.as_ref(),
                start_date,
                end_date,
                zones: bio_zones.as_ref(),
            },
        )
        .await?;

        if ctx.is_historical {
            return Ok(());
        }

        let (eval, event_penalty, today_workouts) = self
            .recompute_engine_and_match(ctx, start_date, end_date, bio_zones)
            .await?;
        self.run_triage_and_emit_proposal(
            ctx,
            &TriageEmitInput {
                end_date,
                eval: &eval,
                event_penalty,
                today_workouts: &today_workouts,
            },
        )
        .await;
        Ok(())
    }

    async fn build_provider(
        &self,
        uid: &UserId,
        default_region: GarminRegion,
    ) -> Result<Arc<dyn HealthDataProvider>, SyncError> {
        let creds = match self.provider_mode {
            ProviderMode::Mock => ProviderCredentials::new("mock-local-token", default_region),
            ProviderMode::Garmin => {
                let decrypted = self
                    .user_dir
                    .decrypt_key(uid, ProviderId::GarminPersonalApi)
                    .await?;
                let Some((api_key, stored_region)) = decrypted else {
                    return Err(SyncError::BadRequest(
                        "Garmin Personal API token is not configured in Settings.".to_owned(),
                    ));
                };
                ProviderCredentials::new(api_key.as_str(), stored_region.unwrap_or(default_region))
            }
        };
        Ok(self.provider_factory.create_provider(creds)?)
    }

    async fn ingest_wellness(
        &self,
        ctx: &mut SyncPipelineContext,
        provider: &dyn HealthDataProvider,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<(), SyncError> {
        ctx.usage.provider_requests += 1;
        let days = provider.sync_wellness(start_date, end_date).await?;
        for day in &days {
            self.telemetry_repo
                .upsert_wellness_partial(&ctx.uid, day)
                .await
                .map_err(|e| SyncError::Internal(anyhow::anyhow!("wellness upsert failed: {e}")))?;
            ctx.job.counts.wellness_days_upserted += 1;
        }
        Ok(())
    }

    async fn ingest_biometrics(
        &self,
        ctx: &mut SyncPipelineContext,
        provider: &dyn HealthDataProvider,
        end_date: NaiveDate,
    ) -> Option<PhysioZones> {
        ctx.usage.provider_requests += 1;
        match provider.fetch_biometrics(end_date).await {
            Ok(bio) => {
                let existing = self
                    .telemetry_repo
                    .get_physio_zones(&ctx.uid)
                    .await
                    .ok()
                    .flatten();
                let hr_zones = if bio.hr_zones.is_empty() {
                    existing
                        .as_ref()
                        .map_or_else(|| default_hr_zones(190), |z| z.hr_zones.clone())
                } else {
                    bio.hr_zones
                };
                Some(PhysioZones {
                    as_of_date: bio.as_of_date,
                    weight_kg: bio
                        .weight_kg
                        .or_else(|| existing.as_ref().and_then(|z| z.weight_kg)),
                    vo2_max_running: bio
                        .vo2_max_running
                        .or_else(|| existing.as_ref().and_then(|z| z.vo2_max_running)),
                    vo2_max_cycling: bio
                        .vo2_max_cycling
                        .or_else(|| existing.as_ref().and_then(|z| z.vo2_max_cycling)),
                    fitness_age: bio
                        .fitness_age
                        .or_else(|| existing.as_ref().and_then(|z| z.fitness_age)),
                    resting_hr_bpm: existing.as_ref().and_then(|z| z.resting_hr_bpm),
                    resting_hr_baseline_30d: existing
                        .as_ref()
                        .and_then(|z| z.resting_hr_baseline_30d),
                    hrv_baseline_7d_ms: existing.as_ref().and_then(|z| z.hrv_baseline_7d_ms),
                    hrv_baseline_30d_ms: existing.as_ref().and_then(|z| z.hrv_baseline_30d_ms),
                    estimated_ftp_watts: existing.as_ref().and_then(|z| z.estimated_ftp_watts),
                    estimated_ftp_w_per_kg: existing
                        .as_ref()
                        .and_then(|z| z.estimated_ftp_w_per_kg),
                    critical_swim_speed_sec_per_100m: existing
                        .as_ref()
                        .and_then(|z| z.critical_swim_speed_sec_per_100m),
                    hr_zones,
                    power_zones: existing.map_or_else(Vec::new, |z| z.power_zones),
                    updated_at: self.clock.now_utc(),
                })
            }
            Err(err) => {
                tracing::warn!(error = %err, "biometrics fetch skipped during sync");
                ctx.warnings.push(format!(
                    "Biometrics fetch skipped: {}",
                    sanitize_provider_warning(&err)
                ));
                None
            }
        }
    }

    async fn ingest_activities_and_streams(
        &self,
        ctx: &mut SyncPipelineContext,
        input: &IngestActivitiesInput<'_>,
    ) -> Result<(), SyncError> {
        let IngestActivitiesInput {
            provider,
            start_date,
            end_date,
            zones,
        } = *input;
        let mut all_activities = Vec::new();
        let mut start = 0u32;
        while all_activities.len() < MAX_SYNC_ACTIVITIES {
            ctx.usage.provider_requests += 1;
            let page = provider
                .search_activities(&ActivitySearchQuery {
                    start_date: Some(start_date),
                    end_date: Some(end_date),
                    start,
                    limit: 50,
                    ..ActivitySearchQuery::default()
                })
                .await?;
            let page_len = page.len();
            all_activities.extend(page);
            if page_len < 50 {
                break;
            }
            start = start.saturating_add(50);
        }

        let mut fit_parsed_attempts = 0usize;
        for act in all_activities.into_iter().take(MAX_SYNC_ACTIVITIES) {
            self.telemetry_repo
                .upsert_activity_from_sync(&ctx.uid, &act)
                .await
                .map_err(|e| SyncError::Internal(anyhow::anyhow!("activity upsert failed: {e}")))?;
            ctx.job.counts.activities_upserted += 1;

            if !ctx.include_fit_streams || fit_parsed_attempts >= MAX_FIT_PARSES_PER_SYNC {
                continue;
            }
            let existing = self
                .telemetry_repo
                .get_activity(&ctx.uid, &act.id)
                .await
                .ok()
                .flatten();
            if existing.is_some_and(|e| e.fit_parsed) {
                continue;
            }
            fit_parsed_attempts += 1;
            self.sync_single_fit_stream(ctx, provider, &act, zones)
                .await;
        }
        Ok(())
    }

    async fn sync_single_fit_stream(
        &self,
        ctx: &mut SyncPipelineContext,
        provider: &dyn HealthDataProvider,
        act: &switchback_domain::Activity,
        zones: Option<&PhysioZones>,
    ) {
        ctx.usage.provider_requests += 1;
        let bytes = match provider
            .download_activity_fit_zip(&act.provider_activity_id)
            .await
        {
            Ok(b) => b,
            Err(err) => {
                tracing::warn!(
                    provider_activity_id = %act.provider_activity_id,
                    error = %err,
                    "FIT download skipped during sync"
                );
                ctx.warnings.push(format!(
                    "FIT download skipped for {}: {}",
                    act.provider_activity_id,
                    sanitize_provider_warning(&err)
                ));
                return;
            }
        };
        let now = self.clock.now_utc();
        let fit_ctx = FitImportContext {
            activity_id: act.id.clone(),
            source: act.source,
            provider_activity_id: act.provider_activity_id.clone(),
            name_override: Some(act.name.clone()),
            imported_at: now,
            local_date_override: Some(act.local_date),
            user_hr_zones: zones.map_or_else(Vec::new, |z| z.hr_zones.clone()),
            // ALLOW: FTP fits cleanly in f64.
            #[allow(clippy::cast_precision_loss)]
            ftp_watts: zones.and_then(|z| z.estimated_ftp_watts.map(|w| w as f64)),
            // ALLOW: resting HR fits cleanly in f64.
            #[allow(clippy::cast_precision_loss)]
            resting_hr_bpm: zones.and_then(|z| z.resting_hr_bpm.map(|r| r as f64)),
            // ALLOW: max HR fits cleanly in f64.
            #[allow(clippy::cast_precision_loss)]
            max_hr_bpm: zones.and_then(|z| z.hr_zones.last().map(|hz| hz.max_bpm as f64)),
            threshold_pace_sec_per_km: None,
        };

        let parse_res =
            tokio::task::spawn_blocking(move || parse_fit_or_zip(&bytes, &fit_ctx)).await;
        match parse_res {
            Ok(Ok(parsed)) => {
                if self
                    .telemetry_repo
                    .replace_activity_streams(&ctx.uid, &act.id, &parsed.chunks, now)
                    .await
                    .is_ok()
                {
                    ctx.job.counts.streams_parsed += 1;
                    ctx.usage.fit_files_parsed += 1;
                } else {
                    ctx.warnings
                        .push(format!("Stream persistence failed for {}", act.id));
                }
            }
            Ok(Err(err)) => {
                let sanitized = format!("FIT parse skipped: {err}");
                let _ = self
                    .telemetry_repo
                    .mark_activity_fit_error(&ctx.uid, &act.id, &sanitized, now)
                    .await;
                ctx.warnings.push(sanitized);
            }
            Err(_) => {
                ctx.warnings
                    .push(format!("FIT parser task failed for {}", act.id));
            }
        }
    }

    async fn recompute_engine_and_match(
        &self,
        ctx: &mut SyncPipelineContext,
        start_date: NaiveDate,
        end_date: NaiveDate,
        bio_zones: Option<PhysioZones>,
    ) -> Result<(ReadinessEvaluation, f64, Vec<PlannedWorkout>), SyncError> {
        let now = self.clock.now_utc();
        let hist_start = end_date - Duration::days(90);
        let wellness_hist = self
            .telemetry_repo
            .list_wellness(&ctx.uid, hist_start, end_date)
            .await
            .map_err(|e| {
                SyncError::Internal(anyhow::anyhow!("wellness history read failed: {e}"))
            })?;
        let activities_hist = self
            .telemetry_repo
            .list_all_activities_in_range(&ctx.uid, hist_start, end_date)
            .await
            .map_err(|e| {
                SyncError::Internal(anyhow::anyhow!("activity history read failed: {e}"))
            })?;
        let active_events = self
            .readiness_port
            .list_active_life_events(&ctx.uid, end_date)
            .await
            .unwrap_or_default();
        let event_penalty = switchback_engine::life_event_score_penalty(&active_events);

        let mut daily_tss: BTreeMap<NaiveDate, f64> = BTreeMap::new();
        let mut load_points = Vec::new();
        for act in &activities_hist {
            if let Some(tss) = act.training_load {
                *daily_tss.entry(act.local_date).or_insert(0.0) += tss;
                load_points.push(DailyLoadPoint {
                    date: act.local_date,
                    tss,
                });
            }
        }
        let load_series = compute_load_series(&load_points);
        let latest_load = load_series
            .iter()
            .find(|m| m.date == end_date)
            .or_else(|| load_series.last());
        let eval = evaluate_readiness(&ReadinessInput {
            as_of_date: end_date,
            wellness_history: &wellness_hist,
            load_metrics: latest_load,
            target_sleep_sec: switchback_engine::DEFAULT_TARGET_SLEEP_SEC,
            sensitivity: ctx.sensitivity,
            strength_load_7d: switchback_engine::compute_strength_load_7d(
                &activities_hist,
                end_date,
            ),
        });
        let snapshot = build_readiness_snapshot(&eval, now);
        let total_today_tss = daily_tss.get(&end_date).copied().unwrap_or(0.0);
        self.telemetry_repo
            .update_wellness_readiness(
                &ctx.uid,
                &crate::features::telemetry::UpdateWellnessReadinessInput {
                    date: end_date,
                    total_daily_tss: total_today_tss,
                    readiness: &snapshot,
                    updated_at: now,
                },
            )
            .await
            .map_err(|e| SyncError::Internal(anyhow::anyhow!("readiness update failed: {e}")))?;

        let zones_input = PersistZonesInput {
            end_date,
            now,
            bio_zones,
            eval: &eval,
            wellness: &wellness_hist,
            activities: &activities_hist,
            ctl_delta_28d: latest_load.and_then(|m| m.ctl_delta_28d),
        };
        self.persist_zones_and_benchmarks(ctx, zones_input).await?;

        let today_workouts = self
            .match_and_apply_workouts(
                ctx,
                &MatchWorkoutsParams {
                    start_date,
                    end_date,
                    activities_hist: &activities_hist,
                    now,
                },
            )
            .await;
        Ok((eval, event_penalty, today_workouts))
    }

    async fn match_and_apply_workouts(
        &self,
        ctx: &SyncPipelineContext,
        params: &MatchWorkoutsParams<'_>,
    ) -> Vec<PlannedWorkout> {
        let workouts = self
            .workouts_port
            .list_workouts_in_range(
                &ctx.uid,
                params.start_date - Duration::days(2),
                params.end_date + Duration::days(2),
            )
            .await
            .unwrap_or_default();
        let matches =
            match_activities_to_workouts(params.activities_hist, &workouts, MatchConfig::default());
        if !matches.is_empty() {
            for m in &matches {
                let update = crate::features::telemetry::ActivityMatchUpdate {
                    activity_id: m.activity_id.clone(),
                    plan_id: m.plan_id.clone(),
                    workout_id: m.workout_id.clone(),
                    status: m.status,
                    score: m.score,
                    updated_at: params.now,
                };
                let _ = self
                    .telemetry_repo
                    .update_activity_match(&ctx.uid, &update)
                    .await;
            }
            let _ = self.workouts_port.apply_matches(&ctx.uid, &matches).await;
        }

        workouts
            .into_iter()
            .filter(|w| w.date == params.end_date)
            .collect()
    }

    async fn persist_zones_and_benchmarks(
        &self,
        ctx: &mut SyncPipelineContext,
        input: PersistZonesInput<'_>,
    ) -> Result<(), SyncError> {
        let PersistZonesInput {
            end_date,
            now,
            bio_zones,
            eval,
            wellness,
            activities,
            ctl_delta_28d,
        } = input;
        let existing_zones = self
            .telemetry_repo
            .get_physio_zones(&ctx.uid)
            .await
            .ok()
            .flatten();
        let mut zones = bio_zones.or(existing_zones).unwrap_or_else(|| PhysioZones {
            as_of_date: end_date,
            weight_kg: None,
            vo2_max_running: None,
            vo2_max_cycling: None,
            fitness_age: None,
            resting_hr_bpm: None,
            resting_hr_baseline_30d: None,
            hrv_baseline_7d_ms: None,
            hrv_baseline_30d_ms: None,
            estimated_ftp_watts: None,
            estimated_ftp_w_per_kg: None,
            critical_swim_speed_sec_per_100m: None,
            hr_zones: default_hr_zones(190),
            power_zones: Vec::new(),
            updated_at: now,
        });

        let running = derive_running_benchmarks(activities, ctl_delta_28d);
        let cycling = derive_cycling_benchmarks(&[], zones.weight_kg);
        let swimming =
            derive_swimming_benchmarks(zones.critical_swim_speed_sec_per_100m, activities);
        let vo2_pts: Vec<(NaiveDate, f64)> = wellness
            .iter()
            .filter_map(|w| {
                w.vo2_max
                    .and_then(|v| v.running.or(v.cycling))
                    .map(|v| (w.date, v))
            })
            .collect();
        let hrv_vals: Vec<f64> = wellness
            .iter()
            .filter_map(|w| w.hrv.as_ref().and_then(|h| h.last_night_avg_ms))
            .collect();
        let health = derive_general_health_benchmarks(&vo2_pts, &hrv_vals, activities, end_date);

        zones.as_of_date = end_date;
        zones.resting_hr_bpm = eval
            .resting_hr_bpm
            .map(|v| {
                // ALLOW: resting HR fits safely in i64.
                #[allow(clippy::cast_possible_truncation)]
                {
                    v.round() as i64
                }
            })
            .or(zones.resting_hr_bpm);
        zones.resting_hr_baseline_30d = eval.rhr_baseline_30d_bpm;
        zones.hrv_baseline_7d_ms = eval.hrv_baseline_7d_ms;
        zones.hrv_baseline_30d_ms = eval.hrv_baseline_30d_ms;
        if let Some(ftp) = cycling.estimated_ftp_watts {
            zones.estimated_ftp_watts = Some(ftp);
            zones.estimated_ftp_w_per_kg = cycling.w_per_kg;
            zones.power_zones = default_power_zones(ftp);
        }
        zones.critical_swim_speed_sec_per_100m = swimming.critical_swim_speed_sec_per_100m;
        zones.updated_at = now;
        let _ = self
            .telemetry_repo
            .upsert_physio_zones(&ctx.uid, &zones)
            .await;

        let snapshots = build_benchmark_snapshots(&switchback_engine::BenchmarkSnapshotInput {
            recorded_date: end_date,
            running: running.as_ref(),
            cycling: &cycling,
            swimming: &swimming,
            health: &health,
            computed_at: now,
        });
        if !snapshots.is_empty() {
            let count = i64::try_from(snapshots.len()).unwrap_or(0);
            self.telemetry_repo
                .upsert_benchmarks(&ctx.uid, &snapshots)
                .await
                .map_err(|e| {
                    SyncError::Internal(anyhow::anyhow!("benchmarks write failed: {e}"))
                })?;
            ctx.job.counts.benchmarks_updated = count;
        }
        Ok(())
    }

    async fn resolve_sync_system_one(
        &self,
        ctx: &mut SyncPipelineContext,
    ) -> Option<(Arc<dyn SystemOneClient>, String)> {
        let resolved: Option<(Arc<dyn SystemOneClient>, String)> = match &self.ai_resolver {
            Some(resolver) => match resolver.resolve_system_one(&ctx.uid).await {
                Ok(pair) => pair,
                Err(err) => {
                    tracing::warn!(
                        uid = %ctx.uid,
                        job_id = %ctx.job.id,
                        correlationId = %ctx.job.correlation_id,
                        ai_mode = %self.ai_mode.as_str(),
                        error = %err,
                        "failed resolving live Layer 2 AI client; skipping Layer 2 triage"
                    );
                    ctx.warnings.push(
                        "Layer 2 triage skipped: unable to resolve live AI provider key."
                            .to_owned(),
                    );
                    return None;
                }
            },
            None => self.system_one.clone().map(|client| {
                let model = match self.ai_mode {
                    AiMode::Mock => switchback_ai::MOCK_JEV_MODEL.to_owned(),
                    AiMode::Live => switchback_ai::DEFAULT_JEV_MODEL.to_owned(),
                };
                (client, model)
            }),
        };
        if resolved.is_none() {
            tracing::warn!(
                uid = %ctx.uid,
                job_id = %ctx.job.id,
                correlationId = %ctx.job.correlation_id,
                ai_mode = %self.ai_mode.as_str(),
                "no live Layer 2 AI key configured; skipping Layer 2 triage"
            );
            ctx.warnings.push(
                "Layer 2 triage skipped: no live TypeSafe Jev, Gemini, or OpenRouter API key configured."
                    .to_owned(),
            );
        }
        resolved
    }

    async fn run_triage_and_emit_proposal(
        &self,
        ctx: &mut SyncPipelineContext,
        input: &TriageEmitInput<'_>,
    ) {
        let now = self.clock.now_utc();
        let Some((system_one, model)) = self.resolve_sync_system_one(ctx).await else {
            return;
        };

        let triage_in = logic::build_sync_triage_input(
            input.end_date,
            input.eval,
            ctx.sensitivity,
            input.today_workouts,
        );
        let call = TriageCallParams {
            system_one: system_one.as_ref(),
            model: &model,
            triage_in: &triage_in,
            eval: input.eval,
        };
        let result = self.execute_triage_call(ctx, &call).await;

        let summary = SyncTriageSummaryDto::from_domain(
            result.decision_layer,
            result.recommended_action,
            result.overtraining_risk,
        );
        crate::telemetry::record_jev_decision(
            "sync",
            &summary.decision_layer,
            &summary.recommended_action,
        );
        ctx.triage = Some(summary);

        self.maybe_emit_triage_proposal(ctx, input, &result, now)
            .await;
    }

    async fn execute_triage_call(
        &self,
        ctx: &mut SyncPipelineContext,
        params: &TriageCallParams<'_>,
    ) -> switchback_ai::SyncTriageResult {
        match evaluate_sync_triage(params.system_one, params.model, params.triage_in).await {
            Ok(mut res) => {
                if self.ai_mode == AiMode::Mock {
                    res.decision_layer = switchback_domain::DecisionLayer::Mock;
                }
                record_sync_jev_usage(ctx, &res);
                res
            }
            Err(err) => {
                tracing::warn!(error = %err, "Layer 2 triage fell back to deterministic rules");
                ctx.warnings.push(format!(
                    "Layer 2 triage fell back to deterministic rules: {}",
                    sanitize_ai_warning(&err)
                ));
                logic::deterministic_triage_fallback(params.eval)
            }
        }
    }

    async fn maybe_emit_triage_proposal(
        &self,
        ctx: &mut SyncPipelineContext,
        input: &TriageEmitInput<'_>,
        result: &switchback_ai::SyncTriageResult,
        now: DateTime<Utc>,
    ) {
        if result.recommended_action == RecommendedAction::KeepPlan {
            return;
        }
        let Some(proposal) = logic::build_proposal_from_triage(&logic::TriageProposalInput {
            job_id: &ctx.job.id,
            end_date: input.end_date,
            now,
            eval: input.eval,
            event_penalty: input.event_penalty,
            triage: result,
            today_workouts: input.today_workouts,
        }) else {
            return;
        };
        match self
            .proposal_sink
            .create_proposal(&ctx.uid, &proposal)
            .await
        {
            Ok(()) => {
                ctx.job.counts.proposals_created += 1;
                ctx.usage.proposals_generated += 1;
            }
            Err(err) => {
                tracing::warn!(error = %err, "failed to persist adaptive proposal during sync");
                ctx.warnings
                    .push("Failed to persist adaptive proposal.".to_owned());
            }
        }
    }

    const fn provider_name(&self) -> &'static str {
        match self.provider_mode {
            ProviderMode::Mock => "mock",
            ProviderMode::Garmin => "garmin_personal_api",
        }
    }
}

struct SyncWindowParams<'a> {
    uid: &'a UserId,
    trigger: SyncTrigger,
    req: &'a TriggerSyncRequest,
    today: NaiveDate,
    correlation_id: &'a str,
}

const fn sync_status_label(status: SyncStatus) -> &'static str {
    match status {
        SyncStatus::Completed => "completed",
        SyncStatus::Partial => "partial",
        SyncStatus::Skipped => "skipped",
        SyncStatus::Failed => "failed",
        SyncStatus::Running => "running",
    }
}

fn log_sync_finished(ctx: &SyncPipelineContext, status_label: &str) {
    tracing::info!(
        uid = %ctx.uid,
        job_id = %ctx.job.id,
        correlationId = %ctx.job.correlation_id,
        operation = "sync",
        status = status_label,
        duration_ms = ctx.job.duration_ms.unwrap_or(0),
        activities_upserted = ctx.job.counts.activities_upserted,
        wellness_days_upserted = ctx.job.counts.wellness_days_upserted,
        "sync job finished"
    );
}

const fn trigger_metric_label(trigger: SyncTrigger) -> &'static str {
    match trigger {
        SyncTrigger::Manual => "manual",
        SyncTrigger::CronMorning => "cron_morning",
        SyncTrigger::CronEvening => "cron_evening",
    }
}

fn sanitize_provider_warning(err: &switchback_providers::ProviderError) -> String {
    use switchback_providers::ProviderError;
    match err {
        ProviderError::Unauthorized { .. } => {
            "upstream provider rejected authentication (HTTP 401/403)".to_owned()
        }
        ProviderError::RateLimited { .. } => {
            "upstream provider rate limit exceeded (HTTP 429)".to_owned()
        }
        ProviderError::UpstreamStatus { status, .. } => {
            format!("upstream provider returned HTTP {status}")
        }
        ProviderError::NotFound { .. } => "upstream resource was not found".to_owned(),
        ProviderError::Transport { .. } => "unable to reach upstream provider".to_owned(),
        ProviderError::PayloadTooLarge { .. } => {
            "upstream response exceeded allowed size limit".to_owned()
        }
        ProviderError::Decode { .. } => "upstream response could not be decoded".to_owned(),
        ProviderError::InvalidDateRange { .. } => "invalid provider date range".to_owned(),
        ProviderError::InvalidConfig { .. } | ProviderError::SsrfRejected { .. } => {
            "upstream provider configuration rejected".to_owned()
        }
    }
}

fn sanitize_ai_warning(err: &switchback_ai::AiError) -> &'static str {
    use switchback_ai::AiError;
    match err {
        AiError::Unauthorized(_) => "upstream AI rejected the API key (HTTP 401/403)",
        AiError::RateLimited { .. } => "upstream AI rate limit exceeded (HTTP 429)",
        AiError::Overloaded(_) => "upstream AI service temporarily overloaded",
        AiError::Timeout(_) => "upstream AI request timed out",
        AiError::Transport(_) => "unable to reach upstream AI service",
        AiError::BadRequest(_) => "upstream AI rejected the request",
        AiError::InvalidResponse(_) => "upstream AI returned an invalid response",
        AiError::SsrfRejected(_) => "upstream AI endpoint configuration rejected",
        AiError::BudgetExceeded { .. } => "upstream AI budget exceeded",
    }
}

fn sanitize_error_summary(err: &SyncError) -> String {
    let raw = match err {
        SyncError::Storage(_) => "Storage operation failed during sync.".to_owned(),
        SyncError::Internal(_) => "Unexpected internal error during sync.".to_owned(),
        SyncError::Provider(prov) => sanitize_provider_warning(prov),
        other => other.to_string(),
    };
    raw.chars().take(480).collect()
}

fn resolve_last_synced_date(
    latest_jobs: &[SyncJob],
    last_ok: Option<&SyncJob>,
) -> Option<NaiveDate> {
    latest_jobs
        .iter()
        .filter(|j| matches!(j.status, SyncStatus::Completed | SyncStatus::Partial))
        .map(|j| j.end_date)
        .chain(last_ok.map(|j| j.end_date))
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::sync::mock_repo::MockSyncRepo;
    use crate::features::sync::models::{
        ConfigureBackfillRequest, CronSyncRequest, UpdateBackfillRequest, status_wire,
    };
    use crate::features::telemetry::mock_repo::MockTelemetryRepo;
    use chrono::TimeZone;
    use std::sync::Mutex;
    use switchback_ai::MockSystemOneClient;
    use switchback_domain::{
        AuthMode, BackfillState, BackfillStatus, FixedClock, PlanId, PlanPriority, SportCategory,
        User, WorkoutId, WorkoutIntensity, WorkoutStatus, WorkoutType,
    };
    use switchback_providers::{MockHealthDataProvider, MockProviderFactory};

    fn running_sync_job(
        id: &str,
        date: NaiveDate,
        now: DateTime<Utc>,
        correlation_id: &str,
    ) -> SyncJob {
        SyncJob {
            id: SyncJobId::new(id).unwrap(),
            trigger: SyncTrigger::Manual,
            provider: "mock".to_owned(),
            status: SyncStatus::Running,
            started_at: now,
            completed_at: None,
            duration_ms: None,
            start_date: date,
            end_date: date,
            counts: SyncCounts::default(),
            warnings: Vec::new(),
            error_message: None,
            correlation_id: correlation_id.to_owned(),
        }
    }

    struct TestUserDir {
        users: Mutex<BTreeMap<UserId, User>>,
    }

    #[async_trait::async_trait]
    impl SyncUserDirectory for TestUserDir {
        async fn get_user(&self, uid: &UserId) -> Result<Option<User>, SyncError> {
            Ok(self.users.lock().unwrap().get(uid).cloned())
        }
        async fn update_cron_watermark(
            &self,
            uid: &UserId,
            slot: &str,
            synced_at: DateTime<Utc>,
        ) -> Result<(), SyncError> {
            if let Some(u) = self.users.lock().unwrap().get_mut(uid) {
                u.last_cron_slot = Some(slot.to_owned());
                u.last_cron_sync_at = Some(synced_at);
            }
            Ok(())
        }
        async fn update_backfill_state(
            &self,
            uid: &UserId,
            backfill: Option<&BackfillState>,
            updated_at: DateTime<Utc>,
        ) -> Result<(), SyncError> {
            if let Some(u) = self.users.lock().unwrap().get_mut(uid) {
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
                .values()
                .filter(|u| u.settings.auto_sync_enabled)
                .cloned()
                .collect())
        }
        async fn decrypt_key(
            &self,
            _uid: &UserId,
            _provider: ProviderId,
        ) -> Result<Option<(zeroize::Zeroizing<String>, Option<GarminRegion>)>, SyncError> {
            Ok(None)
        }
    }

    struct RecordingProposalSink {
        created: Mutex<Vec<switchback_domain::Proposal>>,
    }

    #[async_trait::async_trait]
    impl SyncProposalSink for RecordingProposalSink {
        async fn create_proposal(
            &self,
            _uid: &UserId,
            proposal: &switchback_domain::Proposal,
        ) -> Result<(), SyncError> {
            self.created.lock().unwrap().push(proposal.clone());
            Ok(())
        }
    }

    struct StaticWorkoutsPort(Vec<PlannedWorkout>);

    #[async_trait::async_trait]
    impl SyncWorkoutsPort for StaticWorkoutsPort {
        async fn list_workouts_in_range(
            &self,
            _uid: &UserId,
            _start_date: NaiveDate,
            _end_date: NaiveDate,
        ) -> Result<Vec<PlannedWorkout>, SyncError> {
            Ok(self.0.clone())
        }
        async fn apply_matches(
            &self,
            _uid: &UserId,
            _matches: &[switchback_engine::WorkoutMatch],
        ) -> Result<(), SyncError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn test_manual_sync_runs_end_to_end_and_releases_lease() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 11, 0, 0).unwrap();
        let clock = Arc::new(FixedClock::new(now));
        let uid = UserId::new("athlete-1").unwrap();
        let mut user = User::new_with_defaults(
            uid.clone(),
            "a@switchback.local",
            "Alex".to_owned(),
            AuthMode::DevBypass,
            now,
        );
        user.profile.timezone = "America/Denver".to_owned();
        let mut map = BTreeMap::new();
        map.insert(uid.clone(), user);

        let sync_repo = Arc::new(MockSyncRepo::new());
        let tel_repo = Arc::new(MockTelemetryRepo::new());
        let proposals = Arc::new(RecordingProposalSink {
            created: Mutex::new(Vec::new()),
        });
        let today_local = clock.today_in_tz(chrono_tz::Tz::America__Denver);
        let workout = PlannedWorkout {
            id: WorkoutId::new("w-1").unwrap(),
            plan_id: PlanId::new("p-1").unwrap(),
            plan_priority: PlanPriority::Supporting,
            date: today_local,
            sort_order: 0,
            title: "Tempo Run".to_owned(),
            description: "20 min threshold".to_owned(),
            sport_category: SportCategory::Running,
            workout_type: WorkoutType::Threshold,
            intensity: WorkoutIntensity::Threshold,
            status: WorkoutStatus::Scheduled,
            planned_duration_sec: 3000,
            planned_distance_m: Some(10_000.0),
            planned_tss: 75.0,
            matched_activity_id: None,
            actual_duration_sec: None,
            actual_tss: None,
            adherence_score: None,
            modified_by_proposal_id: None,
            created_at: now,
            updated_at: now,
        };
        let svc = SyncService::new(SyncServiceDeps {
            repo: sync_repo.clone(),
            telemetry_repo: tel_repo.clone(),
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(map),
            }),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock,
        })
        .with_proposal_sink(proposals.clone())
        .with_workouts_port(Arc::new(StaticWorkoutsPort(vec![workout])));

        let resp = svc
            .trigger_manual_sync(&uid, &TriggerSyncRequest::default(), "cid-1")
            .await
            .unwrap();
        assert!(matches!(resp.status.as_str(), "completed" | "partial"));
        assert!(resp.counts.wellness_days_upserted >= 1);
        assert!(sync_repo.get_lock(&uid).await.unwrap().is_none());

        {
            let created = proposals.created.lock().unwrap();
            if let Some(prop) = created.first() {
                let diff = &prop.diffs[0];
                let before: serde_json::Value =
                    serde_json::from_str(diff.before.as_deref().unwrap()).unwrap();
                let after: serde_json::Value =
                    serde_json::from_str(diff.after.as_deref().unwrap()).unwrap();
                assert_eq!(before["title"], "Tempo Run");
                assert_eq!(before["intensity"], "threshold");
                assert_eq!(before["planned_duration_min"], 50);
                assert!(after["title"].as_str().is_some_and(|t| !t.is_empty()));
                assert!(after["planned_load"].as_f64().is_some());
            }
        }

        let status = svc.get_status(&uid).await.unwrap();
        assert!(!status.is_running);
        assert!(status.last_job.is_some());
        assert_eq!(status_wire(SyncStatus::Completed), "completed");
    }

    #[tokio::test]
    async fn test_live_sync_without_keys_skips_triage_and_never_uses_mock() {
        struct EmptyLiveAiResolver;
        #[async_trait::async_trait]
        impl SyncAiResolver for EmptyLiveAiResolver {
            async fn resolve_system_one(
                &self,
                _uid: &UserId,
            ) -> Result<Option<(Arc<dyn SystemOneClient>, String)>, SyncError> {
                Ok(None)
            }
        }

        let now = Utc.with_ymd_and_hms(2026, 12, 31, 11, 0, 0).unwrap();
        let clock = Arc::new(FixedClock::new(now));
        let uid = UserId::new("athlete-live").unwrap();
        let mut user = User::new_with_defaults(
            uid.clone(),
            "live@switchback.local",
            "Live Athlete".to_owned(),
            AuthMode::Firebase,
            now,
        );
        user.profile.timezone = "America/Denver".to_owned();
        let mut map = BTreeMap::new();
        map.insert(uid.clone(), user);

        let proposals = Arc::new(RecordingProposalSink {
            created: Mutex::new(Vec::new()),
        });
        let svc = SyncService::new(SyncServiceDeps {
            repo: Arc::new(MockSyncRepo::new()),
            telemetry_repo: Arc::new(MockTelemetryRepo::new()),
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(map),
            }),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Live,
            system_one: None,
            clock,
        })
        .with_ai_resolver(Arc::new(EmptyLiveAiResolver))
        .with_proposal_sink(proposals.clone());

        let resp = svc
            .trigger_manual_sync(&uid, &TriggerSyncRequest::default(), "cid-live-nokey")
            .await
            .unwrap();
        assert_eq!(resp.status, "partial");
        assert!(resp.triage.is_none());
        assert_eq!(resp.counts.proposals_created, 0);
        assert!(proposals.created.lock().unwrap().is_empty());
        assert!(
            resp.warnings
                .iter()
                .any(|w| w.contains("Layer 2 triage skipped"))
        );
    }

    #[tokio::test]
    async fn test_manual_sync_returns_409_when_lease_already_active() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 11, 0, 0).unwrap();
        let clock = Arc::new(FixedClock::new(now));
        let uid = UserId::new("athlete-1").unwrap();
        let sync_repo = Arc::new(MockSyncRepo::new());
        let d = now.date_naive();
        let active = running_sync_job("busy-job", d, now, "cid");
        assert!(
            sync_repo
                .acquire_lease_and_start_job(&uid, &active, 180)
                .await
                .unwrap()
        );

        let svc = SyncService::new(SyncServiceDeps {
            repo: sync_repo,
            telemetry_repo: Arc::new(MockTelemetryRepo::new()),
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(BTreeMap::new()),
            }),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock,
        });
        assert!(matches!(
            svc.trigger_manual_sync(&uid, &TriggerSyncRequest::default(), "cid-2")
                .await,
            Err(SyncError::Conflict(_))
        ));
    }

    fn stub_wellness_day(date: NaiveDate, now: DateTime<Utc>) -> switchback_domain::DailyWellness {
        switchback_domain::DailyWellness {
            date,
            sleep: None,
            hrv: None,
            rhr_bpm: Some(50),
            body_battery: None,
            stress: None,
            spo2: None,
            weight_kg: None,
            steps: Some(8000),
            hydration_ml: None,
            active_kcal: None,
            vo2_max: None,
            fitness_age: None,
            total_daily_tss: 0.0,
            readiness: None,
            sources: vec!["mock".to_owned()],
            created_at: now,
            updated_at: now,
        }
    }

    #[tokio::test]
    async fn test_manual_sync_expands_initial_backfill_and_respects_warm_baseline_and_explicit_days()
     {
        let now = Utc.with_ymd_and_hms(2027, 1, 1, 12, 0, 0).unwrap();
        let clock = Arc::new(FixedClock::new(now));
        let uid = UserId::new("athlete-bf").unwrap();
        let mut user = User::new_with_defaults(
            uid.clone(),
            "bf@switchback.local",
            "Alex".to_owned(),
            AuthMode::Firebase,
            now,
        );
        user.profile.timezone = "UTC".to_owned();
        let mut map = BTreeMap::new();
        map.insert(uid.clone(), user);

        let tel_empty = Arc::new(MockTelemetryRepo::new());
        let svc_empty = SyncService::new(SyncServiceDeps {
            repo: Arc::new(MockSyncRepo::new()),
            telemetry_repo: tel_empty,
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(map.clone()),
            }),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock: clock.clone(),
        });

        let initial = svc_empty
            .trigger_manual_sync(&uid, &TriggerSyncRequest::default(), "cid-init")
            .await
            .unwrap();
        let today = now.date_naive();
        assert_eq!(initial.date_range.end_date, today);
        assert_eq!(
            initial.date_range.start_date,
            today - Duration::days(i64::from(logic::INITIAL_SYNC_BACKFILL_DAYS) - 1)
        );

        let explicit = svc_empty
            .trigger_manual_sync(
                &uid,
                &TriggerSyncRequest {
                    backfill_days: Some(5),
                    ..TriggerSyncRequest::default()
                },
                "cid-explicit",
            )
            .await
            .unwrap();
        assert_eq!(explicit.date_range.start_date, today - Duration::days(4));

        // Seed 28 wellness days -> subsequent default manual sync drops back to 7 days.
        let tel_warm = Arc::new(MockTelemetryRepo::new());
        for offset in 0..28 {
            let day = today - Duration::days(offset);
            tel_warm
                .upsert_wellness_partial(&uid, &stub_wellness_day(day, now))
                .await
                .unwrap();
        }
        let svc_warm = SyncService::new(SyncServiceDeps {
            repo: Arc::new(MockSyncRepo::new()),
            telemetry_repo: tel_warm,
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(map),
            }),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock,
        });

        let warm = svc_warm
            .trigger_manual_sync(&uid, &TriggerSyncRequest::default(), "cid-warm")
            .await
            .unwrap();
        assert_eq!(warm.date_range.end_date, today);
        assert_eq!(
            warm.date_range.start_date,
            today - Duration::days(i64::from(logic::DEFAULT_SYNC_BACKFILL_DAYS) - 1)
        );
    }

    #[tokio::test]
    async fn test_cron_sync_uses_14d_when_empty_and_3d_when_history_exists_with_auto_trigger() {
        // 13:00 UTC == 20:00 Asia/Jakarta (evening window).
        let now = Utc.with_ymd_and_hms(2027, 1, 1, 13, 0, 0).unwrap();
        let today = now.date_naive();
        let clock = Arc::new(FixedClock::new(now));
        let uid = UserId::new("athlete-cron").unwrap();
        let mut user = User::new_with_defaults(
            uid.clone(),
            "cron@switchback.local",
            "Alex".to_owned(),
            AuthMode::Firebase,
            now,
        );
        user.profile.timezone = "Asia/Jakarta".to_owned();
        user.settings.evening_sync_time = "20:00".to_owned();
        user.settings.auto_sync_enabled = true;
        let mut map = BTreeMap::new();
        map.insert(uid.clone(), user);

        let sync_repo = Arc::new(MockSyncRepo::new());
        let tel_repo = Arc::new(MockTelemetryRepo::new());
        let svc = SyncService::new(SyncServiceDeps {
            repo: sync_repo.clone(),
            telemetry_repo: tel_repo.clone(),
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(map.clone()),
            }),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock: clock.clone(),
        });

        let first = svc
            .run_cron_sync(
                &CronSyncRequest {
                    slot: "auto".to_owned(),
                    triggered_at: None,
                    target_uids: None,
                },
                "cid-cron-1",
            )
            .await
            .unwrap();
        assert_eq!(first.succeeded + first.partial, 1);
        let first_job_id = first.results[0].job_id.as_deref().unwrap();
        let first_job = svc.get_job(&uid, first_job_id).await.unwrap();
        assert_eq!(first_job.trigger, "cron_evening");
        assert_eq!(first_job.date_range.start_date, today - Duration::days(13));

        // Next run with existing synced days uses the fast 3-day cron window.
        let second_repo = Arc::new(MockSyncRepo::new());
        let svc_warm = SyncService::new(SyncServiceDeps {
            repo: second_repo,
            telemetry_repo: tel_repo,
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(map),
            }),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock,
        });
        let second = svc_warm
            .run_cron_sync(
                &CronSyncRequest {
                    slot: "evening".to_owned(),
                    triggered_at: None,
                    target_uids: None,
                },
                "cid-cron-2",
            )
            .await
            .unwrap();
        let second_job_id = second.results[0].job_id.as_deref().unwrap();
        let second_job = svc_warm.get_job(&uid, second_job_id).await.unwrap();
        assert_eq!(second_job.date_range.start_date, today - Duration::days(2));
        assert_eq!(second.backfill_chunks_run, 0);
    }

    struct SpyProvider {
        inner: Arc<MockHealthDataProvider>,
        biometrics_calls: Arc<std::sync::atomic::AtomicUsize>,
        fit_calls: Arc<std::sync::atomic::AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl HealthDataProvider for SpyProvider {
        fn provider_id(&self) -> ProviderId {
            self.inner.provider_id()
        }
        async fn verify_connection(&self) -> Result<(), switchback_providers::ProviderError> {
            self.inner.verify_connection().await
        }
        async fn sync_wellness(
            &self,
            start_date: NaiveDate,
            end_date: NaiveDate,
        ) -> Result<Vec<switchback_domain::DailyWellness>, switchback_providers::ProviderError>
        {
            self.inner.sync_wellness(start_date, end_date).await
        }
        async fn fetch_biometrics(
            &self,
            as_of_date: NaiveDate,
        ) -> Result<switchback_providers::ProviderBiometrics, switchback_providers::ProviderError>
        {
            self.biometrics_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner.fetch_biometrics(as_of_date).await
        }
        async fn search_activities(
            &self,
            query: &ActivitySearchQuery,
        ) -> Result<Vec<switchback_domain::Activity>, switchback_providers::ProviderError> {
            self.inner.search_activities(query).await
        }
        async fn fetch_activity_detail(
            &self,
            activity_id: &str,
        ) -> Result<switchback_providers::ActivityDetail, switchback_providers::ProviderError>
        {
            self.inner.fetch_activity_detail(activity_id).await
        }
        async fn download_activity_fit_zip(
            &self,
            activity_id: &str,
        ) -> Result<Vec<u8>, switchback_providers::ProviderError> {
            self.fit_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner.download_activity_fit_zip(activity_id).await
        }
    }

    struct SpyProviderFactory(Arc<SpyProvider>);

    impl ProviderFactory for SpyProviderFactory {
        fn create_provider(
            &self,
            _credentials: ProviderCredentials,
        ) -> Result<Arc<dyn HealthDataProvider>, switchback_providers::ProviderError> {
            Ok(self.0.clone())
        }
    }

    #[tokio::test]
    async fn test_historical_sync_skips_biometrics_readiness_zones_and_triage() {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 12, 0, 0).unwrap();
        let clock = Arc::new(FixedClock::new(now));
        let uid = UserId::new("athlete-hist").unwrap();
        let user = User::new_with_defaults(
            uid.clone(),
            "hist@switchback.local",
            "Alex".to_owned(),
            AuthMode::Firebase,
            now,
        );
        let mut users = BTreeMap::new();
        users.insert(uid.clone(), user);

        let bio_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let fit_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let spy = Arc::new(SpyProvider {
            inner: Arc::new(MockHealthDataProvider::new(clock.clone())),
            biometrics_calls: bio_calls.clone(),
            fit_calls: fit_calls.clone(),
        });
        let tel_repo = Arc::new(MockTelemetryRepo::new());
        let proposals = Arc::new(RecordingProposalSink {
            created: Mutex::new(Vec::new()),
        });
        let svc = SyncService::new(SyncServiceDeps {
            repo: Arc::new(MockSyncRepo::new()),
            telemetry_repo: tel_repo.clone(),
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(users),
            }),
            provider_factory: Arc::new(SpyProviderFactory(spy)),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock,
        })
        .with_proposal_sink(proposals.clone());

        let today = now.date_naive();
        let hist_end = today - Duration::days(60);
        let hist_start = hist_end - Duration::days(14);
        let resp = svc
            .trigger_manual_sync(
                &uid,
                &TriggerSyncRequest {
                    start_date: Some(hist_start.format("%Y-%m-%d").to_string()),
                    end_date: Some(hist_end.format("%Y-%m-%d").to_string()),
                    ..TriggerSyncRequest::default()
                },
                "cid-hist",
            )
            .await
            .unwrap();

        assert_eq!(resp.status, "completed");
        assert!(resp.counts.wellness_days_upserted >= 1);
        assert!(resp.triage.is_none());
        assert_eq!(resp.counts.proposals_created, 0);
        assert_eq!(resp.counts.benchmarks_updated, 0);
        assert_eq!(bio_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(fit_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(tel_repo.get_physio_zones(&uid).await.unwrap().is_none());
        assert!(proposals.created.lock().unwrap().is_empty());
        let stored_wellness = tel_repo
            .list_wellness(&uid, hist_start, hist_end)
            .await
            .unwrap();
        assert!(!stored_wellness.is_empty());
        assert!(stored_wellness.iter().all(|d| d.readiness.is_none()));
    }

    fn make_backfill_test_service(
        clock: Arc<FixedClock>,
        sync_repo: Arc<MockSyncRepo>,
        users: BTreeMap<UserId, User>,
    ) -> SyncService {
        SyncService::new(SyncServiceDeps {
            repo: sync_repo,
            telemetry_repo: Arc::new(MockTelemetryRepo::new()),
            user_dir: Arc::new(TestUserDir {
                users: Mutex::new(users),
            }),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(clock.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock,
        })
    }

    fn make_cron_backfill_user(id: &str, tz: &str, today: NaiveDate, now: DateTime<Utc>) -> User {
        let uid = UserId::new(id).unwrap();
        let mut u = User::new_with_defaults(
            uid,
            &format!("{id}@switchback.local"),
            id.to_owned(),
            AuthMode::Firebase,
            now,
        );
        u.profile.timezone = tz.to_owned();
        u.settings.morning_sync_time = "04:00".to_owned();
        u.settings.auto_sync_enabled = true;
        u.backfill =
            Some(logic::configure_backfill_state(None, 365, Some(true), today, now).unwrap());
        u
    }

    #[tokio::test]
    async fn test_backfill_configure_advance_to_completion_and_lifecycle() {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 12, 0, 0).unwrap();
        let today = now.date_naive();
        let clock = Arc::new(FixedClock::new(now));
        let uid = UserId::new("athlete-bf-flow").unwrap();
        let mut users = BTreeMap::new();
        users.insert(
            uid.clone(),
            User::new_with_defaults(
                uid.clone(),
                "flow@switchback.local",
                "Alex".to_owned(),
                AuthMode::Firebase,
                now,
            ),
        );
        let svc = make_backfill_test_service(clock, Arc::new(MockSyncRepo::new()), users);

        let configured = svc
            .configure_backfill(
                &uid,
                &ConfigureBackfillRequest {
                    horizon_days: 90,
                    background_assist: Some(true),
                },
                "cid-cfg",
            )
            .await
            .unwrap();
        assert_eq!(configured.status, BackfillStatus::InProgress);
        assert_eq!(configured.chunks_total, 1);
        assert_eq!(
            svc.get_status(&uid).await.unwrap().backfill,
            Some(configured)
        );

        let paused = svc
            .update_backfill(
                &uid,
                &UpdateBackfillRequest {
                    action: Some(crate::features::sync::models::BackfillAction::Pause),
                    background_assist: None,
                },
                "cid-pause",
            )
            .await
            .unwrap();
        assert_eq!(paused.status, BackfillStatus::Paused);

        let resumed = svc
            .update_backfill(
                &uid,
                &UpdateBackfillRequest {
                    action: Some(crate::features::sync::models::BackfillAction::Resume),
                    background_assist: None,
                },
                "cid-resume",
            )
            .await
            .unwrap();
        assert_eq!(resumed.status, BackfillStatus::InProgress);

        let chunk_req = TriggerSyncRequest {
            start_date: Some(resumed.backfill_target_date.format("%Y-%m-%d").to_string()),
            end_date: Some(
                resumed
                    .backfill_cursor_date
                    .unwrap()
                    .format("%Y-%m-%d")
                    .to_string(),
            ),
            historical_backfill: Some(true),
            include_fit_streams: Some(false),
            backfill_days: None,
        };
        assert_eq!(
            svc.trigger_manual_sync(&uid, &chunk_req, "cid-chunk-1")
                .await
                .unwrap()
                .status,
            "completed"
        );
        let after = svc.get_status(&uid).await.unwrap().backfill.unwrap();
        assert_eq!(after.status, BackfillStatus::Completed);
        assert_eq!(after.backfill_cursor_date, None);
        assert_eq!(after.chunks_completed, 1);
        assert_eq!(after.chunks_total, 1);
        assert_eq!(after.earliest_synced_date, Some(today - Duration::days(89)));
        assert!(after.wellness_days_imported > 0);
    }

    #[tokio::test]
    async fn test_cron_sync_two_pass_backfill_chip_away_and_conflict_skip() {
        // 21:00 UTC == 04:00 Asia/Jakarta (due morning), 14:00 America/Denver (not due).
        let now = Utc.with_ymd_and_hms(2027, 1, 1, 21, 0, 0).unwrap();
        let today_jkt = chrono_tz::Tz::Asia__Jakarta
            .from_utc_datetime(&now.naive_utc())
            .date_naive();
        let today_den = chrono_tz::Tz::America__Denver
            .from_utc_datetime(&now.naive_utc())
            .date_naive();
        let u_due = make_cron_backfill_user("u-due", "Asia/Jakarta", today_jkt, now);
        let u_pass2 = make_cron_backfill_user("u-pass2", "America/Denver", today_den, now);
        let u_busy = make_cron_backfill_user("u-busy", "America/Denver", today_den, now);

        let sync_repo = Arc::new(MockSyncRepo::new());
        let busy_job = running_sync_job("busy-lock", today_den, now, "busy");
        assert!(
            sync_repo
                .acquire_lease_and_start_job(&u_busy.uid, &busy_job, 180)
                .await
                .unwrap()
        );

        let mut users = BTreeMap::new();
        users.insert(u_due.uid.clone(), u_due.clone());
        users.insert(u_pass2.uid.clone(), u_pass2.clone());
        users.insert(u_busy.uid.clone(), u_busy.clone());
        let svc = make_backfill_test_service(Arc::new(FixedClock::new(now)), sync_repo, users)
            .with_cron_time_budget(std::time::Duration::from_secs(30));

        let resp = svc
            .run_cron_sync(
                &CronSyncRequest {
                    slot: "morning".to_owned(),
                    triggered_at: Some(now),
                    target_uids: None,
                },
                "cid-cron-bf",
            )
            .await
            .unwrap();
        assert_eq!(resp.processed_users, 3);
        assert_eq!(resp.succeeded + resp.partial, 1);
        assert_eq!(resp.skipped, 2);
        assert_eq!(resp.failed, 0);
        assert_eq!(resp.backfill_chunks_run, 2);
        assert_eq!(
            svc.get_status(&u_due.uid)
                .await
                .unwrap()
                .backfill
                .unwrap()
                .chunks_completed,
            1
        );
        assert_eq!(
            svc.get_status(&u_pass2.uid)
                .await
                .unwrap()
                .backfill
                .unwrap()
                .chunks_completed,
            1
        );
        assert_eq!(
            svc.get_status(&u_busy.uid)
                .await
                .unwrap()
                .backfill
                .unwrap()
                .chunks_completed,
            0
        );
    }

    #[tokio::test]
    async fn test_get_status_last_synced_date_does_not_regress_after_historical_chunk() {
        let t1 = Utc.with_ymd_and_hms(2027, 1, 2, 12, 0, 0).unwrap();
        let t2 = Utc.with_ymd_and_hms(2027, 1, 2, 12, 1, 0).unwrap();
        let uid = UserId::new("athlete-status").unwrap();
        let mut users = BTreeMap::new();
        users.insert(
            uid.clone(),
            User::new_with_defaults(
                uid.clone(),
                "status@switchback.local",
                "Alex".to_owned(),
                AuthMode::Firebase,
                t1,
            ),
        );
        let sync_repo = Arc::new(MockSyncRepo::new());
        let tel_repo = Arc::new(MockTelemetryRepo::new());
        let user_dir = Arc::new(TestUserDir {
            users: Mutex::new(users),
        });

        let c1 = Arc::new(FixedClock::new(t1));
        let svc_recent = SyncService::new(SyncServiceDeps {
            repo: sync_repo.clone(),
            telemetry_repo: tel_repo.clone(),
            user_dir: user_dir.clone(),
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(c1.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock: c1,
        });
        let recent = svc_recent
            .trigger_manual_sync(&uid, &TriggerSyncRequest::default(), "cid-recent")
            .await
            .unwrap();
        let recent_end = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        assert_eq!(recent.date_range.end_date, recent_end);

        let c2 = Arc::new(FixedClock::new(t2));
        let svc_hist = SyncService::new(SyncServiceDeps {
            repo: sync_repo.clone(),
            telemetry_repo: tel_repo,
            user_dir,
            provider_factory: Arc::new(MockProviderFactory::new(Arc::new(
                MockHealthDataProvider::new(c2.clone()),
            ))),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock: c2,
        });
        let hist = svc_hist
            .trigger_manual_sync(
                &uid,
                &TriggerSyncRequest {
                    start_date: Some("2025-11-04".to_owned()),
                    end_date: Some("2026-01-02".to_owned()),
                    historical_backfill: Some(true),
                    include_fit_streams: Some(false),
                    backfill_days: None,
                },
                "cid-hist-chunk",
            )
            .await
            .unwrap();
        assert_eq!(
            hist.date_range.end_date,
            NaiveDate::from_ymd_opt(2026, 1, 2).unwrap()
        );

        let last_ok = sync_repo
            .get_last_successful_job(&uid)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            last_ok.end_date,
            NaiveDate::from_ymd_opt(2026, 1, 2).unwrap()
        );

        let status = svc_hist.get_status(&uid).await.unwrap();
        assert_eq!(status.last_synced_date, Some(recent_end));
        assert_eq!(
            resolve_last_synced_date(&[], Some(&last_ok)),
            Some(NaiveDate::from_ymd_opt(2026, 1, 2).unwrap())
        );
    }

    struct MutateBackfillDuringSyncProvider {
        inner: Arc<MockHealthDataProvider>,
        user_dir: Arc<dyn SyncUserDirectory>,
        uid: UserId,
        action: crate::features::sync::models::BackfillAction,
        background_assist: Option<bool>,
        updated_at: DateTime<Utc>,
        fired: std::sync::atomic::AtomicBool,
    }

    #[async_trait::async_trait]
    impl HealthDataProvider for MutateBackfillDuringSyncProvider {
        fn provider_id(&self) -> ProviderId {
            self.inner.provider_id()
        }
        async fn verify_connection(&self) -> Result<(), switchback_providers::ProviderError> {
            self.inner.verify_connection().await
        }
        async fn sync_wellness(
            &self,
            start_date: NaiveDate,
            end_date: NaiveDate,
        ) -> Result<Vec<switchback_domain::DailyWellness>, switchback_providers::ProviderError>
        {
            if !self.fired.swap(true, std::sync::atomic::Ordering::SeqCst) {
                let user = self.user_dir.get_user(&self.uid).await.unwrap().unwrap();
                let next = logic::apply_backfill_action(
                    user.backfill.as_ref().unwrap(),
                    Some(self.action),
                    self.background_assist,
                    self.updated_at,
                )
                .unwrap();
                self.user_dir
                    .update_backfill_state(&self.uid, Some(&next), self.updated_at)
                    .await
                    .unwrap();
            }
            self.inner.sync_wellness(start_date, end_date).await
        }
        async fn fetch_biometrics(
            &self,
            as_of_date: NaiveDate,
        ) -> Result<switchback_providers::ProviderBiometrics, switchback_providers::ProviderError>
        {
            self.inner.fetch_biometrics(as_of_date).await
        }
        async fn search_activities(
            &self,
            query: &ActivitySearchQuery,
        ) -> Result<Vec<switchback_domain::Activity>, switchback_providers::ProviderError> {
            self.inner.search_activities(query).await
        }
        async fn fetch_activity_detail(
            &self,
            activity_id: &str,
        ) -> Result<switchback_providers::ActivityDetail, switchback_providers::ProviderError>
        {
            self.inner.fetch_activity_detail(activity_id).await
        }
        async fn download_activity_fit_zip(
            &self,
            activity_id: &str,
        ) -> Result<Vec<u8>, switchback_providers::ProviderError> {
            self.inner.download_activity_fit_zip(activity_id).await
        }
    }

    struct SingleProviderFactory(Arc<dyn HealthDataProvider>);

    impl ProviderFactory for SingleProviderFactory {
        fn create_provider(
            &self,
            _credentials: ProviderCredentials,
        ) -> Result<Arc<dyn HealthDataProvider>, switchback_providers::ProviderError> {
            Ok(self.0.clone())
        }
    }

    async fn run_concurrent_backfill_mutation(
        uid_raw: &str,
        horizon_days: u32,
        action: crate::features::sync::models::BackfillAction,
        background_assist: Option<bool>,
    ) -> (NaiveDate, BackfillState) {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 12, 0, 0).unwrap();
        let clock = Arc::new(FixedClock::new(now));
        let uid = UserId::new(uid_raw).unwrap();
        let mut users = BTreeMap::new();
        users.insert(
            uid.clone(),
            User::new_with_defaults(
                uid.clone(),
                &format!("{uid_raw}@switchback.local"),
                "Alex".to_owned(),
                AuthMode::Firebase,
                now,
            ),
        );
        let user_dir: Arc<dyn SyncUserDirectory> = Arc::new(TestUserDir {
            users: Mutex::new(users),
        });
        let provider = Arc::new(MutateBackfillDuringSyncProvider {
            inner: Arc::new(MockHealthDataProvider::new(clock.clone())),
            user_dir: user_dir.clone(),
            uid: uid.clone(),
            action,
            background_assist,
            updated_at: now + Duration::seconds(1),
            fired: std::sync::atomic::AtomicBool::new(false),
        });
        let svc = SyncService::new(SyncServiceDeps {
            repo: Arc::new(MockSyncRepo::new()),
            telemetry_repo: Arc::new(MockTelemetryRepo::new()),
            user_dir,
            provider_factory: Arc::new(SingleProviderFactory(provider)),
            provider_mode: ProviderMode::Mock,
            ai_mode: AiMode::Mock,
            system_one: Some(Arc::new(MockSystemOneClient::new())),
            clock,
        });
        let cfg = svc
            .configure_backfill(
                &uid,
                &ConfigureBackfillRequest {
                    horizon_days,
                    background_assist: Some(true),
                },
                "cid-cfg",
            )
            .await
            .unwrap();
        let cursor = cfg.backfill_cursor_date.unwrap();
        let chunk_start = (cursor - Duration::days(59)).max(cfg.backfill_target_date);
        svc.trigger_manual_sync(
            &uid,
            &TriggerSyncRequest {
                start_date: Some(chunk_start.format("%Y-%m-%d").to_string()),
                end_date: Some(cursor.format("%Y-%m-%d").to_string()),
                historical_backfill: Some(true),
                include_fit_streams: Some(false),
                backfill_days: None,
            },
            "cid-chunk",
        )
        .await
        .unwrap();
        let after = svc.get_status(&uid).await.unwrap().backfill.unwrap();
        (chunk_start, after)
    }

    #[tokio::test]
    async fn test_backfill_concurrent_pause_preserves_status_and_assist() {
        let (chunk_start, after) = run_concurrent_backfill_mutation(
            "athlete-race-pause",
            365,
            crate::features::sync::models::BackfillAction::Pause,
            Some(false),
        )
        .await;
        assert_eq!(after.status, BackfillStatus::Paused);
        assert!(!after.background_assist);
        assert_eq!(
            after.backfill_cursor_date,
            Some(chunk_start - Duration::days(1))
        );
        assert_eq!(after.chunks_completed, 1);
        assert_eq!(after.earliest_synced_date, Some(chunk_start));

        // Final chunk paused mid-flight still completes cleanly without resurrecting assist.
        let (final_start, final_after) = run_concurrent_backfill_mutation(
            "athlete-race-pause-final",
            90,
            crate::features::sync::models::BackfillAction::Pause,
            Some(false),
        )
        .await;
        assert_eq!(final_after.status, BackfillStatus::Completed);
        assert!(!final_after.background_assist);
        assert_eq!(final_after.backfill_cursor_date, None);
        assert_eq!(final_after.earliest_synced_date, Some(final_start));
    }

    #[tokio::test]
    async fn test_backfill_concurrent_cancel_never_overwrites_cancelled_state() {
        let (_chunk_start, after) = run_concurrent_backfill_mutation(
            "athlete-race-cancel",
            365,
            crate::features::sync::models::BackfillAction::Cancel,
            Some(false),
        )
        .await;
        assert_eq!(after.status, BackfillStatus::Cancelled);
        assert!(!after.background_assist);
        assert_eq!(after.backfill_cursor_date, None);
        assert_eq!(after.chunks_completed, 0);
    }
}
