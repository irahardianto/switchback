//! Business orchestration service for the `plans` vertical slice.

use std::sync::Arc;

use chrono::Duration;
use switchback_domain::{Clock, PlanId, PlanPhase, PlanStatus, TrainingPlan, UserId, WorkoutId};

use crate::features::plans::error::PlansError;
use crate::features::plans::logic;
use crate::features::plans::models::{
    CreatePlanRequest, ListPlansQuery, PlanBenchmarksResponse, PlanDetailResponse,
    PlanListResponse, PlannedSessionResponse, PlansScheduleResponse, ScheduleQuery,
    UpdatePlanPriorityRequest, UpdatePlanRequest, UpdateSessionRequest, plan_to_detail,
    plan_to_summary,
};
use crate::features::plans::repo::{PlanGeneratorPort, PlansRepo, PlansTelemetryPort};

/// Constructor-injected service handling parallel training plans and unified schedules.
pub struct PlansService {
    repo: Arc<dyn PlansRepo>,
    telemetry: Arc<dyn PlansTelemetryPort>,
    generator: Arc<dyn PlanGeneratorPort>,
    clock: Arc<dyn Clock>,
}

impl PlansService {
    /// Constructs a new [`PlansService`] from injected dependencies.
    #[must_use]
    pub fn new(
        repo: Arc<dyn PlansRepo>,
        telemetry: Arc<dyn PlansTelemetryPort>,
        generator: Arc<dyn PlanGeneratorPort>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            repo,
            telemetry,
            generator,
            clock,
        }
    }

    /// Lists plans for `uid` with optional `status` and `kind` filters.
    ///
    /// # Errors
    /// Returns [`PlansError`] on invalid query enums or storage errors.
    pub async fn list_plans(
        &self,
        uid: &UserId,
        query: &ListPlansQuery,
    ) -> Result<PlanListResponse, PlansError> {
        let status = match query.status.as_deref() {
            Some(raw) => Some(logic::parse_plan_status(raw)?),
            None => None,
        };
        let kind = match query.kind.as_deref() {
            Some(raw) => Some(logic::parse_plan_kind(raw)?),
            None => None,
        };
        let tz = self.telemetry.get_user_timezone(uid).await?;
        let today = self.clock.today_in_tz(tz);
        let plans = self.repo.list_plans(uid, status, kind).await?;
        let plans = if status.is_none() {
            plans
                .into_iter()
                .filter(|plan| plan.status != PlanStatus::Archived)
                .collect()
        } else {
            plans
        };
        let mut items = Vec::with_capacity(plans.len());
        for plan in &plans {
            let workouts = self.repo.list_workouts_for_plan(uid, &plan.id).await?;
            let adherence = logic::compute_adherence_pct(&workouts, today);
            let progress = logic::compute_progress_pct(plan, &workouts, today);
            items.push(plan_to_summary(plan, progress, adherence));
        }
        Ok(PlanListResponse { items })
    }

    /// Builds the unified multi-plan daily schedule with fatigue-adjusted recovery budgets.
    ///
    /// # Errors
    /// Returns [`PlansError`] on invalid date range (`> 90` days) or port/storage failures.
    pub async fn get_schedule(
        &self,
        uid: &UserId,
        query: &ScheduleQuery,
    ) -> Result<PlansScheduleResponse, PlansError> {
        let tz = self.telemetry.get_user_timezone(uid).await?;
        let today = self.clock.today_in_tz(tz);
        let (start_date, end_date) = logic::resolve_schedule_range(
            today,
            query.start_date.as_deref(),
            query.end_date.as_deref(),
        )?;
        let warmup_start = start_date - Duration::days(logic::SCHEDULE_WARMUP_DAYS);

        let active_plans = self
            .repo
            .list_plans(uid, Some(PlanStatus::Active), None)
            .await?;
        let workouts = self
            .repo
            .list_workouts_in_range(uid, start_date, end_date)
            .await?;
        let wellness = self
            .telemetry
            .list_wellness(uid, warmup_start, end_date)
            .await?;
        let activities = self
            .telemetry
            .list_activities(uid, warmup_start, end_date)
            .await?;
        let active_life_events = self
            .telemetry
            .list_active_life_events(uid, start_date, end_date)
            .await?;

        Ok(logic::build_unified_schedule(&logic::ScheduleBuildInput {
            start_date,
            end_date,
            active_plans: &active_plans,
            workouts: &workouts,
            wellness: &wellness,
            activities: &activities,
            active_life_events: &active_life_events,
        }))
    }

    /// Creates a new training plan enforcing strict `date_bound` vs `ongoing` validation.
    ///
    /// # Errors
    /// Returns [`PlansError::Validation`] (`422`), [`PlansError::Upstream`] (`502`), or storage errors.
    pub async fn create_plan(
        &self,
        uid: &UserId,
        req: CreatePlanRequest,
    ) -> Result<PlanDetailResponse, PlansError> {
        let title = logic::validate_bounded_text("title", &req.title, 1, 120, true)?;
        let kind = logic::parse_plan_kind(&req.kind)?;
        let priority = logic::parse_plan_priority(&req.priority)?;
        if req.sports.is_empty() {
            return Err(PlansError::Validation {
                field: "sports".to_owned(),
                code: "required".to_owned(),
                message: "sports must contain at least one sport category".to_owned(),
            });
        }
        let mut sports = Vec::with_capacity(req.sports.len());
        for raw_sport in &req.sports {
            sports.push(logic::parse_sport_category(raw_sport)?);
        }
        let start_date = logic::parse_date_field("start_date", &req.start_date)?;
        let target_date = match req.target_date.as_deref() {
            Some(raw) => Some(logic::parse_date_field("target_date", raw)?),
            None => None,
        };
        logic::validate_plan_kind_and_dates(kind, start_date, target_date)?;

        let goal_metric = req
            .goal_metric
            .map(logic::validate_goal_metric)
            .transpose()?;
        let weekly_target_hours = req
            .weekly_target_hours
            .map(logic::validate_weekly_hours)
            .transpose()?;
        let weekly_target_load = req
            .weekly_target_load
            .map(logic::validate_weekly_load)
            .transpose()?;
        let description = logic::validate_bounded_text(
            "notes",
            req.notes.as_deref().unwrap_or_default(),
            0,
            1_000,
            false,
        )?;

        let now = self.clock.now_utc();
        let current_phase = if kind == switchback_domain::PlanKind::Ongoing {
            PlanPhase::Maintenance
        } else {
            PlanPhase::Base
        };
        let plan = TrainingPlan {
            id: PlanId::generate(),
            title,
            description,
            kind,
            priority,
            status: PlanStatus::Active,
            sports,
            start_date,
            target_date,
            goal_metric,
            weekly_target_hours,
            weekly_target_load,
            current_phase,
            progress_pct: 0.0,
            created_at: now,
            updated_at: now,
        };

        let workouts = if req.generate_with_ai {
            self.generator.generate_initial_workouts(uid, &plan).await?
        } else {
            Vec::new()
        };

        self.repo
            .create_plan_with_workouts(uid, &plan, &workouts)
            .await?;

        let tz = self.telemetry.get_user_timezone(uid).await?;
        let today = self.clock.today_in_tz(tz);
        let adherence = logic::compute_adherence_pct(&workouts, today);
        let progress = logic::compute_progress_pct(&plan, &workouts, today);
        Ok(plan_to_detail(&plan, &workouts, progress, adherence))
    }

    /// Returns a full training plan detail including scheduled sessions.
    ///
    /// # Errors
    /// Returns [`PlansError::NotFound`] or storage errors.
    pub async fn get_plan(
        &self,
        uid: &UserId,
        raw_plan_id: &str,
    ) -> Result<PlanDetailResponse, PlansError> {
        let plan = self.require_plan(uid, raw_plan_id).await?;
        self.build_detail_response(uid, &plan).await
    }

    /// Applies partial updates to a plan and mirrors `priority` changes to future scheduled workouts.
    ///
    /// # Errors
    /// Returns [`PlansError::NotFound`], [`PlansError::Validation`], or storage errors.
    pub async fn update_plan(
        &self,
        uid: &UserId,
        raw_plan_id: &str,
        req: UpdatePlanRequest,
    ) -> Result<PlanDetailResponse, PlansError> {
        let mut plan = self.require_plan(uid, raw_plan_id).await?;
        let old_priority = plan.priority;
        apply_plan_patch(&mut plan, req)?;
        logic::validate_plan_kind_and_dates(plan.kind, plan.start_date, plan.target_date)?;

        let now = self.clock.now_utc();
        plan.updated_at = now;
        let archived_at = (plan.status == PlanStatus::Archived).then_some(now);
        self.repo.update_plan(uid, &plan, archived_at).await?;

        if plan.priority != old_priority {
            let tz = self.telemetry.get_user_timezone(uid).await?;
            let today = self.clock.today_in_tz(tz);
            self.repo
                .update_plan_priority_and_workouts(uid, &plan, today)
                .await?;
        }

        self.build_detail_response(uid, &plan).await
    }

    /// Updates a plan's priority and atomically mirrors `plan_priority` onto future scheduled workouts.
    ///
    /// # Errors
    /// Returns [`PlansError::NotFound`], [`PlansError::Validation`], or storage errors.
    pub async fn update_priority(
        &self,
        uid: &UserId,
        raw_plan_id: &str,
        req: UpdatePlanPriorityRequest,
    ) -> Result<PlanDetailResponse, PlansError> {
        let mut plan = self.require_plan(uid, raw_plan_id).await?;
        plan.priority = logic::parse_plan_priority(&req.priority)?;
        plan.updated_at = self.clock.now_utc();

        let tz = self.telemetry.get_user_timezone(uid).await?;
        let today = self.clock.today_in_tz(tz);
        self.repo
            .update_plan_priority_and_workouts(uid, &plan, today)
            .await?;

        self.build_detail_response(uid, &plan).await
    }

    /// Soft-archives a training plan (`status = archived`, `archived_at = now`).
    ///
    /// # Errors
    /// Returns [`PlansError::NotFound`] or storage errors.
    pub async fn archive_plan(&self, uid: &UserId, raw_plan_id: &str) -> Result<(), PlansError> {
        let mut plan = self.require_plan(uid, raw_plan_id).await?;
        let now = self.clock.now_utc();
        plan.status = PlanStatus::Archived;
        plan.updated_at = now;
        self.repo.update_plan(uid, &plan, Some(now)).await
    }

    /// Computes deterministic performance benchmarks and goal alignment for a plan.
    ///
    /// # Errors
    /// Returns [`PlansError::NotFound`] or port/storage errors.
    pub async fn get_plan_benchmarks(
        &self,
        uid: &UserId,
        raw_plan_id: &str,
    ) -> Result<PlanBenchmarksResponse, PlansError> {
        let plan = self.require_plan(uid, raw_plan_id).await?;
        let tz = self.telemetry.get_user_timezone(uid).await?;
        let today = self.clock.today_in_tz(tz);
        let activities = self
            .telemetry
            .list_activities(uid, today - Duration::days(120), today)
            .await?;
        let wellness = self
            .telemetry
            .list_wellness(uid, today - Duration::days(60), today)
            .await?;
        let latest_benchmarks = self.telemetry.get_latest_benchmarks(uid).await?;

        Ok(logic::compute_plan_benchmarks(
            &plan,
            &activities,
            &wellness,
            &latest_benchmarks,
            today,
            self.clock.now_utc(),
        ))
    }

    /// Partially updates a single planned workout session belonging to `plan_id`.
    ///
    /// # Errors
    /// Returns [`PlansError::NotFound`], [`PlansError::Validation`], or storage errors.
    pub async fn update_session(
        &self,
        uid: &UserId,
        raw_plan_id: &str,
        raw_session_id: &str,
        req: UpdateSessionRequest,
    ) -> Result<PlannedSessionResponse, PlansError> {
        let plan = self.require_plan(uid, raw_plan_id).await?;
        let session_id = WorkoutId::new(raw_session_id)
            .map_err(|_| PlansError::NotFound("Session not found.".to_owned()))?;
        let mut workout = self
            .repo
            .get_workout(uid, &session_id)
            .await?
            .filter(|w| w.plan_id == plan.id)
            .ok_or_else(|| PlansError::NotFound("Session not found.".to_owned()))?;

        if let Some(date_raw) = req.date {
            workout.date = logic::parse_date_field("date", &date_raw)?;
        }
        if let Some(title_raw) = req.title {
            workout.title = logic::validate_bounded_text("title", &title_raw, 1, 160, true)?;
        }
        if let Some(desc_raw) = req.description {
            workout.description =
                logic::validate_bounded_text("description", &desc_raw, 0, 2_000, false)?;
        }
        if let Some(intensity_raw) = req.intensity {
            workout.intensity = logic::parse_workout_intensity(&intensity_raw)?;
            workout.workout_type = logic::intensity_to_workout_type(workout.intensity);
        }
        if let Some(mins) = req.planned_duration_min {
            if !(0..=1_440).contains(&mins) {
                return Err(PlansError::Validation {
                    field: "planned_duration_min".to_owned(),
                    code: "range".to_owned(),
                    message: "planned_duration_min must be between 0 and 1440".to_owned(),
                });
            }
            workout.planned_duration_sec = mins * 60;
        }
        if let Some(load) = req.planned_load {
            if !load.is_finite() || !(0.0..=1_000.0).contains(&load) {
                return Err(PlansError::Validation {
                    field: "planned_load".to_owned(),
                    code: "range".to_owned(),
                    message: "planned_load must be between 0 and 1000".to_owned(),
                });
            }
            workout.planned_tss = load;
        }
        if let Some(status_raw) = req.status {
            workout.status = logic::parse_workout_status(&status_raw)?;
        }
        workout.updated_at = self.clock.now_utc();
        self.repo.upsert_workout(uid, &workout).await?;
        Ok(PlannedSessionResponse::from(&workout))
    }

    async fn require_plan(
        &self,
        uid: &UserId,
        raw_plan_id: &str,
    ) -> Result<TrainingPlan, PlansError> {
        let plan_id = PlanId::new(raw_plan_id)
            .map_err(|_| PlansError::NotFound("Plan not found.".to_owned()))?;
        self.repo
            .get_plan(uid, &plan_id)
            .await?
            .ok_or_else(|| PlansError::NotFound("Plan not found.".to_owned()))
    }

    async fn build_detail_response(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
    ) -> Result<PlanDetailResponse, PlansError> {
        let workouts = self.repo.list_workouts_for_plan(uid, &plan.id).await?;
        let tz = self.telemetry.get_user_timezone(uid).await?;
        let today = self.clock.today_in_tz(tz);
        let adherence = logic::compute_adherence_pct(&workouts, today);
        let progress = logic::compute_progress_pct(plan, &workouts, today);
        Ok(plan_to_detail(plan, &workouts, progress, adherence))
    }
}

fn apply_plan_patch(plan: &mut TrainingPlan, req: UpdatePlanRequest) -> Result<(), PlansError> {
    if let Some(title_raw) = req.title {
        plan.title = logic::validate_bounded_text("title", &title_raw, 1, 120, true)?;
    }
    if let Some(kind_raw) = req.kind {
        plan.kind = logic::parse_plan_kind(&kind_raw)?;
    }
    if let Some(priority_raw) = req.priority {
        plan.priority = logic::parse_plan_priority(&priority_raw)?;
    }
    if let Some(status_raw) = req.status {
        plan.status = logic::parse_plan_status(&status_raw)?;
    }
    if let Some(start_raw) = req.start_date {
        plan.start_date = logic::parse_date_field("start_date", &start_raw)?;
    }
    match req.target_date {
        Some(Some(raw)) => plan.target_date = Some(logic::parse_date_field("target_date", &raw)?),
        Some(None) => plan.target_date = None,
        None => {}
    }
    match req.goal_metric {
        Some(Some(gm)) => plan.goal_metric = Some(logic::validate_goal_metric(gm)?),
        Some(None) => plan.goal_metric = None,
        None => {}
    }
    match req.weekly_target_hours {
        Some(Some(h)) => plan.weekly_target_hours = Some(logic::validate_weekly_hours(h)?),
        Some(None) => plan.weekly_target_hours = None,
        None => {}
    }
    match req.weekly_target_load {
        Some(Some(l)) => plan.weekly_target_load = Some(logic::validate_weekly_load(l)?),
        Some(None) => plan.weekly_target_load = None,
        None => {}
    }
    if let Some(notes_raw) = req.notes {
        plan.description = logic::validate_bounded_text("notes", &notes_raw, 0, 1_000, false)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::plans::mock_repo::MockPlansRepo;
    use crate::features::plans::repo::{DeterministicPlanGeneratorPort, EmptyPlansTelemetryPort};
    use chrono::{TimeZone, Utc};
    use switchback_domain::FixedClock;

    #[tokio::test]
    async fn test_create_plan_validates_cross_field_and_syncs_priority_to_workouts() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let uid = UserId::new("athlete-1").unwrap();
        let service = PlansService::new(
            Arc::new(MockPlansRepo::new()),
            Arc::new(EmptyPlansTelemetryPort),
            Arc::new(DeterministicPlanGeneratorPort),
            Arc::new(FixedClock::new(now)),
        );

        // date_bound without target_date fails with 422.
        let err = service
            .create_plan(
                &uid,
                CreatePlanRequest {
                    title: "HM".to_owned(),
                    kind: "date_bound".to_owned(),
                    priority: "primary".to_owned(),
                    sports: vec!["running".to_owned()],
                    start_date: "2026-12-31".to_owned(),
                    target_date: None,
                    goal_metric: None,
                    weekly_target_hours: Some(6.0),
                    weekly_target_load: Some(300.0),
                    notes: None,
                    generate_with_ai: false,
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            PlansError::Validation { ref code, .. } if code == "required_for_date_bound"
        ));

        // ongoing with target_date fails with 422.
        let err_ongoing = service
            .create_plan(
                &uid,
                CreatePlanRequest {
                    title: "Base".to_owned(),
                    kind: "ongoing".to_owned(),
                    priority: "supporting".to_owned(),
                    sports: vec!["strength".to_owned()],
                    start_date: "2026-12-31".to_owned(),
                    target_date: Some("2027-04-01".to_owned()),
                    goal_metric: None,
                    weekly_target_hours: None,
                    weekly_target_load: None,
                    notes: None,
                    generate_with_ai: false,
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(
            err_ongoing,
            PlansError::Validation { ref code, .. } if code == "forbidden_for_ongoing"
        ));

        // Valid plan with starter generated workouts.
        let created = service
            .create_plan(
                &uid,
                CreatePlanRequest {
                    title: "Spring HM".to_owned(),
                    kind: "date_bound".to_owned(),
                    priority: "supporting".to_owned(),
                    sports: vec!["running".to_owned()],
                    start_date: "2026-12-31".to_owned(),
                    target_date: Some("2027-04-18".to_owned()),
                    goal_metric: None,
                    weekly_target_hours: Some(6.0),
                    weekly_target_load: Some(300.0),
                    notes: None,
                    generate_with_ai: true,
                },
            )
            .await
            .unwrap();
        assert_eq!(created.sessions.len(), 4);
        assert!(
            created
                .sessions
                .iter()
                .all(|s| s.plan_priority == "supporting")
        );

        // Promoting priority mirrors onto future scheduled workouts.
        let promoted = service
            .update_priority(
                &uid,
                &created.plan_id,
                UpdatePlanPriorityRequest {
                    priority: "primary".to_owned(),
                },
            )
            .await
            .unwrap();
        assert_eq!(promoted.priority, "primary");
        assert!(
            promoted
                .sessions
                .iter()
                .all(|s| s.plan_priority == "primary")
        );

        // Soft archive sets status = archived.
        service.archive_plan(&uid, &created.plan_id).await.unwrap();
        let archived = service.get_plan(&uid, &created.plan_id).await.unwrap();
        assert_eq!(archived.status, "archived");
    }

    #[tokio::test]
    async fn test_list_plans_excludes_archived_unless_explicitly_requested() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let uid = UserId::new("athlete-archive-list").unwrap();
        let service = PlansService::new(
            Arc::new(MockPlansRepo::new()),
            Arc::new(EmptyPlansTelemetryPort),
            Arc::new(DeterministicPlanGeneratorPort),
            Arc::new(FixedClock::new(now)),
        );

        let kept = service
            .create_plan(
                &uid,
                CreatePlanRequest {
                    title: "Kept Base Plan".to_owned(),
                    kind: "ongoing".to_owned(),
                    priority: "supporting".to_owned(),
                    sports: vec!["running".to_owned()],
                    start_date: "2026-12-31".to_owned(),
                    target_date: None,
                    goal_metric: None,
                    weekly_target_hours: Some(5.0),
                    weekly_target_load: Some(240.0),
                    notes: None,
                    generate_with_ai: false,
                },
            )
            .await
            .unwrap();
        let removed = service
            .create_plan(
                &uid,
                CreatePlanRequest {
                    title: "Archived Plan".to_owned(),
                    kind: "ongoing".to_owned(),
                    priority: "supporting".to_owned(),
                    sports: vec!["running".to_owned()],
                    start_date: "2026-12-31".to_owned(),
                    target_date: None,
                    goal_metric: None,
                    weekly_target_hours: Some(4.0),
                    weekly_target_load: Some(200.0),
                    notes: None,
                    generate_with_ai: false,
                },
            )
            .await
            .unwrap();

        service.archive_plan(&uid, &removed.plan_id).await.unwrap();

        let default_list = service
            .list_plans(
                &uid,
                &ListPlansQuery {
                    status: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(default_list.items.len(), 1);
        assert_eq!(default_list.items[0].plan_id, kept.plan_id);

        let archived_list = service
            .list_plans(
                &uid,
                &ListPlansQuery {
                    status: Some("archived".to_owned()),
                    kind: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(archived_list.items.len(), 1);
        assert_eq!(archived_list.items[0].plan_id, removed.plan_id);
        assert_eq!(archived_list.items[0].status, "archived");
    }
}
