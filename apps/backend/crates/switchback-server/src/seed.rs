//! Local development seed data initializer.
//!
//! Populates rich multi-week Switchback athlete data for `dev-athlete-001` in
//! in-memory mode (`STORAGE_MODE=memory && DEV_AUTH_BYPASS=true`) so local dev,
//! Playwright E2E, and Red Team verification work cleanly without credentials.

use chrono::{Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde_json::json;
use switchback_domain::{
    Activity, ActivityId, ActivitySource, AdherenceStatus, AuthMode, BiologicalSex, Clock,
    ConversationId, DecisionLayer, LifeEvent, LifeEventId, LifeEventKind, LifeEventSeverity,
    MessageId, MessageRole, PhysioZones, PlanId, PlanKind, PlanPhase, PlanPriority, PlanStatus,
    PlannedWorkout, Proposal, ProposalDiff, ProposalDiffOp, ProposalId, ProposalStatus,
    ProposalTrigger, RecommendedAction, RecoverySensitivity, SportCategory, StreamChunk,
    StreamSeries, SyncCounts, SyncJob, SyncJobId, SyncStatus, SyncTrigger, Units, User, UserId,
    WorkoutId, WorkoutIntensity, WorkoutStatus, WorkoutType,
};
use switchback_engine::{
    DailyLoadPoint, ReadinessEvaluation, ReadinessInput, build_benchmark_snapshots,
    build_readiness_snapshot, compute_load_series, compute_strength_load_7d, default_hr_zones,
    default_power_zones, derive_cycling_benchmarks, derive_general_health_benchmarks,
    derive_running_benchmarks, derive_swimming_benchmarks, evaluate_readiness,
    life_event_score_penalty,
};
use switchback_providers::{HealthDataProvider, MockHealthDataProvider};

use crate::features::auth::{AuthError, AuthRepo};
use crate::features::coach::models::{
    AppendMessageInput, CoachIntentWire, ConversationRecord, StoredEmbeddedCard,
    StoredMessageUsage, StoredToolCallSummary,
};
use crate::features::coach::repo::CoachRepo;
use crate::features::plans::{PlansRepo, logic as plans_logic};
use crate::features::proposals::ProposalsRepo;
use crate::features::readiness::ReadinessRepo;
use crate::features::sync::models::SyncTriageSummaryDto;
use crate::features::sync::repo::SyncRepo;
use crate::features::telemetry::TelemetryRepo;
use crate::middleware::{DEV_ATHLETE_EMAIL, DEV_ATHLETE_NAME, DEV_ATHLETE_UID};

/// Deterministic seed identifier for the flagship pending proposal.
pub const SEED_PROPOSAL_ID: &str = "prop-001";
/// Deterministic seed identifier for the primary half marathon plan.
pub const SEED_PRIMARY_PLAN_ID: &str = "plan-hm-2027";
/// Deterministic seed identifier for the supporting strength plan.
pub const SEED_SUPPORTING_PLAN_ID: &str = "plan-strength-ongoing";
/// Deterministic seed identifier for today's primary threshold session.
pub const SEED_SESSION_PRIMARY_TODAY: &str = "sess-045";
/// Deterministic seed identifier for today's supporting strength session.
pub const SEED_SESSION_SUPPORTING_TODAY: &str = "sess-046";
/// Deterministic seed identifier for tomorrow's easy shakeout session.
pub const SEED_SESSION_TOMORROW: &str = "sess-047";
/// Deterministic seed identifier for the flagship activity with telemetry streams.
pub const SEED_ACTIVITY_ID: &str = "17823400123";
/// Deterministic seed identifier for the sample coach conversation.
pub const SEED_CONVERSATION_ID: &str = "conv-8821";
/// Deterministic seed identifier for the active travel life event.
pub const SEED_LIFE_EVENT_ID: &str = "evt-001";

/// Seeds only the local development athlete (`dev-athlete-001`) profile if absent.
///
/// # Errors
/// Returns [`AuthError`] if repository lookup or persistence fails.
pub async fn seed_dev_athlete(repo: &dyn AuthRepo, clock: &dyn Clock) -> Result<(), AuthError> {
    let uid = UserId::new(DEV_ATHLETE_UID).map_err(|err| AuthError::Validation {
        field: "uid".to_owned(),
        code: "invalid_id".to_owned(),
        message: err.to_string(),
    })?;
    if repo.get_user(&uid).await?.is_some() {
        return Ok(());
    }

    let now = clock.now_utc();
    let mut user = User::new_with_defaults(
        uid.clone(),
        DEV_ATHLETE_EMAIL,
        DEV_ATHLETE_NAME.to_owned(),
        AuthMode::DevBypass,
        now,
    );
    "America/Denver".clone_into(&mut user.profile.timezone);
    user.profile.units = Units::Metric;
    user.profile.date_of_birth = NaiveDate::from_ymd_opt(1991, 6, 14);
    user.profile.height_cm = Some(178);
    user.profile.sex = Some(BiologicalSex::Male);
    user.profile.primary_sports = vec![
        SportCategory::Running,
        SportCategory::Cycling,
        SportCategory::Swimming,
    ];
    repo.upsert_user(&uid, &user).await?;
    tracing::info!(userId = %uid, "seeded local dev athlete profile");
    Ok(())
}

/// Repository references required to seed a complete local dev Switchback workspace.
pub struct SeedRepos<'a> {
    /// Auth/profile repository.
    pub auth: &'a dyn AuthRepo,
    /// Telemetry repository.
    pub telemetry: &'a dyn TelemetryRepo,
    /// Readiness life-events repository.
    pub readiness: &'a dyn ReadinessRepo,
    /// Plans and workouts repository.
    pub plans: &'a dyn PlansRepo,
    /// Proposals repository.
    pub proposals: &'a dyn ProposalsRepo,
    /// Sync locks and job history repository.
    pub sync: &'a dyn SyncRepo,
    /// Coach conversations and messages repository.
    pub coach: &'a dyn CoachRepo,
}

/// Seeds the full multi-week Switchback dataset for local dev bypass mode (idempotent).
///
/// # Errors
/// Returns an error if any repository fails while writing seed fixtures.
pub async fn seed_dev_workspace(
    repos: &SeedRepos<'_>,
    clock: &dyn Clock,
) -> Result<(), anyhow::Error> {
    seed_dev_athlete(repos.auth, clock).await?;
    let uid = UserId::new(DEV_ATHLETE_UID)?;
    let tz: Tz = "America/Denver".parse()?;
    let today = clock.today_in_tz(tz);
    let now = clock.now_utc();

    // Idempotency check: skip full dataset if primary plan already exists.
    let primary_plan_id = PlanId::new(SEED_PRIMARY_PLAN_ID)?;
    if repos
        .plans
        .get_plan(&uid, &primary_plan_id)
        .await?
        .is_some()
    {
        return Ok(());
    }

    let ctx = SeedContext {
        uid: &uid,
        today,
        now,
    };
    let (mut wellness, mut activities) = fetch_seed_telemetry(today, now).await?;
    seed_plans_and_workouts(&uid, repos.plans, &mut activities, today, now).await?;
    let today_eval =
        persist_seed_telemetry(&ctx, repos.telemetry, &mut wellness, &mut activities).await?;
    let evt = seed_life_event(&uid, repos.readiness, today, now).await?;
    seed_proposal(&ctx, repos.proposals, &today_eval, &evt).await?;
    seed_sync_job(&uid, repos.sync, today, now).await?;
    seed_coach_conversation(&uid, repos.coach, &today_eval, &evt, now).await?;

    tracing::info!(
        userId = %uid,
        today = %today,
        "seeded complete local dev Switchback workspace"
    );
    Ok(())
}

struct SeedContext<'a> {
    uid: &'a UserId,
    today: NaiveDate,
    now: chrono::DateTime<Utc>,
}

async fn fetch_seed_telemetry(
    today: NaiveDate,
    now: chrono::DateTime<Utc>,
) -> Result<(Vec<switchback_domain::DailyWellness>, Vec<Activity>), anyhow::Error> {
    let start = today - Duration::days(41);
    let provider = MockHealthDataProvider::new(arc_fixed_clock(now));
    let wellness = provider.sync_wellness(start, today).await?;
    let mut activities = provider
        .search_activities(&switchback_providers::ActivitySearchQuery {
            start_date: Some(start),
            end_date: Some(today),
            start: 0,
            limit: 100,
            activity_type: None,
            activity_sub_type: None,
        })
        .await?;

    let flagship_id = ActivityId::new(SEED_ACTIVITY_ID)?;
    let flagship = build_flagship_activity(flagship_id, today - Duration::days(2), now)?;
    activities.push(flagship);
    Ok((wellness, activities))
}

async fn persist_seed_telemetry(
    ctx: &SeedContext<'_>,
    repo: &dyn TelemetryRepo,
    wellness: &mut [switchback_domain::DailyWellness],
    activities: &mut [Activity],
) -> Result<ReadinessEvaluation, anyhow::Error> {
    let flagship_id = ActivityId::new(SEED_ACTIVITY_ID)?;
    let flagship_chunk = build_flagship_stream_chunk(flagship_id.clone());

    let cycling_id = activities
        .iter()
        .filter(|a| a.sport_category == SportCategory::Cycling && a.local_date < ctx.today)
        .max_by_key(|a| a.local_date)
        .map(|a| a.id.clone());

    let mut cycling_streams: Vec<(Vec<Option<i64>>, i64)> = Vec::new();
    let cycling_chunk = cycling_id.as_ref().map(|id| {
        let chunk = build_cycling_power_stream_chunk(id.clone());
        cycling_streams.push((chunk.series.power_w.clone(), 30));
        chunk
    });

    for act in activities.iter() {
        repo.insert_or_replace_activity(ctx.uid, act).await?;
    }

    repo.replace_activity_streams(ctx.uid, &flagship_id, &[flagship_chunk], ctx.now)
        .await?;
    if let (Some(id), Some(chunk)) = (cycling_id.as_ref(), cycling_chunk) {
        repo.replace_activity_streams(ctx.uid, id, &[chunk], ctx.now)
            .await?;
    }

    let today_eval = seed_wellness_and_readiness(ctx, repo, wellness, activities).await?;
    seed_zones_and_benchmarks(&SeedZonesInput {
        ctx,
        repo,
        wellness,
        activities,
        cycling_streams: &cycling_streams,
        today_eval: &today_eval,
    })
    .await?;
    Ok(today_eval)
}

fn build_flagship_activity(
    flagship_id: ActivityId,
    flagship_date: NaiveDate,
    now: chrono::DateTime<Utc>,
) -> Result<Activity, anyhow::Error> {
    let flagship_start =
        Utc.from_utc_datetime(&flagship_date.and_hms_opt(13, 30, 0).unwrap_or_default());
    Ok(Activity {
        id: flagship_id,
        source: ActivitySource::Mock,
        provider_activity_id: SEED_ACTIVITY_ID.to_owned(),
        dedup_fingerprint: "seed-flagship-run".to_owned(),
        name: "Morning Table Mesa Threshold".to_owned(),
        sport_category: SportCategory::Running,
        provider_activity_type: "trail_running".to_owned(),
        start_time: flagship_start,
        end_time: Some(flagship_start + Duration::seconds(3120)),
        local_date: flagship_date,
        duration_sec: 3120,
        moving_time_sec: Some(3085),
        distance_m: Some(10_420.0),
        elevation_gain_m: Some(142.0),
        avg_hr_bpm: Some(158),
        max_hr_bpm: Some(177),
        avg_power_w: Some(312),
        normalized_power_w: Some(321),
        max_power_w: Some(388),
        avg_pace_sec_per_km: Some(299.4),
        avg_swim_pace_sec_per_100m: None,
        avg_cadence: Some(176.0),
        calories: Some(684),
        training_load: Some(68.5),
        intensity_factor: Some(0.92),
        tss_source: switchback_domain::TssSource::Hr,
        strength_volume_kg: None,
        strength_sets: None,
        hr_zones_sec: vec![120, 940, 820, 1080, 160],
        power_zones_sec: None,
        laps: vec![switchback_domain::LapSummary {
            lap_number: 1,
            start_offset_sec: 0,
            duration_sec: 600,
            distance_m: Some(1820.0),
            avg_hr_bpm: Some(138),
            avg_power_w: Some(265),
            avg_pace_sec_per_km: Some(329.7),
            avg_cadence: Some(172.0),
        }],
        matched_plan_id: Some(PlanId::new(SEED_PRIMARY_PLAN_ID)?),
        matched_workout_id: None,
        adherence_status: AdherenceStatus::Matched,
        adherence_score: Some(0.94),
        fit_parsed: false,
        stream_chunk_count: 0,
        stream_sample_count: 0,
        user_notes: Some("Crisp morning air; threshold reps felt steady.".to_owned()),
        perceived_exertion: Some(7),
        created_at: now,
        updated_at: now,
    })
}

async fn seed_wellness_and_readiness(
    ctx: &SeedContext<'_>,
    repo: &dyn TelemetryRepo,
    wellness: &mut [switchback_domain::DailyWellness],
    activities: &[Activity],
) -> Result<ReadinessEvaluation, anyhow::Error> {
    let mut daily_loads = Vec::new();
    for day in wellness.iter() {
        let day_tss: f64 = activities
            .iter()
            .filter(|a| a.local_date == day.date)
            .filter_map(|a| a.training_load)
            .sum();
        daily_loads.push(DailyLoadPoint {
            date: day.date,
            tss: day_tss,
        });
    }
    let load_series = compute_load_series(&daily_loads);
    for day in wellness.iter_mut() {
        let day_tss: f64 = activities
            .iter()
            .filter(|a| a.local_date == day.date)
            .filter_map(|a| a.training_load)
            .sum();
        day.total_daily_tss = day_tss;
        repo.upsert_wellness_partial(ctx.uid, day).await?;
    }

    let mut today_eval = None;
    for day in wellness.iter() {
        let history: Vec<_> = wellness
            .iter()
            .filter(|w| w.date <= day.date)
            .cloned()
            .collect();
        let load = load_series.iter().find(|p| p.date == day.date);
        let eval = evaluate_readiness(&ReadinessInput {
            as_of_date: day.date,
            wellness_history: &history,
            load_metrics: load,
            strength_load_7d: compute_strength_load_7d(activities, day.date),
            sensitivity: RecoverySensitivity::Balanced,
            target_sleep_sec: switchback_engine::DEFAULT_TARGET_SLEEP_SEC,
        });
        let snap = build_readiness_snapshot(&eval, ctx.now);
        repo.update_wellness_readiness(
            ctx.uid,
            &crate::features::telemetry::UpdateWellnessReadinessInput {
                date: day.date,
                total_daily_tss: day.total_daily_tss,
                readiness: &snap,
                updated_at: ctx.now,
            },
        )
        .await?;
        if day.date == ctx.today || today_eval.is_none() {
            today_eval = Some(eval);
        }
    }
    today_eval.ok_or_else(|| anyhow::anyhow!("seed wellness history was empty"))
}

struct SeedZonesInput<'a> {
    ctx: &'a SeedContext<'a>,
    repo: &'a dyn TelemetryRepo,
    wellness: &'a [switchback_domain::DailyWellness],
    activities: &'a [Activity],
    cycling_streams: &'a [(Vec<Option<i64>>, i64)],
    today_eval: &'a ReadinessEvaluation,
}

async fn seed_zones_and_benchmarks(input: &SeedZonesInput<'_>) -> Result<(), anyhow::Error> {
    let SeedZonesInput {
        ctx,
        repo,
        wellness,
        activities,
        cycling_streams,
        today_eval,
    } = *input;
    let today = today_eval.date;
    let cyc_refs: Vec<(&[Option<i64>], i64)> = cycling_streams
        .iter()
        .map(|(samples, step)| (samples.as_slice(), *step))
        .collect();
    let cyc_bench = derive_cycling_benchmarks(&cyc_refs, Some(72.4));
    let ftp_watts = cyc_bench.estimated_ftp_watts.or(Some(268));
    let ftp_w_per_kg = cyc_bench
        .w_per_kg
        .map(|v| (v * 100.0).round() / 100.0)
        .or(Some(3.70));
    #[allow(clippy::cast_possible_truncation)] // ALLOW: resting HR bpm fits in i64.
    let resting_hr_bpm = today_eval.resting_hr_bpm.map(|v| v.round() as i64);
    let zones = PhysioZones {
        as_of_date: today,
        weight_kg: Some(72.4),
        vo2_max_running: Some(53.2),
        vo2_max_cycling: Some(55.0),
        fitness_age: Some(29.0),
        resting_hr_bpm,
        resting_hr_baseline_30d: today_eval
            .rhr_baseline_30d_bpm
            .map(|v| (v * 10.0).round() / 10.0),
        hrv_baseline_7d_ms: today_eval
            .hrv_baseline_7d_ms
            .map(|v| (v * 10.0).round() / 10.0),
        hrv_baseline_30d_ms: today_eval
            .hrv_baseline_30d_ms
            .map(|v| (v * 10.0).round() / 10.0),
        estimated_ftp_watts: ftp_watts,
        estimated_ftp_w_per_kg: ftp_w_per_kg,
        critical_swim_speed_sec_per_100m: Some(106.0),
        hr_zones: default_hr_zones(192),
        power_zones: default_power_zones(ftp_watts.unwrap_or(268)),
        updated_at: ctx.now,
    };
    repo.upsert_physio_zones(ctx.uid, &zones).await?;

    let vo2_points: Vec<(NaiveDate, f64)> = wellness
        .iter()
        .filter_map(|w| w.vo2_max.and_then(|v| v.running).map(|val| (w.date, val)))
        .collect();
    let hrv_values: Vec<f64> = wellness
        .iter()
        .filter_map(|w| w.hrv.as_ref().and_then(|h| h.last_night_avg_ms))
        .collect();
    let run_bench = derive_running_benchmarks(activities, Some(1.2));
    let swim_bench = derive_swimming_benchmarks(Some(106.0), activities);
    let general_bench =
        derive_general_health_benchmarks(&vo2_points, &hrv_values, activities, today);
    let snaps = build_benchmark_snapshots(&switchback_engine::BenchmarkSnapshotInput {
        recorded_date: today,
        running: run_bench.as_ref(),
        cycling: &cyc_bench,
        swimming: &swim_bench,
        health: &general_bench,
        computed_at: ctx.now,
    });
    repo.upsert_benchmarks(ctx.uid, &snaps).await?;
    Ok(())
}

fn finalize_seed_stream_chunk(
    activity_id: ActivityId,
    end_offset_sec: i64,
    resolution: &str,
    series: StreamSeries,
) -> StreamChunk {
    let sample_count = i64::try_from(series.t_s.len()).unwrap_or(0);
    StreamChunk {
        id: "chunk_0000".to_owned(),
        activity_id,
        chunk_index: 0,
        start_offset_sec: 0,
        end_offset_sec,
        sample_count,
        resolution: resolution.to_owned(),
        series,
    }
}

fn build_flagship_stream_chunk(activity_id: ActivityId) -> StreamChunk {
    let sample_count = 120usize;
    let mut series = StreamSeries {
        t_s: Vec::with_capacity(sample_count),
        hr_bpm: Vec::with_capacity(sample_count),
        power_w: Vec::with_capacity(sample_count),
        cadence: Vec::with_capacity(sample_count),
        speed_mps: Vec::with_capacity(sample_count),
        altitude_m: Vec::with_capacity(sample_count),
        lat_deg: Vec::with_capacity(sample_count),
        lng_deg: Vec::with_capacity(sample_count),
        temp_c: Vec::with_capacity(sample_count),
    };
    for idx in 0..sample_count {
        let i = i64::try_from(idx).unwrap_or(0);
        #[allow(clippy::cast_precision_loss)] // ALLOW: Deterministic sample index waveform.
        let f = idx as f64;
        series.t_s.push(i * 26);
        series
            .hr_bpm
            .push(Some(124 + (i * 48 / 120) + ((i % 9) - 4)));
        series
            .power_w
            .push(Some(245 + (i * 95 / 120) + ((i % 7) * 6)));
        series.cadence.push(Some(170.0 + (f / 20.0)));
        series.speed_mps.push(Some(2.95 + (f / 180.0)));
        series.altitude_m.push(Some(1630.0 + (f * 0.8)));
        series.lat_deg.push(Some(39.9812 + (f * 0.0001)));
        series.lng_deg.push(Some(-105.2705 - (f * 0.0001)));
        series.temp_c.push(Some(6.5 - (f * 0.005)));
    }
    finalize_seed_stream_chunk(activity_id, 3094, "5s", series)
}

fn build_cycling_power_stream_chunk(activity_id: ActivityId) -> StreamChunk {
    // 121 samples at 30s intervals = 3600s (60m), ensuring all 5 power curve buckets
    // (5s: 580W, 1m: 405W, 5m: 325W, 20m: 282W -> FTP 268W / 3.70 W/kg, 60m: 235W).
    let sample_count = 121usize;
    let mut series = StreamSeries {
        t_s: Vec::with_capacity(sample_count),
        hr_bpm: Vec::with_capacity(sample_count),
        power_w: Vec::with_capacity(sample_count),
        cadence: Vec::with_capacity(sample_count),
        speed_mps: Vec::with_capacity(sample_count),
        altitude_m: Vec::with_capacity(sample_count),
        lat_deg: Vec::with_capacity(sample_count),
        lng_deg: Vec::with_capacity(sample_count),
        temp_c: Vec::with_capacity(sample_count),
    };
    for idx in 0..sample_count {
        let i = i64::try_from(idx).unwrap_or(0);
        #[allow(clippy::cast_precision_loss)] // ALLOW: Deterministic sample index waveform.
        let f = idx as f64;
        let watts = match idx {
            0 => 580,
            1 => 230,
            2..10 => 305,
            10..40 => 268,
            _ => 211,
        };
        series.t_s.push(i * 30);
        series
            .hr_bpm
            .push(Some(142 + (i * 22 / 120) - (i / 60 * 6)));
        series.power_w.push(Some(watts));
        series.cadence.push(Some(88.0 + ((f % 5.0) - 2.0)));
        series.speed_mps.push(Some(8.6 + (f / 200.0)));
        series.altitude_m.push(Some(1615.0 + (f * 1.1)));
        series.lat_deg.push(Some(40.0150 + (f * 0.0005)));
        series.lng_deg.push(Some(-105.2705 - (f * 0.0003)));
        series.temp_c.push(Some(11.0 + (f * 0.01)));
    }
    finalize_seed_stream_chunk(activity_id, 3600, "30s", series)
}

async fn seed_plans_and_workouts(
    uid: &UserId,
    repo: &dyn PlansRepo,
    activities: &mut [Activity],
    today: NaiveDate,
    now: chrono::DateTime<Utc>,
) -> Result<(), anyhow::Error> {
    let primary_id = PlanId::new(SEED_PRIMARY_PLAN_ID)?;
    let primary_workouts = build_primary_workouts(&primary_id, activities, today, now)?;

    let mut primary_plan = switchback_domain::TrainingPlan {
        id: primary_id,
        title: "Spring Half Marathon — Sub 1:45".to_owned(),
        description: "Focus on threshold durability without ACWR spikes above 1.3.".to_owned(),
        kind: PlanKind::DateBound,
        priority: PlanPriority::Primary,
        status: PlanStatus::Active,
        sports: vec![SportCategory::Running],
        start_date: today - Duration::days(30),
        target_date: Some(today + Duration::days(108)),
        goal_metric: Some(switchback_domain::GoalMetric {
            metric_type: "race_time_sec".to_owned(),
            distance_label: Some("Half Marathon".to_owned()),
            target_value: 6300.0,
            unit: "sec".to_owned(),
        }),
        weekly_target_hours: Some(6.0),
        weekly_target_load: Some(320.0),
        current_phase: PlanPhase::Build,
        progress_pct: 0.0,
        created_at: now - Duration::days(30),
        updated_at: now,
    };
    primary_plan.progress_pct =
        plans_logic::compute_progress_pct(&primary_plan, &primary_workouts, today);

    repo.create_plan_with_workouts(uid, &primary_plan, &primary_workouts)
        .await?;
    seed_supporting_plan(uid, repo, activities, today, now).await
}

struct MatchActivitiesParams<'a> {
    plan_id: &'a PlanId,
    priority: PlanPriority,
    sport: SportCategory,
    today: NaiveDate,
    now: chrono::DateTime<Utc>,
    workout_ids: &'a [&'a str],
}

fn match_past_activities_to_workouts(
    params: &MatchActivitiesParams<'_>,
    activities: &mut [Activity],
) -> Result<Vec<PlannedWorkout>, anyhow::Error> {
    let MatchActivitiesParams {
        plan_id,
        priority,
        sport,
        today,
        now,
        workout_ids,
    } = *params;
    let mut candidate_indices: Vec<usize> = activities
        .iter()
        .enumerate()
        .filter(|(_, a)| a.sport_category == sport && a.local_date < today)
        .map(|(idx, _)| idx)
        .collect();
    // Prefer newest dates first, breaking ties so SEED_ACTIVITY_ID is matched first.
    candidate_indices.sort_by(|&a, &b| {
        activities[b]
            .local_date
            .cmp(&activities[a].local_date)
            .then_with(|| {
                let a_flag = activities[a].id.as_str() == SEED_ACTIVITY_ID;
                let b_flag = activities[b].id.as_str() == SEED_ACTIVITY_ID;
                b_flag.cmp(&a_flag)
            })
    });

    let mut matched = Vec::new();
    for (idx, wid_raw) in candidate_indices.into_iter().zip(workout_ids.iter()) {
        let wid = WorkoutId::new(*wid_raw)?;
        let act = &mut activities[idx];
        let tss = act.training_load.unwrap_or(45.0);
        let adherence = act.adherence_score.unwrap_or(0.95);
        act.matched_plan_id = Some(plan_id.clone());
        act.matched_workout_id = Some(wid.clone());
        act.adherence_status = AdherenceStatus::Matched;
        act.adherence_score = Some(adherence);

        let (workout_type, intensity) = if sport == SportCategory::Strength {
            (WorkoutType::Strength, WorkoutIntensity::Strength)
        } else if tss >= 58.0 {
            (WorkoutType::Threshold, WorkoutIntensity::Threshold)
        } else {
            (WorkoutType::Easy, WorkoutIntensity::Easy)
        };
        matched.push(PlannedWorkout {
            id: wid,
            plan_id: plan_id.clone(),
            plan_priority: priority,
            date: act.local_date,
            sort_order: 0,
            title: act.name.clone(),
            description: format!(
                "Completed {} session matched from synced activity.",
                act.name
            ),
            sport_category: sport,
            workout_type,
            intensity,
            status: WorkoutStatus::Completed,
            planned_duration_sec: act.duration_sec,
            planned_distance_m: act.distance_m,
            planned_tss: tss,
            matched_activity_id: Some(act.id.clone()),
            actual_duration_sec: Some(act.duration_sec),
            actual_tss: Some(tss),
            adherence_score: Some(adherence),
            modified_by_proposal_id: None,
            created_at: now - Duration::days(14),
            updated_at: now,
        });
    }
    Ok(matched)
}

fn build_primary_workouts(
    primary_id: &PlanId,
    activities: &mut [Activity],
    today: NaiveDate,
    now: chrono::DateTime<Utc>,
) -> Result<Vec<PlannedWorkout>, anyhow::Error> {
    let mut workouts = match_past_activities_to_workouts(
        &MatchActivitiesParams {
            plan_id: primary_id,
            priority: PlanPriority::Primary,
            sport: SportCategory::Running,
            today,
            now,
            workout_ids: &["sess-044", "sess-043", "sess-042"],
        },
        activities,
    )?;
    let primary_id = primary_id.clone();
    workouts.extend(vec![
        PlannedWorkout {
            id: WorkoutId::new(SEED_SESSION_PRIMARY_TODAY)?,
            plan_id: primary_id.clone(),
            plan_priority: PlanPriority::Primary,
            date: today,
            sort_order: 0,
            title: "Threshold Intervals 3x10m".to_owned(),
            description: "15m Z2 warmup, 3x10m @ 4:40-4:48/km (2m jog), 10m cooldown".to_owned(),
            sport_category: SportCategory::Running,
            workout_type: WorkoutType::Threshold,
            intensity: WorkoutIntensity::Threshold,
            status: WorkoutStatus::Scheduled,
            planned_duration_sec: 55 * 60,
            planned_distance_m: Some(11_000.0),
            planned_tss: 62.0,
            matched_activity_id: None,
            actual_duration_sec: None,
            actual_tss: None,
            adherence_score: None,
            modified_by_proposal_id: None,
            created_at: now - Duration::days(14),
            updated_at: now,
        },
        PlannedWorkout {
            id: WorkoutId::new(SEED_SESSION_TOMORROW)?,
            plan_id: primary_id.clone(),
            plan_priority: PlanPriority::Primary,
            date: today + Duration::days(1),
            sort_order: 0,
            title: "Easy Shakeout 40m".to_owned(),
            description: "Relaxed aerobic flush in Zone 2.".to_owned(),
            sport_category: SportCategory::Running,
            workout_type: WorkoutType::Easy,
            intensity: WorkoutIntensity::Easy,
            status: WorkoutStatus::Scheduled,
            planned_duration_sec: 40 * 60,
            planned_distance_m: Some(7_200.0),
            planned_tss: 28.0,
            matched_activity_id: None,
            actual_duration_sec: None,
            actual_tss: None,
            adherence_score: None,
            modified_by_proposal_id: None,
            created_at: now - Duration::days(14),
            updated_at: now,
        },
        PlannedWorkout {
            id: WorkoutId::new("sess-048")?,
            plan_id: primary_id,
            plan_priority: PlanPriority::Primary,
            date: today + Duration::days(3),
            sort_order: 0,
            title: "Long Aerobic Progression Run".to_owned(),
            description: "90m mostly Z2, final 15m steady tempo.".to_owned(),
            sport_category: SportCategory::Running,
            workout_type: WorkoutType::Long,
            intensity: WorkoutIntensity::Moderate,
            status: WorkoutStatus::Scheduled,
            planned_duration_sec: 90 * 60,
            planned_distance_m: Some(16_500.0),
            planned_tss: 88.0,
            matched_activity_id: None,
            actual_duration_sec: None,
            actual_tss: None,
            adherence_score: None,
            modified_by_proposal_id: None,
            created_at: now - Duration::days(14),
            updated_at: now,
        },
    ]);
    Ok(workouts)
}

async fn seed_supporting_plan(
    uid: &UserId,
    repo: &dyn PlansRepo,
    activities: &mut [Activity],
    today: NaiveDate,
    now: chrono::DateTime<Utc>,
) -> Result<(), anyhow::Error> {
    let supporting_id = PlanId::new(SEED_SUPPORTING_PLAN_ID)?;
    let mut supporting_workouts = match_past_activities_to_workouts(
        &MatchActivitiesParams {
            plan_id: &supporting_id,
            priority: PlanPriority::Supporting,
            sport: SportCategory::Strength,
            today,
            now,
            workout_ids: &["sess-str-042", "sess-str-041"],
        },
        activities,
    )?;
    supporting_workouts.push(PlannedWorkout {
        id: WorkoutId::new(SEED_SESSION_SUPPORTING_TODAY)?,
        plan_id: supporting_id.clone(),
        plan_priority: PlanPriority::Supporting,
        date: today,
        sort_order: 1,
        title: "Heavy Lower Strength & Core".to_owned(),
        description: "Split squats, RDLs, calf raises, anti-rotation core.".to_owned(),
        sport_category: SportCategory::Strength,
        workout_type: WorkoutType::Strength,
        intensity: WorkoutIntensity::Strength,
        status: WorkoutStatus::Scheduled,
        planned_duration_sec: 45 * 60,
        planned_distance_m: None,
        planned_tss: 48.0,
        matched_activity_id: None,
        actual_duration_sec: None,
        actual_tss: None,
        adherence_score: None,
        modified_by_proposal_id: None,
        created_at: now - Duration::days(14),
        updated_at: now,
    });

    let mut supporting_plan = switchback_domain::TrainingPlan {
        id: supporting_id,
        title: "Durability & Base Strength".to_owned(),
        description: "Ongoing injury-prevention strength and tendon resilience.".to_owned(),
        kind: PlanKind::Ongoing,
        priority: PlanPriority::Supporting,
        status: PlanStatus::Active,
        sports: vec![SportCategory::Strength],
        start_date: today - Duration::days(60),
        target_date: None,
        goal_metric: None,
        weekly_target_hours: Some(2.0),
        weekly_target_load: Some(100.0),
        current_phase: PlanPhase::Maintenance,
        progress_pct: 0.0,
        created_at: now - Duration::days(60),
        updated_at: now,
    };
    supporting_plan.progress_pct =
        plans_logic::compute_progress_pct(&supporting_plan, &supporting_workouts, today);
    repo.create_plan_with_workouts(uid, &supporting_plan, &supporting_workouts)
        .await?;
    Ok(())
}

async fn seed_life_event(
    uid: &UserId,
    repo: &dyn ReadinessRepo,
    today: NaiveDate,
    now: chrono::DateTime<Utc>,
) -> Result<LifeEvent, anyhow::Error> {
    let evt = LifeEvent {
        id: LifeEventId::new(SEED_LIFE_EVENT_ID)?,
        kind: LifeEventKind::Travel,
        title: "Red-eye flight to Denver".to_owned(),
        start_date: today - Duration::days(1),
        end_date: today,
        severity: LifeEventSeverity::Moderate,
        notes: "Overnight flight, 4.5h sleep in cabin.".to_owned(),
        impact_tags: vec!["sleep_disruption".to_owned(), "travel".to_owned()],
        active: true,
        triggered_proposal_id: Some(ProposalId::new(SEED_PROPOSAL_ID)?),
        created_at: now - Duration::hours(6),
        updated_at: now - Duration::hours(6),
    };
    repo.upsert_life_event(uid, &evt).await?;
    Ok(evt)
}

fn format_seed_readiness_brief(
    eval: &ReadinessEvaluation,
    evt: &LifeEvent,
) -> (i64, String, String, String) {
    let penalty = life_event_score_penalty(std::slice::from_ref(evt));
    #[allow(clippy::cast_possible_truncation)] // ALLOW: clamped to 0..=100.
    let adjusted_score = (eval.score - penalty).clamp(0.0, 100.0).round() as i64;
    let status_wire = crate::features::readiness::models::enum_to_wire(&eval.status);
    let hrv_clause = match (eval.hrv_delta_pct, eval.hrv_ms, eval.hrv_baseline_30d_ms) {
        (Some(delta), Some(hrv), Some(base)) if delta < 0.0 => format!(
            "HRV dropped {:.1}% below your 30-day baseline ({hrv:.1} vs {base:.1} ms)",
            delta.abs()
        ),
        (Some(delta), Some(hrv), Some(base)) => {
            format!("HRV is {delta:.1}% above your 30-day baseline ({hrv:.1} vs {base:.1} ms)")
        }
        _ => "HRV baseline is still stabilizing".to_owned(),
    };
    #[allow(clippy::cast_precision_loss)] // ALLOW: sleep seconds fit cleanly in f64.
    let sleep_h = eval
        .sleep_duration_sec
        .map_or(0.0, |s| (s as f64) / 3_600.0);
    #[allow(clippy::cast_precision_loss)] // ALLOW: 7d sleep debt fits cleanly in f64.
    let debt_h = eval.sleep_debt_sec_7d.map_or(0.0, |s| (s as f64) / 3_600.0);
    let acwr = eval.acwr.unwrap_or(0.0);
    let brief = format!(
        "{hrv_clause}, sleep was {sleep_h:.1}h ({debt_h:.1}h 7-day debt), and ACWR reached {acwr:.2} — readiness is {adjusted_score} ({status_wire}) after yesterday's red-eye flight."
    );
    let coach_msg = format!(
        "{hrv_clause}, sleep was {sleep_h:.1}h ({debt_h:.1}h 7-day debt), and ACWR reached {acwr:.2} (readiness {adjusted_score}, {status_wire}) after your red-eye flight. Swapping today's threshold run for 35m Easy Z2 protects your Half Marathon build."
    );
    let tool_summary = format!("Score {adjusted_score} ({status_wire}), ACWR {acwr:.2}");
    (adjusted_score, brief, coach_msg, tool_summary)
}

async fn seed_proposal(
    ctx: &SeedContext<'_>,
    repo: &dyn ProposalsRepo,
    today_eval: &ReadinessEvaluation,
    evt: &LifeEvent,
) -> Result<(), anyhow::Error> {
    let SeedContext { uid, today, now } = *ctx;
    let primary_plan_id = PlanId::new(SEED_PRIMARY_PLAN_ID)?;
    let supporting_plan_id = PlanId::new(SEED_SUPPORTING_PLAN_ID)?;
    let prop_id = ProposalId::new(SEED_PROPOSAL_ID)?;
    let tomorrow = today + Duration::days(1);
    let saturday = today + Duration::days(2);
    let (_, situational_brief, _, _) = format_seed_readiness_brief(today_eval, evt);
    let proposal = Proposal {
        id: prop_id,
        status: ProposalStatus::Pending,
        trigger: ProposalTrigger::Sync,
        decision_layer: DecisionLayer::Mock,
        recommended_action: RecommendedAction::DowngradeToday,
        title: "Swap today's threshold run for Easy Zone 2".to_owned(),
        situational_brief,
        rationale: "Moving Threshold Intervals to Saturday protects your Primary Half Marathon plan while trimming Supporting strength load.".to_owned(),
        overtraining_risk: 0.78,
        missed_key_session: 0.12,
        schedule_conflict: 0.48,
        confidence: 0.86,
        affected_plan_ids: vec![primary_plan_id.clone(), supporting_plan_id],
        diffs: vec![
            ProposalDiff {
                diff_id: "diff-1".to_owned(),
                operation: ProposalDiffOp::ModifySession,
                plan_id: primary_plan_id.clone(),
                plan_priority: PlanPriority::Primary,
                session_id: Some(WorkoutId::new(SEED_SESSION_PRIMARY_TODAY)?),
                before: Some(
                    json!({
                        "date": today.to_string(),
                        "title": "Threshold Intervals 3x10m",
                        "intensity": "threshold",
                        "planned_duration_min": 55,
                        "planned_load": 62.0
                    })
                    .to_string(),
                ),
                after: Some(
                    json!({
                        "date": today.to_string(),
                        "title": "Easy Aerobic Zone 2",
                        "intensity": "easy",
                        "planned_duration_min": 35,
                        "planned_load": 26.0
                    })
                    .to_string(),
                ),
                summary: "Downgrade today's threshold intervals to 35m Easy Z2.".to_owned(),
            },
            ProposalDiff {
                diff_id: "diff-2".to_owned(),
                operation: ProposalDiffOp::MoveSession,
                plan_id: primary_plan_id,
                plan_priority: PlanPriority::Primary,
                session_id: Some(WorkoutId::new(SEED_SESSION_TOMORROW)?),
                before: Some(
                    json!({
                        "date": tomorrow.to_string(),
                        "title": "Easy Shakeout 40m",
                        "intensity": "easy",
                        "planned_duration_min": 40,
                        "planned_load": 28.0
                    })
                    .to_string(),
                ),
                after: Some(
                    json!({
                        "date": saturday.to_string(),
                        "title": "Threshold Intervals 3x10m",
                        "intensity": "threshold",
                        "planned_duration_min": 55,
                        "planned_load": 62.0
                    })
                    .to_string(),
                ),
                summary: "Reschedule quality run after recovery day.".to_owned(),
            },
        ],
        sync_job_id: Some(SyncJobId::new("5b07c8be-32a2-4be4-9d5f-710c2d96cb01")?),
        life_event_id: Some(LifeEventId::new(SEED_LIFE_EVENT_ID)?),
        conversation_id: None,
        idempotency_token: "seed-prop-001".to_owned(),
        decision_note: None,
        decided_at: None,
        expires_at: now + Duration::hours(72),
        version: 1,
        created_at: now - Duration::hours(2),
        updated_at: now - Duration::hours(2),
    };
    repo.create_proposal(uid, &proposal).await?;
    Ok(())
}

async fn seed_sync_job(
    uid: &UserId,
    repo: &dyn SyncRepo,
    today: NaiveDate,
    now: chrono::DateTime<Utc>,
) -> Result<(), anyhow::Error> {
    let job = SyncJob {
        id: SyncJobId::new("5b07c8be-32a2-4be4-9d5f-710c2d96cb01")?,
        trigger: SyncTrigger::CronMorning,
        provider: "garmin_personal_api".to_owned(),
        status: SyncStatus::Completed,
        started_at: now - Duration::hours(2),
        completed_at: Some(now - Duration::hours(2) + Duration::seconds(2)),
        duration_ms: Some(2040),
        start_date: today - Duration::days(7),
        end_date: today,
        counts: SyncCounts {
            wellness_days_upserted: 8,
            activities_upserted: 6,
            streams_parsed: 1,
            benchmarks_updated: 1,
            proposals_created: 1,
        },
        warnings: Vec::new(),
        error_message: None,
        correlation_id: "seed-cron-001".to_owned(),
    };
    let triage = SyncTriageSummaryDto {
        decision_layer: "mock".to_owned(),
        recommended_action: "downgrade_today".to_owned(),
        overtraining_risk: 0.78,
    };
    let _ = repo.acquire_lease_and_start_job(uid, &job, 180).await?;
    repo.release_lease_and_finalize_job(uid, &job, Some(&triage))
        .await?;
    Ok(())
}

async fn seed_coach_conversation(
    uid: &UserId,
    repo: &dyn CoachRepo,
    today_eval: &ReadinessEvaluation,
    evt: &LifeEvent,
    now: chrono::DateTime<Utc>,
) -> Result<(), anyhow::Error> {
    let (_, _, coach_msg, tool_summary) = format_seed_readiness_brief(today_eval, evt);
    let conv_id = ConversationId::new(SEED_CONVERSATION_ID)?;
    let conv = ConversationRecord {
        id: conv_id.clone(),
        title: "Adjusting threshold week after travel".to_owned(),
        proposal_id: Some(ProposalId::new(SEED_PROPOSAL_ID)?),
        plan_id: Some(PlanId::new(SEED_PRIMARY_PLAN_ID)?),
        archived: false,
        message_count: 0,
        last_sequence: 0,
        last_message_at: now - Duration::minutes(30),
        last_intent: Some(CoachIntentWire::ExplainAdjustment.as_str().to_owned()),
        last_message_preview: None,
        active_plan_ids: vec![SEED_PRIMARY_PLAN_ID.to_owned()],
        total_input_tokens: 0,
        total_output_tokens: 0,
        total_cost_micro_usd: 0,
        created_at: now - Duration::minutes(35),
        updated_at: now - Duration::minutes(30),
    };
    repo.create_conversation(uid, &conv).await?;
    repo.append_message(
        uid,
        &conv_id,
        AppendMessageInput {
            id: MessageId::new("msg-001")?,
            role: MessageRole::User,
            content: "Why should I skip threshold intervals today?".to_owned(),
            intent: Some(CoachIntentWire::ExplainAdjustment.as_str().to_owned()),
            provider: None,
            model: None,
            decision_layer: None,
            tool_calls_summary: Vec::new(),
            embedded_cards: Vec::new(),
            usage: None,
            correlation_id: "seed-conv-001".to_owned(),
            created_at: now - Duration::minutes(32),
            last_message_preview: None,
        },
    )
    .await?;
    repo.append_message(
        uid,
        &conv_id,
        AppendMessageInput {
            id: MessageId::new("msg-002")?,
            role: MessageRole::Assistant,
            content: coach_msg,
            intent: Some(CoachIntentWire::ExplainAdjustment.as_str().to_owned()),
            provider: Some("mock".to_owned()),
            model: Some("mock-coach-v1".to_owned()),
            decision_layer: Some("mock".to_owned()),
            tool_calls_summary: vec![StoredToolCallSummary {
                tool_call_id: "tc-1".to_owned(),
                tool_name: "get_readiness_summary".to_owned(),
                status: "ok".to_owned(),
                latency_ms: 4,
                args_summary: "{}".to_owned(),
                result_summary: tool_summary,
            }],
            embedded_cards: vec![StoredEmbeddedCard::FormCueCard {
                exercise_name: "Hip Hinge Mobility Drill".to_owned(),
                cues: vec![
                    "Neutral spine".to_owned(),
                    "Drive hips back slowly".to_owned(),
                    "Stop short of lumbar rounding".to_owned(),
                ],
                youtube_search_url:
                    "https://www.youtube.com/results?search_query=hip+hinge+mobility+drill+runners"
                        .to_owned(),
            }],
            usage: Some(StoredMessageUsage {
                input_tokens: 412,
                output_tokens: 186,
                jev_calls: 1,
                estimated_cost_micro_usd: 0,
            }),
            correlation_id: "seed-conv-001".to_owned(),
            created_at: now - Duration::minutes(30),
            last_message_preview: Some(
                "Swapping today's threshold run for 35m Easy Z2...".to_owned(),
            ),
        },
    )
    .await?;
    Ok(())
}

fn arc_fixed_clock(now: chrono::DateTime<Utc>) -> std::sync::Arc<dyn Clock> {
    std::sync::Arc::new(switchback_domain::FixedClock::new(now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::auth::mock_repo::MockAuthRepo;
    use crate::features::coach::mock_repo::MockCoachRepo;
    use crate::features::plans::MockPlansRepo;
    use crate::features::proposals::MockProposalsRepo;
    use crate::features::readiness::MockReadinessRepo;
    use crate::features::sync::mock_repo::MockSyncRepo;
    use crate::features::telemetry::mock_repo::MockTelemetryRepo;
    use crate::features::telemetry::service::TelemetryService;
    use std::sync::Arc;
    use switchback_domain::FixedClock;

    #[tokio::test]
    async fn test_seed_dev_athlete_is_idempotent_and_sets_profile_fields() {
        let repo = MockAuthRepo::new();
        let clock = FixedClock::new(Utc.with_ymd_and_hms(2026, 12, 31, 4, 0, 0).unwrap());

        seed_dev_athlete(&repo, &clock).await.unwrap();
        seed_dev_athlete(&repo, &clock).await.unwrap();

        let uid = UserId::new(DEV_ATHLETE_UID).unwrap();
        let user = repo.get_user(&uid).await.unwrap().unwrap();
        assert_eq!(user.email, DEV_ATHLETE_EMAIL);
        assert_eq!(user.profile.display_name, DEV_ATHLETE_NAME);
        assert_eq!(user.profile.timezone, "America/Denver");
        assert_eq!(user.profile.height_cm, Some(178));
    }

    #[tokio::test]
    async fn test_seed_dev_workspace_populates_all_slices_idempotently() {
        let auth = MockAuthRepo::new();
        let tel = Arc::new(MockTelemetryRepo::new());
        let ready = MockReadinessRepo::new();
        let plans: Arc<dyn PlansRepo> = Arc::new(MockPlansRepo::new());
        let props = MockProposalsRepo::new(Arc::clone(&plans));
        let sync = MockSyncRepo::new();
        let coach = MockCoachRepo::new();
        let clock = Arc::new(FixedClock::new(
            Utc.with_ymd_and_hms(2026, 12, 31, 16, 0, 0).unwrap(),
        ));

        let seed_repos = SeedRepos {
            auth: &auth,
            telemetry: tel.as_ref(),
            readiness: &ready,
            plans: plans.as_ref(),
            proposals: &props,
            sync: &sync,
            coach: &coach,
        };
        seed_dev_workspace(&seed_repos, clock.as_ref())
            .await
            .unwrap();
        seed_dev_workspace(&seed_repos, clock.as_ref())
            .await
            .unwrap();

        let uid = UserId::new(DEV_ATHLETE_UID).unwrap();
        let tz: Tz = "America/Denver".parse().unwrap();
        let today = clock.today_in_tz(tz);

        let prop = props
            .get_proposal(&uid, &ProposalId::new(SEED_PROPOSAL_ID).unwrap())
            .await
            .unwrap()
            .unwrap();
        assert!(!prop.situational_brief.contains("47.2 vs 58.4"));
        assert!(!prop.situational_brief.contains("4.6h 7-day debt"));

        assert!(
            tel.get_activity(&uid, &ActivityId::new(SEED_ACTIVITY_ID).unwrap())
                .await
                .unwrap()
                .is_some_and(|a| a.fit_parsed)
        );

        let all_plans = plans.list_plans(&uid, None, None).await.unwrap();
        assert_eq!(all_plans.len(), 2);
        let ctx = SeedCheckCtx {
            uid: &uid,
            today,
            prop: &prop,
            all_plans: &all_plans,
            tel: &tel,
            ready: &ready,
            plans: &plans,
            coach: &coach,
            clock: &clock,
        };
        assert_seeded_cross_view_consistency(&ctx).await;
    }

    struct SeedCheckCtx<'a> {
        uid: &'a UserId,
        today: NaiveDate,
        prop: &'a Proposal,
        all_plans: &'a [switchback_domain::TrainingPlan],
        tel: &'a Arc<MockTelemetryRepo>,
        ready: &'a MockReadinessRepo,
        plans: &'a Arc<dyn PlansRepo>,
        coach: &'a MockCoachRepo,
        clock: &'a Arc<FixedClock>,
    }

    async fn assert_seeded_cross_view_consistency(ctx: &SeedCheckCtx<'_>) {
        let SeedCheckCtx {
            uid,
            today,
            prop,
            all_plans,
            tel,
            ready,
            plans,
            coach,
            clock,
        } = *ctx;
        let mut all_workouts = Vec::new();
        for plan in all_plans {
            let workouts = plans.list_workouts_for_plan(uid, &plan.id).await.unwrap();
            let adh = plans_logic::compute_adherence_pct(&workouts, today);
            assert!(adh > 0.0, "expected seeded adherence > 0 for {}", plan.id);
            assert!(
                workouts.iter().any(
                    |w| w.status == WorkoutStatus::Completed && w.matched_activity_id.is_some()
                )
            );
            all_workouts.extend(workouts);
        }

        let wellness = tel
            .list_wellness(uid, today - Duration::days(69), today)
            .await
            .unwrap();
        let acts = tel
            .list_activities(
                uid,
                &crate::features::telemetry::repo::ActivityQueryFilter {
                    start_date: Some(today - Duration::days(69)),
                    end_date: Some(today),
                    sport: None,
                    search: None,
                    limit: 100,
                    cursor: None,
                },
            )
            .await
            .unwrap()
            .items;
        let events = ready
            .list_life_events(uid, Some(today), Some(today), true)
            .await
            .unwrap();
        let daily_loads =
            crate::features::readiness::logic::build_daily_load_points(&wellness, &acts);
        let load_series = compute_load_series(&daily_loads);
        let load_today = load_series.iter().find(|p| p.date == today);
        let eval_today = evaluate_readiness(&ReadinessInput {
            as_of_date: today,
            wellness_history: &wellness,
            load_metrics: load_today,
            strength_load_7d: compute_strength_load_7d(&acts, today),
            sensitivity: RecoverySensitivity::Balanced,
            target_sleep_sec: switchback_engine::DEFAULT_TARGET_SLEEP_SEC,
        });
        let overview = crate::features::readiness::logic::build_overview_response(
            &eval_today,
            load_today,
            &events,
            1,
            clock.now_utc(),
        );
        let schedule = plans_logic::build_unified_schedule(&plans_logic::ScheduleBuildInput {
            start_date: today,
            end_date: today,
            active_plans: all_plans,
            workouts: &all_workouts,
            wellness: &wellness,
            activities: &acts,
            active_life_events: &events,
        });
        assert_eq!(
            schedule.days[0].readiness_score, overview.score,
            "dashboard/schedule readiness score must match readiness/overview"
        );
        assert!(
            prop.situational_brief
                .contains(&format!("readiness is {}", overview.score)),
            "prop-001 brief must match overview readiness score"
        );

        assert_benchmarks_and_coach_consistency(uid, tel, coach, clock, overview.score).await;
    }

    async fn assert_benchmarks_and_coach_consistency(
        uid: &UserId,
        tel: &Arc<MockTelemetryRepo>,
        coach: &MockCoachRepo,
        clock: &Arc<FixedClock>,
        overview_score: i64,
    ) {
        let tel_dyn: Arc<dyn TelemetryRepo> = Arc::clone(tel) as Arc<dyn TelemetryRepo>;
        let clock_dyn: Arc<dyn Clock> = Arc::clone(clock) as Arc<dyn Clock>;
        let tel_svc = TelemetryService::new(tel_dyn, clock_dyn);
        let benches = tel_svc.get_benchmarks(uid).await.unwrap();
        let labels: Vec<&str> = benches
            .cycling
            .power_curve
            .iter()
            .map(|p| p.label.as_str())
            .collect();
        assert_eq!(labels, vec!["5s", "1m", "5m", "20m", "60m"]);

        let conv = coach
            .get_conversation(uid, &ConversationId::new(SEED_CONVERSATION_ID).unwrap())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(conv.message_count, 2);
        let msgs = coach.list_messages(uid, &conv.id, 10).await.unwrap();
        assert!(
            msgs[1].tool_calls_summary[0]
                .result_summary
                .starts_with(&format!("Score {overview_score} ("))
        );
    }
}
