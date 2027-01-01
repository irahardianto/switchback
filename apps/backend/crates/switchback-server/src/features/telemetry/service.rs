//! Business orchestration service for the `telemetry` vertical slice.

use std::sync::Arc;

use chrono::Duration;
use switchback_domain::{ActivityId, ActivitySource, Clock, UserId};
use switchback_engine::{FitImportContext, MAX_COMPRESSED_BYTES, parse_fit_or_zip};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::features::telemetry::error::TelemetryError;
use crate::features::telemetry::logic;
use crate::features::telemetry::models::{
    ActivitiesPageResponse, ActivitiesQuery, ActivityDetailResponse, ActivityStreamsResponse,
    ActivitySummaryDto, BenchmarksResponse, BiometricsResponse, DailyWellnessItem, StreamsQuery,
    WellnessListResponse, WellnessQuery,
};
use crate::features::telemetry::repo::{DefaultUtcTzPort, TelemetryRepo, TelemetryUserTzPort};

/// Maximum concurrent FIT/ZIP parses permitted per server container (`512Mi` Cloud Run guard).
pub const MAX_CONCURRENT_FIT_PARSES: usize = 2;

/// Constructor-injected service serving wellness, biometrics, activities, streams,
/// deterministic benchmarks, and safe FIT/ZIP uploads.
pub struct TelemetryService {
    repo: Arc<dyn TelemetryRepo>,
    clock: Arc<dyn Clock>,
    tz_port: Arc<dyn TelemetryUserTzPort>,
    max_fit_upload_bytes: usize,
    fit_parse_semaphore: Arc<Semaphore>,
}

impl TelemetryService {
    /// Constructs a new [`TelemetryService`] defaulting user timezone resolution to `UTC`.
    #[must_use]
    pub fn new(repo: Arc<dyn TelemetryRepo>, clock: Arc<dyn Clock>) -> Self {
        Self {
            repo,
            clock,
            tz_port: Arc::new(DefaultUtcTzPort),
            max_fit_upload_bytes: MAX_COMPRESSED_BYTES,
            fit_parse_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_FIT_PARSES)),
        }
    }

    /// Attaches a [`TelemetryUserTzPort`] for resolving per-user local calendar dates.
    #[must_use]
    pub fn with_tz_port(mut self, tz_port: Arc<dyn TelemetryUserTzPort>) -> Self {
        self.tz_port = tz_port;
        self
    }

    /// Overrides the maximum accepted compressed FIT/ZIP upload payload size (bytes).
    #[must_use]
    pub fn with_max_fit_upload_bytes(mut self, max_bytes: usize) -> Self {
        self.max_fit_upload_bytes = max_bytes.min(MAX_COMPRESSED_BYTES);
        self
    }

    /// Returns the effective compressed upload byte ceiling.
    #[must_use]
    pub const fn max_fit_upload_bytes(&self) -> usize {
        self.max_fit_upload_bytes
    }

    /// Returns daily wellness records and range averages (`GET /api/v1/telemetry/wellness`).
    ///
    /// # Errors
    /// Returns [`TelemetryError::BadRequest`] on invalid dates/spans or storage errors.
    pub async fn get_wellness_range(
        &self,
        uid: &UserId,
        query: &WellnessQuery,
    ) -> Result<WellnessListResponse, TelemetryError> {
        let tz = self.tz_port.user_timezone(uid).await;
        let today = self.clock.today_in_tz(tz);
        let (start_date, end_date) = logic::resolve_wellness_range(
            query.start_date.as_deref(),
            query.end_date.as_deref(),
            today,
        )?;
        let rows = self.repo.list_wellness(uid, start_date, end_date).await?;
        let items: Vec<DailyWellnessItem> = rows.iter().map(DailyWellnessItem::from).collect();
        let averages = logic::compute_wellness_averages(&items);
        Ok(WellnessListResponse {
            start_date,
            end_date,
            items,
            averages,
        })
    }

    /// Returns a single daily wellness record (`GET /api/v1/telemetry/wellness/{date}`).
    ///
    /// # Errors
    /// Returns [`TelemetryError::BadRequest`] for bad dates or [`TelemetryError::NotFound`].
    pub async fn get_wellness_day(
        &self,
        uid: &UserId,
        raw_date: &str,
    ) -> Result<DailyWellnessItem, TelemetryError> {
        let date = logic::parse_date_param(raw_date, "date")?;
        let record =
            self.repo.get_wellness(uid, date).await?.ok_or_else(|| {
                TelemetryError::NotFound(format!("No wellness data for '{date}'."))
            })?;
        Ok(DailyWellnessItem::from(&record))
    }

    /// Returns biometrics, zones, and rolling baselines (`GET /api/v1/telemetry/biometrics`).
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    pub async fn get_biometrics(&self, uid: &UserId) -> Result<BiometricsResponse, TelemetryError> {
        let tz = self.tz_port.user_timezone(uid).await;
        let today = self.clock.today_in_tz(tz);
        let start = today - Duration::days(35);
        let zones = self.repo.get_physio_zones(uid).await?;
        let wellness = self.repo.list_wellness(uid, start, today).await?;
        let activities = self
            .repo
            .list_all_activities_in_range(uid, today - Duration::days(90), today)
            .await?;
        let power_chunks = self.load_cycling_power_streams(uid, &activities).await?;
        let refs: Vec<(&[Option<i64>], i64)> = power_chunks
            .iter()
            .map(|(samples, interval)| (samples.as_slice(), *interval))
            .collect();
        Ok(logic::assemble_biometrics_response(
            today,
            zones.as_ref(),
            &wellness,
            &activities,
            &refs,
        ))
    }

    /// Returns paginated activity summaries (`GET /api/v1/telemetry/activities`).
    ///
    /// # Errors
    /// Returns [`TelemetryError::BadRequest`] on invalid query filters or storage failure.
    pub async fn list_activities(
        &self,
        uid: &UserId,
        query: &ActivitiesQuery,
    ) -> Result<ActivitiesPageResponse, TelemetryError> {
        let filter = logic::resolve_activity_filter(query)?;
        let page = self.repo.list_activities(uid, &filter).await?;
        Ok(ActivitiesPageResponse {
            items: page.items.iter().map(ActivitySummaryDto::from).collect(),
            next_cursor: page.next_cursor.as_ref().map(logic::encode_cursor),
            has_more: page.has_more,
            total_count: page.total_count,
        })
    }

    /// Returns full detail for an activity owned by `uid` (`GET /telemetry/activities/{id}`).
    ///
    /// # Errors
    /// Returns [`TelemetryError::NotFound`] if missing or owned by another user.
    pub async fn get_activity_detail(
        &self,
        uid: &UserId,
        raw_activity_id: &str,
    ) -> Result<ActivityDetailResponse, TelemetryError> {
        let activity_id = ActivityId::new(raw_activity_id)
            .map_err(|_| TelemetryError::NotFound("Activity not found.".to_owned()))?;
        let activity = self
            .repo
            .get_activity(uid, &activity_id)
            .await?
            .ok_or_else(|| TelemetryError::NotFound("Activity not found.".to_owned()))?;
        Ok(ActivityDetailResponse::from(&activity))
    }

    /// Returns downsampled equal-length columnar streams (`GET .../streams`).
    ///
    /// # Errors
    /// Returns [`TelemetryError::NotFound`] if the activity or its streams do not exist.
    pub async fn get_activity_streams(
        &self,
        uid: &UserId,
        raw_activity_id: &str,
        query: &StreamsQuery,
    ) -> Result<ActivityStreamsResponse, TelemetryError> {
        let activity_id = ActivityId::new(raw_activity_id)
            .map_err(|_| TelemetryError::NotFound("Activity not found.".to_owned()))?;
        let _activity = self
            .repo
            .get_activity(uid, &activity_id)
            .await?
            .ok_or_else(|| TelemetryError::NotFound("Activity not found.".to_owned()))?;
        let chunks = self.repo.get_activity_streams(uid, &activity_id).await?;
        let max_points = query
            .downsample_max_points
            .unwrap_or(logic::DEFAULT_STREAM_MAX_POINTS);
        Ok(logic::merge_streams_and_downsample(
            activity_id.as_str(),
            &chunks,
            max_points,
        ))
    }

    /// Returns deterministic multi-sport performance benchmarks (`GET /telemetry/benchmarks`).
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    pub async fn get_benchmarks(&self, uid: &UserId) -> Result<BenchmarksResponse, TelemetryError> {
        let tz = self.tz_port.user_timezone(uid).await;
        let now = self.clock.now_utc();
        let today = self.clock.today_in_tz(tz);
        let zones = self.repo.get_physio_zones(uid).await?;
        let wellness = self
            .repo
            .list_wellness(uid, today - Duration::days(90), today)
            .await?;
        let activities = self
            .repo
            .list_all_activities_in_range(uid, today - Duration::days(180), today)
            .await?;
        let power_chunks = self.load_cycling_power_streams(uid, &activities).await?;
        let refs: Vec<(&[Option<i64>], i64)> = power_chunks
            .iter()
            .map(|(samples, interval)| (samples.as_slice(), *interval))
            .collect();
        Ok(logic::compute_benchmarks_response(
            today,
            now,
            zones.as_ref(),
            &wellness,
            &activities,
            &refs,
        ))
    }

    /// Safely validates, parses (`spawn_blocking`), commits chunks first, and persists an uploaded
    /// `.fit` or `.zip` activity (`POST /api/v1/telemetry/activities/upload-fit`).
    ///
    /// # Errors
    /// Returns `413` on oversize payload, `415` on invalid magic bytes, `400` on corrupt/bomb/
    /// path-traversal archives, or storage error.
    pub async fn upload_fit(
        &self,
        uid: &UserId,
        payload: Vec<u8>,
        name_override: Option<String>,
    ) -> Result<ActivityDetailResponse, TelemetryError> {
        if payload.len() > self.max_fit_upload_bytes {
            return Err(TelemetryError::PayloadTooLarge(format!(
                "Uploaded file exceeds maximum allowed size of {} bytes.",
                self.max_fit_upload_bytes
            )));
        }
        logic::validate_fit_upload_magic(&payload)?;

        let sanitized_name = logic::sanitize_fit_upload_name(name_override.as_deref());
        let tz = self.tz_port.user_timezone(uid).await;
        let now = self.clock.now_utc();
        let zones = self.repo.get_physio_zones(uid).await?;
        let raw_uuid = Uuid::new_v4().to_string();
        let activity_id_str = format!("manual__{raw_uuid}");
        let activity_id = ActivityId::new(&activity_id_str).map_err(|err| {
            TelemetryError::Internal(anyhow::anyhow!("invalid activity id: {err}"))
        })?;

        let ctx = FitImportContext {
            activity_id: activity_id.clone(),
            source: ActivitySource::Manual,
            provider_activity_id: raw_uuid,
            name_override: sanitized_name,
            imported_at: now,
            local_date_override: None,
            user_hr_zones: zones.as_ref().map_or_else(Vec::new, |z| z.hr_zones.clone()),
            // ALLOW: FTP is well under 2^52.
            #[allow(clippy::cast_precision_loss)]
            ftp_watts: zones
                .as_ref()
                .and_then(|z| z.estimated_ftp_watts.map(|w| w as f64)),
            // ALLOW: resting HR is a small positive integer.
            #[allow(clippy::cast_precision_loss)]
            resting_hr_bpm: zones
                .as_ref()
                .and_then(|z| z.resting_hr_bpm.map(|r| r as f64)),
            // ALLOW: max HR is a small positive integer.
            #[allow(clippy::cast_precision_loss)]
            max_hr_bpm: zones
                .as_ref()
                .and_then(|z| z.hr_zones.last().map(|hz| hz.max_bpm as f64)),
            threshold_pace_sec_per_km: None,
        };

        let permit = Arc::clone(&self.fit_parse_semaphore)
            .try_acquire_owned()
            .map_err(|_| {
                TelemetryError::ServiceUnavailable(
                    "FIT parser is busy; please retry shortly.".to_owned(),
                )
            })?;
        let parsed = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            parse_fit_or_zip(&payload, &ctx)
        })
        .await
        .map_err(|err| {
            TelemetryError::Internal(anyhow::anyhow!("FIT parser task panicked: {err}"))
        })?
        .map_err(|err| logic::map_engine_error(&err))?;

        let mut activity = parsed.activity;
        activity.local_date = activity.start_time.with_timezone(&tz).date_naive();
        let expected_chunks = i64::try_from(parsed.chunks.len()).unwrap_or(0);
        let expected_samples: i64 = parsed.chunks.iter().map(|c| c.sample_count).sum();

        // Persist parent with `fit_parsed = false` FIRST; flip `true` only after chunks commit.
        activity.fit_parsed = false;
        activity.stream_chunk_count = 0;
        activity.stream_sample_count = 0;
        self.repo.insert_or_replace_activity(uid, &activity).await?;

        if let Err(err) = self
            .repo
            .replace_activity_streams(uid, &activity.id, &parsed.chunks, now)
            .await
        {
            let _ = self
                .repo
                .mark_activity_fit_error(uid, &activity.id, "Failed to persist stream chunks.", now)
                .await;
            return Err(err);
        }

        activity.fit_parsed = true;
        activity.stream_chunk_count = expected_chunks;
        activity.stream_sample_count = expected_samples;
        activity.updated_at = now;
        Ok(ActivityDetailResponse::from(&activity))
    }

    async fn load_cycling_power_streams(
        &self,
        uid: &UserId,
        activities: &[switchback_domain::Activity],
    ) -> Result<Vec<(Vec<Option<i64>>, i64)>, TelemetryError> {
        let with_streams: Vec<&switchback_domain::Activity> = activities
            .iter()
            .filter(|a| a.fit_parsed && a.stream_chunk_count > 0)
            .collect();
        let cycling_only: Vec<&switchback_domain::Activity> = with_streams
            .iter()
            .copied()
            .filter(|a| a.sport_category == switchback_domain::SportCategory::Cycling)
            .collect();
        let candidates = if cycling_only.is_empty() {
            with_streams
        } else {
            cycling_only
        };

        let mut out = Vec::new();
        for act in candidates.into_iter().take(10) {
            let chunks = self.repo.get_activity_streams(uid, &act.id).await?;
            let mut power = Vec::new();
            let mut ts = Vec::new();
            for c in chunks {
                power.extend_from_slice(&c.series.power_w);
                ts.extend_from_slice(&c.series.t_s);
            }
            if power.iter().any(Option::is_some) {
                let interval = infer_median_interval_sec(&ts);
                out.push((power, interval));
            }
        }
        Ok(out)
    }
}

fn infer_median_interval_sec(t_s: &[i64]) -> i64 {
    if t_s.len() < 2 {
        return 1;
    }
    let mut deltas: Vec<i64> = t_s
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|&d| d > 0)
        .collect();
    if deltas.is_empty() {
        return 1;
    }
    deltas.sort_unstable();
    deltas[deltas.len() / 2].max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::telemetry::mock_repo::MockTelemetryRepo;
    use chrono::{NaiveDate, TimeZone, Utc};
    use switchback_domain::{
        Activity, AdherenceStatus, FixedClock, SleepSummary, SportCategory, TssSource,
    };

    fn make_service() -> (TelemetryService, Arc<MockTelemetryRepo>) {
        let repo = Arc::new(MockTelemetryRepo::new());
        let clock = Arc::new(FixedClock::new(
            Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap(),
        ));
        let svc = TelemetryService::new(repo.clone(), clock);
        (svc, repo)
    }

    #[tokio::test]
    async fn test_wellness_range_and_cross_user_isolation() {
        let (svc, repo) = make_service();
        let u1 = UserId::new("athlete-1").unwrap();
        let u2 = UserId::new("athlete-2").unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 30, 8, 0, 0).unwrap();
        repo.upsert_wellness_partial(
            &u1,
            &switchback_domain::DailyWellness {
                date: d,
                sleep: Some(SleepSummary {
                    duration_sec: Some(25_200),
                    score: Some(80),
                    ..SleepSummary::default()
                }),
                hrv: None,
                rhr_bpm: Some(50),
                body_battery: None,
                stress: None,
                spo2: None,
                weight_kg: Some(72.0),
                steps: Some(9000),
                hydration_ml: None,
                active_kcal: None,
                vo2_max: None,
                fitness_age: Some(29),
                total_daily_tss: 0.0,
                readiness: None,
                sources: vec!["mock".to_owned()],
                created_at: now,
                updated_at: now,
            },
        )
        .await
        .unwrap();

        let res = svc
            .get_wellness_range(&u1, &WellnessQuery::default())
            .await
            .unwrap();
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.averages.sleep_duration_min, Some(420.0));
        assert!(matches!(
            svc.get_wellness_day(&u2, "2026-12-30").await,
            Err(TelemetryError::NotFound(_))
        ));

        let act = Activity {
            id: ActivityId::new("mock__run1").unwrap(),
            source: ActivitySource::Mock,
            provider_activity_id: "run1".to_owned(),
            dedup_fingerprint: "abcdef0123456789".to_owned(),
            name: "Easy Run".to_owned(),
            sport_category: SportCategory::Running,
            provider_activity_type: "running".to_owned(),
            start_time: now,
            end_time: None,
            local_date: d,
            duration_sec: 1800,
            moving_time_sec: None,
            distance_m: Some(6000.0),
            elevation_gain_m: None,
            avg_hr_bpm: Some(140),
            max_hr_bpm: Some(155),
            avg_power_w: None,
            normalized_power_w: None,
            max_power_w: None,
            avg_pace_sec_per_km: Some(300.0),
            avg_swim_pace_sec_per_100m: None,
            avg_cadence: None,
            calories: None,
            training_load: Some(40.0),
            intensity_factor: None,
            tss_source: TssSource::Hr,
            strength_volume_kg: None,
            strength_sets: None,
            hr_zones_sec: vec![0, 1800, 0, 0, 0],
            power_zones_sec: None,
            laps: Vec::new(),
            matched_plan_id: None,
            matched_workout_id: None,
            adherence_status: AdherenceStatus::Unlinked,
            adherence_score: None,
            fit_parsed: false,
            stream_chunk_count: 0,
            stream_sample_count: 0,
            user_notes: None,
            perceived_exertion: None,
            created_at: now,
            updated_at: now,
        };
        repo.insert_or_replace_activity(&u1, &act).await.unwrap();
        assert!(svc.get_activity_detail(&u1, "mock__run1").await.is_ok());
        assert!(matches!(
            svc.get_activity_detail(&u2, "mock__run1").await,
            Err(TelemetryError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn test_upload_fit_rejects_bad_magic_and_oversize_and_corrupt_fit() {
        let (svc, _) = make_service();
        let u1 = UserId::new("athlete-1").unwrap();
        assert!(matches!(
            svc.upload_fit(&u1, b"not-a-fit".to_vec(), None).await,
            Err(TelemetryError::UnsupportedMediaType(_))
        ));
        assert!(matches!(
            svc.upload_fit(&u1, b"PK\x03\x04corrupt".to_vec(), None)
                .await,
            Err(TelemetryError::BadRequest(_))
        ));
        let tiny_svc = svc.with_max_fit_upload_bytes(16);
        assert!(matches!(
            tiny_svc.upload_fit(&u1, vec![0u8; 32], None).await,
            Err(TelemetryError::PayloadTooLarge(_))
        ));
    }

    #[tokio::test]
    async fn test_upload_fit_returns_service_unavailable_when_semaphore_saturated() {
        let (svc, _) = make_service();
        let u1 = UserId::new("athlete-1").unwrap();
        let _p1 = Arc::clone(&svc.fit_parse_semaphore)
            .try_acquire_owned()
            .unwrap();
        let _p2 = Arc::clone(&svc.fit_parse_semaphore)
            .try_acquire_owned()
            .unwrap();
        assert!(matches!(
            svc.upload_fit(&u1, b"PK\x03\x04corrupt".to_vec(), None)
                .await,
            Err(TelemetryError::ServiceUnavailable(_))
        ));
    }
}
