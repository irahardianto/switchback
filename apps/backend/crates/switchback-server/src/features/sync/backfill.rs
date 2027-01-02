//! Progressive backfill configuration and Cloud Scheduler cron execution for [`SyncService`].

use std::collections::BTreeSet;
use std::time::Instant;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use switchback_domain::{BackfillState, BackfillStatus, SyncTrigger, User, UserId};

use crate::features::sync::error::SyncError;
use crate::features::sync::logic;
use crate::features::sync::models::{
    BackfillStateDto, ConfigureBackfillRequest, CronSyncRequest, CronSyncResponse,
    CronUserResultDto, SyncJobResponse, TriggerSyncRequest, UpdateBackfillRequest,
};
use crate::features::sync::service::{SyncPipelineContext, SyncService};

struct CronUserStepParams<'a> {
    slot: logic::CronSlot,
    triggered_at: DateTime<Utc>,
    has_target_uids: bool,
    batch_start: Instant,
    correlation_id: &'a str,
}

struct CronBackfillParams<'a> {
    user: &'a User,
    trigger: SyncTrigger,
    batch_start: Instant,
    correlation_id: &'a str,
}

struct CronBackfillPassParams<'a> {
    candidates: &'a [User],
    already_attempted: &'a BTreeSet<UserId>,
    trigger: SyncTrigger,
    batch_start: Instant,
    correlation_id: &'a str,
    resp: &'a mut CronSyncResponse,
}

struct CronOutcomeParams<'a> {
    resp: &'a mut CronSyncResponse,
    uid: &'a UserId,
    tz: chrono_tz::Tz,
    triggered_at: DateTime<Utc>,
    correlation_id: &'a str,
    outcome: Result<SyncJobResponse, SyncError>,
}

impl SyncService {
    /// Configures, starts, or extends an athlete's progressive multi-year backfill horizon.
    ///
    /// # Errors
    /// Returns [`SyncError::BadRequest`] on invalid horizon preset, [`SyncError::NotFound`] if the
    /// user record does not exist, or [`SyncError::Storage`] on persistence failure.
    pub async fn configure_backfill(
        &self,
        uid: &UserId,
        req: &ConfigureBackfillRequest,
        correlation_id: &str,
    ) -> Result<BackfillStateDto, SyncError> {
        let timer = Instant::now();
        tracing::info!(
            uid = %uid,
            correlationId = %correlation_id,
            operation = "configure_backfill",
            horizon_days = req.horizon_days,
            "configuring progressive backfill"
        );
        let result = self.configure_backfill_inner(uid, req).await;
        let duration_ms = i64::try_from(timer.elapsed().as_millis()).unwrap_or(i64::MAX);
        log_backfill_outcome(
            "configure_backfill",
            uid,
            correlation_id,
            duration_ms,
            &result,
        );
        result
    }

    async fn configure_backfill_inner(
        &self,
        uid: &UserId,
        req: &ConfigureBackfillRequest,
    ) -> Result<BackfillStateDto, SyncError> {
        let user = self
            .user_dir
            .get_user(uid)
            .await?
            .ok_or_else(|| SyncError::NotFound("User profile not found.".to_owned()))?;
        let tz = logic::parse_user_tz(&user.profile.timezone);
        let today = self.clock.today_in_tz(tz);
        let now = self.clock.now_utc();
        let next = logic::configure_backfill_state(
            user.backfill.as_ref(),
            req.horizon_days,
            req.background_assist,
            today,
            now,
        )?;
        self.user_dir
            .update_backfill_state(uid, Some(&next), now)
            .await?;
        Ok(next)
    }

    /// Pauses, resumes, cancels, or updates background-assist on an existing backfill state.
    ///
    /// # Errors
    /// Returns [`SyncError::BadRequest`] when no fields are set, [`SyncError::NotFound`] when no
    /// backfill state exists, [`SyncError::Conflict`] on invalid transitions, or
    /// [`SyncError::Storage`] on persistence failure.
    pub async fn update_backfill(
        &self,
        uid: &UserId,
        req: &UpdateBackfillRequest,
        correlation_id: &str,
    ) -> Result<BackfillStateDto, SyncError> {
        let timer = Instant::now();
        tracing::info!(
            uid = %uid,
            correlationId = %correlation_id,
            operation = "update_backfill",
            "updating progressive backfill state"
        );
        let result = self.update_backfill_inner(uid, req).await;
        let duration_ms = i64::try_from(timer.elapsed().as_millis()).unwrap_or(i64::MAX);
        log_backfill_outcome("update_backfill", uid, correlation_id, duration_ms, &result);
        result
    }

    async fn update_backfill_inner(
        &self,
        uid: &UserId,
        req: &UpdateBackfillRequest,
    ) -> Result<BackfillStateDto, SyncError> {
        if req.action.is_none() && req.background_assist.is_none() {
            return Err(SyncError::BadRequest(
                "At least one of action or background_assist must be provided.".to_owned(),
            ));
        }
        let user = self.user_dir.get_user(uid).await?;
        let existing = user
            .as_ref()
            .and_then(|u| u.backfill.as_ref())
            .ok_or_else(|| {
                SyncError::NotFound("No backfill configuration found for this user.".to_owned())
            })?;
        let now = self.clock.now_utc();
        let next = logic::apply_backfill_action(existing, req.action, req.background_assist, now)?;
        self.user_dir
            .update_backfill_state(uid, Some(&next), now)
            .await?;
        Ok(next)
    }

    /// Executes a Cloud Scheduler batch sync honoring per-user timezones, hourly slot dedup,
    /// and a time-budgeted two-pass historical backfill chip-away.
    ///
    /// # Errors
    /// Returns [`SyncError::Validation`] for invalid slot names or directory storage failure.
    pub async fn run_cron_sync(
        &self,
        req: &CronSyncRequest,
        correlation_id: &str,
    ) -> Result<CronSyncResponse, SyncError> {
        let batch_start = Instant::now();
        let slot = logic::parse_cron_slot(&req.slot)?;
        let triggered_at = req.triggered_at.unwrap_or_else(|| self.clock.now_utc());
        let candidates = self.load_cron_candidates(req).await?;
        log_cron_batch_start(correlation_id, slot.as_str(), candidates.len());
        let mut resp = CronSyncResponse {
            slot: slot.as_str().to_owned(),
            processed_users: 0,
            succeeded: 0,
            partial: 0,
            failed: 0,
            skipped: 0,
            backfill_chunks_run: 0,
            duration_ms: 0,
            results: Vec::new(),
        };
        let mut attempted_backfill = BTreeSet::new();
        let step_params = CronUserStepParams {
            slot,
            triggered_at,
            has_target_uids: req.target_uids.is_some(),
            batch_start,
            correlation_id,
        };
        for user in &candidates {
            if self
                .run_cron_incremental_user(user, &step_params, &mut resp)
                .await
            {
                attempted_backfill.insert(user.uid.clone());
            }
        }
        self.run_cron_backfill_pass(CronBackfillPassParams {
            candidates: &candidates,
            already_attempted: &attempted_backfill,
            trigger: slot.to_trigger(),
            batch_start,
            correlation_id,
            resp: &mut resp,
        })
        .await;
        resp.duration_ms = i64::try_from(batch_start.elapsed().as_millis()).unwrap_or(i64::MAX);
        log_cron_batch_end(correlation_id, &resp);
        Ok(resp)
    }

    async fn run_cron_incremental_user(
        &self,
        user: &User,
        params: &CronUserStepParams<'_>,
        resp: &mut CronSyncResponse,
    ) -> bool {
        resp.processed_users += 1;
        let trigger = if params.has_target_uids {
            params.slot.to_trigger()
        } else if let Some(matched) =
            logic::matching_trigger_for_cron_slot(user, params.slot, params.triggered_at)
        {
            matched
        } else {
            resp.skipped += 1;
            resp.results.push(CronUserResultDto {
                uid: user.uid.as_str().to_owned(),
                status: "skipped".to_owned(),
                job_id: None,
            });
            return false;
        };
        let tz = logic::parse_user_tz(&user.profile.timezone);
        let today = self.clock.today_in_tz(tz);
        let backfill_days = self
            .resolve_cron_backfill_days(&user.uid, today, params.correlation_id)
            .await;
        let sync_req = TriggerSyncRequest {
            start_date: None,
            end_date: None,
            backfill_days: Some(backfill_days),
            include_fit_streams: Some(true),
            historical_backfill: Some(false),
        };
        let outcome = self
            .run_sync_internal(&user.uid, trigger, &sync_req, params.correlation_id)
            .await;
        let inc_ok = outcome.is_ok();
        self.record_cron_user_outcome(CronOutcomeParams {
            resp,
            uid: &user.uid,
            tz,
            triggered_at: params.triggered_at,
            correlation_id: params.correlation_id,
            outcome,
        })
        .await;
        if inc_ok
            && user
                .backfill
                .as_ref()
                .and_then(logic::next_cron_backfill_chunk)
                .is_some()
        {
            let ran = self
                .execute_backfill_chunk(&CronBackfillParams {
                    user,
                    trigger,
                    batch_start: params.batch_start,
                    correlation_id: params.correlation_id,
                })
                .await;
            if ran {
                resp.backfill_chunks_run += 1;
            }
            return true;
        }
        false
    }

    async fn run_cron_backfill_pass(&self, params: CronBackfillPassParams<'_>) {
        for user in params.candidates {
            if params.batch_start.elapsed() >= self.cron_time_budget {
                tracing::info!(
                    correlationId = %params.correlation_id,
                    elapsed_ms = i64::try_from(params.batch_start.elapsed().as_millis()).unwrap_or(i64::MAX),
                    budget_ms = i64::try_from(self.cron_time_budget.as_millis()).unwrap_or(i64::MAX),
                    "stopping cron backfill pass: time budget reached"
                );
                break;
            }
            if params.already_attempted.contains(&user.uid) {
                continue;
            }
            let ran = self
                .execute_backfill_chunk(&CronBackfillParams {
                    user,
                    trigger: params.trigger,
                    batch_start: params.batch_start,
                    correlation_id: params.correlation_id,
                })
                .await;
            if ran {
                params.resp.backfill_chunks_run += 1;
            }
        }
    }

    async fn execute_backfill_chunk(&self, params: &CronBackfillParams<'_>) -> bool {
        if params.batch_start.elapsed() >= self.cron_time_budget {
            return false;
        }
        let Some((chunk_start, chunk_end)) = params
            .user
            .backfill
            .as_ref()
            .and_then(logic::next_cron_backfill_chunk)
        else {
            return false;
        };
        let req = TriggerSyncRequest {
            start_date: Some(chunk_start.format("%Y-%m-%d").to_string()),
            end_date: Some(chunk_end.format("%Y-%m-%d").to_string()),
            backfill_days: None,
            include_fit_streams: Some(false),
            historical_backfill: Some(true),
        };
        let outcome = self
            .run_sync_internal(
                &params.user.uid,
                params.trigger,
                &req,
                params.correlation_id,
            )
            .await;
        log_backfill_chunk_outcome(params, chunk_start, chunk_end, &outcome)
    }

    async fn record_cron_user_outcome(&self, params: CronOutcomeParams<'_>) {
        let CronOutcomeParams {
            resp,
            uid,
            tz,
            triggered_at,
            correlation_id,
            outcome,
        } = params;
        match outcome {
            Ok(job_resp) => {
                let local_slot = logic::compute_local_cron_slot(triggered_at, tz);
                if let Err(err) = self
                    .user_dir
                    .update_cron_watermark(uid, &local_slot, self.clock.now_utc())
                    .await
                {
                    tracing::warn!(
                        uid = %uid,
                        correlationId = %correlation_id,
                        slot = %local_slot,
                        error = %err,
                        "failed updating cron sync watermark"
                    );
                }
                if job_resp.status == "partial" {
                    resp.partial += 1;
                } else {
                    resp.succeeded += 1;
                }
                resp.results.push(CronUserResultDto {
                    uid: uid.as_str().to_owned(),
                    status: job_resp.status,
                    job_id: Some(job_resp.job_id),
                });
            }
            Err(SyncError::Conflict(_)) => {
                resp.skipped += 1;
                resp.results.push(CronUserResultDto {
                    uid: uid.as_str().to_owned(),
                    status: "skipped".to_owned(),
                    job_id: None,
                });
            }
            Err(err) => {
                tracing::warn!(
                    uid = %uid,
                    correlationId = %correlation_id,
                    error = %err,
                    "cron sync failed for user"
                );
                resp.failed += 1;
                resp.results.push(CronUserResultDto {
                    uid: uid.as_str().to_owned(),
                    status: "failed".to_owned(),
                    job_id: None,
                });
            }
        }
    }

    async fn resolve_cron_backfill_days(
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
            Ok(days) if days.is_empty() => 14,
            Ok(_) => 3,
            Err(err) => {
                tracing::warn!(
                    uid = %uid,
                    correlationId = %correlation_id,
                    error = %err,
                    "failed checking wellness history before cron sync; defaulting to 3d backfill"
                );
                3
            }
        }
    }

    async fn load_cron_candidates(&self, req: &CronSyncRequest) -> Result<Vec<User>, SyncError> {
        if let Some(target_uids) = &req.target_uids {
            let mut users = Vec::new();
            for raw in target_uids {
                if let Ok(uid) = UserId::new(raw)
                    && let Some(user) = self.user_dir.get_user(&uid).await?
                {
                    users.push(user);
                }
            }
            return Ok(users);
        }
        self.user_dir.list_cron_enabled_users().await
    }

    pub(super) async fn maybe_advance_backfill_state(
        &self,
        ctx: &SyncPipelineContext,
        completed_at: DateTime<Utc>,
    ) {
        let fresh = match self.user_dir.get_user(&ctx.uid).await {
            Ok(Some(user)) => match user.backfill {
                Some(state) => state,
                None => return,
            },
            Ok(None) => return,
            Err(err) => {
                tracing::warn!(
                    uid = %ctx.uid,
                    job_id = %ctx.job.id,
                    correlationId = %ctx.job.correlation_id,
                    error = %err,
                    "failed re-reading backfill state before advancing; skipping update"
                );
                return;
            }
        };
        let Some(next) = compute_safe_backfill_advance(&fresh, ctx, completed_at) else {
            return;
        };
        if let Err(err) = self
            .user_dir
            .update_backfill_state(&ctx.uid, Some(&next), completed_at)
            .await
        {
            tracing::warn!(
                uid = %ctx.uid,
                job_id = %ctx.job.id,
                correlationId = %ctx.job.correlation_id,
                error = %err,
                "failed persisting advanced backfill state after sync"
            );
        }
    }
}

fn compute_safe_backfill_advance(
    fresh: &BackfillState,
    ctx: &SyncPipelineContext,
    completed_at: DateTime<Utc>,
) -> Option<BackfillState> {
    if !matches!(
        fresh.status,
        BackfillStatus::InProgress | BackfillStatus::Paused
    ) {
        return None;
    }
    let covers_cursor = fresh
        .backfill_cursor_date
        .is_some_and(|c| ctx.job.start_date <= c && ctx.job.end_date >= c);
    if !ctx.is_historical && !covers_cursor {
        return None;
    }
    let mut next = logic::advance_backfill_state(
        fresh,
        ctx.job.start_date,
        ctx.job.end_date,
        &ctx.job.counts,
        completed_at,
    );
    if fresh.status == BackfillStatus::Paused {
        if next.status != BackfillStatus::Completed {
            next.status = BackfillStatus::Paused;
        }
        next.background_assist = fresh.background_assist;
    }
    Some(next)
}

fn log_backfill_outcome(
    operation: &str,
    uid: &UserId,
    correlation_id: &str,
    duration_ms: i64,
    result: &Result<BackfillStateDto, SyncError>,
) {
    match result {
        Ok(dto) => tracing::info!(
            uid = %uid,
            correlationId = %correlation_id,
            operation,
            status = dto.status.as_str(),
            chunks_total = dto.chunks_total,
            background_assist = dto.background_assist,
            duration_ms,
            "progressive backfill operation succeeded"
        ),
        Err(err) => tracing::warn!(
            uid = %uid,
            correlationId = %correlation_id,
            operation,
            duration_ms,
            error = %err,
            "progressive backfill operation failed"
        ),
    }
}

fn log_cron_batch_start(correlation_id: &str, slot: &str, candidates: usize) {
    tracing::info!(
        correlationId = %correlation_id,
        operation = "cron_sync",
        slot,
        candidates,
        "starting cron sync batch"
    );
}

fn log_cron_batch_end(correlation_id: &str, resp: &CronSyncResponse) {
    tracing::info!(
        correlationId = %correlation_id,
        operation = "cron_sync",
        slot = %resp.slot,
        processed_users = resp.processed_users,
        succeeded = resp.succeeded,
        partial = resp.partial,
        failed = resp.failed,
        skipped = resp.skipped,
        backfill_chunks_run = resp.backfill_chunks_run,
        duration_ms = resp.duration_ms,
        "finished cron sync batch"
    );
}

fn log_backfill_chunk_outcome(
    params: &CronBackfillParams<'_>,
    chunk_start: NaiveDate,
    chunk_end: NaiveDate,
    outcome: &Result<SyncJobResponse, SyncError>,
) -> bool {
    match outcome {
        Ok(job) => {
            tracing::info!(
                uid = %params.user.uid,
                job_id = %job.job_id,
                start_date = %chunk_start,
                end_date = %chunk_end,
                correlationId = %params.correlation_id,
                "cron backfill chunk completed"
            );
            true
        }
        Err(err) => {
            log_backfill_chunk_err(params, err);
            false
        }
    }
}

fn log_backfill_chunk_err(params: &CronBackfillParams<'_>, err: &SyncError) {
    if matches!(err, SyncError::Conflict(_)) {
        tracing::info!(
            uid = %params.user.uid,
            correlationId = %params.correlation_id,
            "cron backfill chunk skipped due to active sync lease"
        );
    } else {
        tracing::warn!(
            uid = %params.user.uid,
            correlationId = %params.correlation_id,
            error = %err,
            "cron backfill chunk failed; continuing batch"
        );
    }
}
