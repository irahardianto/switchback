//! Cloud Firestore v1 REST implementation of [`PlansRepo`] plus shared plan/workout codecs.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use switchback_domain::{
    ActivityId, GoalMetric, PlanId, PlanKind, PlanPhase, PlanPriority, PlanStatus, PlannedWorkout,
    ProposalDiff, ProposalDiffOp, ProposalId, SportCategory, TrainingPlan, UserId, WorkoutId,
    WorkoutIntensity, WorkoutStatus, WorkoutType, validate_date_str,
};

use crate::features::plans::error::PlansError;
use crate::features::plans::logic;
use crate::features::plans::models::enum_to_wire;
use crate::features::plans::repo::{AppliedDiffResult, PlansRepo};
use crate::firestore::{CommitOp, CommitWrite, FirestoreClient, FirestoreDocument, FsValue};

const MAX_COMMIT_WRITES_PER_BATCH: usize = 400;

/// Firestore-backed repository storing plans under `/users/{uid}/plans` and workouts under `/users/{uid}/workouts`.
#[derive(Clone)]
pub struct FirestorePlansRepo {
    client: Arc<FirestoreClient>,
}

impl FirestorePlansRepo {
    /// Constructs a new [`FirestorePlansRepo`].
    #[must_use]
    pub fn new(client: Arc<FirestoreClient>) -> Self {
        Self { client }
    }

    async fn commit_chunked(&self, writes: Vec<CommitWrite>) -> Result<(), PlansError> {
        for chunk in writes.chunks(MAX_COMMIT_WRITES_PER_BATCH) {
            self.client.commit_writes(chunk).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl PlansRepo for FirestorePlansRepo {
    async fn list_plans(
        &self,
        uid: &UserId,
        status: Option<PlanStatus>,
        kind: Option<PlanKind>,
    ) -> Result<Vec<TrainingPlan>, PlansError> {
        let parent = format!("users/{uid}");
        let query = if let Some(st) = status {
            json!({
                "from": [{ "collectionId": "plans" }],
                "where": {
                    "fieldFilter": {
                        "field": { "fieldPath": "status" },
                        "op": "EQUAL",
                        "value": { "stringValue": enum_to_wire(&st) }
                    }
                },
                "orderBy": [
                    { "field": { "fieldPath": "priority_rank" }, "direction": "ASCENDING" },
                    { "field": { "fieldPath": "created_at" }, "direction": "DESCENDING" }
                ]
            })
        } else {
            json!({
                "from": [{ "collectionId": "plans" }],
                "orderBy": [
                    { "field": { "fieldPath": "priority_rank" }, "direction": "ASCENDING" }
                ]
            })
        };
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut plans = Vec::with_capacity(docs.len());
        for doc in &docs {
            let plan = decode_plan(doc)?;
            if let Some(k) = kind
                && plan.kind != k
            {
                continue;
            }
            plans.push(plan);
        }
        plans.sort_by(|a, b| {
            a.priority
                .rank()
                .cmp(&b.priority.rank())
                .then_with(|| b.created_at.cmp(&a.created_at))
        });
        Ok(plans)
    }

    async fn get_plan(
        &self,
        uid: &UserId,
        plan_id: &PlanId,
    ) -> Result<Option<TrainingPlan>, PlansError> {
        let path = format!("users/{uid}/plans/{plan_id}");
        match self.client.get_document(&path).await? {
            Some(doc) => decode_plan(&doc).map(Some),
            None => Ok(None),
        }
    }

    async fn create_plan_with_workouts(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        workouts: &[PlannedWorkout],
    ) -> Result<(), PlansError> {
        let mut writes = Vec::with_capacity(1 + workouts.len());
        writes.push(CommitWrite {
            doc_path: format!("users/{uid}/plans/{}", plan.id),
            op: CommitOp::Upsert {
                fields: encode_plan(plan, None),
                update_mask: None,
            },
        });
        for workout in workouts {
            writes.push(CommitWrite {
                doc_path: format!("users/{uid}/workouts/{}", workout.id),
                op: CommitOp::Upsert {
                    fields: encode_workout(workout, None),
                    update_mask: None,
                },
            });
        }
        self.commit_chunked(writes).await
    }

    async fn update_plan(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        archived_at: Option<DateTime<Utc>>,
    ) -> Result<(), PlansError> {
        let path = format!("users/{uid}/plans/{}", plan.id);
        let fields = encode_plan(plan, archived_at);
        let mask = [
            "id",
            "title",
            "description",
            "priority",
            "priority_rank",
            "kind",
            "status",
            "sports",
            "start_date",
            "target_date",
            "goal_metrics",
            "current_phase",
            "progress_pct",
            "archived_at",
            "schema_version",
            "updated_at",
        ];
        self.client
            .upsert_document(&path, &fields, Some(&mask))
            .await?;
        Ok(())
    }

    async fn update_plan_priority_and_workouts(
        &self,
        uid: &UserId,
        plan: &TrainingPlan,
        from_date: NaiveDate,
    ) -> Result<usize, PlansError> {
        let workouts = self.list_workouts_for_plan(uid, &plan.id).await?;
        let mut writes = Vec::with_capacity(1 + workouts.len());

        let mut plan_patch = BTreeMap::new();
        plan_patch.insert(
            "priority".to_owned(),
            FsValue::String(enum_to_wire(&plan.priority)),
        );
        plan_patch.insert(
            "priority_rank".to_owned(),
            FsValue::Integer(plan.priority.rank()),
        );
        plan_patch.insert("updated_at".to_owned(), FsValue::Timestamp(plan.updated_at));
        writes.push(CommitWrite {
            doc_path: format!("users/{uid}/plans/{}", plan.id),
            op: CommitOp::Upsert {
                fields: plan_patch,
                update_mask: Some(vec![
                    "priority".to_owned(),
                    "priority_rank".to_owned(),
                    "updated_at".to_owned(),
                ]),
            },
        });

        let mut updated_count = 0_usize;
        for w in workouts {
            if w.date >= from_date
                && matches!(w.status, WorkoutStatus::Planned | WorkoutStatus::Scheduled)
            {
                let mut wp = BTreeMap::new();
                wp.insert(
                    "plan_priority".to_owned(),
                    FsValue::String(enum_to_wire(&plan.priority)),
                );
                wp.insert("updated_at".to_owned(), FsValue::Timestamp(plan.updated_at));
                writes.push(CommitWrite {
                    doc_path: format!("users/{uid}/workouts/{}", w.id),
                    op: CommitOp::Upsert {
                        fields: wp,
                        update_mask: Some(vec![
                            "plan_priority".to_owned(),
                            "updated_at".to_owned(),
                        ]),
                    },
                });
                updated_count += 1;
            }
        }
        self.commit_chunked(writes).await?;
        Ok(updated_count)
    }

    async fn list_workouts_for_plan(
        &self,
        uid: &UserId,
        plan_id: &PlanId,
    ) -> Result<Vec<PlannedWorkout>, PlansError> {
        let parent = format!("users/{uid}");
        let query = json!({
            "from": [{ "collectionId": "workouts" }],
            "where": {
                "fieldFilter": {
                    "field": { "fieldPath": "plan_id" },
                    "op": "EQUAL",
                    "value": { "stringValue": plan_id.as_str() }
                }
            },
            "orderBy": [{ "field": { "fieldPath": "date" }, "direction": "ASCENDING" }]
        });
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut out = Vec::with_capacity(docs.len());
        for doc in &docs {
            out.push(decode_workout(doc)?);
        }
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
        let parent = format!("users/{uid}");
        let query = json!({
            "from": [{ "collectionId": "workouts" }],
            "where": {
                "compositeFilter": {
                    "op": "AND",
                    "filters": [
                        {
                            "fieldFilter": {
                                "field": { "fieldPath": "date" },
                                "op": "GREATER_THAN_OR_EQUAL",
                                "value": { "stringValue": start.format("%Y-%m-%d").to_string() }
                            }
                        },
                        {
                            "fieldFilter": {
                                "field": { "fieldPath": "date" },
                                "op": "LESS_THAN_OR_EQUAL",
                                "value": { "stringValue": end.format("%Y-%m-%d").to_string() }
                            }
                        }
                    ]
                }
            },
            "orderBy": [
                { "field": { "fieldPath": "date" }, "direction": "ASCENDING" },
                { "field": { "fieldPath": "sort_order" }, "direction": "ASCENDING" }
            ]
        });
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut out = Vec::with_capacity(docs.len());
        for doc in &docs {
            out.push(decode_workout(doc)?);
        }
        Ok(out)
    }

    async fn get_workout(
        &self,
        uid: &UserId,
        workout_id: &WorkoutId,
    ) -> Result<Option<PlannedWorkout>, PlansError> {
        let path = format!("users/{uid}/workouts/{workout_id}");
        match self.client.get_document(&path).await? {
            Some(doc) => decode_workout(&doc).map(Some),
            None => Ok(None),
        }
    }

    async fn upsert_workout(
        &self,
        uid: &UserId,
        workout: &PlannedWorkout,
    ) -> Result<(), PlansError> {
        let path = format!("users/{uid}/workouts/{}", workout.id);
        let fields = encode_workout(workout, None);
        let mask = [
            "id",
            "plan_id",
            "plan_priority",
            "date",
            "sort_order",
            "title",
            "description",
            "sport_category",
            "workout_type",
            "intensity",
            "status",
            "planned_duration_sec",
            "planned_distance_m",
            "planned_tss",
            "matched_activity_id",
            "actual_duration_sec",
            "actual_tss",
            "adherence_score",
            "modified_by_proposal_id",
            "schema_version",
            "updated_at",
        ];
        self.client
            .upsert_document(&path, &fields, Some(&mask))
            .await?;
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
        let mut writes = Vec::new();
        let mut touched_plans = BTreeSet::new();
        let mut touched_sessions = BTreeSet::new();

        for diff in diffs {
            match diff.operation {
                ProposalDiffOp::AddSession => {
                    let plan = self
                        .get_plan(uid, &diff.plan_id)
                        .await?
                        .ok_or_else(|| PlansError::NotFound("Target plan not found.".to_owned()))?;
                    let workout =
                        logic::build_new_workout_from_diff(&plan, diff, proposal_id, now)?;
                    touched_plans.insert(plan.id);
                    touched_sessions.insert(workout.id.clone());
                    writes.push(CommitWrite {
                        doc_path: format!("users/{uid}/workouts/{}", workout.id),
                        op: CommitOp::Upsert {
                            fields: encode_workout(&workout, None),
                            update_mask: None,
                        },
                    });
                }
                ProposalDiffOp::ScaleLoad => {
                    let mut plan = self
                        .get_plan(uid, &diff.plan_id)
                        .await?
                        .ok_or_else(|| PlansError::NotFound("Target plan not found.".to_owned()))?;
                    logic::apply_diff_to_plan(&mut plan, diff, now)?;
                    touched_plans.insert(plan.id.clone());
                    writes.push(CommitWrite {
                        doc_path: format!("users/{uid}/plans/{}", plan.id),
                        op: CommitOp::Upsert {
                            fields: encode_plan(&plan, None),
                            update_mask: Some(vec![
                                "goal_metrics".to_owned(),
                                "updated_at".to_owned(),
                            ]),
                        },
                    });
                    if let Some(sid) = &diff.session_id {
                        let write = self
                            .stage_workout_diff(&StageWorkoutDiffInput {
                                uid,
                                sid,
                                diff,
                                proposal_id,
                                now,
                            })
                            .await?;
                        touched_sessions.insert(sid.clone());
                        writes.push(write);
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
                    let write = self
                        .stage_workout_diff(&StageWorkoutDiffInput {
                            uid,
                            sid,
                            diff,
                            proposal_id,
                            now,
                        })
                        .await?;
                    touched_plans.insert(diff.plan_id.clone());
                    touched_sessions.insert(sid.clone());
                    writes.push(write);
                }
            }
        }
        self.commit_chunked(writes).await?;
        Ok(AppliedDiffResult {
            updated_plan_ids: touched_plans.into_iter().collect(),
            updated_session_ids: touched_sessions.into_iter().collect(),
        })
    }
}

struct StageWorkoutDiffInput<'a> {
    uid: &'a UserId,
    sid: &'a WorkoutId,
    diff: &'a ProposalDiff,
    proposal_id: &'a ProposalId,
    now: DateTime<Utc>,
}

impl FirestorePlansRepo {
    async fn stage_workout_diff(
        &self,
        input: &StageWorkoutDiffInput<'_>,
    ) -> Result<CommitWrite, PlansError> {
        let StageWorkoutDiffInput {
            uid,
            sid,
            diff,
            proposal_id,
            now,
        } = *input;
        let mut workout = self
            .get_workout(uid, sid)
            .await?
            .ok_or_else(|| PlansError::NotFound("Target session not found.".to_owned()))?;
        let snapshot = FsValue::Map(encode_workout(&workout, None));
        logic::apply_diff_to_workout(&mut workout, diff, proposal_id, now)?;
        Ok(CommitWrite {
            doc_path: format!("users/{uid}/workouts/{}", workout.id),
            op: CommitOp::Upsert {
                fields: encode_workout(&workout, Some(snapshot)),
                update_mask: None,
            },
        })
    }
}

/// Encodes a [`TrainingPlan`] into Firestore document fields matching `db_contracts.md` §2.8.
#[must_use]
pub fn encode_plan(
    plan: &TrainingPlan,
    archived_at: Option<DateTime<Utc>>,
) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert(
        "id".to_owned(),
        FsValue::String(plan.id.as_str().to_owned()),
    );
    f.insert("title".to_owned(), FsValue::String(plan.title.clone()));
    f.insert(
        "description".to_owned(),
        FsValue::String(plan.description.clone()),
    );
    f.insert(
        "priority".to_owned(),
        FsValue::String(enum_to_wire(&plan.priority)),
    );
    f.insert(
        "priority_rank".to_owned(),
        FsValue::Integer(plan.priority.rank()),
    );
    f.insert("kind".to_owned(), FsValue::String(enum_to_wire(&plan.kind)));
    f.insert(
        "status".to_owned(),
        FsValue::String(enum_to_wire(&plan.status)),
    );
    f.insert(
        "sports".to_owned(),
        FsValue::Array(
            plan.sports
                .iter()
                .map(|s| FsValue::String(s.as_str().to_owned()))
                .collect(),
        ),
    );
    f.insert(
        "start_date".to_owned(),
        FsValue::String(plan.start_date.format("%Y-%m-%d").to_string()),
    );
    f.insert(
        "target_date".to_owned(),
        plan.target_date.map_or(FsValue::Null, |d| {
            FsValue::String(d.format("%Y-%m-%d").to_string())
        }),
    );
    let mut goals = BTreeMap::new();
    if let Some(gm) = &plan.goal_metric {
        goals.insert(
            "metric_type".to_owned(),
            FsValue::String(gm.metric_type.clone()),
        );
        goals.insert(
            "distance_label".to_owned(),
            gm.distance_label
                .as_ref()
                .map_or(FsValue::Null, |v| FsValue::String(v.clone())),
        );
        goals.insert(
            "target_value".to_owned(),
            FsValue::Double(finite_or_zero(gm.target_value)),
        );
        goals.insert("unit".to_owned(), FsValue::String(gm.unit.clone()));
    }
    if let Some(hours) = plan.weekly_target_hours.filter(|v| v.is_finite()) {
        goals.insert("target_weekly_hours".to_owned(), FsValue::Double(hours));
    }
    if let Some(load) = plan.weekly_target_load.filter(|v| v.is_finite()) {
        goals.insert("target_weekly_load".to_owned(), FsValue::Double(load));
    }
    f.insert("goal_metrics".to_owned(), FsValue::Map(goals));
    f.insert(
        "current_phase".to_owned(),
        FsValue::String(enum_to_wire(&plan.current_phase)),
    );
    f.insert(
        "progress_pct".to_owned(),
        FsValue::Double(finite_or_zero(plan.progress_pct)),
    );
    f.insert(
        "archived_at".to_owned(),
        archived_at.map_or(FsValue::Null, FsValue::Timestamp),
    );
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(plan.created_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(plan.updated_at));
    f
}

/// Decodes a [`TrainingPlan`] from a Firestore document.
///
/// # Errors
/// Returns [`PlansError::Internal`] if required fields are missing or malformed.
pub fn decode_plan(doc: &FirestoreDocument) -> Result<TrainingPlan, PlansError> {
    let f = &doc.fields;
    let id = PlanId::new(
        field_str(f, "id")
            .ok_or_else(|| PlansError::Internal(anyhow::anyhow!("plan missing id")))?,
    )
    .map_err(|e| PlansError::Internal(anyhow::anyhow!("invalid plan id: {e}")))?;
    let start_date = parse_req_date(f, "start_date")?;
    let target_date = field_str(f, "target_date").and_then(|s| validate_date_str(s).ok());
    let now = Utc::now();
    let sports = f
        .get("sports")
        .and_then(FsValue::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(FsValue::as_str)
                .filter_map(from_wire::<SportCategory>)
                .collect()
        })
        .unwrap_or_default();

    let gm_map = f.get("goal_metrics").and_then(FsValue::as_map);
    let goal_metric = gm_map.and_then(|m| {
        let metric_type = field_str(m, "metric_type")?.to_owned();
        let target_value = m.get("target_value").and_then(FsValue::as_f64)?;
        let unit = field_str(m, "unit")?.to_owned();
        Some(GoalMetric {
            metric_type,
            distance_label: field_str(m, "distance_label").map(str::to_owned),
            target_value,
            unit,
        })
    });
    let weekly_target_hours = gm_map
        .and_then(|m| m.get("target_weekly_hours"))
        .and_then(FsValue::as_f64);
    let weekly_target_load = gm_map
        .and_then(|m| m.get("target_weekly_load"))
        .and_then(FsValue::as_f64);

    Ok(TrainingPlan {
        id,
        title: field_str(f, "title").unwrap_or_default().to_owned(),
        description: field_str(f, "description").unwrap_or_default().to_owned(),
        kind: field_str(f, "kind")
            .and_then(from_wire::<PlanKind>)
            .unwrap_or(PlanKind::Ongoing),
        priority: field_str(f, "priority")
            .and_then(from_wire::<PlanPriority>)
            .unwrap_or(PlanPriority::Supporting),
        status: field_str(f, "status")
            .and_then(from_wire::<PlanStatus>)
            .unwrap_or(PlanStatus::Active),
        sports,
        start_date,
        target_date,
        goal_metric,
        weekly_target_hours,
        weekly_target_load,
        current_phase: field_str(f, "current_phase")
            .and_then(from_wire::<PlanPhase>)
            .unwrap_or_default(),
        progress_pct: f
            .get("progress_pct")
            .and_then(FsValue::as_f64)
            .unwrap_or(0.0),
        created_at: field_ts(f, "created_at").unwrap_or(now),
        updated_at: field_ts(f, "updated_at").unwrap_or(now),
    })
}

/// Encodes a [`PlannedWorkout`] into Firestore document fields matching `db_contracts.md` §2.9.
#[must_use]
pub fn encode_workout(
    w: &PlannedWorkout,
    original_snapshot: Option<FsValue>,
) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String(w.id.as_str().to_owned()));
    f.insert(
        "plan_id".to_owned(),
        FsValue::String(w.plan_id.as_str().to_owned()),
    );
    f.insert(
        "plan_priority".to_owned(),
        FsValue::String(enum_to_wire(&w.plan_priority)),
    );
    f.insert(
        "date".to_owned(),
        FsValue::String(w.date.format("%Y-%m-%d").to_string()),
    );
    f.insert("sort_order".to_owned(), FsValue::Integer(w.sort_order));
    f.insert("title".to_owned(), FsValue::String(w.title.clone()));
    f.insert(
        "description".to_owned(),
        FsValue::String(w.description.clone()),
    );
    f.insert(
        "sport_category".to_owned(),
        FsValue::String(enum_to_wire(&w.sport_category)),
    );
    f.insert(
        "workout_type".to_owned(),
        FsValue::String(enum_to_wire(&w.workout_type)),
    );
    f.insert(
        "intensity".to_owned(),
        FsValue::String(enum_to_wire(&w.intensity)),
    );
    f.insert(
        "status".to_owned(),
        FsValue::String(enum_to_wire(&w.status)),
    );
    f.insert(
        "planned_duration_sec".to_owned(),
        FsValue::Integer(w.planned_duration_sec),
    );
    f.insert(
        "planned_distance_m".to_owned(),
        w.planned_distance_m
            .filter(|v| v.is_finite())
            .map_or(FsValue::Null, FsValue::Double),
    );
    f.insert(
        "planned_tss".to_owned(),
        FsValue::Double(finite_or_zero(w.planned_tss)),
    );
    f.insert(
        "matched_activity_id".to_owned(),
        w.matched_activity_id
            .as_ref()
            .map_or(FsValue::Null, |id| FsValue::String(id.as_str().to_owned())),
    );
    f.insert(
        "actual_duration_sec".to_owned(),
        w.actual_duration_sec
            .map_or(FsValue::Null, FsValue::Integer),
    );
    f.insert(
        "actual_tss".to_owned(),
        w.actual_tss
            .filter(|v| v.is_finite())
            .map_or(FsValue::Null, FsValue::Double),
    );
    f.insert(
        "adherence_score".to_owned(),
        w.adherence_score
            .filter(|v| v.is_finite())
            .map_or(FsValue::Null, FsValue::Double),
    );
    f.insert(
        "modified_by_proposal_id".to_owned(),
        w.modified_by_proposal_id
            .as_ref()
            .map_or(FsValue::Null, |id| FsValue::String(id.as_str().to_owned())),
    );
    if let Some(snap) = original_snapshot {
        f.insert("original_snapshot".to_owned(), snap);
    }
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(w.created_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(w.updated_at));
    f
}

/// Decodes a [`PlannedWorkout`] from a Firestore document.
///
/// # Errors
/// Returns [`PlansError::Internal`] if required fields are missing or malformed.
pub fn decode_workout(doc: &FirestoreDocument) -> Result<PlannedWorkout, PlansError> {
    let f = &doc.fields;
    let id = WorkoutId::new(
        field_str(f, "id")
            .ok_or_else(|| PlansError::Internal(anyhow::anyhow!("workout missing id")))?,
    )
    .map_err(|e| PlansError::Internal(anyhow::anyhow!("invalid workout id: {e}")))?;
    let plan_id = PlanId::new(
        field_str(f, "plan_id")
            .ok_or_else(|| PlansError::Internal(anyhow::anyhow!("workout missing plan_id")))?,
    )
    .map_err(|e| PlansError::Internal(anyhow::anyhow!("invalid workout plan_id: {e}")))?;
    let date = parse_req_date(f, "date")?;
    let now = Utc::now();

    Ok(PlannedWorkout {
        id,
        plan_id,
        plan_priority: field_str(f, "plan_priority")
            .and_then(from_wire::<PlanPriority>)
            .unwrap_or(PlanPriority::Supporting),
        date,
        sort_order: f.get("sort_order").and_then(FsValue::as_i64).unwrap_or(0),
        title: field_str(f, "title").unwrap_or_default().to_owned(),
        description: field_str(f, "description").unwrap_or_default().to_owned(),
        sport_category: field_str(f, "sport_category")
            .and_then(from_wire::<SportCategory>)
            .unwrap_or(SportCategory::Other),
        workout_type: field_str(f, "workout_type")
            .and_then(from_wire::<WorkoutType>)
            .unwrap_or(WorkoutType::Easy),
        intensity: field_str(f, "intensity")
            .and_then(from_wire::<WorkoutIntensity>)
            .unwrap_or(WorkoutIntensity::Easy),
        status: field_str(f, "status")
            .and_then(from_wire::<WorkoutStatus>)
            .unwrap_or(WorkoutStatus::Scheduled),
        planned_duration_sec: f
            .get("planned_duration_sec")
            .and_then(FsValue::as_i64)
            .unwrap_or(0),
        planned_distance_m: f.get("planned_distance_m").and_then(FsValue::as_f64),
        planned_tss: f
            .get("planned_tss")
            .and_then(FsValue::as_f64)
            .unwrap_or(0.0),
        matched_activity_id: field_str(f, "matched_activity_id")
            .and_then(|s| ActivityId::new(s).ok()),
        actual_duration_sec: f.get("actual_duration_sec").and_then(FsValue::as_i64),
        actual_tss: f.get("actual_tss").and_then(FsValue::as_f64),
        adherence_score: f.get("adherence_score").and_then(FsValue::as_f64),
        modified_by_proposal_id: field_str(f, "modified_by_proposal_id")
            .and_then(|s| ProposalId::new(s).ok()),
        created_at: field_ts(f, "created_at").unwrap_or(now),
        updated_at: field_ts(f, "updated_at").unwrap_or(now),
    })
}

fn parse_req_date(f: &BTreeMap<String, FsValue>, key: &str) -> Result<NaiveDate, PlansError> {
    let raw = field_str(f, key)
        .ok_or_else(|| PlansError::Internal(anyhow::anyhow!("missing date field '{key}'")))?;
    validate_date_str(raw)
        .map_err(|e| PlansError::Internal(anyhow::anyhow!("invalid '{key}': {e}")))
}

fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

fn field_str<'a>(map: &'a BTreeMap<String, FsValue>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(FsValue::as_str)
}

fn field_ts(map: &BTreeMap<String, FsValue>, key: &str) -> Option<DateTime<Utc>> {
    map.get(key).and_then(FsValue::as_timestamp)
}

fn from_wire<T: serde::de::DeserializeOwned>(raw: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(raw.to_owned())).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_plan_and_workout_firestore_codecs_roundtrip() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 4, 0, 0).unwrap();
        let plan = TrainingPlan {
            id: PlanId::new("plan-hm-2027").unwrap(),
            title: "Half Marathon".to_owned(),
            description: "Sub 1:45".to_owned(),
            kind: PlanKind::DateBound,
            priority: PlanPriority::Primary,
            status: PlanStatus::Active,
            sports: vec![SportCategory::Running],
            start_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            target_date: Some(NaiveDate::from_ymd_opt(2027, 4, 18).unwrap()),
            goal_metric: Some(GoalMetric {
                metric_type: "race_time_sec".to_owned(),
                distance_label: Some("Half Marathon".to_owned()),
                target_value: 6_300.0,
                unit: "sec".to_owned(),
            }),
            weekly_target_hours: Some(6.0),
            weekly_target_load: Some(320.0),
            current_phase: PlanPhase::Build,
            progress_pct: 25.0,
            created_at: now,
            updated_at: now,
        };
        let plan_doc = FirestoreDocument {
            name: "p".to_owned(),
            fields: encode_plan(&plan, None),
        };
        assert_eq!(decode_plan(&plan_doc).unwrap(), plan);

        let workout = PlannedWorkout {
            id: WorkoutId::new("sess-001").unwrap(),
            plan_id: plan.id.clone(),
            plan_priority: PlanPriority::Primary,
            date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            sort_order: 0,
            title: "Threshold 3x10m".to_owned(),
            description: "Warmup + intervals".to_owned(),
            sport_category: SportCategory::Running,
            workout_type: WorkoutType::Threshold,
            intensity: WorkoutIntensity::Threshold,
            status: WorkoutStatus::Scheduled,
            planned_duration_sec: 3_300,
            planned_distance_m: Some(10_000.0),
            planned_tss: 62.0,
            matched_activity_id: None,
            actual_duration_sec: None,
            actual_tss: None,
            adherence_score: None,
            modified_by_proposal_id: Some(ProposalId::new("prop-1").unwrap()),
            created_at: now,
            updated_at: now,
        };
        let workout_doc = FirestoreDocument {
            name: "w".to_owned(),
            fields: encode_workout(&workout, None),
        };
        assert_eq!(decode_workout(&workout_doc).unwrap(), workout);
    }
}

#[cfg(test)]
#[path = "firestore_repo_test.rs"]
mod extra_tests;
