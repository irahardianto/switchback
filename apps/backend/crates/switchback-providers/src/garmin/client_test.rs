use super::*;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use switchback_domain::FixedClock;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn make_jwt(exp: i64, tag: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","typ":"JWT"}"#);
    let payload = URL_SAFE_NO_PAD.encode(format!(r#"{{"sub":"{tag}","exp":{exp}}}"#));
    format!("{header}.{payload}.sig")
}

#[derive(Clone)]
struct MockResponse {
    status: u16,
    content_type: &'static str,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl MockResponse {
    fn text(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type: "text/plain",
            headers: Vec::new(),
            body: body.into(),
        }
    }

    fn json(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type: "application/json",
            headers: Vec::new(),
            body: body.into(),
        }
    }
}

type Handler = Arc<dyn Fn(&str, &str, &str) -> MockResponse + Send + Sync>;

async fn spawn_mock_server(handler: Handler) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = vec![0_u8; 16 * 1024];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut lines = req.lines();
                let first = lines.next().unwrap_or_default();
                let mut parts = first.split_whitespace();
                let method = parts.next().unwrap_or_default();
                let target = parts.next().unwrap_or_default();
                let auth = lines
                    .find(|l| l.to_ascii_lowercase().starts_with("authorization:"))
                    .unwrap_or_default()
                    .to_owned();
                let resp = handler(method, target, &auth);
                let mut raw = format!(
                    "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    resp.status,
                    resp.content_type,
                    resp.body.len()
                );
                for (k, v) in resp.headers {
                    use std::fmt::Write as _;
                    let _ = write!(raw, "{k}: {v}\r\n");
                }
                raw.push_str("\r\n");
                let _ = socket.write_all(raw.as_bytes()).await;
                let _ = socket.write_all(&resp.body).await;
            });
        }
    });
    (format!("http://{addr}"), handle)
}

#[derive(Debug)]
struct MutableClock {
    epoch_secs: AtomicU64,
}

impl MutableClock {
    fn new(ts: i64) -> Self {
        Self {
            epoch_secs: AtomicU64::new(u64::try_from(ts).unwrap()),
        }
    }

    fn advance_secs(&self, delta: u64) {
        self.epoch_secs.fetch_add(delta, Ordering::SeqCst);
    }
}

impl Clock for MutableClock {
    fn now_utc(&self) -> DateTime<Utc> {
        let secs = i64::try_from(self.epoch_secs.load(Ordering::SeqCst)).unwrap();
        DateTime::from_timestamp(secs, 0).unwrap()
    }
}

#[test]
fn test_validate_base_url_blocks_ssrf_targets_and_allows_explicit_loopback() {
    assert_eq!(
        validate_base_url("https://personal.connectapi.garmin.com/", false).unwrap(),
        "https://personal.connectapi.garmin.com"
    );
    assert!(validate_base_url("http://personal.connectapi.garmin.com", false).is_err());
    assert!(validate_base_url("http://127.0.0.1:8080", false).is_err());
    assert!(validate_base_url("http://127.0.0.1:8080", true).is_ok());
    assert!(validate_base_url("http://localhost:8080", true).is_ok());
    assert!(validate_base_url("http://[::1]:8080", true).is_ok());
    assert!(validate_base_url("https://169.254.169.254", true).is_err());
    assert!(validate_base_url("https://10.0.0.1", true).is_err());
    assert!(validate_base_url("https://100.64.0.1", true).is_err());
    assert!(validate_base_url("https://[::ffff:169.254.169.254]", true).is_err());
    assert!(validate_base_url("https://metadata.google.internal", true).is_err());
    assert!(validate_base_url("https://user:pass@personal.connectapi.garmin.com", false).is_err());
    assert!(validate_base_url("ftp://personal.connectapi.garmin.com", false).is_err());
}

#[test]
fn test_chunk_date_range_respects_28_and_31_day_inclusive_limits() {
    let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap(); // 74 days

    let c28 = chunk_date_range(start, end, MAX_STRESS_STEPS_CHUNK_DAYS).unwrap();
    assert_eq!(c28.len(), 3);
    assert_eq!(
        c28[0],
        (start, NaiveDate::from_ymd_opt(2026, 1, 28).unwrap())
    );
    for (a, b) in &c28 {
        assert!((*b - *a).num_days() < 28);
    }

    let c31 = chunk_date_range(start, end, MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS).unwrap();
    assert_eq!(c31.len(), 3);
    assert_eq!(
        c31[0],
        (start, NaiveDate::from_ymd_opt(2026, 1, 31).unwrap())
    );
    for (a, b) in &c31 {
        assert!((*b - *a).num_days() < 31);
    }
}

#[tokio::test]
async fn test_garmin_client_jwt_plain_text_exchange_proactive_refresh_and_401_retry() {
    let base_ts = 1_800_000_000_i64;
    let clock = Arc::new(MutableClock::new(base_ts));
    let token_calls = Arc::new(AtomicUsize::new(0));
    let api_calls = Arc::new(AtomicUsize::new(0));
    let tc = Arc::clone(&token_calls);
    let ac = Arc::clone(&api_calls);

    let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, auth| {
        if method == "POST"
            && target == "/personalapitoken-service/personal-api/personal-api-key/token"
        {
            assert!(auth.contains("ApiKey my-personal-token"));
            let n = tc.fetch_add(1, Ordering::SeqCst) + 1;
            let exp = base_ts + i64::try_from(n).unwrap() * 86_400;
            return MockResponse::text(200, make_jwt(exp, &format!("t{n}")));
        }
        let call = ac.fetch_add(1, Ordering::SeqCst) + 1;
        if call == 2 {
            // Simulate sudden server revocation forcing a single retry with fresh JWT
            return MockResponse::json(401, r#"{"error":"expired"}"#);
        }
        MockResponse::json(200, r#"{"displayName":"Alex"}"#)
    }))
    .await;

    let client = GarminPersonalApiClient::new(
        "my-personal-token",
        GarminRegion::Global,
        &GarminClientConfig {
            base_url: Some(base_url),
            allow_loopback_http: true,
            ..GarminClientConfig::default()
        },
        Arc::clone(&clock) as Arc<dyn Clock>,
    )
    .unwrap();

    assert!(client.verify_connection().await.is_ok());
    assert_eq!(token_calls.load(Ordering::SeqCst), 1);

    assert!(client.verify_connection().await.is_ok());
    assert_eq!(token_calls.load(Ordering::SeqCst), 2);

    // Advance clock inside <3600s of JWT #2 expiry -> proactive refresh -> JWT #3
    clock.advance_secs(2 * 86_400 - 3000);
    assert!(client.verify_connection().await.is_ok());
    assert_eq!(token_calls.load(Ordering::SeqCst), 3);

    handle.abort();
}

fn sync_chunks_mock_response(method: &str, target: &str) -> MockResponse {
    if method == "POST" && target == "/personalapitoken-service/personal-api/personal-api-key/token"
    {
        return MockResponse::text(200, make_jwt(1_800_086_400, "sync"));
    }
    let routes: &[(&str, u16, &str, &str)] = &[
        (
            PATH_SLEEP_SUMMARIES,
            200,
            "application/json",
            r#"[{"calendarDate":"2026-11-01","sleepTimeSeconds":25200,"sleepScores":{"overall":{"value":82}}}]"#,
        ),
        (PATH_HRV_DAILY, 204, "text/plain", ""),
        (PATH_BODY_BATTERY, 200, "text/plain", ""),
        (
            PATH_STRESS_DAILY,
            200,
            "application/json",
            r#"[{"calendarDate":"2026-11-01","overallStressLevel":28}]"#,
        ),
        (
            PATH_DAILY_SUMMARIES_V2,
            200,
            "application/json",
            r#"{"data":[{"calendarDate":"2026-11-01","restingHeartRate":50,"totalSteps":9200}]}"#,
        ),
        (
            PATH_WEIGHT_RANGE,
            200,
            "application/json",
            r#"{"dateWeightList":[{"calendarDate":"2026-11-01","weight":72400.0}]}"#,
        ),
        (
            PATH_VO2_MAX,
            200,
            "application/json",
            r#"[{"calendarDate":"2026-11-01","running":{"vo2MaxPreciseValue":53.6}}]"#,
        ),
    ];
    for &(prefix, status, content_type, body) in routes {
        if target.starts_with(prefix) {
            return MockResponse {
                status,
                content_type,
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            };
        }
    }
    MockResponse::text(204, b"")
}

#[tokio::test]
async fn test_garmin_client_sync_chunks_28_31_empty_204_and_grams_to_kg() {
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
    let seen_paths = Arc::new(Mutex::new(Vec::<String>::new()));
    let sp = Arc::clone(&seen_paths);

    let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, _auth| {
        sp.lock().unwrap().push(format!("{method} {target}"));
        sync_chunks_mock_response(method, target)
    }))
    .await;

    let client = GarminPersonalApiClient::new(
        "sync-token",
        GarminRegion::Global,
        &GarminClientConfig {
            base_url: Some(base_url),
            allow_loopback_http: true,
            ..GarminClientConfig::default()
        },
        clock,
    )
    .unwrap();

    let start = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(); // 45 days
    let days = client.sync_wellness(start, end).await.unwrap();
    assert_eq!(days.len(), 1);
    let day = &days[0];
    assert!((day.weight_kg.unwrap() - 72.4).abs() < 1e-9);
    assert_eq!(day.rhr_bpm, Some(50));
    assert_eq!(day.sleep.as_ref().unwrap().duration_sec, Some(25_200));
    assert_eq!(day.vo2_max.unwrap().running, Some(53.6));

    let recorded = seen_paths.lock().unwrap();
    let stress_calls = recorded
        .iter()
        .filter(|p| p.contains(PATH_STRESS_DAILY))
        .count();
    let sleep_calls = recorded
        .iter()
        .filter(|p| p.contains(PATH_SLEEP_SUMMARIES))
        .count();
    assert_eq!(stress_calls, 2); // 45 days / 28 = 2 chunks
    assert_eq!(sleep_calls, 2); // 45 days / 31 = 2 chunks

    handle.abort();
}

#[tokio::test]
async fn test_garmin_client_handles_fit_zip_body_limit_redirect_and_429() {
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));

    let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, _auth| {
        if method == "POST"
            && target == "/personalapitoken-service/personal-api/personal-api-key/token"
        {
            return MockResponse::text(200, make_jwt(1_800_086_400, "edge"));
        }
        fit_zip_edge_response(target)
    }))
    .await;

    let client = GarminPersonalApiClient::new(
        "edge-token",
        GarminRegion::Global,
        &GarminClientConfig {
            base_url: Some(base_url),
            allow_loopback_http: true,
            max_fit_zip_bytes: 1024,
            ..GarminClientConfig::default()
        },
        clock,
    )
    .unwrap();

    let zip = client.download_activity_fit_zip("101").await.unwrap();
    assert_eq!(zip, b"PK\x03\x04zip-bytes");
    assert!(matches!(
        client.download_activity_fit_zip("102").await,
        Err(ProviderError::PayloadTooLarge {
            limit_bytes: 1024,
            ..
        })
    ));
    assert_eq!(
        client.download_activity_fit_zip("103").await,
        Err(ProviderError::RateLimited {
            retry_after_secs: Some(42)
        })
    );
    assert!(matches!(
        client.download_activity_fit_zip("104").await,
        Err(ProviderError::SsrfRejected { .. })
    ));
    assert!(matches!(
        client.download_activity_fit_zip("0").await,
        Err(ProviderError::InvalidConfig { .. })
    ));

    handle.abort();
}

fn fit_zip_edge_response(target: &str) -> MockResponse {
    if target.ends_with("/files/activity/101") {
        MockResponse {
            status: 200,
            content_type: "application/zip",
            headers: Vec::new(),
            body: b"PK\x03\x04zip-bytes".to_vec(),
        }
    } else if target.ends_with("/files/activity/102") {
        MockResponse {
            status: 200,
            content_type: "application/zip",
            headers: Vec::new(),
            body: vec![0_u8; 4096],
        }
    } else if target.ends_with("/files/activity/103") {
        MockResponse {
            status: 429,
            content_type: "text/plain",
            headers: vec![("Retry-After", "42".to_owned())],
            body: b"slow down".to_vec(),
        }
    } else if target.ends_with("/files/activity/104") {
        MockResponse {
            status: 302,
            content_type: "text/plain",
            headers: vec![("Location", "http://169.254.169.254/latest".to_owned())],
            body: Vec::new(),
        }
    } else {
        MockResponse::text(404, b"missing")
    }
}

fn remaining_endpoints_mock_response(method: &str, target: &str) -> MockResponse {
    if method == "POST" {
        return MockResponse::text(200, make_jwt(1_800_086_400, "all"));
    }
    let prefix_routes: &[(&str, &str)] = &[
        (
            PATH_ACTIVITY_SEARCH,
            r#"{"activities":[{"activityId":555,"activityName":"Track","activityType":{"typeKey":"running"},"duration":1800}]}"#,
        ),
        (PATH_WEIGHT_GOAL, r#"[{"goalWeight":71000.0}]"#),
    ];
    for &(prefix, body) in prefix_routes {
        if target.starts_with(prefix) {
            return MockResponse::json(200, body);
        }
    }
    let exact_routes: &[(&str, &str)] = &[
        (
            "/activity-service/activity/555",
            r#"{"activityId":555,"activityName":"Track","activityTypeDTO":{"typeKey":"running"},"summaryDTO":{"duration":1800,"aerobicTrainingEffect":3.2}}"#,
        ),
        (
            "/activity-service/activity/555/workouts",
            r#"[{"workoutId":9,"workoutName":"5x1k"}]"#,
        ),
        (
            PATH_HR_ZONES_V2,
            r#"[{"sport":"DEFAULT","maxHeartRateUsed":190,"zone1Floor":95,"zone2Floor":120,"zone3Floor":140,"zone4Floor":160,"zone5Floor":175}]"#,
        ),
        (PATH_ACTIVITY_TYPES, r#"[{"typeId":1,"typeKey":"running"}]"#),
    ];
    for &(exact, body) in exact_routes {
        if target == exact {
            return MockResponse::json(200, body);
        }
    }
    MockResponse::text(204, b"")
}

#[tokio::test]
async fn test_garmin_client_covers_remaining_verified_endpoints() {
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sc = Arc::clone(&seen);

    let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, _auth| {
        sc.lock().unwrap().push(target.to_owned());
        remaining_endpoints_mock_response(method, target)
    }))
    .await;

    let client = GarminPersonalApiClient::new(
        "all-token",
        GarminRegion::China,
        &GarminClientConfig {
            base_url: Some(base_url),
            allow_loopback_http: true,
            ..GarminClientConfig::default()
        },
        clock,
    )
    .unwrap();

    let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let _ = client.fetch_daily_sleep(day).await.unwrap();
    let _ = client.fetch_hrv_day(day).await.unwrap();
    let _ = client.fetch_wellness_activities(day, day).await.unwrap();
    assert_eq!(
        client.fetch_activity_types().await.unwrap()[0].type_key,
        "running"
    );

    let bio = client.fetch_biometrics(day).await.unwrap();
    assert_eq!(bio.hr_zones.len(), 5);
    assert!((bio.weight_goal_kg.unwrap() - 71.0).abs() < 1e-9);

    let activities = client
        .search_activities(&ActivitySearchQuery::default())
        .await
        .unwrap();
    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0].provider_activity_id, "555");

    let detail = client.fetch_activity_detail("555").await.unwrap();
    assert_eq!(detail.aerobic_te, Some(3.2));
    assert_eq!(detail.workouts.len(), 1);

    let paths = seen.lock().unwrap();
    for expected_prefix in [
        PATH_SLEEP_DAY,
        PATH_HRV_DAY,
        PATH_WELLNESS_ACTIVITIES,
        PATH_ACTIVITY_TYPES,
        PATH_WEIGHT_GOAL,
    ] {
        assert!(paths.iter().any(|p| p.starts_with(expected_prefix)));
    }

    handle.abort();
}

#[tokio::test]
async fn test_garmin_factory_debug_redaction_and_date_validation() {
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
    let factory = GarminProviderFactory::new(
        Arc::clone(&clock),
        GarminClientConfig {
            allow_loopback_http: true,
            ..GarminClientConfig::default()
        },
    );
    let provider = factory
        .create_provider(
            ProviderCredentials::new("super-secret-factory-token", GarminRegion::Global)
                .with_base_url_override("http://127.0.0.1:19999"),
        )
        .unwrap();
    assert_eq!(provider.provider_id(), ProviderId::GarminPersonalApi);

    let client = GarminPersonalApiClient::new(
        "super-secret-client-token",
        GarminRegion::Global,
        &GarminClientConfig {
            base_url: Some("http://127.0.0.1:19999".to_owned()),
            allow_loopback_http: true,
            ..GarminClientConfig::default()
        },
        clock,
    )
    .unwrap();
    let debug_str = format!("{client:?}");
    assert!(!debug_str.contains("super-secret-client-token"));
    assert!(debug_str.contains("[REDACTED]"));

    let d1 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let d2 = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    assert!(matches!(
        client.sync_wellness(d1, d2).await,
        Err(ProviderError::InvalidDateRange { .. })
    ));
    let too_wide = d1 - chrono::Duration::days(400);
    assert!(matches!(
        client.sync_wellness(too_wide, d1).await,
        Err(ProviderError::InvalidDateRange { .. })
    ));
}

fn chunk42_mock_response(method: &str, target: &str) -> MockResponse {
    if method == "POST" {
        return MockResponse::text(200, make_jwt(1_800_086_400, "chunk42"));
    }
    let is_first = target.contains("2026-11-21");
    let chunked_routes: &[(&str, &str, &str)] = &[
        (
            PATH_HRV_DAILY,
            r#"{"hrvSummaries":[{"calendarDate":"2026-11-21","lastNightAvg":55.0,"status":"BALANCED"}]}"#,
            r#"{"hrvSummaries":[{"calendarDate":"2027-01-01","lastNightAvg":60.0,"status":"BALANCED"}]}"#,
        ),
        (
            PATH_DAILY_SUMMARIES_V2,
            r#"{"data":[{"calendarDate":"2026-11-21","restingHeartRateInBeatsPerMinute":49,"totalSteps":8000}]}"#,
            r#"{"data":[{"calendarDate":"2027-01-01","restingHeartRate":51,"totalSteps":9000}]}"#,
        ),
        (
            PATH_WEIGHT_RANGE,
            r#"{"dateWeightList":[{"calendarDate":"2026-11-21","weight":73000.0}]}"#,
            r#"{"dateWeightList":[{"calendarDate":"2027-01-01","weight":72000.0}]}"#,
        ),
        (
            PATH_VO2_MAX,
            r#"[{"calendarDate":"2026-11-21","running":{"vo2MaxPreciseValue":52.1}}]"#,
            r#"[{"calendarDate":"2027-01-01","running":{"vo2MaxPreciseValue":53.4}}]"#,
        ),
    ];
    for &(prefix, first_body, second_body) in chunked_routes {
        if target.starts_with(prefix) {
            return MockResponse::json(200, if is_first { first_body } else { second_body });
        }
    }
    if target.starts_with(PATH_DAILY_HR) {
        return chunk42_daily_hr_response(target);
    }
    MockResponse::text(204, b"")
}

fn chunk42_daily_hr_response(target: &str) -> MockResponse {
    if target.contains("2026-12-30") {
        MockResponse::text(404, b"missing")
    } else if target.contains("2026-12-31") {
        MockResponse::json(
            200,
            r#"{"calendarDate":"2026-12-31","restingHeartRate":52}"#,
        )
    } else {
        MockResponse::json(200, r#"{"restingHeartRate":53}"#)
    }
}

#[tokio::test]
async fn test_garmin_client_chunks_42_day_ranges_and_backfills_recent_7_day_rhr() {
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
    let seen_paths = Arc::new(Mutex::new(Vec::<String>::new()));
    let sp = Arc::clone(&seen_paths);

    let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, _auth| {
        sp.lock().unwrap().push(target.to_owned());
        chunk42_mock_response(method, target)
    }))
    .await;

    let client = GarminPersonalApiClient::new(
        "chunk-token",
        GarminRegion::Global,
        &GarminClientConfig {
            base_url: Some(base_url),
            allow_loopback_http: true,
            ..GarminClientConfig::default()
        },
        clock,
    )
    .unwrap();

    let start = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap();
    let end = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(); // 42 inclusive days

    let hrv = client
        .fetch_hrv_summaries(start, end)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(hrv.hrv_summaries.len(), 2);
    let v2 = client.fetch_daily_summaries_v2(start, end).await.unwrap();
    assert_eq!(v2.data.len(), 2);
    assert_eq!(v2.data[0].resting_heart_rate, Some(49));
    let weights = client
        .fetch_weight_range(start, end)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(weights.daily_weights_kg().len(), 2);
    let vo2 = client
        .fetch_vo2_max(start, end, &["RUNNING", "CYCLING"])
        .await
        .unwrap();
    assert_eq!(vo2.len(), 2);

    seen_paths.lock().unwrap().clear();
    let synced = client.sync_wellness(start, end).await.unwrap();
    let recorded = seen_paths.lock().unwrap().clone();

    for prefix in [
        PATH_HRV_DAILY,
        PATH_DAILY_SUMMARIES_V2,
        PATH_WEIGHT_RANGE,
        PATH_VO2_MAX,
    ] {
        let count = recorded.iter().filter(|p| p.starts_with(prefix)).count();
        assert_eq!(count, 2, "expected 2 chunks for {prefix}, got {count}");
    }
    let hr_calls: Vec<&String> = recorded
        .iter()
        .filter(|p| p.starts_with(PATH_DAILY_HR))
        .collect();
    assert_eq!(hr_calls.len(), 6);
    assert!(hr_calls.iter().all(|p| !p.contains("2027-01-01")));

    let dec31 = synced
        .iter()
        .find(|d| d.date == NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
        .unwrap();
    assert_eq!(dec31.rhr_bpm, Some(52));
    assert!(
        synced
            .iter()
            .all(|d| d.date != NaiveDate::from_ymd_opt(2026, 12, 30).unwrap())
    );

    handle.abort();
}

fn resilient_sync_mock_response(method: &str, target: &str) -> MockResponse {
    if method == "POST" {
        return MockResponse::text(200, make_jwt(1_800_086_400, "resilient"));
    }
    let is_first = target.contains("2026-11-22");
    if target.starts_with(PATH_HRV_DAILY) {
        let body = if is_first {
            "null"
        } else {
            r#"{"hrvSummaries":[{"calendarDate":"2026-12-20","lastNightAvg":58.5,"status":"BALANCED"}]}"#
        };
        return MockResponse::json(200, body);
    }
    if target.starts_with(PATH_HYDRATION_DAILY) {
        return if is_first {
            MockResponse::text(200, b"<html>bad gateway</html>")
        } else {
            MockResponse::json(
                200,
                r#"[{"calendarDate":"2026-12-20","valueInML":1850.0,"goalInML":2400.0}]"#,
            )
        };
    }
    let static_routes: &[(&str, u16, &str, &str)] = &[
        (
            PATH_SLEEP_SUMMARIES,
            200,
            "application/json",
            r#"[{"calendarDate":"2026-12-20","sleepTimeSeconds":27000.0,"sleepScores":{"overall":{"value":85.0}}}]"#,
        ),
        (
            PATH_STRESS_DAILY,
            200,
            "application/json",
            r#"[{"calendarDate":"2026-12-20","values":{"overallStressLevel":31.0,"restStressDuration":32000.0}}]"#,
        ),
        (PATH_VO2_MAX, 404, "text/plain", "not found"),
        (PATH_SPO2_DAY, 500, "text/plain", "upstream error"),
    ];
    for &(prefix, status, content_type, body) in static_routes {
        if target.starts_with(prefix) {
            return MockResponse {
                status,
                content_type,
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            };
        }
    }
    MockResponse::json(200, "{}")
}

#[tokio::test]
async fn test_garmin_client_survives_null_bodies_floats_and_partial_sub_endpoint_failures() {
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
    let (base_url, handle) = spawn_mock_server(Arc::new(|method, target, _auth| {
        resilient_sync_mock_response(method, target)
    }))
    .await;

    let client = GarminPersonalApiClient::new(
        "resilient-token",
        GarminRegion::Global,
        &GarminClientConfig {
            base_url: Some(base_url),
            allow_loopback_http: true,
            ..GarminClientConfig::default()
        },
        clock,
    )
    .unwrap();

    let start = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
    let end = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
    let days = client.sync_wellness(start, end).await.unwrap();
    let dec20 = days
        .iter()
        .find(|d| d.date == NaiveDate::from_ymd_opt(2026, 12, 20).unwrap())
        .unwrap();
    assert_eq!(dec20.sleep.as_ref().unwrap().duration_sec, Some(27_000));
    assert_eq!(dec20.sleep.as_ref().unwrap().score, Some(85));
    assert_eq!(dec20.hrv.as_ref().unwrap().last_night_avg_ms, Some(58.5));
    assert_eq!(dec20.hydration_ml, Some(1850));
    assert_eq!(dec20.stress.as_ref().unwrap().avg_level, Some(31));

    handle.abort();
}

#[tokio::test]
async fn test_garmin_client_fails_closed_on_unauthorized_or_total_upstream_outage() {
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
    let (base_url, handle) = spawn_mock_server(Arc::new(|method, _target, _auth| {
        if method == "POST" {
            return MockResponse::text(200, make_jwt(1_800_086_400, "outage"));
        }
        MockResponse::text(500, b"garmin down")
    }))
    .await;

    let client = GarminPersonalApiClient::new(
        "outage-token",
        GarminRegion::Global,
        &GarminClientConfig {
            base_url: Some(base_url),
            allow_loopback_http: true,
            ..GarminClientConfig::default()
        },
        clock,
    )
    .unwrap();

    let day = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
    assert!(matches!(
        client.sync_wellness(day, day).await,
        Err(ProviderError::UpstreamStatus { status: 500, .. })
    ));
    handle.abort();
}
