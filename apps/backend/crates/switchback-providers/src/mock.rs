//! Deterministic in-memory [`HealthDataProvider`] for local dev, demos, and tests.
//!
//! Generates 42 days of realistic multi-sport endurance athlete data anchored to the
//! injected [`Clock`] (or requested `end_date`) featuring:
//! - Running, cycling, swimming, and strength sessions.
//! - Balanced baseline weeks followed by a 7-day load ramp (ACWR climb).
//! - Clear HRV dip, shortened sleep, lower Body Battery, higher stress, and elevated
//!   RHR across the final 3 days so Switchback naturally triggers an overtraining
//!   adjustment proposal.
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
        let anchor = self.clock.now_utc().date_naive();
        let activities = self.build_dataset(anchor - Duration::days(90), anchor);
        let activity = activities
            .into_iter()
            .find(|act| act.provider_activity_id == activity_id || act.id.as_str() == activity_id)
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
        let anchor = self.clock.now_utc().date_naive();
        let matched = self
            .build_dataset(anchor - Duration::days(90), anchor)
            .into_iter()
            .find(|act| act.provider_activity_id == activity_id || act.id.as_str() == activity_id);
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

fn build_wellness_day(
    date: NaiveDate,
    days_ago: i64,
    total_daily_tss: f64,
    now: chrono::DateTime<Utc>,
) -> DailyWellness {
    let phase = date.num_days_from_ce().rem_euclid(5);
    let profile = build_wellness_profile(days_ago, phase);
    let vo2_run = if days_ago > 20 { 53.0 } else { 53.4 };
    let vo2_bike = if days_ago > 20 { 54.8 } else { 55.1 };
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
            weekly_avg_ms: Some(if profile.fatigued { 53.4 } else { 59.6 }),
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
    let specs = specs_for_weekday(date.weekday(), overreaching_week);
    specs
        .into_iter()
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

/// Builds a valid uncompressed (STORE) single-file ZIP archive without external zip crates.
fn build_minimal_stored_zip(filename: &str, payload: &[u8]) -> Vec<u8> {
    let name_bytes = filename.as_bytes();
    let name_len = u16::try_from(name_bytes.len()).unwrap_or(u16::MAX);
    let data_len = u32::try_from(payload.len()).unwrap_or(u32::MAX);
    let crc = crc32_ieee(payload);

    let mut out = Vec::with_capacity(98 + name_bytes.len() * 2 + payload.len());
    // Local file header
    out.extend_from_slice(b"PK\x03\x04");
    out.extend_from_slice(&20_u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0_u16.to_le_bytes()); // flags
    out.extend_from_slice(&0_u16.to_le_bytes()); // compression = STORE
    out.extend_from_slice(&0_u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0_u16.to_le_bytes()); // mod date
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
    out.extend_from_slice(&name_bytes[..usize::from(name_len)]);
    out.extend_from_slice(payload);

    let cd_offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
    // Central directory header
    out.extend_from_slice(b"PK\x01\x02");
    out.extend_from_slice(&20_u16.to_le_bytes()); // version made by
    out.extend_from_slice(&20_u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0_u16.to_le_bytes()); // flags
    out.extend_from_slice(&0_u16.to_le_bytes()); // compression = STORE
    out.extend_from_slice(&0_u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0_u16.to_le_bytes()); // mod date
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
    out.extend_from_slice(&0_u16.to_le_bytes()); // comment len
    out.extend_from_slice(&0_u16.to_le_bytes()); // disk start
    out.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
    out.extend_from_slice(&0_u32.to_le_bytes()); // external attrs
    out.extend_from_slice(&0_u32.to_le_bytes()); // local header offset
    out.extend_from_slice(&name_bytes[..usize::from(name_len)]);

    let cd_size = u32::try_from(out.len())
        .unwrap_or(u32::MAX)
        .saturating_sub(cd_offset);
    // End of central directory record
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Number of 1 Hz telemetry records emitted by [`build_minimal_mock_fit`].
const MOCK_FIT_RECORD_COUNT: u32 = 10;

/// Unix timestamp of the ANT FIT epoch (`1989-12-31T00:00:00Z`).
const FIT_EPOCH_UNIX_SECS: i64 = 631_065_600;

use switchback_engine::fit_crc16;

const fn fit_sport_enum(sport: SportCategory) -> u8 {
    match sport {
        SportCategory::Running => 1,
        SportCategory::Cycling => 2,
        SportCategory::Swimming => 5,
        SportCategory::Triathlon => 18,
        SportCategory::Strength => 10,
        SportCategory::Other => 0,
    }
}

struct FitSessionSpec {
    fit_start: u32,
    sport: SportCategory,
    record_count: u32,
    avg_hr: u8,
    avg_power: Option<u16>,
}

fn append_fit_file_id(data: &mut Vec<u8>, fit_start: u32) {
    // Definition local 0: FileId (mesg_num 0)
    data.extend_from_slice(&[0x40, 0x00, 0x00]);
    data.extend_from_slice(&0_u16.to_le_bytes());
    data.push(5); // 5 fields
    data.extend_from_slice(&[0, 1, 0x00]); // type (enum): 4 = activity
    data.extend_from_slice(&[1, 2, 0x84]); // manufacturer (uint16): 1 = garmin
    data.extend_from_slice(&[2, 2, 0x84]); // product (uint16)
    data.extend_from_slice(&[3, 4, 0x8C]); // serial_number (uint32z)
    data.extend_from_slice(&[4, 4, 0x86]); // time_created (uint32)

    // Data local 0: FileId
    data.push(0x00);
    data.push(4);
    data.extend_from_slice(&1_u16.to_le_bytes());
    data.extend_from_slice(&3_943_u16.to_le_bytes());
    data.extend_from_slice(&100_001_u32.to_le_bytes());
    data.extend_from_slice(&fit_start.to_le_bytes());
}

fn append_fit_session(data: &mut Vec<u8>, spec: &FitSessionSpec) {
    // Definition local 1: Session (mesg_num 18)
    data.extend_from_slice(&[0x41, 0x00, 0x00]);
    data.extend_from_slice(&18_u16.to_le_bytes());
    data.push(6); // 6 fields
    data.extend_from_slice(&[5, 1, 0x00]); // sport (enum)
    data.extend_from_slice(&[2, 4, 0x86]); // start_time (uint32)
    data.extend_from_slice(&[7, 4, 0x86]); // total_elapsed_time (uint32, scale 1000)
    data.extend_from_slice(&[9, 4, 0x86]); // total_distance (uint32, scale 100)
    data.extend_from_slice(&[16, 1, 0x02]); // avg_heart_rate (uint8)
    data.extend_from_slice(&[20, 2, 0x84]); // avg_power (uint16)

    // Data local 1: Session
    data.push(0x01);
    data.push(fit_sport_enum(spec.sport));
    data.extend_from_slice(&spec.fit_start.to_le_bytes());
    data.extend_from_slice(&spec.record_count.saturating_mul(1_000).to_le_bytes());
    data.extend_from_slice(&spec.record_count.saturating_mul(350).to_le_bytes());
    data.push(spec.avg_hr);
    data.extend_from_slice(&spec.avg_power.unwrap_or(u16::MAX).to_le_bytes());
}

fn append_fit_lap(data: &mut Vec<u8>, fit_start: u32, record_count: u32, avg_hr: u8) {
    // Definition local 2: Lap (mesg_num 19)
    data.extend_from_slice(&[0x42, 0x00, 0x00]);
    data.extend_from_slice(&19_u16.to_le_bytes());
    data.push(3); // 3 fields
    data.extend_from_slice(&[2, 4, 0x86]); // start_time (uint32)
    data.extend_from_slice(&[7, 4, 0x86]); // total_elapsed_time (uint32, scale 1000)
    data.extend_from_slice(&[15, 1, 0x02]); // avg_heart_rate (uint8)

    // Data local 2: Lap
    data.push(0x02);
    data.extend_from_slice(&fit_start.to_le_bytes());
    data.extend_from_slice(&record_count.saturating_mul(1_000).to_le_bytes());
    data.push(avg_hr);
}

fn append_fit_records(
    data: &mut Vec<u8>,
    fit_start: u32,
    record_count: u32,
    avg_hr: u8,
    avg_power: Option<u16>,
) {
    // Definition local 3: Record (mesg_num 20)
    data.extend_from_slice(&[0x43, 0x00, 0x00]);
    data.extend_from_slice(&20_u16.to_le_bytes());
    data.push(6); // 6 fields
    data.extend_from_slice(&[253, 4, 0x86]); // timestamp (uint32)
    data.extend_from_slice(&[3, 1, 0x02]); // heart_rate (uint8)
    data.extend_from_slice(&[7, 2, 0x84]); // power (uint16)
    data.extend_from_slice(&[4, 1, 0x02]); // cadence (uint8)
    data.extend_from_slice(&[6, 2, 0x84]); // speed (uint16, scale 1000)
    data.extend_from_slice(&[2, 2, 0x84]); // altitude (uint16, scale 5, offset 500)

    for offset in 0..record_count {
        let step = u8::try_from(offset).unwrap_or(u8::MAX);
        let hr = avg_hr.saturating_sub(4).saturating_add(step % 8);
        let power = avg_power.map_or(u16::MAX, |p| {
            p.saturating_sub(15).saturating_add(u16::from(step) * 5)
        });
        let cadence = 88_u8.saturating_add(step % 4);
        let speed_mm_per_s = 3_500_u16.saturating_add(u16::from(step) * 40);
        let altitude_raw = 10_750_u16.saturating_add(u16::from(step) * 5);

        data.push(0x03);
        data.extend_from_slice(&fit_start.saturating_add(offset).to_le_bytes());
        data.push(hr);
        data.extend_from_slice(&power.to_le_bytes());
        data.push(cadence);
        data.extend_from_slice(&speed_mm_per_s.to_le_bytes());
        data.extend_from_slice(&altitude_raw.to_le_bytes());
    }
}

/// Builds a valid minimal binary `.FIT` file (14-byte header + `FileId`, `Session`, `Lap`, and
/// `Record` messages + ANT FIT SDK CRC-16).
fn build_minimal_mock_fit(
    start_time: chrono::DateTime<Utc>,
    sport: SportCategory,
    avg_hr: u8,
    avg_power: Option<u16>,
) -> Vec<u8> {
    let fit_start =
        u32::try_from((start_time.timestamp() - FIT_EPOCH_UNIX_SECS).max(0)).unwrap_or(u32::MAX);
    let session = FitSessionSpec {
        fit_start,
        sport,
        record_count: MOCK_FIT_RECORD_COUNT,
        avg_hr,
        avg_power,
    };
    let mut data = Vec::with_capacity(256);
    append_fit_file_id(&mut data, fit_start);
    append_fit_session(&mut data, &session);
    append_fit_lap(&mut data, fit_start, MOCK_FIT_RECORD_COUNT, avg_hr);
    append_fit_records(
        &mut data,
        fit_start,
        MOCK_FIT_RECORD_COUNT,
        avg_hr,
        avg_power,
    );

    let data_len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let mut header = Vec::with_capacity(14);
    header.extend_from_slice(&[14, 0x20, 0x00, 0x08]);
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(b".FIT");
    let header_crc = fit_crc16(&header);
    header.extend_from_slice(&header_crc.to_le_bytes());

    let file_crc = fit_crc16(&data);
    let mut fit = Vec::with_capacity(header.len() + data.len() + 2);
    fit.extend_from_slice(&header);
    fit.extend_from_slice(&data);
    fit.extend_from_slice(&file_crc.to_le_bytes());
    fit
}

#[cfg(test)]
mod tests {
    use super::*;
    use switchback_domain::FixedClock;
    use switchback_engine::{
        FitImportContext, default_hr_zones, extract_single_fit_from_zip, parse_fit_or_zip,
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
}
