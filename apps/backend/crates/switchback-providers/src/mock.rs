//! Deterministic in-memory [`HealthDataProvider`] for local dev, demos, and tests.
//!
//! Generates realistic multi-sport endurance athlete data anchored to the injected
//! [`Clock`] (or requested `end_date`) across arbitrary multi-year spans featuring:
//! - Running, cycling, swimming, and strength sessions.
//! - Balanced baseline weeks followed by a 7-day load ramp (ACWR climb, `days_ago 0..=6`).
//! - Clear HRV dip, shortened sleep, lower Body Battery, higher stress, and elevated
//!   RHR across the final 3 days (`days_ago 0..=2`) so Switchback naturally triggers an
//!   overtraining adjustment proposal.
//! - Deterministic seasonal variation and multi-year aerobic progression for `days_ago >= 7`.
//! - O(1) historical activity lookup by `YYYYMMDD` ID prefix (with optional `mock__` prefix).
//! - Controllable error injection per operation for unit and integration tests.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc};
use switchback_domain::{
    Activity, ActivityId, ActivitySource, AdherenceStatus, BodyBatterySummary, Clock,
    DailyWellness, HrZone, HrvStatus, HrvSummary, ProviderId, SleepSummary, Spo2Summary,
    SportCategory, StressSummary, TssSource, Vo2MaxSummary,
};

use crate::error::ProviderError;
use crate::garmin::dto::activity_dedup_fingerprint;
use crate::mock_fit::{build_minimal_mock_fit, build_minimal_stored_zip};
use crate::traits::{
    ActivityDetail, ActivitySearchQuery, ActivityWorkoutSummary, HealthDataProvider,
    ProviderBiometrics, ProviderCredentials, ProviderFactory,
};

/// Operation selector for [`MockHealthDataProvider::inject_error`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MockOperation {
    /// Applies to every provider method.
    All,
    /// Applies to [`HealthDataProvider::verify_connection`].
    VerifyConnection,
    /// Applies to [`HealthDataProvider::sync_wellness`].
    SyncWellness,
    /// Applies to [`HealthDataProvider::fetch_biometrics`].
    FetchBiometrics,
    /// Applies to [`HealthDataProvider::search_activities`].
    SearchActivities,
    /// Applies to [`HealthDataProvider::fetch_activity_detail`].
    FetchActivityDetail,
    /// Applies to [`HealthDataProvider::download_activity_fit_zip`].
    DownloadFitZip,
}

#[derive(Debug, Clone)]
struct ErrorRule {
    error: ProviderError,
    once: bool,
}

/// Deterministic mock provider returning rich endurance athlete telemetry.
pub struct MockHealthDataProvider {
    clock: Arc<dyn Clock>,
    injected_errors: Mutex<BTreeMap<MockOperation, ErrorRule>>,
}

impl MockHealthDataProvider {
    /// Creates a new mock provider anchored to `clock`.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            injected_errors: Mutex::new(BTreeMap::new()),
        }
    }

    /// Configures a persistent error returned whenever `operation` is called.
    pub fn inject_error(&self, operation: MockOperation, error: ProviderError) {
        if let Ok(mut guard) = self.injected_errors.lock() {
            guard.insert(operation, ErrorRule { error, once: false });
        }
    }

    /// Configures a one-shot error returned on the next call to `operation`.
    pub fn inject_error_once(&self, operation: MockOperation, error: ProviderError) {
        if let Ok(mut guard) = self.injected_errors.lock() {
            guard.insert(operation, ErrorRule { error, once: true });
        }
    }

    /// Clears all configured error injections.
    pub fn clear_errors(&self) {
        if let Ok(mut guard) = self.injected_errors.lock() {
            guard.clear();
        }
    }

    fn check_injected_error(&self, operation: MockOperation) -> Result<(), ProviderError> {
        let mut guard = self
            .injected_errors
            .lock()
            .map_err(|_| ProviderError::Transport {
                message: "mock error state lock poisoned".to_owned(),
            })?;
        for key in [operation, MockOperation::All] {
            if let Some(rule) = guard.get(&key).cloned() {
                if rule.once {
                    guard.remove(&key);
                }
                return Err(rule.error);
            }
        }
        Ok(())
    }

    fn build_dataset(&self, start_date: NaiveDate, end_date: NaiveDate) -> Vec<Activity> {
        let anchor = self.clock.now_utc().date_naive();
        let now = self.clock.now_utc();
        let mut out = Vec::new();
        let mut day = start_date;
        while day <= end_date {
            let days_ago = (anchor - day).num_days();
            out.extend(build_activities_for_day(day, days_ago, now));
            match day.succ_opt() {
                Some(next) => day = next,
                None => break,
            }
        }
        out
    }

    fn find_activity_by_id(&self, activity_id: &str) -> Option<Activity> {
        let activities = if let Some(date) = parse_mock_activity_date(activity_id) {
            self.build_dataset(date, date)
        } else {
            let anchor = self.clock.now_utc().date_naive();
            self.build_dataset(anchor - Duration::days(90), anchor)
        };
        activities
            .into_iter()
            .find(|act| act.provider_activity_id == activity_id || act.id.as_str() == activity_id)
    }
}

/// Factory returning [`MockHealthDataProvider`] instances without external network I/O.
pub struct MockProviderFactory {
    provider: Arc<MockHealthDataProvider>,
}

impl MockProviderFactory {
    /// Creates a factory backed by the supplied shared mock provider instance.
    #[must_use]
    pub const fn new(provider: Arc<MockHealthDataProvider>) -> Self {
        Self { provider }
    }
}

impl ProviderFactory for MockProviderFactory {
    fn create_provider(
        &self,
        _credentials: ProviderCredentials,
    ) -> Result<Arc<dyn HealthDataProvider>, ProviderError> {
        Ok(Arc::clone(&self.provider) as Arc<dyn HealthDataProvider>)
    }
}

#[async_trait]
impl HealthDataProvider for MockHealthDataProvider {
    fn provider_id(&self) -> ProviderId {
        ProviderId::GarminPersonalApi
    }

    async fn verify_connection(&self) -> Result<(), ProviderError> {
        self.check_injected_error(MockOperation::VerifyConnection)
    }

    async fn sync_wellness(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<DailyWellness>, ProviderError> {
        self.check_injected_error(MockOperation::SyncWellness)?;
        if start_date > end_date {
            return Err(ProviderError::InvalidDateRange {
                start_date,
                end_date,
                reason: "start_date must not be after end_date".to_owned(),
            });
        }
        let anchor = self.clock.now_utc().date_naive();
        let now = self.clock.now_utc();
        let mut days = Vec::new();
        let mut cursor = start_date;
        while cursor <= end_date {
            let days_ago = (anchor - cursor).num_days();
            let day_activities = build_activities_for_day(cursor, days_ago, now);
            let total_daily_tss: f64 = day_activities
                .iter()
                .filter_map(|act| act.training_load)
                .sum();
            days.push(build_wellness_day(cursor, days_ago, total_daily_tss, now));
            match cursor.succ_opt() {
                Some(next) => cursor = next,
                None => break,
            }
        }
        Ok(days)
    }

    async fn fetch_biometrics(
        &self,
        as_of_date: NaiveDate,
    ) -> Result<ProviderBiometrics, ProviderError> {
        self.check_injected_error(MockOperation::FetchBiometrics)?;
        Ok(ProviderBiometrics {
            as_of_date,
            weight_kg: Some(72.4),
            weight_goal_kg: Some(71.0),
            vo2_max_running: Some(53.4),
            vo2_max_cycling: Some(55.1),
            fitness_age: Some(29.0),
            hr_zones: default_mock_hr_zones(),
        })
    }

    async fn search_activities(
        &self,
        query: &ActivitySearchQuery,
    ) -> Result<Vec<Activity>, ProviderError> {
        self.check_injected_error(MockOperation::SearchActivities)?;
        let anchor = self.clock.now_utc().date_naive();
        let start_date = query
            .start_date
            .unwrap_or_else(|| anchor - Duration::days(41));
        let end_date = query.end_date.unwrap_or(anchor);
        if start_date > end_date {
            return Err(ProviderError::InvalidDateRange {
                start_date,
                end_date,
                reason: "start_date must not be after end_date".to_owned(),
            });
        }
        let type_filter = query.activity_type.as_deref().map(str::to_ascii_lowercase);
        let mut activities = self.build_dataset(start_date, end_date);
        activities.retain(|act| {
            type_filter.as_deref().is_none_or(|filter| {
                act.sport_category.as_str() == filter || act.provider_activity_type == filter
            })
        });
        activities.sort_by_key(|a| std::cmp::Reverse(a.start_time));
        let offset = usize::try_from(query.start).unwrap_or(usize::MAX);
        let limit = usize::try_from(query.limit.max(1)).unwrap_or(20);
        Ok(activities.into_iter().skip(offset).take(limit).collect())
    }

    async fn fetch_activity_detail(
        &self,
        activity_id: &str,
    ) -> Result<ActivityDetail, ProviderError> {
        self.check_injected_error(MockOperation::FetchActivityDetail)?;
        let activity =
            self.find_activity_by_id(activity_id)
                .ok_or_else(|| ProviderError::NotFound {
                    resource: format!("activity '{activity_id}'"),
                })?;
        let workout = ActivityWorkoutSummary {
            workout_id: Some(9001),
            name: Some(format!("Structured {}", activity.name)),
            description: Some("Seeded mock workout progression".to_owned()),
            sport_type: Some(activity.sport_category.as_str().to_owned()),
        };
        Ok(ActivityDetail {
            description: Some("Deterministic Switchback mock athlete session.".to_owned()),
            aerobic_te: Some(3.4),
            anaerobic_te: Some(1.1),
            workouts: vec![workout],
            activity,
        })
    }

    async fn download_activity_fit_zip(&self, activity_id: &str) -> Result<Vec<u8>, ProviderError> {
        self.check_injected_error(MockOperation::DownloadFitZip)?;
        if activity_id.trim().is_empty() {
            return Err(ProviderError::InvalidConfig {
                reason: "activity_id must not be empty".to_owned(),
            });
        }
        let matched = self.find_activity_by_id(activity_id);
        let (start_time, sport, avg_hr, avg_power) = match matched {
            Some(act) => (
                act.start_time,
                act.sport_category,
                act.avg_hr_bpm
                    .and_then(|hr| u8::try_from(hr.clamp(40, 220)).ok())
                    .unwrap_or(152),
                act.avg_power_w
                    .and_then(|pwr| u16::try_from(pwr.clamp(0, 2_500)).ok()),
            ),
            None => (
                self.clock.now_utc() - Duration::hours(1),
                SportCategory::Running,
                152,
                Some(285),
            ),
        };
        let fit_payload = build_minimal_mock_fit(start_time, sport, avg_hr, avg_power);
        Ok(build_minimal_stored_zip(
            &format!("{activity_id}.fit"),
            &fit_payload,
        ))
    }
}

fn default_mock_hr_zones() -> Vec<HrZone> {
    vec![
        HrZone {
            zone: 1,
            label: "Recovery".to_owned(),
            min_bpm: 96,
            max_bpm: 124,
        },
        HrZone {
            zone: 2,
            label: "Aerobic".to_owned(),
            min_bpm: 125,
            max_bpm: 145,
        },
        HrZone {
            zone: 3,
            label: "Tempo".to_owned(),
            min_bpm: 146,
            max_bpm: 161,
        },
        HrZone {
            zone: 4,
            label: "Threshold".to_owned(),
            min_bpm: 162,
            max_bpm: 175,
        },
        HrZone {
            zone: 5,
            label: "VO2 Max".to_owned(),
            min_bpm: 176,
            max_bpm: 192,
        },
    ]
}

struct WellnessDayProfile {
    sleep_min: i64,
    sleep_score: i64,
    hrv_ms: f64,
    hrv_status: HrvStatus,
    rhr_bpm: i64,
    bb_morning: i64,
    stress_avg: i64,
    spo2_avg: f64,
    fatigued: bool,
}

fn build_wellness_profile(days_ago: i64, phase: i32) -> WellnessDayProfile {
    match days_ago {
        0 => WellnessDayProfile {
            sleep_min: 318,
            sleep_score: 61,
            hrv_ms: 46.5,
            hrv_status: HrvStatus::Low,
            rhr_bpm: 56,
            bb_morning: 55,
            stress_avg: 46,
            spo2_avg: 96.2,
            fatigued: true,
        },
        1 => WellnessDayProfile {
            sleep_min: 340,
            sleep_score: 63,
            hrv_ms: 49.1,
            hrv_status: HrvStatus::Low,
            rhr_bpm: 54,
            bb_morning: 61,
            stress_avg: 42,
            spo2_avg: 96.5,
            fatigued: true,
        },
        2 => WellnessDayProfile {
            sleep_min: 375,
            sleep_score: 68,
            hrv_ms: 51.8,
            hrv_status: HrvStatus::Unbalanced,
            rhr_bpm: 53,
            bb_morning: 66,
            stress_avg: 39,
            spo2_avg: 96.8,
            fatigued: true,
        },
        _ => WellnessDayProfile {
            sleep_min: 438 + i64::from(phase) * 6,
            sleep_score: 80 + i64::from(phase) * 2,
            hrv_ms: 58.0 + f64::from(phase) * 1.1,
            hrv_status: HrvStatus::Balanced,
            rhr_bpm: 49 + i64::from(phase.rem_euclid(3)),
            bb_morning: 80 + i64::from(phase) * 3,
            stress_avg: 25 + i64::from(phase) * 2,
            spo2_avg: 97.0 + f64::from(phase.rem_euclid(4)) * 0.2,
            fatigued: false,
        },
    }
}

fn build_sleep_summary(profile: &WellnessDayProfile) -> SleepSummary {
    let sleep_sec = profile.sleep_min * 60;
    let deep_sec = sleep_sec * 17 / 100;
    let rem_sec = sleep_sec * 21 / 100;
    let awake_sec = if profile.fatigued { 2100 } else { 960 };
    SleepSummary {
        duration_sec: Some(sleep_sec),
        deep_sec: Some(deep_sec),
        light_sec: Some((sleep_sec - deep_sec - rem_sec).max(0)),
        rem_sec: Some(rem_sec),
        awake_sec: Some(awake_sec),
        score: Some(profile.sleep_score),
        efficiency_pct: Some(if profile.fatigued { 86.0 } else { 93.5 }),
        start_at: None,
        end_at: None,
    }
}

fn parse_mock_activity_date(activity_id: &str) -> Option<NaiveDate> {
    let trimmed = activity_id.strip_prefix("mock__").unwrap_or(activity_id);
    let prefix = trimmed.get(..8)?;
    if !prefix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i32 = prefix.get(..4)?.parse().ok()?;
    let month: u32 = prefix.get(4..6)?.parse().ok()?;
    let day: u32 = prefix.get(6..8)?.parse().ok()?;
    NaiveDate::from_ymd_opt(year, month, day)
}

#[derive(Clone, Copy)]
struct HistoricalScaling {
    seasonal_pct: i32,
    volume_pct: i32,
    distance_pm: i32,
}

const fn historical_year_offset(days_ago: i64) -> i32 {
    match days_ago {
        ..365 => 0,
        365..730 => 1,
        730..1_095 => 2,
        1_095..1_460 => 3,
        1_460..1_825 => 4,
        1_825.. => 5,
    }
}

const fn seasonal_volume_pct(month: u32) -> i32 {
    match month {
        6..=8 => 112,
        4 | 5 | 9 | 10 => 104,
        _ => 92,
    }
}

const fn historical_scaling(date_month: u32, days_ago: i64) -> Option<HistoricalScaling> {
    if days_ago < 7 {
        return None;
    }
    let year_offset = historical_year_offset(days_ago);
    Some(HistoricalScaling {
        seasonal_pct: seasonal_volume_pct(date_month),
        volume_pct: 100 - year_offset * 4,
        distance_pm: 1_000 - year_offset * 35,
    })
}

fn scale_activity_spec(spec: ActivitySpec, scaling: HistoricalScaling) -> ActivitySpec {
    let seasonal = f64::from(scaling.seasonal_pct) / 100.0;
    let volume_factor = f64::from(scaling.volume_pct) / 100.0;
    let distance_factor = f64::from(scaling.distance_pm) / 1_000.0;
    let combined_volume = seasonal * volume_factor;
    let seasonal_i64 = i64::from(scaling.seasonal_pct);
    let volume_i64 = i64::from(scaling.volume_pct);
    ActivitySpec {
        duration_sec: ((spec.duration_sec * seasonal_i64 * volume_i64 + 5_000) / 10_000).max(1),
        distance_m: spec.distance_m.map(|d| d * seasonal * distance_factor),
        elevation_m: spec.elevation_m.map(|e| e * combined_volume),
        avg_power: spec.avg_power.map(|p| ((p * volume_i64 + 50) / 100).max(1)),
        norm_power: spec
            .norm_power
            .map(|p| ((p * volume_i64 + 50) / 100).max(1)),
        calories: ((spec.calories * seasonal_i64 * volume_i64 + 5_000) / 10_000).max(1),
        tss: spec.tss * combined_volume,
        strength_volume_kg: spec.strength_volume_kg.map(|v| v * combined_volume),
        ..spec
    }
}

fn build_wellness_day(
    date: NaiveDate,
    days_ago: i64,
    total_daily_tss: f64,
    now: chrono::DateTime<Utc>,
) -> DailyWellness {
    let phase = date.num_days_from_ce().rem_euclid(5);
    let year_offset = historical_year_offset(days_ago);
    let year_offset_f = f64::from(year_offset);
    let mut profile = build_wellness_profile(days_ago, phase);
    if year_offset > 0 {
        profile.hrv_ms -= year_offset_f * 1.4;
        profile.rhr_bpm += i64::from(year_offset / 2);
    }
    let weekly_hrv = if profile.fatigued {
        53.4
    } else {
        59.6 - year_offset_f * 1.4
    };
    let vo2_run = (if days_ago > 20 { 53.0 } else { 53.4 }) - year_offset_f * 0.6;
    let vo2_bike = (if days_ago > 20 { 54.8 } else { 55.1 }) - year_offset_f * 0.7;
    let (charged, drained, evening_low) = if profile.fatigued {
        (52, 64, 14)
    } else {
        (68, 60, 26)
    };
    let (medium_sec, high_sec) = if profile.fatigued {
        (14_400, 5_400)
    } else {
        (7_200, 1_800)
    };

    DailyWellness {
        date,
        sleep: Some(build_sleep_summary(&profile)),
        hrv: Some(HrvSummary {
            weekly_avg_ms: Some(weekly_hrv),
            last_night_avg_ms: Some(profile.hrv_ms),
            last_night_5min_high_ms: Some(profile.hrv_ms + 11.5),
            baseline_low_ms: Some(54.0),
            baseline_high_ms: Some(66.0),
            status: profile.hrv_status,
        }),
        rhr_bpm: Some(profile.rhr_bpm),
        body_battery: Some(BodyBatterySummary {
            charged: Some(charged),
            drained: Some(drained),
            morning_high: Some(profile.bb_morning),
            evening_low: Some(evening_low),
            current: Some(profile.bb_morning - 10),
        }),
        stress: Some(StressSummary {
            avg_level: Some(profile.stress_avg),
            max_level: Some(profile.stress_avg + 38),
            rest_sec: Some(25_200),
            low_sec: Some(18_000),
            medium_sec: Some(medium_sec),
            high_sec: Some(high_sec),
        }),
        spo2: Some(Spo2Summary {
            avg_pct: Some(profile.spo2_avg),
            lowest_pct: Some(profile.spo2_avg - 2.4),
            latest_pct: Some(profile.spo2_avg),
        }),
        weight_kg: Some(72.4 + f64::from(phase) * 0.12),
        steps: Some(8_400 + i64::from(phase) * 950),
        hydration_ml: Some(2_400 + i64::from(phase) * 180),
        active_kcal: Some(if days_ago <= 6 { 980 } else { 620 }),
        vo2_max: Some(Vo2MaxSummary {
            running: Some(vo2_run),
            cycling: Some(vo2_bike),
        }),
        fitness_age: Some(29),
        total_daily_tss,
        readiness: None,
        sources: vec!["mock".to_owned()],
        created_at: now,
        updated_at: now,
    }
}

#[derive(Clone, Copy)]
struct ActivitySpec {
    suffix: u8,
    sport: SportCategory,
    raw_type: &'static str,
    name: &'static str,
    hour_utc: u32,
    duration_sec: i64,
    distance_m: Option<f64>,
    elevation_m: Option<f64>,
    avg_hr: i64,
    max_hr: i64,
    avg_power: Option<i64>,
    norm_power: Option<i64>,
    cadence: Option<f64>,
    calories: i64,
    tss: f64,
    strength_volume_kg: Option<f64>,
    strength_sets: Option<i64>,
}

fn build_activities_for_day(
    date: NaiveDate,
    days_ago: i64,
    now: chrono::DateTime<Utc>,
) -> Vec<Activity> {
    let overreaching_week = (0..=6).contains(&days_ago);
    let scaling = historical_scaling(date.month(), days_ago);
    let specs = specs_for_weekday(date.weekday(), overreaching_week);
    specs
        .into_iter()
        .map(|spec| scaling.map_or(spec, |s| scale_activity_spec(spec, s)))
        .filter_map(|spec| materialize_activity(date, spec, now))
        .collect()
}

fn specs_for_weekday(weekday: chrono::Weekday, heavy_week: bool) -> Vec<ActivitySpec> {
    let scale = if heavy_week { 1.48 } else { 1.0 };
    match weekday {
        chrono::Weekday::Mon => vec![monday_swim(heavy_week, scale)],
        chrono::Weekday::Tue => tuesday_brick(heavy_week, scale),
        chrono::Weekday::Wed => vec![wednesday_ride(heavy_week, scale)],
        chrono::Weekday::Thu => vec![thursday_run(heavy_week, scale)],
        chrono::Weekday::Fri => vec![friday_swim(heavy_week, scale)],
        chrono::Weekday::Sat => vec![saturday_ride(heavy_week, scale)],
        chrono::Weekday::Sun => vec![sunday_run(heavy_week)],
    }
}

fn monday_swim(heavy_week: bool, scale: f64) -> ActivitySpec {
    ActivitySpec {
        suffix: 1,
        sport: SportCategory::Swimming,
        raw_type: "lap_swimming",
        name: "Scott Carpenter CSS Repeats",
        hour_utc: 13,
        duration_sec: if heavy_week { 3_300 } else { 2_400 },
        distance_m: Some(if heavy_week { 2_800.0 } else { 2_000.0 }),
        elevation_m: None,
        avg_hr: 142,
        max_hr: 168,
        avg_power: None,
        norm_power: None,
        cadence: Some(29.0),
        calories: if heavy_week { 620 } else { 440 },
        tss: 44.0 * scale,
        strength_volume_kg: None,
        strength_sets: None,
    }
}

fn tuesday_brick(heavy_week: bool, scale: f64) -> Vec<ActivitySpec> {
    vec![
        ActivitySpec {
            suffix: 1,
            sport: SportCategory::Running,
            raw_type: "running",
            name: "Table Mesa Threshold Intervals",
            hour_utc: 13,
            duration_sec: if heavy_week { 4_200 } else { 3_000 },
            distance_m: Some(if heavy_week { 14_200.0 } else { 10_000.0 }),
            elevation_m: Some(156.0),
            avg_hr: if heavy_week { 163 } else { 156 },
            max_hr: 179,
            avg_power: Some(314),
            norm_power: Some(326),
            cadence: Some(178.0),
            calories: if heavy_week { 910 } else { 660 },
            tss: 64.0 * scale,
            strength_volume_kg: None,
            strength_sets: None,
        },
        ActivitySpec {
            suffix: 2,
            sport: SportCategory::Strength,
            raw_type: "strength_training",
            name: "Alpine Durability Strength",
            hour_utc: 23,
            duration_sec: 2_700,
            distance_m: None,
            elevation_m: None,
            avg_hr: 112,
            max_hr: 139,
            avg_power: None,
            norm_power: None,
            cadence: None,
            calories: 320,
            tss: 26.0 * scale,
            strength_volume_kg: Some(if heavy_week { 6_450.0 } else { 4_800.0 }),
            strength_sets: Some(if heavy_week { 20 } else { 16 }),
        },
    ]
}

#[derive(Clone, Copy)]
struct RideTemplate {
    raw_type: &'static str,
    name: &'static str,
    duration_sec: i64,
    distance_m: f64,
    elevation_m: f64,
    avg_hr: i64,
    max_hr: i64,
    avg_power: i64,
    norm_power: i64,
    cadence: f64,
    calories: i64,
    base_tss: f64,
}

const WEDNESDAY_RIDE_LIGHT: RideTemplate = RideTemplate {
    raw_type: "gravel_cycling",
    name: "Boulder Creek Aerobic Ride",
    duration_sec: 4_500,
    distance_m: 36_000.0,
    elevation_m: 420.0,
    avg_hr: 144,
    max_hr: 171,
    avg_power: 204,
    norm_power: 218,
    cadence: 88.0,
    calories: 890,
    base_tss: 68.0,
};

const WEDNESDAY_RIDE_HEAVY: RideTemplate = RideTemplate {
    duration_sec: 6_600,
    distance_m: 54_000.0,
    elevation_m: 760.0,
    avg_power: 228,
    norm_power: 246,
    calories: 1_360,
    ..WEDNESDAY_RIDE_LIGHT
};

const SATURDAY_RIDE_LIGHT: RideTemplate = RideTemplate {
    raw_type: "road_biking",
    name: "Peak-to-Peak Long Ride",
    duration_sec: 6_600,
    distance_m: 56_000.0,
    elevation_m: 880.0,
    avg_hr: 149,
    max_hr: 176,
    avg_power: 212,
    norm_power: 226,
    cadence: 86.0,
    calories: 1_310,
    base_tss: 86.0,
};

const SATURDAY_RIDE_HEAVY: RideTemplate = RideTemplate {
    duration_sec: 9_600,
    distance_m: 82_000.0,
    elevation_m: 1_420.0,
    avg_power: 234,
    norm_power: 252,
    calories: 2_050,
    ..SATURDAY_RIDE_LIGHT
};

fn build_ride_spec(template: RideTemplate, scale: f64) -> ActivitySpec {
    ActivitySpec {
        suffix: 1,
        sport: SportCategory::Cycling,
        raw_type: template.raw_type,
        name: template.name,
        hour_utc: 14,
        duration_sec: template.duration_sec,
        distance_m: Some(template.distance_m),
        elevation_m: Some(template.elevation_m),
        avg_hr: template.avg_hr,
        max_hr: template.max_hr,
        avg_power: Some(template.avg_power),
        norm_power: Some(template.norm_power),
        cadence: Some(template.cadence),
        calories: template.calories,
        tss: template.base_tss * scale,
        strength_volume_kg: None,
        strength_sets: None,
    }
}

fn wednesday_ride(heavy_week: bool, scale: f64) -> ActivitySpec {
    let template = if heavy_week {
        WEDNESDAY_RIDE_HEAVY
    } else {
        WEDNESDAY_RIDE_LIGHT
    };
    build_ride_spec(template, scale)
}

fn thursday_run(heavy_week: bool, scale: f64) -> ActivitySpec {
    ActivitySpec {
        suffix: 1,
        sport: SportCategory::Running,
        raw_type: "trail_running",
        name: "Sanitas Tempo Climb",
        hour_utc: 13,
        duration_sec: if heavy_week { 4_500 } else { 3_120 },
        distance_m: Some(if heavy_week { 13_400.0 } else { 9_600.0 }),
        elevation_m: Some(if heavy_week { 410.0 } else { 260.0 }),
        avg_hr: 158,
        max_hr: 180,
        avg_power: Some(308),
        norm_power: Some(322),
        cadence: Some(174.0),
        calories: if heavy_week { 940 } else { 640 },
        tss: 62.0 * scale,
        strength_volume_kg: None,
        strength_sets: None,
    }
}

fn friday_swim(heavy_week: bool, scale: f64) -> ActivitySpec {
    ActivitySpec {
        suffix: 1,
        sport: SportCategory::Swimming,
        raw_type: "lap_swimming",
        name: "Aerobic Pull & Endurance Swim",
        hour_utc: 13,
        duration_sec: if heavy_week { 3_000 } else { 2_400 },
        distance_m: Some(if heavy_week { 2_600.0 } else { 2_100.0 }),
        elevation_m: None,
        avg_hr: 136,
        max_hr: 158,
        avg_power: None,
        norm_power: None,
        cadence: Some(28.0),
        calories: 460,
        tss: 40.0 * scale,
        strength_volume_kg: None,
        strength_sets: None,
    }
}

fn saturday_ride(heavy_week: bool, scale: f64) -> ActivitySpec {
    let template = if heavy_week {
        SATURDAY_RIDE_HEAVY
    } else {
        SATURDAY_RIDE_LIGHT
    };
    build_ride_spec(template, scale)
}

fn sunday_run(heavy_week: bool) -> ActivitySpec {
    let (name, duration_sec, distance_m, elevation_m) = if heavy_week {
        ("Long Progression Run", 6_300, 21_100.0, 210.0)
    } else {
        ("Easy Zone 2 Long Run", 4_800, 15_200.0, 140.0)
    };
    let (avg_hr, max_hr, avg_power, norm_power) = if heavy_week {
        (156, 178, 302, 316)
    } else {
        (141, 154, 268, 274)
    };
    ActivitySpec {
        suffix: 1,
        sport: SportCategory::Running,
        raw_type: "running",
        name,
        hour_utc: 14,
        duration_sec,
        distance_m: Some(distance_m),
        elevation_m: Some(elevation_m),
        avg_hr,
        max_hr,
        avg_power: Some(avg_power),
        norm_power: Some(norm_power),
        cadence: Some(if heavy_week { 176.0 } else { 172.0 }),
        calories: if heavy_week { 1_380 } else { 980 },
        tss: if heavy_week { 108.0 } else { 68.0 },
        strength_volume_kg: None,
        strength_sets: None,
    }
}

fn materialize_activity(
    date: NaiveDate,
    spec: ActivitySpec,
    now: chrono::DateTime<Utc>,
) -> Option<Activity> {
    let provider_activity_id = format!(
        "{:04}{:02}{:02}{}",
        date.year(),
        date.month(),
        date.day(),
        spec.suffix
    );
    let doc_id = ActivityId::new(format!("mock__{provider_activity_id}")).ok()?;
    let start_time = Utc
        .with_ymd_and_hms(date.year(), date.month(), date.day(), spec.hour_utc, 0, 0)
        .single()?;
    let avg_speed = spec
        .distance_m
        .filter(|d| *d > 0.0 && spec.duration_sec > 0)
        .map(|d| d / duration_to_f64(spec.duration_sec));
    let avg_pace_sec_per_km = if spec.sport == SportCategory::Running {
        avg_speed.map(|s| 1000.0 / s)
    } else {
        None
    };
    let avg_swim_pace_sec_per_100m = if spec.sport == SportCategory::Swimming {
        avg_speed.map(|s| 100.0 / s)
    } else {
        None
    };
    let z = spec.duration_sec;
    let hr_zones_sec = vec![
        z / 10,
        z * 3 / 10,
        z * 3 / 10,
        z / 5,
        z - (z / 10 + z * 6 / 10 + z / 5),
    ];

    Some(Activity {
        id: doc_id,
        source: ActivitySource::Mock,
        provider_activity_id,
        dedup_fingerprint: activity_dedup_fingerprint(spec.sport, start_time, spec.duration_sec),
        name: spec.name.to_owned(),
        sport_category: spec.sport,
        provider_activity_type: spec.raw_type.to_owned(),
        start_time,
        end_time: Some(start_time + Duration::seconds(spec.duration_sec)),
        local_date: date,
        duration_sec: spec.duration_sec,
        moving_time_sec: Some(spec.duration_sec.saturating_sub(45)),
        distance_m: spec.distance_m,
        elevation_gain_m: spec.elevation_m,
        avg_hr_bpm: Some(spec.avg_hr),
        max_hr_bpm: Some(spec.max_hr),
        avg_power_w: spec.avg_power,
        normalized_power_w: spec.norm_power,
        max_power_w: spec.norm_power.map(|np| np + 140),
        avg_pace_sec_per_km,
        avg_swim_pace_sec_per_100m,
        avg_cadence: spec.cadence,
        calories: Some(spec.calories),
        training_load: Some(spec.tss),
        intensity_factor: Some((spec.tss / 100.0).clamp(0.45, 1.15)),
        tss_source: if spec.avg_power.is_some() {
            TssSource::Power
        } else {
            TssSource::Hr
        },
        strength_volume_kg: spec.strength_volume_kg,
        strength_sets: spec.strength_sets,
        hr_zones_sec,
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
    })
}

fn duration_to_f64(seconds: i64) -> f64 {
    // ALLOW: activity durations are small positive integers (< 10^6 seconds).
    #[allow(clippy::cast_precision_loss)]
    {
        seconds as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_fit::MOCK_FIT_RECORD_COUNT;
    use switchback_domain::FixedClock;
    use switchback_engine::{
        FitImportContext, default_hr_zones, extract_single_fit_from_zip, fit_crc16,
        parse_fit_or_zip,
    };

    fn fixed_clock() -> Arc<dyn Clock> {
        Arc::new(FixedClock::new(
            Utc.with_ymd_and_hms(2026, 12, 31, 12, 0, 0).unwrap(),
        ))
    }

    #[tokio::test]
    async fn test_mock_provider_generates_42_days_with_fatigue_arc_and_all_sports() {
        let provider = MockHealthDataProvider::new(fixed_clock());
        let end = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let start = end - Duration::days(41);

        let wellness = provider.sync_wellness(start, end).await.unwrap();
        assert_eq!(wellness.len(), 42);

        let baseline = &wellness[0];
        let latest = wellness.last().unwrap();
        assert!(
            latest.hrv.as_ref().unwrap().last_night_avg_ms.unwrap()
                < baseline.hrv.as_ref().unwrap().last_night_avg_ms.unwrap() - 10.0
        );
        assert!(latest.rhr_bpm.unwrap() > baseline.rhr_bpm.unwrap() + 4);

        let activities = provider
            .search_activities(&ActivitySearchQuery {
                start_date: Some(start),
                end_date: Some(end),
                start: 0,
                limit: 100,
                ..ActivitySearchQuery::default()
            })
            .await
            .unwrap();
        assert!(
            activities
                .iter()
                .any(|a| a.sport_category == SportCategory::Running)
        );
        assert!(
            activities
                .iter()
                .any(|a| a.sport_category == SportCategory::Cycling)
        );
        assert!(
            activities
                .iter()
                .any(|a| a.sport_category == SportCategory::Swimming)
        );
        assert!(
            activities
                .iter()
                .any(|a| a.sport_category == SportCategory::Strength)
        );

        let heavy_tss: f64 = wellness[35..].iter().map(|d| d.total_daily_tss).sum();
        let normal_tss: f64 = wellness[..7].iter().map(|d| d.total_daily_tss).sum();
        assert!(heavy_tss > normal_tss * 1.3);
    }

    #[tokio::test]
    async fn test_mock_provider_error_injection_once_and_clear() {
        let provider = MockHealthDataProvider::new(fixed_clock());
        provider.inject_error_once(
            MockOperation::VerifyConnection,
            ProviderError::RateLimited {
                retry_after_secs: Some(15),
            },
        );
        assert_eq!(
            provider.verify_connection().await,
            Err(ProviderError::RateLimited {
                retry_after_secs: Some(15)
            })
        );
        assert!(provider.verify_connection().await.is_ok());

        provider.inject_error(
            MockOperation::All,
            ProviderError::Unauthorized {
                message: "revoked".to_owned(),
            },
        );
        assert!(matches!(
            provider
                .fetch_biometrics(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
                .await,
            Err(ProviderError::Unauthorized { .. })
        ));
        provider.clear_errors();
        assert!(
            provider
                .fetch_biometrics(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn test_mock_provider_fit_zip_has_valid_pk_headers_fit_crc_and_records() {
        let provider = MockHealthDataProvider::new(fixed_clock());
        for activity_id in ["202612311", "arbitrary-fallback-id"] {
            let zip_bytes = provider
                .download_activity_fit_zip(activity_id)
                .await
                .unwrap();
            assert!(zip_bytes.starts_with(b"PK\x03\x04"));
            assert!(zip_bytes.windows(4).any(|w| w == b"PK\x01\x02"));
            assert!(zip_bytes.windows(4).any(|w| w == b"PK\x05\x06"));

            let fit_bytes = extract_single_fit_from_zip(&zip_bytes).unwrap();
            assert!(fit_bytes.len() > 16);
            assert_eq!(fit_bytes[0], 14);
            assert_eq!(&fit_bytes[8..12], b".FIT");

            let data_size = u32::from_le_bytes(fit_bytes[4..8].try_into().unwrap()) as usize;
            assert!(data_size > 0);
            assert_eq!(fit_bytes.len(), 14 + data_size + 2);

            let header_crc = u16::from_le_bytes([fit_bytes[12], fit_bytes[13]]);
            assert_eq!(fit_crc16(&fit_bytes[..12]), header_crc);
            assert_eq!(fit_crc16(&fit_bytes[..14]), 0);

            let file_crc = u16::from_le_bytes([
                fit_bytes[fit_bytes.len() - 2],
                fit_bytes[fit_bytes.len() - 1],
            ]);
            assert_eq!(fit_crc16(&fit_bytes[14..fit_bytes.len() - 2]), file_crc);
            assert_eq!(fit_crc16(&fit_bytes[..fit_bytes.len() - 2]), file_crc);

            let ctx = FitImportContext {
                activity_id: ActivityId::new(format!("mock__{activity_id}")).unwrap(),
                source: ActivitySource::Mock,
                provider_activity_id: activity_id.to_owned(),
                name_override: None,
                imported_at: Utc.with_ymd_and_hms(2026, 12, 31, 12, 0, 0).unwrap(),
                local_date_override: None,
                user_hr_zones: default_hr_zones(190),
                ftp_watts: Some(260.0),
                resting_hr_bpm: Some(50.0),
                max_hr_bpm: Some(190.0),
                threshold_pace_sec_per_km: None,
            };
            let parsed = parse_fit_or_zip(&zip_bytes, &ctx).unwrap();
            assert!(parsed.activity.fit_parsed);
            assert!(!parsed.activity.laps.is_empty());
            assert!(!parsed.chunks.is_empty());
            assert_eq!(
                parsed.activity.stream_sample_count,
                i64::from(MOCK_FIT_RECORD_COUNT)
            );
            assert!(parsed.chunks[0].series.hr_bpm.iter().all(Option::is_some));
        }
    }

    #[tokio::test]
    async fn test_mock_provider_factory_and_activity_detail() {
        let clock = fixed_clock();
        let mock = Arc::new(MockHealthDataProvider::new(clock));
        let factory = MockProviderFactory::new(mock);
        let provider = factory
            .create_provider(ProviderCredentials::new(
                "mock-token-value",
                switchback_domain::GarminRegion::Global,
            ))
            .unwrap();
        assert_eq!(provider.provider_id(), ProviderId::GarminPersonalApi);

        let activities = provider
            .search_activities(&ActivitySearchQuery::default())
            .await
            .unwrap();
        let first_id = activities[0].provider_activity_id.clone();
        let detail = provider.fetch_activity_detail(&first_id).await.unwrap();
        assert_eq!(detail.activity.provider_activity_id, first_id);
        assert!(!detail.workouts.is_empty());

        assert!(matches!(
            provider.fetch_activity_detail("nonexistent-id").await,
            Err(ProviderError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn test_mock_provider_five_year_historical_sync_and_search() {
        let provider = MockHealthDataProvider::new(fixed_clock());
        let start = NaiveDate::from_ymd_opt(2021, 12, 31).unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();

        let wellness = provider.sync_wellness(start, end).await.unwrap();
        assert_eq!(wellness.len(), 1_827);
        assert_eq!(wellness.first().unwrap().date, start);
        assert_eq!(wellness.last().unwrap().date, end);
        assert!(wellness.windows(2).all(|w| w[0].date < w[1].date));
        assert!(wellness.iter().all(|w| w.total_daily_tss.is_finite()));

        let activities = provider
            .search_activities(&ActivitySearchQuery {
                start_date: Some(start),
                end_date: Some(end),
                start: 0,
                limit: 5_000,
                ..ActivitySearchQuery::default()
            })
            .await
            .unwrap();
        assert!(activities.len() > 2_000);
        for sport in [
            SportCategory::Running,
            SportCategory::Cycling,
            SportCategory::Swimming,
            SportCategory::Strength,
        ] {
            assert!(activities.iter().any(|a| a.sport_category == sport));
        }

        assert!(matches!(
            provider.sync_wellness(end, start).await,
            Err(ProviderError::InvalidDateRange { .. })
        ));
        assert!(matches!(
            provider
                .search_activities(&ActivitySearchQuery {
                    start_date: Some(end),
                    end_date: Some(start),
                    ..ActivitySearchQuery::default()
                })
                .await,
            Err(ProviderError::InvalidDateRange { .. })
        ));
    }

    #[tokio::test]
    async fn test_mock_provider_preserves_recent_overreaching_and_fatigue_window() {
        let provider = MockHealthDataProvider::new(fixed_clock());
        let start = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();

        let wellness = provider.sync_wellness(start, end).await.unwrap();
        assert_eq!(wellness.len(), 7);
        let day0 = &wellness[6];
        let day2 = &wellness[4];
        assert_eq!(day0.hrv.as_ref().unwrap().last_night_avg_ms, Some(46.5));
        assert_eq!(day0.rhr_bpm, Some(56));
        assert_eq!(day0.vo2_max.as_ref().unwrap().running, Some(53.4));
        assert_eq!(day0.vo2_max.as_ref().unwrap().cycling, Some(55.1));
        assert_eq!(day2.hrv.as_ref().unwrap().last_night_avg_ms, Some(51.8));
        assert_eq!(day2.rhr_bpm, Some(53));
        assert_eq!(day2.sleep.as_ref().unwrap().score, Some(68));

        let day0_act = provider.fetch_activity_detail("202612311").await.unwrap();
        assert_eq!(day0_act.activity.duration_sec, 4_500);
        assert_eq!(day0_act.activity.distance_m, Some(13_400.0));
        assert!((day0_act.activity.training_load.unwrap() - (62.0 * 1.48)).abs() < 1e-9);

        let day6_act = provider.fetch_activity_detail("202612251").await.unwrap();
        assert_eq!(day6_act.activity.duration_sec, 3_000);
        assert_eq!(day6_act.activity.distance_m, Some(2_600.0));
        assert!((day6_act.activity.training_load.unwrap() - (40.0 * 1.48)).abs() < 1e-9);
    }

    #[tokio::test]
    async fn test_mock_provider_seasonal_multipliers_on_historical_days() {
        let provider = MockHealthDataProvider::new(fixed_clock());
        let summer = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let shoulder = NaiveDate::from_ymd_opt(2026, 9, 2).unwrap();
        let winter = NaiveDate::from_ymd_opt(2026, 11, 4).unwrap();
        for date in [summer, shoulder, winter] {
            assert_eq!(date.weekday(), chrono::Weekday::Wed);
        }

        let summer_act = provider
            .fetch_activity_detail("202607011")
            .await
            .unwrap()
            .activity;
        let shoulder_act = provider
            .fetch_activity_detail("202609021")
            .await
            .unwrap()
            .activity;
        let winter_act = provider
            .fetch_activity_detail("202611041")
            .await
            .unwrap()
            .activity;

        assert_eq!(summer_act.duration_sec, 5_040);
        assert!((summer_act.distance_m.unwrap() - 40_320.0).abs() < 1e-6);
        assert!((summer_act.training_load.unwrap() - 68.0 * 1.12).abs() < 1e-6);
        assert_eq!(shoulder_act.duration_sec, 4_680);
        assert!((shoulder_act.distance_m.unwrap() - 37_440.0).abs() < 1e-6);
        assert_eq!(winter_act.duration_sec, 4_140);
        assert!((winter_act.distance_m.unwrap() - 33_120.0).abs() < 1e-6);
    }

    #[tokio::test]
    async fn test_mock_provider_o1_lookup_fit_and_detail_for_three_year_old_activity() {
        let provider = MockHealthDataProvider::new(fixed_clock());
        let target_date = NaiveDate::from_ymd_opt(2023, 12, 31).unwrap();

        for id in ["202312311", "mock__202312311"] {
            let detail = provider.fetch_activity_detail(id).await.unwrap();
            assert_eq!(detail.activity.local_date, target_date);
            assert_eq!(detail.activity.provider_activity_id, "202312311");

            let zip_bytes = provider.download_activity_fit_zip(id).await.unwrap();
            let ctx = FitImportContext {
                activity_id: ActivityId::new("mock__202312311").unwrap(),
                source: ActivitySource::Mock,
                provider_activity_id: "202312311".to_owned(),
                name_override: None,
                imported_at: Utc.with_ymd_and_hms(2026, 12, 31, 12, 0, 0).unwrap(),
                local_date_override: None,
                user_hr_zones: default_hr_zones(190),
                ftp_watts: Some(260.0),
                resting_hr_bpm: Some(50.0),
                max_hr_bpm: Some(190.0),
                threshold_pace_sec_per_km: None,
            };
            let parsed = parse_fit_or_zip(&zip_bytes, &ctx).unwrap();
            assert!(parsed.activity.fit_parsed);
            assert_eq!(parsed.activity.start_time.date_naive(), target_date);
        }

        assert_eq!(parse_mock_activity_date("202313451"), None);
        assert_eq!(parse_mock_activity_date("short"), None);
        assert_eq!(parse_mock_activity_date("éééééééé"), None);
    }

    #[tokio::test]
    async fn test_mock_provider_yoy_progression_is_monotonic() {
        let provider = MockHealthDataProvider::new(fixed_clock());
        let july_wednesdays = [
            "202607011",
            "202507021",
            "202407031",
            "202307051",
            "202207061",
            "202107071",
        ];
        let mut acts = Vec::new();
        for id in july_wednesdays {
            let act = provider.fetch_activity_detail(id).await.unwrap().activity;
            assert_eq!(act.local_date.weekday(), chrono::Weekday::Wed);
            assert_eq!(act.local_date.month(), 7);
            acts.push(act);
        }
        for pair in acts.windows(2) {
            assert!(pair[0].duration_sec > pair[1].duration_sec);
            assert!(pair[0].distance_m.unwrap() > pair[1].distance_m.unwrap());
            assert!(pair[0].training_load.unwrap() > pair[1].training_load.unwrap());
            assert!(pair[0].avg_power_w.unwrap() > pair[1].avg_power_w.unwrap());
            assert!(pair[0].normalized_power_w.unwrap() > pair[1].normalized_power_w.unwrap());
        }

        let anchor = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut means = Vec::new();
        for offset in 0_i64..=5 {
            let end = anchor - Duration::days(offset * 365 + 30);
            let start = end - Duration::days(4);
            let days = provider.sync_wellness(start, end).await.unwrap();
            let hrv = days
                .iter()
                .map(|d| d.hrv.as_ref().unwrap().last_night_avg_ms.unwrap())
                .sum::<f64>()
                / 5.0;
            let rhr = days
                .iter()
                .map(|d| duration_to_f64(d.rhr_bpm.unwrap()))
                .sum::<f64>()
                / 5.0;
            let vo2_run = days
                .iter()
                .map(|d| d.vo2_max.as_ref().unwrap().running.unwrap())
                .sum::<f64>()
                / 5.0;
            let vo2_bike = days
                .iter()
                .map(|d| d.vo2_max.as_ref().unwrap().cycling.unwrap())
                .sum::<f64>()
                / 5.0;
            means.push((hrv, rhr, vo2_run, vo2_bike));
        }
        for pair in means.windows(2) {
            assert!(pair[0].0 > pair[1].0 + 1.3);
            assert!(pair[0].1 <= pair[1].1);
            assert!(pair[0].2 > pair[1].2 + 0.5);
            assert!(pair[0].3 > pair[1].3 + 0.6);
        }
        assert!(means[0].1 < means[5].1);
    }
}
