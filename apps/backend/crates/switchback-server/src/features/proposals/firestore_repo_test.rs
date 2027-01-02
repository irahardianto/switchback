use super::*;
use crate::firestore::StaticTokenProvider;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::TimeZone;
use serde_json::Value;
use switchback_domain::{
    PlanKind, PlanPhase, PlanStatus, PlannedWorkout, SportCategory, TrainingPlan, WorkoutIntensity,
    WorkoutStatus, WorkoutType,
};
use tokio::net::TcpListener;

fn sample_proposal(id: &str, now: DateTime<Utc>, status: ProposalStatus) -> Proposal {
    Proposal {
        id: ProposalId::new(id).unwrap(),
        status,
        trigger: ProposalTrigger::Sync,
        decision_layer: DecisionLayer::Jev,
        recommended_action: RecommendedAction::DowngradeToday,
        title: "Adjust".into(),
        situational_brief: "Brief".into(),
        rationale: "Why".into(),
        overtraining_risk: 0.7,
        missed_key_session: 0.2,
        schedule_conflict: 0.3,
        confidence: 0.85,
        affected_plan_ids: vec![PlanId::new("plan-1").unwrap()],
        diffs: vec![ProposalDiff {
            diff_id: "d1".into(),
            operation: ProposalDiffOp::ModifySession,
            plan_id: PlanId::new("plan-1").unwrap(),
            plan_priority: PlanPriority::Primary,
            session_id: Some(WorkoutId::new("w-1").unwrap()),
            before: None,
            after: Some(r#"{"title":"Easier"}"#.into()),
            summary: "Ease".into(),
        }],
        sync_job_id: None,
        life_event_id: None,
        conversation_id: None,
        idempotency_token: "tok".into(),
        decision_note: None,
        decided_at: None,
        expires_at: now + chrono::Duration::hours(24),
        version: 1,
        created_at: now,
        updated_at: now,
    }
}

fn sample_plan(now: DateTime<Utc>) -> TrainingPlan {
    TrainingPlan {
        id: PlanId::new("plan-1").unwrap(),
        title: "HM".into(),
        description: String::new(),
        kind: PlanKind::Ongoing,
        priority: PlanPriority::Primary,
        status: PlanStatus::Active,
        sports: vec![SportCategory::Running],
        start_date: now.date_naive(),
        target_date: None,
        goal_metric: None,
        weekly_target_hours: Some(5.0),
        weekly_target_load: Some(250.0),
        current_phase: PlanPhase::Base,
        progress_pct: 10.0,
        created_at: now,
        updated_at: now,
    }
}

fn sample_workout(now: DateTime<Utc>) -> PlannedWorkout {
    PlannedWorkout {
        id: WorkoutId::new("w-1").unwrap(),
        plan_id: PlanId::new("plan-1").unwrap(),
        plan_priority: PlanPriority::Primary,
        date: now.date_naive(),
        sort_order: 0,
        title: "Run".into(),
        description: String::new(),
        sport_category: SportCategory::Running,
        workout_type: WorkoutType::Easy,
        intensity: WorkoutIntensity::Easy,
        status: WorkoutStatus::Scheduled,
        planned_duration_sec: 2_400,
        planned_distance_m: None,
        planned_tss: 40.0,
        matched_activity_id: None,
        actual_duration_sec: None,
        actual_tss: None,
        adherence_score: None,
        modified_by_proposal_id: None,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn test_diff_tx_accumulator_and_helpers() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
    let uid = UserId::new("u1").unwrap();
    let pid = ProposalId::new("p1").unwrap();
    let mut docs = BTreeMap::new();
    docs.insert(
        "users/u1/plans/plan-1".to_owned(),
        FirestoreDocMeta {
            document: FirestoreDocument {
                name: "users/u1/plans/plan-1".into(),
                fields: encode_plan(&sample_plan(now), None),
            },
            update_time: Some("2026-12-31T08:00:00Z".into()),
        },
    );
    docs.insert(
        "users/u1/workouts/w-1".to_owned(),
        FirestoreDocMeta {
            document: FirestoreDocument {
                name: "users/u1/workouts/w-1".into(),
                fields: encode_workout(&sample_workout(now), None),
            },
            update_time: Some("2026-12-31T08:00:00Z".into()),
        },
    );
    let mut acc = DiffTxAccumulator {
        uid: &uid,
        proposal_id: &pid,
        now,
        docs_by_path: &docs,
        writes: Vec::new(),
        touched_plans: BTreeSet::new(),
        touched_sessions: BTreeSet::new(),
    };
    let diffs = [
        ProposalDiff {
            diff_id: "d1".into(),
            operation: ProposalDiffOp::AddSession,
            plan_id: PlanId::new("plan-1").unwrap(),
            plan_priority: PlanPriority::Primary,
            session_id: Some(WorkoutId::new("w-new").unwrap()),
            before: None,
            after: Some(r#"{"date":"2027-01-01"}"#.into()),
            summary: "add".into(),
        },
        ProposalDiff {
            diff_id: "d2".into(),
            operation: ProposalDiffOp::ScaleLoad,
            plan_id: PlanId::new("plan-1").unwrap(),
            plan_priority: PlanPriority::Primary,
            session_id: Some(WorkoutId::new("w-1").unwrap()),
            before: None,
            after: Some(r#"{"scale_factor":0.8}"#.into()),
            summary: "scale".into(),
        },
        ProposalDiff {
            diff_id: "d3".into(),
            operation: ProposalDiffOp::SkipSession,
            plan_id: PlanId::new("plan-1").unwrap(),
            plan_priority: PlanPriority::Primary,
            session_id: Some(WorkoutId::new("w-1").unwrap()),
            before: None,
            after: None,
            summary: "skip".into(),
        },
    ];
    for d in &diffs {
        acc.apply_diff(d).unwrap();
    }
    assert_eq!(acc.writes.len(), 4);
    assert!(matches!(
        map_precondition_err(FirestoreError::Http {
            status: Some(412),
            message: "pre".into()
        }),
        ProposalsError::Conflict(_)
    ));
    assert!(matches!(
        map_precondition_err(FirestoreError::Codec("bad".into())),
        ProposalsError::Storage(_)
    ));
    assert!((finite_unit(f64::NAN) - 0.0).abs() < 1e-9);
    assert!((finite_unit(1.5) - 1.0).abs() < 1e-9);
    assert!(
        decode_proposal_with_meta(&FirestoreDocument {
            name: "x".into(),
            fields: BTreeMap::new()
        })
        .is_err()
    );
    assert!(collect_validated_target_paths(&uid, &diffs).unwrap().len() >= 2);
}

#[tokio::test]
async fn test_firestore_proposals_repo_list_get_create_dismiss_escalate() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
    let p_doc = crate::firestore::encode_fields(&encode_proposal(
        &sample_proposal("p-1", now, ProposalStatus::Pending),
        None,
        None,
    ))
    .unwrap();
    let p_doc_q = p_doc.clone();
    let prefix = "/v1/projects/p/databases/(default)/documents";

    let app = Router::new()
        .route(
            &format!("{prefix}/users/u1:runQuery"),
            post(move || {
                let p = p_doc_q.clone();
                async move {
                    Json(json!([
                        { "document": { "name": "p1", "fields": p["fields"] } },
                        { "document": { "name": "p2", "fields": p["fields"] } }
                    ]))
                }
            }),
        )
        .route(
            &format!("{prefix}/users/u1/proposals/{{id}}"),
            get(move |Path(id): Path<String>| {
                let p = p_doc.clone();
                async move {
                    if id == "missing" {
                        return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                    }
                    Json(json!({
                        "name": id,
                        "updateTime": "2026-12-31T08:00:00Z",
                        "fields": p["fields"]
                    }))
                    .into_response()
                }
            })
            .merge(patch(|Json(body): Json<Value>| async move {
                Json(json!({ "name": "p-1", "fields": body["fields"] }))
            })),
        )
        .route(
            &format!("{prefix}:commit"),
            post(|| async { Json(json!({ "writeResults": [] })) }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let client = Arc::new(
        FirestoreClient::new_with_base_url(
            "p",
            format!("http://{addr}{prefix}"),
            Arc::new(StaticTokenProvider("owner".into())),
        )
        .unwrap(),
    );
    let repo = FirestoreProposalsRepo::new(client);
    let uid = UserId::new("u1").unwrap();
    let pid = ProposalId::new("p-1").unwrap();

    repo.create_proposal(&uid, &sample_proposal("p-1", now, ProposalStatus::Pending))
        .await
        .unwrap();
    let page = repo
        .list_proposals(
            &uid,
            &crate::features::proposals::repo::ListProposalsParams {
                status: Some(ProposalStatus::Pending),
                plan_id: Some(&PlanId::new("plan-1").unwrap()),
                limit: 1,
                cursor: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert!(page.has_more);
    assert!(repo.get_proposal(&uid, &pid).await.unwrap().is_some());
    assert!(
        repo.get_proposal(&uid, &ProposalId::new("missing").unwrap())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(repo.count_pending(&uid).await.unwrap(), 2);

    let dismissed = repo
        .dismiss_proposal(&uid, &pid, Some("rest".into()), now)
        .await
        .unwrap();
    assert_eq!(dismissed.status, ProposalStatus::Dismissed);
    let escalated = repo
        .mark_escalated(&uid, &pid, &ConversationId::new("conv-1").unwrap(), now)
        .await
        .unwrap();
    assert_eq!(escalated.status, ProposalStatus::Escalated);
    handle.abort();
}
