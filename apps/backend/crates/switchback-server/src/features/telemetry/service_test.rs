use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::features::telemetry::mock_repo::MockTelemetryRepo;
use crate::features::telemetry::repo::TelemetryFitProviderPort;
use chrono::{NaiveDate, TimeZone, Utc};
use switchback_domain::{Activity, AdherenceStatus, FixedClock, SportCategory, TssSource};
use switchback_engine::fit_crc16;

struct CountingFitProvider {
    calls: Arc<AtomicUsize>,
    payload: Result<Vec<u8>, &'static str>,
}

#[async_trait::async_trait]
impl TelemetryFitProviderPort for CountingFitProvider {
    async fn download_activity_fit_zip(
        &self,
        _uid: &UserId,
        _activity: &Activity,
    ) -> Result<Vec<u8>, TelemetryError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match &self.payload {
            Ok(bytes) => Ok(bytes.clone()),
            Err(msg) => Err(TelemetryError::BadGateway((*msg).to_owned())),
        }
    }
}

fn build_minimal_fit(record_count: u32) -> Vec<u8> {
    let mut data = Vec::new();
    let fit_epoch = Utc.with_ymd_and_hms(1989, 12, 31, 0, 0, 0).unwrap();
    let start_ts = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
    let fit_start = u32::try_from((start_ts - fit_epoch).num_seconds()).unwrap();

    // Session (mesg_num 18): sport, start_time, elapsed, distance, avg_hr, avg_power.
    data.extend_from_slice(&[0x40, 0x00, 0x00]);
    data.extend_from_slice(&18_u16.to_le_bytes());
    data.extend_from_slice(&[6, 5, 1, 0x00, 2, 4, 0x86, 7, 4, 0x86]);
    data.extend_from_slice(&[9, 4, 0x86, 16, 1, 0x02, 20, 2, 0x84]);
    data.extend_from_slice(&[0x00, 1]);
    data.extend_from_slice(&fit_start.to_le_bytes());
    data.extend_from_slice(&(record_count * 1000).to_le_bytes());
    data.extend_from_slice(&100_000_u32.to_le_bytes());
    data.push(152);
    data.extend_from_slice(&280_u16.to_le_bytes());

    // Lap (mesg_num 19).
    data.extend_from_slice(&[0x41, 0x00, 0x00]);
    data.extend_from_slice(&19_u16.to_le_bytes());
    data.extend_from_slice(&[3, 2, 4, 0x86, 7, 4, 0x86, 15, 1, 0x02]);
    data.push(0x01);
    data.extend_from_slice(&fit_start.to_le_bytes());
    data.extend_from_slice(&(record_count * 1000).to_le_bytes());
    data.push(152);

    // Record (mesg_num 20).
    data.extend_from_slice(&[0x42, 0x00, 0x00]);
    data.extend_from_slice(&20_u16.to_le_bytes());
    data.extend_from_slice(&[4, 253, 4, 0x86, 3, 1, 0x02, 7, 2, 0x84, 4, 1, 0x02]);
    for offset in 0..record_count {
        data.push(0x02);
        data.extend_from_slice(&(fit_start + offset).to_le_bytes());
        data.push(150);
        data.extend_from_slice(&265_u16.to_le_bytes());
        data.push(88);
    }

    let data_len = u32::try_from(data.len()).unwrap();
    let mut header = vec![14, 0x20, 0x00, 0x08];
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(b".FIT");
    header.extend_from_slice(&fit_crc16(&header).to_le_bytes());
    header.extend_from_slice(&data);
    header.extend_from_slice(&fit_crc16(&data).to_le_bytes());
    header
}

fn sample_activity(id: &str, source: ActivitySource, date: NaiveDate, parsed: bool) -> Activity {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
    Activity {
        id: ActivityId::new(id).unwrap(),
        source,
        provider_activity_id: "prov-1".to_owned(),
        dedup_fingerprint: "fp-1".to_owned(),
        name: "Original Name".to_owned(),
        sport_category: SportCategory::Running,
        provider_activity_type: "running".to_owned(),
        start_time: now,
        end_time: None,
        local_date: date,
        duration_sec: 1200,
        moving_time_sec: None,
        distance_m: Some(5_000.0),
        elevation_gain_m: Some(50.0),
        avg_hr_bpm: Some(150),
        max_hr_bpm: Some(170),
        avg_power_w: Some(250),
        normalized_power_w: None,
        max_power_w: None,
        avg_pace_sec_per_km: Some(240.0),
        avg_swim_pace_sec_per_100m: None,
        avg_cadence: None,
        calories: None,
        training_load: Some(50.0),
        intensity_factor: None,
        tss_source: TssSource::Hr,
        strength_volume_kg: None,
        strength_sets: None,
        hr_zones_sec: Vec::new(),
        power_zones_sec: None,
        laps: Vec::new(),
        matched_plan_id: None,
        matched_workout_id: None,
        adherence_status: AdherenceStatus::Unlinked,
        adherence_score: None,
        fit_parsed: parsed,
        stream_chunk_count: i64::from(parsed),
        stream_sample_count: if parsed { 10 } else { 0 },
        user_notes: None,
        perceived_exertion: None,
        created_at: now,
        updated_at: now,
    }
}

fn make_svc(
    provider: Arc<dyn TelemetryFitProviderPort>,
) -> (TelemetryService, Arc<MockTelemetryRepo>) {
    let repo = Arc::new(MockTelemetryRepo::new());
    let clock = Arc::new(FixedClock::new(
        Utc.with_ymd_and_hms(2027, 1, 2, 8, 0, 0).unwrap(),
    ));
    let svc = TelemetryService::new(repo.clone(), clock).with_fit_provider(provider);
    (svc, repo)
}

#[tokio::test]
async fn test_parse_activity_fit_validation_idempotency_and_guards() {
    let calls = Arc::new(AtomicUsize::new(0));
    let (svc, repo) = make_svc(Arc::new(CountingFitProvider {
        calls: Arc::clone(&calls),
        payload: Ok(build_minimal_fit(5)),
    }));
    let u1 = UserId::new("athlete-1").unwrap();
    let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();

    assert!(matches!(
        svc.parse_activity_fit(&u1, "../bad").await,
        Err(TelemetryError::BadRequest(_))
    ));
    assert!(matches!(
        svc.parse_activity_fit(&u1, "mock__missing").await,
        Err(TelemetryError::NotFound(_))
    ));

    let already = sample_activity("mock__parsed", ActivitySource::Mock, d, true);
    repo.insert_or_replace_activity(&u1, &already)
        .await
        .unwrap();
    let cached = svc.parse_activity_fit(&u1, "mock__parsed").await.unwrap();
    assert!(cached.summary.fit_parsed);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let manual = sample_activity("manual__1", ActivitySource::Manual, d, false);
    repo.insert_or_replace_activity(&u1, &manual).await.unwrap();
    assert!(matches!(
        svc.parse_activity_fit(&u1, "manual__1").await,
        Err(TelemetryError::BadRequest(_))
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn test_parse_activity_fit_semaphore_provider_and_parse_errors() {
    let u1 = UserId::new("athlete-1").unwrap();
    let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let unparsed = sample_activity("mock__unparsed", ActivitySource::Mock, d, false);

    let calls = Arc::new(AtomicUsize::new(0));
    let (svc, repo) = make_svc(Arc::new(CountingFitProvider {
        calls: Arc::clone(&calls),
        payload: Err("provider boom"),
    }));
    repo.insert_or_replace_activity(&u1, &unparsed)
        .await
        .unwrap();

    // Provider download runs BEFORE acquiring fit_parse_semaphore, so provider errors surface
    // instead of blocking or returning 503 while upstream I/O is in flight.
    let p1 = Arc::clone(&svc.fit_parse_semaphore)
        .try_acquire_owned()
        .unwrap();
    let p2 = Arc::clone(&svc.fit_parse_semaphore)
        .try_acquire_owned()
        .unwrap();
    assert!(matches!(
        svc.parse_activity_fit(&u1, "mock__unparsed").await,
        Err(TelemetryError::BadGateway(_))
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let (busy_svc, busy_repo) = make_svc(Arc::new(CountingFitProvider {
        calls: Arc::new(AtomicUsize::new(0)),
        payload: Ok(build_minimal_fit(5)),
    }));
    busy_repo
        .insert_or_replace_activity(&u1, &unparsed)
        .await
        .unwrap();
    let bp1 = Arc::clone(&busy_svc.fit_parse_semaphore)
        .try_acquire_owned()
        .unwrap();
    let bp2 = Arc::clone(&busy_svc.fit_parse_semaphore)
        .try_acquire_owned()
        .unwrap();
    assert!(matches!(
        busy_svc.parse_activity_fit(&u1, "mock__unparsed").await,
        Err(TelemetryError::ServiceUnavailable(_))
    ));
    drop((p1, p2, bp1, bp2));

    let (oversize_svc, oversize_repo) = make_svc(Arc::new(CountingFitProvider {
        calls: Arc::new(AtomicUsize::new(0)),
        payload: Ok(vec![0u8; MAX_COMPRESSED_BYTES + 1]),
    }));
    oversize_repo
        .insert_or_replace_activity(&u1, &unparsed)
        .await
        .unwrap();
    let op1 = Arc::clone(&oversize_svc.fit_parse_semaphore)
        .try_acquire_owned()
        .unwrap();
    let op2 = Arc::clone(&oversize_svc.fit_parse_semaphore)
        .try_acquire_owned()
        .unwrap();
    assert!(matches!(
        oversize_svc.parse_activity_fit(&u1, "mock__unparsed").await,
        Err(TelemetryError::PayloadTooLarge(_))
    ));
    drop((op1, op2));

    let (bad_svc, bad_repo) = make_svc(Arc::new(CountingFitProvider {
        calls: Arc::new(AtomicUsize::new(0)),
        payload: Ok(b"PK\x03\x04corrupt".to_vec()),
    }));
    bad_repo
        .insert_or_replace_activity(&u1, &unparsed)
        .await
        .unwrap();
    assert!(matches!(
        bad_svc.parse_activity_fit(&u1, "mock__unparsed").await,
        Err(TelemetryError::BadRequest(_))
    ));
    let still_unparsed = bad_repo
        .get_activity(&u1, &unparsed.id)
        .await
        .unwrap()
        .unwrap();
    assert!(!still_unparsed.fit_parsed);
}

#[tokio::test]
async fn test_parse_activity_fit_happy_path_enriches_and_preserves_identity() {
    let calls = Arc::new(AtomicUsize::new(0));
    let (svc, repo) = make_svc(Arc::new(CountingFitProvider {
        calls: Arc::clone(&calls),
        payload: Ok(build_minimal_fit(10)),
    }));
    let u1 = UserId::new("athlete-1").unwrap();
    let d = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let act = sample_activity("mock__lazy", ActivitySource::Mock, d, false);
    repo.insert_or_replace_activity(&u1, &act).await.unwrap();

    let detail = svc.parse_activity_fit(&u1, "mock__lazy").await.unwrap();
    assert_eq!(detail.summary.activity_id, "mock__lazy");
    assert_eq!(detail.summary.name, "Original Name");
    assert_eq!(detail.summary.local_date, d);
    assert!(detail.summary.fit_parsed);
    assert!(detail.summary.has_streams);
    assert!(detail.raw_fit_available);
    assert_eq!(detail.laps.len(), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let streams = repo.get_activity_streams(&u1, &act.id).await.unwrap();
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0].sample_count, 10);

    // Repeat call is idempotent and does not hit provider again.
    let cached = svc.parse_activity_fit(&u1, "mock__lazy").await.unwrap();
    assert!(cached.summary.fit_parsed);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn test_get_comparisons_computes_multi_year_rollups_and_validates() {
    let (svc, repo) = make_svc(Arc::new(UnavailableFitProviderPort));
    let u1 = UserId::new("athlete-1").unwrap();
    let d2027 = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
    let d2026 = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    repo.insert_or_replace_activity(
        &u1,
        &sample_activity("mock__2027", ActivitySource::Mock, d2027, false),
    )
    .await
    .unwrap();
    repo.insert_or_replace_activity(
        &u1,
        &sample_activity("mock__2026", ActivitySource::Mock, d2026, false),
    )
    .await
    .unwrap();

    let res = svc
        .get_comparisons(
            &u1,
            &ComparisonsQuery {
                as_of_date: Some("2027-01-02".to_owned()),
                years: Some(2),
                sport: Some("running".to_owned()),
            },
        )
        .await
        .unwrap();
    assert_eq!(res.years, 2);
    assert_eq!(res.sport, Some(switchback_domain::SportCategory::Running));
    assert_eq!(serde_json::to_value(&res).unwrap()["sport"], "running");
    assert_eq!(res.coverage.total_activities, 2);
    assert_eq!(res.ytd.series.len(), 2);
    assert_eq!(res.calendar_years.len(), 2);
    assert!(res.ytd.vs_prior_year.is_some());

    assert!(matches!(
        svc.get_comparisons(
            &u1,
            &ComparisonsQuery {
                years: Some(9),
                ..ComparisonsQuery::default()
            }
        )
        .await,
        Err(TelemetryError::BadRequest(_))
    ));
}
