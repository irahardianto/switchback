//! Persistence and narrow port traits for the `plans` vertical slice.

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use switchback_domain::{
    Activity, Benchmark, DailyWellness, LifeEvent, PlanId, PlanKind, PlanStatus, PlannedWorkout,
    ProposalDiff, ProposalId, SportCategory, TrainingPlan, UserId, WorkoutId, WorkoutIntensity,
    WorkoutStatus,
};

use crate::features::plans::error::PlansError;
use crate::features::plans::logic::intensity_to_workout_type;

/// Summary of plans and sessions modified when applying proposal diffs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppliedDiffResult {
    /// Distinct plan IDs touched by the diff batch.
    pub updated_plan_ids: Vec<PlanId>,
    /// Distinct workout/session IDs touched or created by the diff batch.
    pub updated_session_ids: Vec<WorkoutId>,
}

/// Persistence contract for `/users/{uid}/plans/**` and `/users/{uid}/workouts/**`.
#[async_trait]
pub trait PlansRepo: Send + Sync {
    /// Lists plans for `uid` with optional `status` and `kind` filters.
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn list_plans(
        &self,
        uid: &UserId,
        status: Option<PlanStatus>,
        kind: Option<PlanKind>,
    ) -> Result<Vec<TrainingPlan>, PlansError>;

    /// Fetches a single plan owned by `uid`.
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn get_plan(
        &self,
        uid: &UserId,
        plan_id: &PlanId,
    ) -> Result<Option<TrainingPlan>, PlansError>;

    /// Atomically creates a plan and its initial workouts (chunked in Firestore <= 400 writes).
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn create_plan_with_workouts(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        workouts: &[PlannedWorkout],
    ) -> Result<(), PlansError>;

    /// Persists updates to an existing plan (including optional soft-archive timestamp).
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn update_plan(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        archived_at: Option<DateTime<Utc>>,
    ) -> Result<(), PlansError>;

    /// Updates a plan's priority and mirrors `plan_priority` onto future scheduled workouts.
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn update_plan_priority_and_workouts(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        from_date: NaiveDate,
    ) -> Result<usize, PlansError>;

    /// Lists all workouts belonging to `plan_id`.
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn list_workouts_for_plan(
        &self,
        uid: &UserId,
        plan_id: &PlanId,
    ) -> Result<Vec<PlannedWorkout>, PlansError>;

    /// Lists workouts scheduled in `[start, end]` across all plans for `uid`.
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn list_workouts_in_range(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<PlannedWorkout>, PlansError>;

    /// Fetches a single workout by ID for `uid`.
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn get_workout(
        &self,
        uid: &UserId,
        workout_id: &WorkoutId,
    ) -> Result<Option<PlannedWorkout>, PlansError>;

    /// Creates or updates a single workout session.
    ///
    /// # Errors
    /// Returns [`PlansError::Storage`] on persistence failure.
    async fn upsert_workout(
        &self,
        uid: &UserId,
        workout: &PlannedWorkout,
    ) -> Result<(), PlansError>;

    /// Applies an allowlisted proposal diff batch atomically to plans and workouts.
    ///
    /// # Errors
    /// Returns [`PlansError`] if validation fails, targets are missing, or persistence errors.
    async fn apply_proposal_diffs(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        diffs: &[ProposalDiff],
        now: DateTime<Utc>,
    ) -> Result<AppliedDiffResult, PlansError>;
}

/// Narrow read port providing timezone, wellness, activities, and benchmark snapshots.
#[async_trait]
pub trait PlansTelemetryPort: Send + Sync {
    /// Returns the athlete's configured IANA timezone.
    ///
    /// # Errors
    /// Returns [`PlansError`] if profile lookup fails.
    async fn get_user_timezone(&self, uid: &UserId) -> Result<Tz, PlansError>;

    /// Lists daily wellness records in `[start, end]`.
    ///
    /// # Errors
    /// Returns [`PlansError`] if wellness lookup fails.
    async fn list_wellness(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<DailyWellness>, PlansError>;

    /// Lists completed activities in `[start, end]`.
    ///
    /// # Errors
    /// Returns [`PlansError`] if activity lookup fails.
    async fn list_activities(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<Activity>, PlansError>;

    /// Lists recent benchmark snapshots used for FTP/W/kg and 30-day trends.
    ///
    /// # Errors
    /// Returns [`PlansError`] if benchmark lookup fails.
    async fn get_latest_benchmarks(&self, uid: &UserId) -> Result<Vec<Benchmark>, PlansError>;

    /// Lists active life events overlapping `[start, end]`.
    ///
    /// # Errors
    /// Returns [`PlansError`] if life event lookup fails.
    async fn list_active_life_events(
        &self,
        _uid: &UserId,
        _start: NaiveDate,
        _end: NaiveDate,
    ) -> Result<Vec<LifeEvent>, PlansError> {
        Ok(Vec::new())
    }
}

/// Optional AI/deterministic workout generator invoked when `generate_with_ai == true`.
#[async_trait]
pub trait PlanGeneratorPort: Send + Sync {
    /// Generates initial scheduled workouts for a newly created [`TrainingPlan`].
    ///
    /// # Errors
    /// Returns [`PlansError::Upstream`] when an external LLM provider fails (`502 Bad Gateway`).
    async fn generate_initial_workouts(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
    ) -> Result<Vec<PlannedWorkout>, PlansError>;
}

/// Default empty telemetry port returning UTC and empty lists.
#[derive(Debug, Default, Clone, Copy)]
pub struct EmptyPlansTelemetryPort;

#[async_trait]
impl PlansTelemetryPort for EmptyPlansTelemetryPort {
    async fn get_user_timezone(&self, _uid: &UserId) -> Result<Tz, PlansError> {
        Ok(Tz::UTC)
    }

    async fn list_wellness(
        &self,
        _uid: &UserId,
        _start: NaiveDate,
        _end: NaiveDate,
    ) -> Result<Vec<DailyWellness>, PlansError> {
        Ok(Vec::new())
    }

    async fn list_activities(
        &self,
        _uid: &UserId,
        _start: NaiveDate,
        _end: NaiveDate,
    ) -> Result<Vec<Activity>, PlansError> {
        Ok(Vec::new())
    }

    async fn get_latest_benchmarks(&self, _uid: &UserId) -> Result<Vec<Benchmark>, PlansError> {
        Ok(Vec::new())
    }
}

/// Deterministic starter-week generator used when no live LLM plan generator is wired.
#[derive(Debug, Default, Clone, Copy)]
pub struct DeterministicPlanGeneratorPort;

#[async_trait]
impl PlanGeneratorPort for DeterministicPlanGeneratorPort {
    async fn generate_initial_workouts(
        &self,
        _uid: &UserId,
        plan: &TrainingPlan,
    ) -> Result<Vec<PlannedWorkout>, PlansError> {
        let primary_sport = plan
            .sports
            .first()
            .copied()
            .unwrap_or(SportCategory::Running);
        let weekly_tss = plan.weekly_target_load.unwrap_or(200.0).max(60.0);
        let slots = [
            (
                0_i64,
                "Aerobic Base Session",
                WorkoutIntensity::Easy,
                0.22,
                45_i64,
            ),
            (
                2,
                "Quality Threshold Session",
                WorkoutIntensity::Threshold,
                0.30,
                55,
            ),
            (4, "Steady Tempo Session", WorkoutIntensity::Tempo, 0.23, 50),
            (
                6,
                "Endurance Long Session",
                WorkoutIntensity::Easy,
                0.25,
                75,
            ),
        ];

        let mut workouts = Vec::with_capacity(slots.len());
        for (idx, (day_offset, title, intensity, share, mins)) in slots.into_iter().enumerate() {
            let sort_order = i64::try_from(idx).unwrap_or(0);
            workouts.push(PlannedWorkout {
                id: WorkoutId::generate(),
                plan_id: plan.id.clone(),
                plan_priority: plan.priority,
                date: plan.start_date + Duration::days(day_offset),
                sort_order,
                title: title.to_owned(),
                description: format!("Starter prescription for {}", plan.title),
                sport_category: primary_sport,
                workout_type: intensity_to_workout_type(intensity),
                intensity,
                status: WorkoutStatus::Scheduled,
                planned_duration_sec: mins * 60,
                planned_distance_m: None,
                planned_tss: (weekly_tss * share).round(),
                matched_activity_id: None,
                actual_duration_sec: None,
                actual_tss: None,
                adherence_score: None,
                modified_by_proposal_id: None,
                created_at: plan.created_at,
                updated_at: plan.updated_at,
            });
        }
        Ok(workouts)
    }
}
