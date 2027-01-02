use super::*;
use crate::firestore::StaticTokenProvider;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::TimeZone;
use serde_json::Value;
use tokio::net::TcpListener;

fn sample_event(id: &str, start: NaiveDate, end: NaiveDate, active: bool) -> LifeEvent {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 15, 0).unwrap();
    LifeEvent {
        id: LifeEventId::new(id).unwrap(),
        kind: LifeEventKind::Travel,
        title: "Flight".into(),
        start_date: start,
        end_date: end,
        severity: LifeEventSeverity::Moderate,
        notes: "Cabin".into(),
        impact_tags: vec!["sleep".into()],
        active,
        triggered_proposal_id: Some(ProposalId::new("prop-1").unwrap()),
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn test_query_builder_filter_and_decode_errors() {
    let d1 = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    let d2 = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let ev = sample_event("e1", d1, d2, true);
    assert!(matches_life_event_filter(&ev, Some(d1), Some(d2), true));
    assert!(!matches_life_event_filter(
        &sample_event("e2", d1, d2, false),
        None,
        None,
        true
    ));
    assert!(!matches_life_event_filter(
        &ev,
        Some(NaiveDate::from_ymd_opt(2026, 12, 25).unwrap()),
        None,
        false
    ));
    assert!(!matches_life_event_filter(
        &ev,
        None,
        Some(NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()),
        false
    ));

    assert!(build_life_events_query(None, false).get("where").is_none());
    assert!(
        build_life_events_query(None, true)["where"]
            .get("fieldFilter")
            .is_some()
    );
    assert!(
        build_life_events_query(Some(d1), true)["where"]
            .get("compositeFilter")
            .is_some()
    );

    let missing_id = FirestoreDocument {
        name: "bad".into(),
        fields: BTreeMap::new(),
    };
    assert!(decode_life_event(&missing_id).is_err());
    let mut bad_date = BTreeMap::new();
    bad_date.insert("id".into(), FsValue::String("e1".into()));
    bad_date.insert("start_date".into(), FsValue::String("not-a-date".into()));
    assert!(
        decode_life_event(&FirestoreDocument {
            name: "bad".into(),
            fields: bad_date,
        })
        .is_err()
    );
}

#[tokio::test]
async fn test_firestore_readiness_repo_crud_and_list_filtering() {
    let d1 = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    let d2 = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let ev_active =
        crate::firestore::encode_fields(&encode_life_event(&sample_event("e1", d1, d2, true)))
            .unwrap();
    let ev_inactive =
        crate::firestore::encode_fields(&encode_life_event(&sample_event("e2", d1, d2, false)))
            .unwrap();
    let ev_get = ev_active.clone();
    let prefix = "/v1/projects/p/databases/(default)/documents";

    let app = Router::new()
        .route(
            &format!("{prefix}/users/u1:runQuery"),
            post(move || {
                let (a, b) = (ev_active.clone(), ev_inactive.clone());
                async move {
                    Json(json!([
                        { "document": { "name": "e1", "fields": a["fields"] } },
                        { "document": { "name": "e2", "fields": b["fields"] } }
                    ]))
                }
            }),
        )
        .route(
            &format!("{prefix}/users/u1/life_events/{{id}}"),
            get(move |Path(id): Path<String>| {
                let doc = ev_get.clone();
                async move {
                    if id == "missing" {
                        return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                    }
                    Json(json!({ "name": id, "fields": doc["fields"] })).into_response()
                }
            })
            .merge(patch(|Json(body): Json<Value>| async move {
                Json(json!({ "name": "e1", "fields": body["fields"] }))
            })),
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
    let repo = FirestoreReadinessRepo::new(client);
    let uid = UserId::new("u1").unwrap();

    let active_only = repo
        .list_life_events(&uid, Some(d1), Some(d2), true)
        .await
        .unwrap();
    assert_eq!(active_only.len(), 1);
    let all = repo
        .list_life_events(&uid, None, None, false)
        .await
        .unwrap();
    assert_eq!(all.len(), 2);
    assert!(
        repo.get_life_event(&uid, &LifeEventId::new("e1").unwrap())
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        repo.get_life_event(&uid, &LifeEventId::new("missing").unwrap())
            .await
            .unwrap()
            .is_none()
    );
    repo.upsert_life_event(&uid, &sample_event("e1", d1, d2, true))
        .await
        .unwrap();
    handle.abort();
}
