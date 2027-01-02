use super::*;
use crate::features::telemetry::firestore_queries::{
    ACTIVITY_SEARCH_PAGE_SIZE, MAX_ACTIVITY_SEARCH_PAGES, matches_search,
};
use crate::features::telemetry::repo::{ActivityMatchUpdate, UpdateWellnessReadinessInput};
use crate::firestore::StaticTokenProvider;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::TimeZone;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::net::TcpListener;

fn full_readiness(now: DateTime<Utc>) -> ReadinessSnapshot {
    ReadinessSnapshot {
        score: 82.0,
        band: ReadinessBand::Ready,
        ctl: 48.0,
        atl: 52.0,
        tsb: -4.0,
        acwr: Some(1.08),
        hrv_baseline_7d_ms: Some(61.0),
        hrv_baseline_30d_ms: Some(59.0),
        hrv_delta_pct: Some(3.4),
        rhr_baseline_7d_bpm: Some(49.0),
        rhr_baseline_30d_bpm: Some(50.0),
        rhr_delta_bpm: Some(-1.0),
        sleep_debt_sec: Some(1_200),
        strength_load_7d: Some(45.0),
        risk_flags: vec!["moderate_load".into()],
        engine_version: "1.0.0".into(),
        computed_at: now,
    }
}

fn full_wellness(now: DateTime<Utc>) -> DailyWellness {
    DailyWellness {
        date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        sleep: Some(SleepSummary {
            duration_sec: Some(27_000),
            deep_sec: Some(5_400),
            light_sec: Some(14_400),
            rem_sec: Some(6_300),
            awake_sec: Some(900),
            score: Some(86),
            efficiency_pct: Some(96.5),
            start_at: Some(now),
            end_at: Some(now),
        }),
        hrv: Some(HrvSummary {
            weekly_avg_ms: Some(60.0),
            last_night_avg_ms: Some(62.5),
            last_night_5min_high_ms: Some(74.0),
            baseline_low_ms: Some(52.0),
            baseline_high_ms: Some(68.0),
            status: HrvStatus::Balanced,
        }),
        rhr_bpm: Some(48),
        body_battery: Some(BodyBatterySummary {
            charged: Some(75),
            drained: Some(55),
            morning_high: Some(92),
            evening_low: Some(28),
            current: Some(64),
        }),
        stress: Some(StressSummary {
            avg_level: Some(26),
            max_level: Some(78),
            rest_sec: Some(40_000),
            low_sec: Some(20_000),
            medium_sec: Some(8_000),
            high_sec: Some(1_200),
        }),
        spo2: Some(Spo2Summary {
            avg_pct: Some(97.2),
            lowest_pct: Some(93.0),
            latest_pct: Some(98.0),
        }),
        weight_kg: Some(70.5),
        steps: Some(10_500),
        hydration_ml: Some(2_400),
        active_kcal: Some(620),
        vo2_max: Some(Vo2MaxSummary {
            running: Some(54.2),
            cycling: Some(56.0),
        }),
        fitness_age: Some(29),
        total_daily_tss: 68.0,
        readiness: Some(full_readiness(now)),
        sources: vec!["garmin_personal_api".into()],
        created_at: now,
        updated_at: now,
    }
}

fn full_activity(id: &str, name: &str, now: DateTime<Utc>) -> Activity {
    Activity {
        id: ActivityId::new(id).unwrap(),
        source: ActivitySource::GarminPersonalApi,
        provider_activity_id: "g-123".into(),
        dedup_fingerprint: "fp-1".into(),
        name: name.into(),
        sport_category: SportCategory::Running,
        provider_activity_type: "running".into(),
        start_time: now,
        end_time: Some(now),
        local_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        duration_sec: 3_600,
        moving_time_sec: Some(3_540),
        distance_m: Some(12_000.0),
        elevation_gain_m: Some(140.0),
        avg_hr_bpm: Some(152),
        max_hr_bpm: Some(176),
        avg_power_w: Some(295),
        normalized_power_w: Some(304),
        max_power_w: Some(410),
        avg_pace_sec_per_km: Some(300.0),
        avg_swim_pace_sec_per_100m: None,
        avg_cadence: Some(178.0),
        calories: Some(720),
        training_load: Some(68.0),
        intensity_factor: Some(0.84),
        tss_source: TssSource::Power,
        strength_volume_kg: None,
        strength_sets: None,
        hr_zones_sec: vec![300, 1200, 1500, 500, 100],
        power_zones_sec: Some(vec![200, 1000, 1800, 600]),
        laps: vec![LapSummary {
            lap_number: 1,
            start_offset_sec: 0,
            duration_sec: 1_800,
            distance_m: Some(6_000.0),
            avg_hr_bpm: Some(150),
            avg_power_w: Some(290),
            avg_pace_sec_per_km: Some(300.0),
            avg_cadence: Some(176.0),
        }],
        matched_plan_id: Some(PlanId::new("plan-1").unwrap()),
        matched_workout_id: Some(WorkoutId::new("w-1").unwrap()),
        adherence_status: AdherenceStatus::Matched,
        adherence_score: Some(0.95),
        fit_parsed: true,
        stream_chunk_count: 1,
        stream_sample_count: 100,
        user_notes: Some("Felt smooth".into()),
        perceived_exertion: Some(6),
        created_at: now,
        updated_at: now,
    }
}

fn full_zones(now: DateTime<Utc>) -> PhysioZones {
    PhysioZones {
        as_of_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        weight_kg: Some(70.5),
        vo2_max_running: Some(54.2),
        vo2_max_cycling: Some(56.0),
        fitness_age: Some(29.0),
        resting_hr_bpm: Some(48),
        resting_hr_baseline_30d: Some(49.5),
        hrv_baseline_7d_ms: Some(61.0),
        hrv_baseline_30d_ms: Some(59.0),
        estimated_ftp_watts: Some(280),
        estimated_ftp_w_per_kg: Some(3.97),
        critical_swim_speed_sec_per_100m: Some(102.0),
        hr_zones: vec![HrZone {
            zone: 2,
            label: "Aerobic".into(),
            min_bpm: 130,
            max_bpm: 148,
        }],
        power_zones: vec![PowerZone {
            zone: 2,
            label: "Endurance".into(),
            min_w: 155,
            max_w: 210,
        }],
        updated_at: now,
    }
}

fn full_benchmark(now: DateTime<Utc>) -> Benchmark {
    Benchmark {
        id: "bm-1".into(),
        recorded_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        sport_category: SportCategory::Running,
        metric_key: MetricKey::Pred5kSec,
        value: 1_240.0,
        unit: "sec".into(),
        confidence: BenchmarkConfidence::High,
        source_activity_id: Some(ActivityId::new("act-1").unwrap()),
        plan_id: Some(PlanId::new("plan-1").unwrap()),
        method: BenchmarkMethod::RollingStats,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn test_telemetry_firestore_wellness_codec_roundtrip() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
    let (w_fields, w_mask) = encode_wellness_partial(&full_wellness(now)).unwrap();
    assert!(w_mask.iter().any(|k| k == "sleep"));
    assert!(w_mask.iter().any(|k| k == "vo2_max"));
    let mut w_full = w_fields;
    w_full.insert(
        "readiness".into(),
        encode_readiness(&full_readiness(now)).unwrap(),
    );
    w_full.insert("total_daily_tss".into(), FsValue::Double(68.0));
    let w_dec = decode_wellness(&FirestoreDocument {
        name: "w".into(),
        fields: w_full,
    })
    .unwrap();
    assert_eq!(w_dec.sleep.unwrap().score, Some(86));
    assert_eq!(w_dec.hrv.unwrap().last_night_avg_ms, Some(62.5));
    assert_eq!(w_dec.body_battery.unwrap().morning_high, Some(92));
    assert_eq!(w_dec.stress.unwrap().avg_level, Some(26));
    assert_eq!(w_dec.spo2.unwrap().avg_pct, Some(97.2));
    assert_eq!(w_dec.vo2_max.unwrap().running, Some(54.2));
    assert_eq!(w_dec.readiness.unwrap().band, ReadinessBand::Ready);
}

#[test]
fn test_telemetry_firestore_activity_zones_and_benchmark_codecs() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
    let act = full_activity("act-1", "Tempo Run", now);
    let act_dec = decode_activity(&FirestoreDocument {
        name: "a".into(),
        fields: encode_activity(&act).unwrap(),
    })
    .unwrap();
    assert_eq!(act_dec.name, "Tempo Run");
    assert_eq!(act_dec.laps.len(), 1);
    assert_eq!(act_dec.power_zones_sec.as_ref().unwrap().len(), 4);
    assert!(matches_search(&act_dec, Some("tempo")));
    assert!(matches_search(&act_dec, None));
    assert!(!matches_search(&act_dec, Some("swim")));

    let zones = full_zones(now);
    let z_dec = decode_physio_zones(&FirestoreDocument {
        name: "z".into(),
        fields: encode_physio_zones(&zones).unwrap(),
    })
    .unwrap();
    assert_eq!(z_dec.estimated_ftp_watts, Some(280));
    assert_eq!(z_dec.hr_zones.len(), 1);
    assert_eq!(z_dec.power_zones.len(), 1);

    let bm = full_benchmark(now);
    let b_dec = decode_benchmark(&FirestoreDocument {
        name: "b".into(),
        fields: encode_benchmark(&bm).unwrap(),
    })
    .unwrap();
    assert_eq!(b_dec.id, "bm-1");
    assert!((b_dec.value - 1_240.0).abs() < 1e-9);
    assert!(opt_f64(Some(f64::NAN)).is_err());
}

fn build_telemetry_router(now: DateTime<Utc>, commits: Arc<Mutex<Vec<Value>>>) -> Router {
    let w_json =
        crate::firestore::encode_fields(&encode_wellness_partial(&full_wellness(now)).unwrap().0)
            .unwrap();
    let tempo_json = crate::firestore::encode_fields(
        &encode_activity(&full_activity("act-1", "Tempo Run", now)).unwrap(),
    )
    .unwrap();
    let easy_json = crate::firestore::encode_fields(
        &encode_activity(&full_activity("act-2", "Easy Jog", now)).unwrap(),
    )
    .unwrap();
    let z_json =
        crate::firestore::encode_fields(&encode_physio_zones(&full_zones(now)).unwrap()).unwrap();
    let b_json =
        crate::firestore::encode_fields(&encode_benchmark(&full_benchmark(now)).unwrap()).unwrap();
    let stream_calls = Arc::new(AtomicUsize::new(0));
    let prefix = "/v1/projects/p/databases/(default)/documents";

    Router::new()
        .route(
            &format!("{prefix}/users/u1:runQuery"),
            post(move |Json(body): Json<Value>| {
                let (w, tempo, easy, b) = (
                    w_json.clone(),
                    tempo_json.clone(),
                    easy_json.clone(),
                    b_json.clone(),
                );
                async move {
                    let col = body["structuredQuery"]["from"][0]["collectionId"].as_str().unwrap_or("");
                    match col {
                        "wellness" => Json(json!([{ "document": { "name": "w1", "fields": w["fields"] } }])),
                        "activities" => Json(json!([
                            { "document": { "name": "a1", "fields": tempo["fields"] } },
                            { "document": { "name": "a2", "fields": easy["fields"] } }
                        ])),
                        _ => Json(json!([{ "document": { "name": "b1", "fields": b["fields"] } }])),
                    }
                }
            }),
        )
        .route(
            &format!("{prefix}/users/u1/wellness/{{d}}"),
            get(move |Path(d): Path<String>| {
                let w = crate::firestore::encode_fields(&encode_wellness_partial(&full_wellness(now)).unwrap().0).unwrap();
                async move {
                    if d == "2020-01-01" {
                        return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                    }
                    Json(json!({ "name": "w", "fields": w["fields"] })).into_response()
                }
            })
            .merge(patch(|Json(body): Json<Value>| async move { Json(json!({ "name": "w", "fields": body["fields"] })) })),
        )
        .route(
            &format!("{prefix}/users/u1/activities/{{id}}"),
            get(move || {
                let a = crate::firestore::encode_fields(&encode_activity(&full_activity("act-1", "Tempo Run", now)).unwrap()).unwrap();
                async move { Json(json!({ "name": "a", "fields": a["fields"] })) }
            })
            .merge(patch(|Json(body): Json<Value>| async move { Json(json!({ "name": "a", "fields": body["fields"] })) })),
        )
        .route(
            &format!("{prefix}/users/u1/activities/act-1/streams"),
            get(move || {
                let call = stream_calls.fetch_add(1, Ordering::SeqCst);
                async move {
                    if call == 0 {
                        Json(json!({
                            "documents": [{
                                "name": "c0",
                                "fields": { "id": { "stringValue": "chunk_0000" }, "chunk_index": { "integerValue": "0" }, "series": { "mapValue": { "fields": { "t_s": { "arrayValue": { "values": [{ "integerValue": "0" }] } } } } } }
                            }],
                            "nextPageToken": "p2"
                        }))
                    } else {
                        Json(json!({ "documents": [] }))
                    }
                }
            }),
        )
        .route(
            &format!("{prefix}/users/u1/physio_zones/current"),
            get(move || async move { Json(json!({ "name": "z", "fields": z_json["fields"] })) })
                .merge(patch(|Json(body): Json<Value>| async move { Json(json!({ "name": "z", "fields": body["fields"] })) })),
        )
        .route(
            &format!("{prefix}:commit"),
            post(move |Json(body): Json<Value>| {
                commits.lock().unwrap().push(body);
                async { Json(json!({ "writeResults": [] })) }
            }),
        )
}

async fn exercise_telemetry_activities(
    repo: &FirestoreTelemetryRepo,
    uid: &UserId,
    aid: &ActivityId,
    date: NaiveDate,
    now: DateTime<Utc>,
) {
    let page = repo
        .list_activities(
            uid,
            &ActivityQueryFilter {
                start_date: Some(date),
                end_date: Some(date),
                sport: Some(SportCategory::Running),
                search: None,
                limit: 1,
                cursor: None,
            },
        )
        .await
        .unwrap();
    assert!(page.has_more);
    assert!(page.next_cursor.is_some());
    assert_eq!(
        repo.list_all_activities_in_range(uid, date, date)
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(repo.get_activity(uid, aid).await.unwrap().is_some());
    let act = full_activity("act-1", "Tempo Run", now);
    repo.upsert_activity_from_sync(uid, &act).await.unwrap();
    repo.insert_or_replace_activity(uid, &act).await.unwrap();
    repo.update_activity_match(
        uid,
        &ActivityMatchUpdate {
            activity_id: aid.clone(),
            plan_id: PlanId::new("plan-1").unwrap(),
            workout_id: WorkoutId::new("w-1").unwrap(),
            status: AdherenceStatus::Matched,
            score: 0.95,
            updated_at: now,
        },
    )
    .await
    .unwrap();
    repo.mark_activity_fit_error(uid, aid, "corrupt FIT", now)
        .await
        .unwrap();
}

async fn exercise_telemetry_streams_zones_benchmarks(
    repo: &FirestoreTelemetryRepo,
    uid: &UserId,
    aid: &ActivityId,
    date: NaiveDate,
    now: DateTime<Utc>,
) {
    assert_eq!(repo.get_activity_streams(uid, aid).await.unwrap().len(), 1);
    assert!(repo.get_physio_zones(uid).await.unwrap().is_some());
    repo.upsert_physio_zones(uid, &full_zones(now))
        .await
        .unwrap();
    repo.upsert_benchmarks(uid, &[]).await.unwrap();
    repo.upsert_benchmarks(uid, &[full_benchmark(now)])
        .await
        .unwrap();
    assert_eq!(
        repo.list_benchmarks(uid, Some(date), Some(date))
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn test_firestore_telemetry_repo_wellness_activities_zones_and_benchmarks() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
    let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let commits = Arc::new(Mutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = build_telemetry_router(now, Arc::clone(&commits));
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = Arc::new(
        FirestoreClient::new_with_base_url(
            "p",
            format!("http://{addr}/v1/projects/p/databases/(default)/documents"),
            Arc::new(StaticTokenProvider("owner".into())),
        )
        .unwrap(),
    );
    let repo = FirestoreTelemetryRepo::new(client);
    let uid = UserId::new("u1").unwrap();
    let aid = ActivityId::new("act-1").unwrap();

    assert_eq!(repo.list_wellness(&uid, date, date).await.unwrap().len(), 1);
    assert!(repo.get_wellness(&uid, date).await.unwrap().is_some());
    assert!(
        repo.get_wellness(&uid, NaiveDate::from_ymd_opt(2020, 1, 1).unwrap())
            .await
            .unwrap()
            .is_none()
    );
    repo.upsert_wellness_partial(&uid, &full_wellness(now))
        .await
        .unwrap();
    let readiness = full_readiness(now);
    repo.update_wellness_readiness(
        &uid,
        &UpdateWellnessReadinessInput {
            date,
            total_daily_tss: 68.0,
            readiness: &readiness,
            updated_at: now,
        },
    )
    .await
    .unwrap();

    exercise_telemetry_activities(&repo, &uid, &aid, date, now).await;
    exercise_telemetry_streams_zones_benchmarks(&repo, &uid, &aid, date, now).await;
    assert_eq!(commits.lock().unwrap().len(), 1);
    handle.abort();
}

async fn spawn_repo(app: Router) -> (FirestoreTelemetryRepo, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let client = Arc::new(
        FirestoreClient::new_with_base_url(
            "p",
            format!("http://{addr}/v1/projects/p/databases/(default)/documents"),
            Arc::new(StaticTokenProvider("owner".into())),
        )
        .unwrap(),
    );
    (FirestoreTelemetryRepo::new(client), handle)
}

fn encoded_wellness_doc(date: NaiveDate, now: DateTime<Utc>) -> Value {
    let mut w = full_wellness(now);
    w.date = date;
    let fields = crate::firestore::encode_fields(&encode_wellness_partial(&w).unwrap().0).unwrap();
    json!({ "document": { "name": format!("w/{date}"), "fields": fields["fields"] } })
}

fn encoded_activity_doc(id: &str, name: &str, date: NaiveDate, now: DateTime<Utc>) -> Value {
    let mut act = full_activity(id, name, now);
    act.local_date = date;
    let fields = crate::firestore::encode_fields(&encode_activity(&act).unwrap()).unwrap();
    json!({ "document": { "name": format!("a/{id}"), "fields": fields["fields"] } })
}

#[tokio::test]
async fn test_list_wellness_paginates_with_start_at_cursor() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
    let start = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let calls = Arc::new(Mutex::new(Vec::<Value>::new()));
    let calls_ref = Arc::clone(&calls);

    let app = Router::new().route(
        "/v1/projects/p/databases/(default)/documents/users/u1:runQuery",
        post(move |Json(body): Json<Value>| {
            let mut log = calls_ref.lock().unwrap();
            let page = log.len();
            log.push(body["structuredQuery"].clone());
            async move {
                if page == 0 {
                    let docs: Vec<Value> = (0..WELLNESS_PAGE_SIZE)
                        .map(|i| {
                            encoded_wellness_doc(
                                start + chrono::Duration::days(i64::try_from(i).unwrap()),
                                now,
                            )
                        })
                        .collect();
                    Json(Value::Array(docs))
                } else {
                    let d =
                        start + chrono::Duration::days(i64::try_from(WELLNESS_PAGE_SIZE).unwrap());
                    Json(Value::Array(vec![encoded_wellness_doc(d, now)]))
                }
            }
        }),
    );

    let (repo, handle) = spawn_repo(app).await;
    let uid = UserId::new("u1").unwrap();
    let rows = repo.list_wellness(&uid, start, end).await.unwrap();
    assert_eq!(rows.len(), WELLNESS_PAGE_SIZE + 1);

    let log = calls.lock().unwrap().clone();
    assert_eq!(log.len(), 2);
    assert!(log[0].get("startAt").is_none());
    let expected_last = (start
        + chrono::Duration::days(i64::try_from(WELLNESS_PAGE_SIZE - 1).unwrap()))
    .to_string();
    assert_eq!(log[1]["startAt"]["before"], false);
    assert_eq!(log[1]["startAt"]["values"][0]["stringValue"], expected_last);
    handle.abort();
}

#[tokio::test]
async fn test_list_activities_plain_and_range_pagination_send_tiebreaker_cursor() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
    let d1 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let d2 = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    let calls = Arc::new(Mutex::new(Vec::<Value>::new()));
    let calls_ref = Arc::clone(&calls);

    let app = Router::new().route(
        "/v1/projects/p/databases/(default)/documents/users/u1:runQuery",
        post(move |Json(body): Json<Value>| {
            let mut log = calls_ref.lock().unwrap();
            let idx = log.len();
            log.push(body["structuredQuery"].clone());
            async move {
                match idx {
                    0 => Json(json!([
                        encoded_activity_doc("act-3", "Run 3", d1, now),
                        encoded_activity_doc("act-2", "Run 2", d1, now),
                        encoded_activity_doc("act-1", "Run 1", d2, now)
                    ])),
                    1 => {
                        let docs: Vec<Value> = (0..ACTIVITY_RANGE_PAGE_SIZE)
                            .map(|i| encoded_activity_doc(&format!("r-{i:04}"), "Base", d1, now))
                            .collect();
                        Json(Value::Array(docs))
                    }
                    _ => Json(json!([encoded_activity_doc("r-last", "Base", d2, now)])),
                }
            }
        }),
    );

    let (repo, handle) = spawn_repo(app).await;
    let uid = UserId::new("u1").unwrap();
    let page = repo
        .list_activities(
            &uid,
            &ActivityQueryFilter {
                start_date: Some(d2),
                end_date: Some(d1),
                sport: None,
                search: None,
                limit: 2,
                cursor: Some(ActivityCursor {
                    local_date: d1,
                    id: "act-9".to_owned(),
                }),
            },
        )
        .await
        .unwrap();
    assert!(page.has_more);
    assert_eq!(page.items.len(), 2);

    let all = repo
        .list_all_activities_in_range(&uid, d2, d1)
        .await
        .unwrap();
    assert_eq!(all.len(), ACTIVITY_RANGE_PAGE_SIZE + 1);

    let log = calls.lock().unwrap().clone();
    assert_eq!(log[0]["limit"], 3);
    assert_eq!(log[0]["orderBy"][0]["field"]["fieldPath"], "local_date");
    assert_eq!(log[0]["orderBy"][1]["field"]["fieldPath"], "__name__");
    assert_eq!(log[0]["startAt"]["before"], false);
    assert_eq!(
        log[0]["startAt"]["values"][1]["referenceValue"],
        "projects/p/databases/(default)/documents/users/u1/activities/act-9"
    );
    assert_eq!(log[1]["limit"], ACTIVITY_RANGE_PAGE_SIZE);
    assert_eq!(log[2]["startAt"]["before"], false);
    assert_eq!(
        log[2]["startAt"]["values"][1]["referenceValue"],
        format!(
            "projects/p/databases/(default)/documents/users/u1/activities/r-{:04}",
            ACTIVITY_RANGE_PAGE_SIZE - 1
        )
    );
    handle.abort();
}

#[tokio::test]
async fn test_list_activities_search_advances_cursor_and_caps_at_max_pages() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
    let d1 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let hit_pages = Arc::new(AtomicUsize::new(0));
    let hit_ref = Arc::clone(&hit_pages);

    let app = Router::new().route(
        "/v1/projects/p/databases/(default)/documents/users/u1:runQuery",
        post(move |Json(body): Json<Value>| {
            assert_eq!(body["structuredQuery"]["limit"], ACTIVITY_SEARCH_PAGE_SIZE);
            let p = hit_ref.fetch_add(1, Ordering::SeqCst);
            async move {
                let docs: Vec<Value> = (0..ACTIVITY_SEARCH_PAGE_SIZE)
                    .map(|i| {
                        let id = format!("s-{p:02}-{i:03}");
                        let name = if p == 1 && i == 0 {
                            "Marathon Match"
                        } else {
                            "Easy Ride"
                        };
                        encoded_activity_doc(&id, name, d1, now)
                    })
                    .collect();
                Json(Value::Array(docs))
            }
        }),
    );

    let (repo, handle) = spawn_repo(app).await;
    let uid = UserId::new("u1").unwrap();
    let res = repo
        .list_activities(
            &uid,
            &ActivityQueryFilter {
                start_date: None,
                end_date: None,
                sport: None,
                search: Some("marathon".to_owned()),
                limit: 5,
                cursor: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(hit_pages.load(Ordering::SeqCst), MAX_ACTIVITY_SEARCH_PAGES);
    assert_eq!(res.items.len(), 1);
    assert!(res.has_more);
    assert_eq!(
        res.next_cursor.as_ref().map(|c| c.id.as_str()),
        Some("s-24-099")
    );
    handle.abort();
}

fn sample_stream_chunk(aid: &ActivityId) -> StreamChunk {
    StreamChunk {
        id: "chunk_0000".to_owned(),
        activity_id: aid.clone(),
        chunk_index: 0,
        start_offset_sec: 0,
        end_offset_sec: 1,
        sample_count: 1,
        resolution: "1hz".to_owned(),
        series: StreamSeries {
            t_s: vec![0],
            hr_bpm: vec![Some(145)],
            power_w: vec![Some(250)],
            cadence: vec![None],
            speed_mps: vec![None],
            altitude_m: vec![None],
            lat_deg: vec![None],
            lng_deg: vec![None],
            temp_c: vec![None],
        },
    }
}

#[tokio::test]
async fn test_list_activities_search_stops_early_on_limit_plus_one() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
    let d1 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let hit_pages = Arc::new(AtomicUsize::new(0));
    let hit_ref = Arc::clone(&hit_pages);

    let app = Router::new().route(
        "/v1/projects/p/databases/(default)/documents/users/u1:runQuery",
        post(move |Json(body): Json<Value>| {
            assert_eq!(body["structuredQuery"]["limit"], ACTIVITY_SEARCH_PAGE_SIZE);
            let p = hit_ref.fetch_add(1, Ordering::SeqCst);
            async move {
                let docs: Vec<Value> = (0..ACTIVITY_SEARCH_PAGE_SIZE)
                    .map(|i| {
                        let name = if i == 0 { "Tempo Match" } else { "Easy Ride" };
                        encoded_activity_doc(&format!("e-{p:02}-{i:03}"), name, d1, now)
                    })
                    .collect();
                Json(Value::Array(docs))
            }
        }),
    );

    let (repo, handle) = spawn_repo(app).await;
    let uid = UserId::new("u1").unwrap();
    let res = repo
        .list_activities(
            &uid,
            &ActivityQueryFilter {
                start_date: None,
                end_date: None,
                sport: None,
                search: Some("tempo".to_owned()),
                limit: 2,
                cursor: None,
            },
        )
        .await
        .unwrap();
    // 1 match per page -> needs 3 pages to reach limit + 1 (3), well below 25.
    assert_eq!(hit_pages.load(Ordering::SeqCst), 3);
    assert_eq!(res.items.len(), 2);
    assert!(res.has_more);
    assert_eq!(
        res.next_cursor.as_ref().map(|c| c.id.as_str()),
        Some("e-01-000")
    );
    handle.abort();
}

#[tokio::test]
async fn test_apply_parsed_fit_enrichment_commits_in_crash_safe_order() {
    let ops: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let masks: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let (ops_c, ops_p, masks_p) = (Arc::clone(&ops), Arc::clone(&ops), Arc::clone(&masks));
    let prefix = "/v1/projects/p/databases/(default)/documents";

    let app = Router::new()
        .route(
            &format!("{prefix}/users/u1/activities/act-1"),
            get(|| async {
                Json(json!({
                    "name": "a",
                    "fields": { "stream_chunk_count": { "integerValue": "2" } }
                }))
            })
            .merge(patch(move |req: axum::extract::Request| {
                *masks_p.lock().unwrap() = req.uri().query().unwrap_or("").to_owned();
                ops_p.lock().unwrap().push("patch_parent".to_owned());
                async { Json(json!({ "name": "a", "fields": {} })) }
            })),
        )
        .route(
            &format!("{prefix}:commit"),
            post(move |Json(body): Json<Value>| {
                let mut log = ops_c.lock().unwrap();
                for w in body["writes"].as_array().cloned().unwrap_or_default() {
                    if w.get("update").is_some() {
                        log.push("commit_chunk".to_owned());
                    } else if let Some(del) = w.get("delete").and_then(Value::as_str) {
                        log.push(format!("delete:{del}"));
                    }
                }
                async { Json(json!({ "writeResults": [] })) }
            }),
        );

    let (repo, handle) = spawn_repo(app).await;
    let uid = UserId::new("u1").unwrap();
    let aid = ActivityId::new("act-1").unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
    let chunk = sample_stream_chunk(&aid);
    let pz = vec![10, 20, 30];
    repo.apply_parsed_fit_enrichment(
        &uid,
        &ParsedFitEnrichment {
            activity_id: &aid,
            chunks: &[chunk],
            laps: &[],
            hr_zones_sec: &[5, 15],
            power_zones_sec: Some(&pz),
            normalized_power_w: Some(260),
            max_power_w: Some(400),
            updated_at: now,
        },
    )
    .await
    .unwrap();

    let log = ops.lock().unwrap().clone();
    assert_eq!(log.len(), 3);
    assert_eq!(log[0], "commit_chunk");
    assert_eq!(log[1], "patch_parent");
    assert!(log[2].starts_with("delete:") && log[2].ends_with("chunk_0001"));
    let mask_query = masks.lock().unwrap().clone();
    for field in [
        "fit_parsed",
        "fit_parse_error",
        "laps",
        "hr_zones_sec",
        "power_zones_sec",
        "normalized_power_w",
        "max_power_w",
    ] {
        assert!(
            mask_query.contains(field),
            "missing {field} in {mask_query}"
        );
    }
    handle.abort();
}
