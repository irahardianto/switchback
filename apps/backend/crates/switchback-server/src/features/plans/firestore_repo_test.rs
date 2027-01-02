use super::*;
use crate::firestore::StaticTokenProvider;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::TimeZone;
use serde_json::Value;
use std::sync::Mutex;
use tokio::net::TcpListener;

fn sample_plan(now: DateTime<Utc>) -> TrainingPlan {
    TrainingPlan {
        id: PlanId::new("plan-1").unwrap(),
        title: "HM Plan".into(),
        description: "Sub 1:45".into(),
        kind: PlanKind::DateBound,
        priority: PlanPriority::Primary,
        status: PlanStatus::Active,
        sports: vec![SportCategory::Running],
        start_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        target_date: Some(NaiveDate::from_ymd_opt(2027, 4, 18).unwrap()),
        goal_metric: None,
        weekly_target_hours: Some(6.0),
        weekly_target_load: Some(300.0),
        current_phase: PlanPhase::Build,
        progress_pct: 25.0,
        created_at: now,
        updated_at: now,
    }
}

fn sample_workout(id: &str, date: NaiveDate, now: DateTime<Utc>) -> PlannedWorkout {
    PlannedWorkout {
        id: WorkoutId::new(id).unwrap(),
        plan_id: PlanId::new("plan-1").unwrap(),
        plan_priority: PlanPriority::Primary,
        date,
        sort_order: 0,
        title: "Tempo".into(),
        description: String::new(),
        sport_category: SportCategory::Running,
        workout_type: WorkoutType::Tempo,
        intensity: WorkoutIntensity::Tempo,
        status: WorkoutStatus::Scheduled,
        planned_duration_sec: 3_000,
        planned_distance_m: Some(10_000.0),
        planned_tss: 60.0,
        matched_activity_id: None,
        actual_duration_sec: None,
        actual_tss: None,
        adherence_score: None,
        modified_by_proposal_id: None,
        created_at: now,
        updated_at: now,
    }
}

fn build_plans_router(
    now: DateTime<Utc>,
    date: NaiveDate,
    commits: Arc<Mutex<Vec<Value>>>,
) -> Router {
    let plan_doc = crate::firestore::encode_fields(&encode_plan(&sample_plan(now), None)).unwrap();
    let plan_doc_q = plan_doc.clone();
    let w_doc =
        crate::firestore::encode_fields(&encode_workout(&sample_workout("w-1", date, now), None))
            .unwrap();
    let w_doc_q = w_doc.clone();
    let prefix = "/v1/projects/p/databases/(default)/documents";

    Router::new()
        .route(
            &format!("{prefix}/users/u1:runQuery"),
            post(move |Json(body): Json<Value>| {
                let (p, w) = (plan_doc_q.clone(), w_doc_q.clone());
                async move {
                    let col = body["structuredQuery"]["from"][0]["collectionId"]
                        .as_str()
                        .unwrap_or("");
                    if col == "plans" {
                        Json(json!([{ "document": { "name": "p1", "fields": p["fields"] } }]))
                    } else {
                        Json(json!([{ "document": { "name": "w1", "fields": w["fields"] } }]))
                    }
                }
            }),
        )
        .route(
            &format!("{prefix}/users/u1/plans/{{id}}"),
            get(move |Path(id): Path<String>| {
                let p = plan_doc.clone();
                async move {
                    if id == "missing" {
                        return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                    }
                    Json(json!({ "name": id, "fields": p["fields"] })).into_response()
                }
            })
            .merge(patch(|Json(body): Json<Value>| async move {
                Json(json!({ "name": "p1", "fields": body["fields"] }))
            })),
        )
        .route(
            &format!("{prefix}/users/u1/workouts/{{id}}"),
            get(move |Path(id): Path<String>| {
                let w = w_doc.clone();
                async move {
                    if id == "missing" {
                        return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                    }
                    Json(json!({ "name": id, "fields": w["fields"] })).into_response()
                }
            })
            .merge(patch(|Json(body): Json<Value>| async move {
                Json(json!({ "name": "w1", "fields": body["fields"] }))
            })),
        )
        .route(
            &format!("{prefix}:commit"),
            post(move |Json(body): Json<Value>| {
                commits.lock().unwrap().push(body);
                async { Json(json!({ "writeResults": [] })) }
            }),
        )
}

fn sample_plan_diffs(plan_id: &PlanId, workout_id: &WorkoutId) -> Vec<ProposalDiff> {
    vec![
        ProposalDiff {
            diff_id: "d1".into(),
            operation: ProposalDiffOp::AddSession,
            plan_id: plan_id.clone(),
            plan_priority: PlanPriority::Primary,
            session_id: Some(WorkoutId::new("w-new").unwrap()),
            before: None,
            after: Some(r#"{"date":"2027-01-02","title":"Easy"}"#.into()),
            summary: "add".into(),
        },
        ProposalDiff {
            diff_id: "d2".into(),
            operation: ProposalDiffOp::ScaleLoad,
            plan_id: plan_id.clone(),
            plan_priority: PlanPriority::Primary,
            session_id: Some(workout_id.clone()),
            before: None,
            after: Some(r#"{"scale_factor":0.8}"#.into()),
            summary: "scale".into(),
        },
        ProposalDiff {
            diff_id: "d3".into(),
            operation: ProposalDiffOp::ModifySession,
            plan_id: plan_id.clone(),
            plan_priority: PlanPriority::Primary,
            session_id: Some(workout_id.clone()),
            before: None,
            after: Some(r#"{"title":"Adjusted"}"#.into()),
            summary: "mod".into(),
        },
    ]
}

#[tokio::test]
async fn test_firestore_plans_repo_crud_priority_and_apply_diffs() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 6, 0, 0).unwrap();
    let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let commits: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let prefix = "/v1/projects/p/databases/(default)/documents";
    let app = build_plans_router(now, d, Arc::clone(&commits));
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
    let repo = FirestorePlansRepo::new(client);
    let uid = UserId::new("u1").unwrap();
    let plan = sample_plan(now);
    let workout = sample_workout("w-1", d, now);

    assert_eq!(
        repo.list_plans(&uid, Some(PlanStatus::Active), Some(PlanKind::DateBound))
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        repo.list_plans(&uid, None, Some(PlanKind::Ongoing))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.get_plan(&uid, &PlanId::new("missing").unwrap())
            .await
            .unwrap()
            .is_none()
    );
    repo.create_plan_with_workouts(&uid, &plan, std::slice::from_ref(&workout))
        .await
        .unwrap();
    repo.update_plan(&uid, &plan, Some(now)).await.unwrap();
    assert_eq!(
        repo.update_plan_priority_and_workouts(&uid, &plan, d)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        repo.list_workouts_in_range(&uid, d, d).await.unwrap().len(),
        1
    );
    assert!(
        repo.get_workout(&uid, &WorkoutId::new("missing").unwrap())
            .await
            .unwrap()
            .is_none()
    );
    repo.upsert_workout(&uid, &workout).await.unwrap();

    let pid = ProposalId::new("prop-1").unwrap();
    let diffs = sample_plan_diffs(&plan.id, &workout.id);
    let applied = repo
        .apply_proposal_diffs(&uid, &pid, &diffs, now)
        .await
        .unwrap();
    assert_eq!(applied.updated_plan_ids.len(), 1);
    assert_eq!(applied.updated_session_ids.len(), 2);
    assert_eq!(commits.lock().unwrap().len(), 3);
    handle.abort();
}
