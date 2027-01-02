use super::*;
use crate::features::telemetry::repo::{ActivityMatchUpdate, UpdateWellnessReadinessInput};
use crate::firestore::StaticTokenProvider;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::TimeZone;
use serde_json::Value;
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
