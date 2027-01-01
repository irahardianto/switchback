//! Thread-safe in-memory implementation of [`PlansRepo`] for local dev and tests.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use switchback_domain::{
    PlanId, PlanKind, PlanStatus, PlannedWorkout, ProposalDiff, ProposalDiffOp, ProposalId,
    TrainingPlan, UserId, WorkoutId, WorkoutStatus,
};

use crate::features::plans::error::PlansError;
use crate::features::plans::logic;
use crate::features::plans::repo::{AppliedDiffResult, PlansRepo};

#[derive(Default)]
struct MockPlansState {
    plans: BTreeMap<(UserId, PlanId), TrainingPlan>,
    archived_at: BTreeMap<(UserId, PlanId), DateTime<Utc>>,
    workouts: BTreeMap<(UserId, WorkoutId), PlannedWorkout>,
}

/// In-memory [`PlansRepo`] adapter used when `STORAGE_MODE=memory` and in tests.
#[derive(Clone, Default)]
pub struct MockPlansRepo {
    state: Arc<RwLock<MockPlansState>>,
}

impl MockPlansRepo {
    /// Creates an empty [`MockPlansRepo`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl PlansRepo for MockPlansRepo {
    async fn list_plans(
        &self,
        uid: &UserId,
        status: Option<PlanStatus>,
        kind: Option<PlanKind>,
    ) -> Result<Vec<TrainingPlan>, PlansError> {
        let guard = self
            .state
            .read()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        let mut items: Vec<TrainingPlan> = guard
            .plans
            .iter()
            .filter(|((owner, _), p)| {
                owner == uid
                    && status.is_none_or(|s| p.status == s)
                    && kind.is_none_or(|k| p.kind == k)
            })
            .map(|(_, p)| p.clone())
            .collect();
        items.sort_by(|a, b| {
            a.priority
                .rank()
                .cmp(&b.priority.rank())
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(items)
    }

    async fn get_plan(
        &self,
        uid: &UserId,
        plan_id: &PlanId,
    ) -> Result<Option<TrainingPlan>, PlansError> {
        let guard = self
            .state
            .read()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        Ok(guard.plans.get(&(uid.clone(), plan_id.clone())).cloned())
    }

    async fn create_plan_with_workouts(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        workouts: &[PlannedWorkout],
    ) -> Result<(), PlansError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        guard
            .plans
            .insert((uid.clone(), plan.id.clone()), plan.clone());
        for w in workouts {
            guard
                .workouts
                .insert((uid.clone(), w.id.clone()), w.clone());
        }
        Ok(())
    }

    async fn update_plan(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        archived_at: Option<DateTime<Utc>>,
    ) -> Result<(), PlansError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        guard
            .plans
            .insert((uid.clone(), plan.id.clone()), plan.clone());
        if let Some(ts) = archived_at {
            guard.archived_at.insert((uid.clone(), plan.id.clone()), ts);
        }
        Ok(())
    }

    async fn update_plan_priority_and_workouts(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        from_date: NaiveDate,
    ) -> Result<usize, PlansError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        guard
            .plans
            .insert((uid.clone(), plan.id.clone()), plan.clone());
        let mut count = 0_usize;
        for ((owner, _), w) in &mut guard.workouts {
            if owner == uid
                && w.plan_id == plan.id
                && w.date >= from_date
                && matches!(w.status, WorkoutStatus::Planned | WorkoutStatus::Scheduled)
            {
                w.plan_priority = plan.priority;
                w.updated_at = plan.updated_at;
                count += 1;
            }
        }
        Ok(count)
    }

    async fn list_workouts_for_plan(
        &self,
        uid: &UserId,
        plan_id: &PlanId,
    ) -> Result<Vec<PlannedWorkout>, PlansError> {
        let guard = self
            .state
            .read()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        let mut out: Vec<PlannedWorkout> = guard
            .workouts
            .iter()
            .filter(|((owner, _), w)| owner == uid && w.plan_id == *plan_id)
            .map(|(_, w)| w.clone())
            .collect();
        out.sort_by(|a, b| {
            a.date
                .cmp(&b.date)
                .then_with(|| a.sort_order.cmp(&b.sort_order))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    async fn list_workouts_in_range(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<PlannedWorkout>, PlansError> {
        let guard = self
            .state
            .read()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        let mut out: Vec<PlannedWorkout> = guard
            .workouts
            .iter()
            .filter(|((owner, _), w)| owner == uid && w.date >= start && w.date <= end)
            .map(|(_, w)| w.clone())
            .collect();
        out.sort_by(|a, b| {
            a.date
                .cmp(&b.date)
                .then_with(|| a.sort_order.cmp(&b.sort_order))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    async fn get_workout(
        &self,
        uid: &UserId,
        workout_id: &WorkoutId,
    ) -> Result<Option<PlannedWorkout>, PlansError> {
        let guard = self
            .state
            .read()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        Ok(guard
            .workouts
            .get(&(uid.clone(), workout_id.clone()))
            .cloned())
    }

    async fn upsert_workout(
        &self,
        uid: &UserId,
        workout: &PlannedWorkout,
    ) -> Result<(), PlansError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;
        guard
            .workouts
            .insert((uid.clone(), workout.id.clone()), workout.clone());
        Ok(())
    }

    async fn apply_proposal_diffs(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        diffs: &[ProposalDiff],
        now: DateTime<Utc>,
    ) -> Result<AppliedDiffResult, PlansError> {
        logic::validate_proposal_diffs(diffs)?;
        let mut guard = self
            .state
            .write()
            .map_err(|_| PlansError::Internal(anyhow::anyhow!("mock plans lock poisoned")))?;

        // Stage mutations on clones so any validation/not-found error rolls back atomically.
        let mut staged_plans = guard.plans.clone();
        let mut staged_workouts = guard.workouts.clone();
        let mut touched_plans = BTreeSet::new();
        let mut touched_sessions = BTreeSet::new();

        for diff in diffs {
            match diff.operation {
                ProposalDiffOp::AddSession => {
                    let plan = staged_plans
                        .get(&(uid.clone(), diff.plan_id.clone()))
                        .ok_or_else(|| PlansError::NotFound("Target plan not found.".to_owned()))?;
                    let workout = logic::build_new_workout_from_diff(plan, diff, proposal_id, now)?;
                    touched_plans.insert(plan.id.clone());
                    touched_sessions.insert(workout.id.clone());
                    staged_workouts.insert((uid.clone(), workout.id.clone()), workout);
                }
                ProposalDiffOp::ScaleLoad => {
                    let plan = staged_plans
                        .get_mut(&(uid.clone(), diff.plan_id.clone()))
                        .ok_or_else(|| PlansError::NotFound("Target plan not found.".to_owned()))?;
                    logic::apply_diff_to_plan(plan, diff, now)?;
                    touched_plans.insert(plan.id.clone());
                    if let Some(sid) = &diff.session_id {
                        let w = staged_workouts
                            .get_mut(&(uid.clone(), sid.clone()))
                            .ok_or_else(|| {
                                PlansError::NotFound("Target session not found.".to_owned())
                            })?;
                        logic::apply_diff_to_workout(w, diff, proposal_id, now)?;
                        touched_sessions.insert(w.id.clone());
                    }
                }
                ProposalDiffOp::ModifySession
                | ProposalDiffOp::MoveSession
                | ProposalDiffOp::SkipSession => {
                    let sid = diff
                        .session_id
                        .as_ref()
                        .ok_or_else(|| PlansError::Validation {
                            field: "diffs.session_id".to_owned(),
                            code: "required".to_owned(),
                            message: "session_id is required for session diff".to_owned(),
                        })?;
                    let w = staged_workouts
                        .get_mut(&(uid.clone(), sid.clone()))
                        .ok_or_else(|| {
                            PlansError::NotFound("Target session not found.".to_owned())
                        })?;
                    logic::apply_diff_to_workout(w, diff, proposal_id, now)?;
                    touched_plans.insert(w.plan_id.clone());
                    touched_sessions.insert(w.id.clone());
                }
            }
        }

        guard.plans = staged_plans;
        guard.workouts = staged_workouts;
        Ok(AppliedDiffResult {
            updated_plan_ids: touched_plans.into_iter().collect(),
            updated_session_ids: touched_sessions.into_iter().collect(),
        })
    }
}
