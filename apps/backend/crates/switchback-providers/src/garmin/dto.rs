//! Permissive Garmin Connect Personal API DTOs (`#[serde(default)]`).
//!
//! Garmin's Swagger documentation is portal-gated and payload fields vary by device
//! model. Every struct uses `#[serde(default)]`, optional fields, and ignores unknown
//! fields cleanly (preserving vendor `camelCase` strictly inside this module).

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer};
use serde_json::Value;
use switchback_domain::{
    Activity, ActivityId, ActivitySource, AdherenceStatus, BodyBatterySummary, HrZone, HrvStatus,
    HrvSummary, SleepSummary, Spo2Summary, SportCategory, StressSummary, TssSource,
};

use crate::traits::{
    ActivityDetail, ActivityTypeInfo, ActivityWorkoutSummary, ProviderProfileSettings,
};

/// Permissive integer deserializer accepting JSON integers, finite floats (rounded),
/// numeric strings, `null`, or unexpected vendor field shapes (falling back to `None`).
fn de_opt_i64<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<Value>::deserialize(deserializer)?;
    Ok(raw.and_then(|v| value_to_i64(&v)))
}

/// Permissive finite `f64` deserializer accepting JSON numbers, numeric strings, `null`,
/// or unexpected vendor field shapes (falling back to `None`).
fn de_opt_f64<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<Value>::deserialize(deserializer)?;
    Ok(raw.and_then(|v| value_to_f64(&v)))
}

/// Permissive `Vec<T>` deserializer accepting JSON arrays or `null` (empty vec),
/// while skipping `null` or malformed elements instead of failing the entire payload.
fn de_vec_or_null<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = Option::<Value>::deserialize(deserializer)?;
    match raw {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(decode_vec_items(items)),
        Some(_) => Err(serde::de::Error::custom("expected JSON array or null")),
    }
}

/// Permissive nested struct deserializer returning `None` for `null` or unexpected JSON shapes.
fn de_opt_lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = Option::<Value>::deserialize(deserializer)?;
    Ok(match raw {
        None | Some(Value::Null) => None,
        Some(other) => serde_json::from_value::<T>(other).ok(),
    })
}

fn value_to_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(num) => num
            .as_i64()
            .or_else(|| num.as_u64().and_then(|u| i64::try_from(u).ok()))
            .or_else(|| opt_f64_to_i64(num.as_f64())),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            trimmed
                .parse::<i64>()
                .ok()
                .or_else(|| opt_f64_to_i64(trimmed.parse::<f64>().ok()))
        }
        _ => None,
    }
}

fn value_to_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(num) => num.as_f64().filter(|f| f.is_finite()),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            trimmed.parse::<f64>().ok().filter(|f| f.is_finite())
        }
        _ => None,
    }
}

/// Permissive list envelope accepting a bare JSON array, `null`, an empty object `{}`,
/// or an object wrapping the array under common Garmin collection keys.
#[derive(Debug, Clone)]
pub struct GarminListResponse<T> {
    /// Decoded items (malformed/null items skipped cleanly).
    pub items: Vec<T>,
}

impl<T> Default for GarminListResponse<T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for GarminListResponse<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Option::<Value>::deserialize(deserializer)?;
        let items = match raw {
            Some(Value::Array(arr)) => decode_vec_items(arr),
            Some(Value::Object(mut map)) => {
                const WRAPPER_KEYS: &[&str] = &[
                    "data",
                    "items",
                    "values",
                    "summaries",
                    "activities",
                    "dailySleepSummaries",
                    "hrvSummaries",
                    "weightGoals",
                ];
                let mut extracted = Vec::new();
                for key in WRAPPER_KEYS {
                    if let Some(val) = map.remove(*key) {
                        if let Value::Array(arr) = val {
                            extracted = decode_vec_items(arr);
                        }
                        break;
                    }
                }
                extracted
            }
            _ => Vec::new(),
        };
        Ok(Self { items })
    }
}

fn decode_vec_items<T: DeserializeOwned>(items: Vec<Value>) -> Vec<T> {
    items
        .into_iter()
        .filter(|v| !v.is_null())
        .filter_map(|v| serde_json::from_value::<T>(v).ok())
        .collect()
}

/// Converts Garmin weight in **grams** to kilograms, rejecting non-finite or non-positive values.
#[must_use]
pub fn grams_to_kg(grams: f64) -> Option<f64> {
    if !grams.is_finite() || grams <= 0.0 {
        return None;
    }
    Some(grams / 1000.0)
}

/// Maps a Garmin `activityType.typeKey` string into Switchback's canonical [`SportCategory`].
#[must_use]
pub fn map_garmin_sport_category(type_key: &str) -> SportCategory {
    let key = type_key.trim().to_ascii_lowercase();
    if key.contains("run") || key.contains("jog") {
        SportCategory::Running
    } else if key.contains("cycl") || key.contains("bik") || key.contains("ride") {
        SportCategory::Cycling
    } else if key.contains("swim") {
        SportCategory::Swimming
    } else if key.contains("triathlon") || key.contains("multi_sport") || key.contains("duathlon") {
        SportCategory::Triathlon
    } else if key.contains("strength")
        || key.contains("weight")
        || key.contains("crossfit")
        || key.contains("hiit")
    {
        SportCategory::Strength
    } else {
        SportCategory::Other
    }
}

/// Maps Garmin's uppercase HRV status label into [`HrvStatus`].
#[must_use]
pub fn map_garmin_hrv_status(raw: Option<&str>) -> HrvStatus {
    match raw.map(|s| s.trim().to_ascii_uppercase()).as_deref() {
        Some("BALANCED") => HrvStatus::Balanced,
        Some("UNBALANCED") => HrvStatus::Unbalanced,
        Some("LOW") => HrvStatus::Low,
        Some("POOR") => HrvStatus::Poor,
        _ => HrvStatus::Unknown,
    }
}

/// Parses an ISO date (`YYYY-MM-DD`) leniently, returning `None` if absent or malformed.
#[must_use]
pub fn parse_garmin_date(raw: Option<&str>) -> Option<NaiveDate> {
    let text = raw?.trim();
    let date_prefix = text.get(..10).unwrap_or(text);
    NaiveDate::parse_from_str(date_prefix, "%Y-%m-%d").ok()
}

/// Parses a Garmin timestamp supplied as epoch milliseconds, RFC 3339, or naive UTC datetime.
#[must_use]
pub fn parse_garmin_timestamp(value: Option<&Value>) -> Option<DateTime<Utc>> {
    match value? {
        Value::Number(num) => {
            let raw = num.as_i64()?;
            if raw.abs() > 10_000_000_000 {
                DateTime::from_timestamp_millis(raw)
            } else {
                DateTime::from_timestamp(raw, 0)
            }
        }
        Value::String(text) => parse_timestamp_str(text),
        _ => None,
    }
}

fn parse_timestamp_str(raw: &str) -> Option<DateTime<Utc>> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.with_timezone(&Utc));
    }
    for fmt in [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Some(naive.and_utc());
        }
    }
    None
}

/// Computes a deterministic 16-hex deduplication fingerprint without external hash crates.
#[must_use]
pub fn activity_dedup_fingerprint(
    sport: SportCategory,
    start_time: DateTime<Utc>,
    duration_sec: i64,
) -> String {
    let started_min = start_time.timestamp().div_euclid(60);
    let duration_10s = duration_sec.max(0).div_euclid(10);
    let material = format!("{}|{started_min}|{duration_10s}", sport.as_str());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in material.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Response from `GET /userprofile-service/userprofile/settings`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminProfileSettingsDto {
    /// Display name if present.
    pub display_name: Option<String>,
    /// Measurement system preference (e.g., `"metric"`).
    pub measurement_system: Option<String>,
    /// Preferred timezone ID.
    pub time_zone: Option<String>,
    /// First day of week setting.
    pub first_day_of_week: Option<Value>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl From<GarminProfileSettingsDto> for ProviderProfileSettings {
    fn from(dto: GarminProfileSettingsDto) -> Self {
        let first_day_of_week = dto.first_day_of_week.and_then(|v| match v {
            Value::String(s) => Some(s),
            Value::Object(map) => map
                .get("possibleEndDay")
                .or_else(|| map.get("name"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            _ => None,
        });
        Self {
            display_name: dto.display_name,
            measurement_system: dto.measurement_system,
            timezone: dto.time_zone,
            first_day_of_week,
        }
    }
}

/// Nested sleep score container (`sleepScores.overall.value`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GarminSleepScoresDto {
    /// Overall sleep score entry.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub overall: Option<GarminScoreValueDto>,
}

/// Score numeric wrapper.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GarminScoreValueDto {
    /// Integer score value.
    #[serde(deserialize_with = "de_opt_i64")]
    pub value: Option<i64>,
}

/// Response from sleep endpoints (`dailySleep` or elements of `dailySleepSummariesByDate`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminSleepDayDto {
    /// Calendar date string (`YYYY-MM-DD`).
    #[serde(alias = "date")]
    pub calendar_date: Option<String>,
    /// Optional nested `dailySleepDTO` wrapper used by some Garmin sleep endpoints.
    #[serde(rename = "dailySleepDTO", deserialize_with = "de_opt_lenient")]
    pub daily_sleep_dto: Option<Box<GarminSleepDayDto>>,
    /// Total sleep duration (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub sleep_time_seconds: Option<i64>,
    /// Deep sleep duration (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub deep_sleep_seconds: Option<i64>,
    /// Light sleep duration (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub light_sleep_seconds: Option<i64>,
    /// REM sleep duration (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub rem_sleep_seconds: Option<i64>,
    /// Awake duration (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub awake_sleep_seconds: Option<i64>,
    /// Direct sleep score fallback.
    #[serde(deserialize_with = "de_opt_i64")]
    pub sleep_score: Option<i64>,
    /// Nested sleep scores object.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub sleep_scores: Option<GarminSleepScoresDto>,
    /// Sleep efficiency percentage.
    #[serde(deserialize_with = "de_opt_f64")]
    pub sleep_efficiency: Option<f64>,
    /// Sleep start timestamp (GMT millis or ISO string).
    #[serde(rename = "sleepStartTimestampGMT")]
    pub sleep_start_timestamp_gmt: Option<Value>,
    /// Sleep end timestamp (GMT millis or ISO string).
    #[serde(rename = "sleepEndTimestampGMT")]
    pub sleep_end_timestamp_gmt: Option<Value>,
    /// Resting HR sometimes bundled with single-day sleep payload.
    #[serde(deserialize_with = "de_opt_i64")]
    pub resting_heart_rate: Option<i64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminSleepDayDto {
    /// Flattens an outer `dailySleepDTO` wrapper when present.
    #[must_use]
    pub fn effective(&self) -> &Self {
        self.daily_sleep_dto.as_deref().unwrap_or(self)
    }

    /// Converts this DTO into the canonical [`SleepSummary`].
    #[must_use]
    pub fn to_summary(&self) -> SleepSummary {
        let src = self.effective();
        let score = src
            .sleep_scores
            .as_ref()
            .and_then(|scores| scores.overall.as_ref())
            .and_then(|overall| overall.value)
            .or_else(|| {
                self.sleep_scores
                    .as_ref()
                    .and_then(|scores| scores.overall.as_ref())
                    .and_then(|overall| overall.value)
            })
            .or(src.sleep_score);
        SleepSummary {
            duration_sec: src.sleep_time_seconds,
            deep_sec: src.deep_sleep_seconds,
            light_sec: src.light_sleep_seconds,
            rem_sec: src.rem_sleep_seconds,
            awake_sec: src.awake_sleep_seconds,
            score,
            efficiency_pct: src.sleep_efficiency,
            start_at: parse_garmin_timestamp(src.sleep_start_timestamp_gmt.as_ref()),
            end_at: parse_garmin_timestamp(src.sleep_end_timestamp_gmt.as_ref()),
        }
    }
}

/// HRV baseline sub-object.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminHrvBaselineDto {
    /// Lower edge of balanced baseline (ms).
    #[serde(deserialize_with = "de_opt_f64")]
    pub balanced_low: Option<f64>,
    /// Upper edge of balanced baseline (ms).
    #[serde(deserialize_with = "de_opt_f64")]
    pub balanced_upper: Option<f64>,
}

/// Single-day HRV summary item.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminHrvSummaryItemDto {
    /// Calendar date string (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Weekly average HRV (ms).
    #[serde(deserialize_with = "de_opt_f64")]
    pub weekly_avg: Option<f64>,
    /// Last night average HRV (ms).
    #[serde(deserialize_with = "de_opt_f64")]
    pub last_night_avg: Option<f64>,
    /// Peak 5-minute HRV (ms).
    #[serde(rename = "lastNight5MinHigh", deserialize_with = "de_opt_f64")]
    pub last_night_5min_high: Option<f64>,
    /// Baseline window.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub baseline: Option<GarminHrvBaselineDto>,
    /// Status string (e.g., `"BALANCED"`).
    pub status: Option<String>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminHrvSummaryItemDto {
    /// Converts this item into canonical [`HrvSummary`].
    #[must_use]
    pub fn to_summary(&self) -> HrvSummary {
        HrvSummary {
            weekly_avg_ms: self.weekly_avg,
            last_night_avg_ms: self.last_night_avg,
            last_night_5min_high_ms: self.last_night_5min_high,
            baseline_low_ms: self.baseline.as_ref().and_then(|b| b.balanced_low),
            baseline_high_ms: self.baseline.as_ref().and_then(|b| b.balanced_upper),
            status: map_garmin_hrv_status(self.status.as_deref()),
        }
    }
}

/// Response from `GET /hrv-service/hrv/{calendarDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminHrvDayDto {
    /// Summary object for the day.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub hrv_summary: Option<GarminHrvSummaryItemDto>,
    /// Overnight HRV readings array (opaque for forward compatibility).
    #[serde(deserialize_with = "de_vec_or_null")]
    pub hrv_readings: Vec<Value>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Response from `GET /hrv-service/hrv/daily/{startDate}/{endDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminHrvRangeDto {
    /// Daily HRV summary entries.
    #[serde(deserialize_with = "de_vec_or_null")]
    pub hrv_summaries: Vec<GarminHrvSummaryItemDto>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Item returned by `GET /wellness-service/wellness/bodyBattery/reports/daily`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminBodyBatteryDayDto {
    /// Calendar date (`YYYY-MM-DD`).
    #[serde(alias = "calendarDate")]
    pub date: Option<String>,
    /// Total charged points.
    #[serde(deserialize_with = "de_opt_i64")]
    pub charged: Option<i64>,
    /// Total drained points.
    #[serde(deserialize_with = "de_opt_i64")]
    pub drained: Option<i64>,
    /// Highest level (often morning peak).
    #[serde(deserialize_with = "de_opt_i64")]
    pub body_battery_highest_value: Option<i64>,
    /// Lowest level.
    #[serde(deserialize_with = "de_opt_i64")]
    pub body_battery_lowest_value: Option<i64>,
    /// Most recent level.
    #[serde(deserialize_with = "de_opt_i64")]
    pub body_battery_most_recent_value: Option<i64>,
    /// Raw `[timestamp_ms, level]` sample pairs.
    #[serde(deserialize_with = "de_vec_or_null")]
    pub body_battery_values_array: Vec<Value>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminBodyBatteryDayDto {
    /// Converts this DTO into canonical [`BodyBatterySummary`], deriving bounds from samples if needed.
    #[must_use]
    pub fn to_summary(&self) -> BodyBatterySummary {
        let levels: Vec<i64> = self
            .body_battery_values_array
            .iter()
            .filter_map(|entry| value_to_i64(entry.as_array()?.get(1)?))
            .collect();
        let morning_high = self
            .body_battery_highest_value
            .or_else(|| levels.iter().copied().max());
        let evening_low = self
            .body_battery_lowest_value
            .or_else(|| levels.iter().copied().min());
        let current = self
            .body_battery_most_recent_value
            .or_else(|| levels.last().copied());
        BodyBatterySummary {
            charged: self.charged,
            drained: self.drained,
            morning_high,
            evening_low,
            current,
        }
    }
}

/// Nested `values` block returned by `GET /usersummary-service/stats/stress/daily/{start}/{end}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminStressValuesDto {
    /// Overall average stress level (`0..=100`).
    #[serde(alias = "avgStressLevel", deserialize_with = "de_opt_i64")]
    pub overall_stress_level: Option<i64>,
    /// Maximum stress level (`0..=100`).
    #[serde(deserialize_with = "de_opt_i64")]
    pub max_stress_level: Option<i64>,
    /// Time in rest stress zone (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub rest_stress_duration: Option<i64>,
    /// Time in low stress zone (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub low_stress_duration: Option<i64>,
    /// Time in medium stress zone (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub medium_stress_duration: Option<i64>,
    /// Time in high stress zone (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub high_stress_duration: Option<i64>,
}

/// Item returned by `GET /usersummary-service/stats/stress/daily/{startDate}/{endDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminStressDayDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Optional nested `values` block used by Garmin's daily stats endpoints.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub values: Option<GarminStressValuesDto>,
    /// Overall average stress level (`0..=100`).
    #[serde(alias = "avgStressLevel", deserialize_with = "de_opt_i64")]
    pub overall_stress_level: Option<i64>,
    /// Maximum stress level (`0..=100`).
    #[serde(deserialize_with = "de_opt_i64")]
    pub max_stress_level: Option<i64>,
    /// Time in rest stress zone (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub rest_stress_duration: Option<i64>,
    /// Time in low stress zone (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub low_stress_duration: Option<i64>,
    /// Time in medium stress zone (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub medium_stress_duration: Option<i64>,
    /// Time in high stress zone (seconds).
    #[serde(deserialize_with = "de_opt_i64")]
    pub high_stress_duration: Option<i64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminStressDayDto {
    /// Converts this DTO into canonical [`StressSummary`], preferring flat fields and falling back to nested `values`.
    #[must_use]
    pub fn to_summary(&self) -> StressSummary {
        let nested = self.values.as_ref();
        StressSummary {
            avg_level: self
                .overall_stress_level
                .or_else(|| nested.and_then(|v| v.overall_stress_level)),
            max_level: self
                .max_stress_level
                .or_else(|| nested.and_then(|v| v.max_stress_level)),
            rest_sec: self
                .rest_stress_duration
                .or_else(|| nested.and_then(|v| v.rest_stress_duration)),
            low_sec: self
                .low_stress_duration
                .or_else(|| nested.and_then(|v| v.low_stress_duration)),
            medium_sec: self
                .medium_stress_duration
                .or_else(|| nested.and_then(|v| v.medium_stress_duration)),
            high_sec: self
                .high_stress_duration
                .or_else(|| nested.and_then(|v| v.high_stress_duration)),
        }
    }
}

/// Item returned by `GET /usersummary-service/stats/steps/daily/{startDate}/{endDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminStepsDayDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Total daily steps.
    #[serde(deserialize_with = "de_opt_i64")]
    pub total_steps: Option<i64>,
    /// Configured step goal.
    #[serde(deserialize_with = "de_opt_i64")]
    pub step_goal: Option<i64>,
    /// Distance (meters).
    #[serde(deserialize_with = "de_opt_f64")]
    pub total_distance: Option<f64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Item returned by `GET /usersummary-service/stats/hydration/daily/{startDate}/{endDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminHydrationDayDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Daily fluid intake in milliliters.
    #[serde(
        alias = "valueInMl",
        alias = "valueInML",
        alias = "valueInMilliliters",
        deserialize_with = "de_opt_i64"
    )]
    pub value_in_ml: Option<i64>,
    /// Daily goal in milliliters.
    #[serde(
        alias = "goalInMl",
        alias = "goalInML",
        alias = "goalInMilliliters",
        deserialize_with = "de_opt_i64"
    )]
    pub goal_in_ml: Option<i64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Response from `GET /wellness-service/wellness/dailyHeartRate`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminDailyHrDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Resting heart rate (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub resting_heart_rate: Option<i64>,
    /// Maximum heart rate (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub max_heart_rate: Option<i64>,
    /// Minimum heart rate (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub min_heart_rate: Option<i64>,
    /// 7-day rolling resting heart rate average (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub last_seven_days_avg_resting_heart_rate: Option<i64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Response from `GET /wellness-service/wellness/daily/spo2acclimation/{calendarDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminSpo2Dto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Average `SpO2` percentage.
    #[serde(
        rename = "averageSpO2",
        alias = "averageSpo2",
        deserialize_with = "de_opt_f64"
    )]
    pub average_spo2: Option<f64>,
    /// Lowest `SpO2` percentage.
    #[serde(
        rename = "lowestSpO2",
        alias = "lowestSpo2",
        deserialize_with = "de_opt_f64"
    )]
    pub lowest_spo2: Option<f64>,
    /// Latest `SpO2` percentage.
    #[serde(
        rename = "latestSpO2",
        alias = "latestSpo2",
        deserialize_with = "de_opt_f64"
    )]
    pub latest_spo2: Option<f64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminSpo2Dto {
    /// Converts this DTO into canonical [`Spo2Summary`].
    #[must_use]
    pub const fn to_summary(&self) -> Spo2Summary {
        Spo2Summary {
            avg_pct: self.average_spo2,
            lowest_pct: self.lowest_spo2,
            latest_pct: self.latest_spo2,
        }
    }
}

/// Single day entry inside `GET /usersummary-service/v2/dailysummaries` (`{ data: [...] }`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminDailySummaryV2ItemDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Resting heart rate (bpm).
    #[serde(
        alias = "restingHeartRateInBeatsPerMinute",
        deserialize_with = "de_opt_i64"
    )]
    pub resting_heart_rate: Option<i64>,
    /// Total step count.
    #[serde(deserialize_with = "de_opt_i64")]
    pub total_steps: Option<i64>,
    /// Active kilocalories burned.
    #[serde(deserialize_with = "de_opt_i64")]
    pub active_kilocalories: Option<i64>,
    /// Average stress level (`0..=100`).
    #[serde(deserialize_with = "de_opt_i64")]
    pub average_stress_level: Option<i64>,
    /// Max stress level (`0..=100`).
    #[serde(deserialize_with = "de_opt_i64")]
    pub max_stress_level: Option<i64>,
    /// Average `SpO2` percentage.
    #[serde(deserialize_with = "de_opt_f64")]
    pub average_spo2: Option<f64>,
    /// Lowest `SpO2` percentage.
    #[serde(deserialize_with = "de_opt_f64")]
    pub lowest_spo2: Option<f64>,
    /// Body Battery charged value.
    #[serde(deserialize_with = "de_opt_i64")]
    pub body_battery_charged_value: Option<i64>,
    /// Body Battery drained value.
    #[serde(deserialize_with = "de_opt_i64")]
    pub body_battery_drained_value: Option<i64>,
    /// Body Battery highest value.
    #[serde(deserialize_with = "de_opt_i64")]
    pub body_battery_highest_value: Option<i64>,
    /// Body Battery lowest value.
    #[serde(deserialize_with = "de_opt_i64")]
    pub body_battery_lowest_value: Option<i64>,
    /// Body Battery most recent value.
    #[serde(deserialize_with = "de_opt_i64")]
    pub body_battery_most_recent_value: Option<i64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Response wrapper from `GET /usersummary-service/v2/dailysummaries`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GarminDailySummariesV2Dto {
    /// Daily summary items (Garmin wraps even single-day responses inside `data`).
    #[serde(deserialize_with = "de_vec_or_null")]
    pub data: Vec<GarminDailySummaryV2ItemDto>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Individual weight entry (reported in **grams** by Garmin).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminWeightEntryDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Weight in **grams**.
    #[serde(deserialize_with = "de_opt_f64")]
    pub weight: Option<f64>,
    /// Optional body mass index.
    #[serde(deserialize_with = "de_opt_f64")]
    pub bmi: Option<f64>,
    /// Optional body fat percentage.
    #[serde(deserialize_with = "de_opt_f64")]
    pub body_fat: Option<f64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Daily weight summary group inside `weight/range`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminDailyWeightSummaryDto {
    /// Summary date (`YYYY-MM-DD`).
    pub summary_date: Option<String>,
    /// Latest weight summary for the day.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub latest_weight: Option<GarminWeightEntryDto>,
    /// All weight measurements recorded on the day.
    #[serde(deserialize_with = "de_vec_or_null")]
    pub all_weight_metrics: Vec<GarminWeightEntryDto>,
}

/// Response from `GET /weight-service/weight/range/{startDate}/{endDate}?includeAll=true`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminWeightRangeDto {
    /// Grouped daily weight summaries.
    #[serde(deserialize_with = "de_vec_or_null")]
    pub daily_weight_summaries: Vec<GarminDailyWeightSummaryDto>,
    /// Flat list of weight entries used by some Garmin API versions.
    #[serde(deserialize_with = "de_vec_or_null")]
    pub date_weight_list: Vec<GarminWeightEntryDto>,
    /// Aggregate average across the requested range.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub total_average: Option<GarminWeightEntryDto>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminWeightRangeDto {
    /// Extracts daily weights converted from **grams** to kilograms.
    #[must_use]
    pub fn daily_weights_kg(&self) -> BTreeMap<NaiveDate, f64> {
        let mut out = BTreeMap::new();
        for summary in &self.daily_weight_summaries {
            let date = parse_garmin_date(
                summary
                    .summary_date
                    .as_deref()
                    .or_else(|| summary.latest_weight.as_ref()?.calendar_date.as_deref()),
            );
            let grams = summary
                .latest_weight
                .as_ref()
                .and_then(|w| w.weight)
                .or_else(|| summary.all_weight_metrics.last().and_then(|w| w.weight));
            if let (Some(day), Some(kg)) = (date, grams.and_then(grams_to_kg)) {
                out.insert(day, kg);
            }
        }
        for entry in &self.date_weight_list {
            if let (Some(day), Some(kg)) = (
                parse_garmin_date(entry.calendar_date.as_deref()),
                entry.weight.and_then(grams_to_kg),
            ) {
                out.insert(day, kg);
            }
        }
        out
    }

    /// Returns the most recent weight in kilograms, falling back to `total_average`.
    #[must_use]
    pub fn latest_weight_kg(&self) -> Option<f64> {
        self.daily_weights_kg()
            .into_iter()
            .next_back()
            .map(|(_, kg)| kg)
            .or_else(|| {
                self.total_average
                    .as_ref()
                    .and_then(|avg| avg.weight)
                    .and_then(grams_to_kg)
            })
    }
}

/// Response from `GET /goal-service/goal/user/effective/weightgoal/{startDate}/{endDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminWeightGoalDto {
    /// Effective start date.
    pub effective_date: Option<String>,
    /// Goal weight in **grams** (or kg if upstream already normalized — see [`Self::goal_weight_kg`]).
    #[serde(
        alias = "userGoalWeight",
        alias = "value",
        deserialize_with = "de_opt_f64"
    )]
    pub goal_weight: Option<f64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminWeightGoalDto {
    /// Returns the weight goal converted from grams to kilograms when reported in grams.
    #[must_use]
    pub fn goal_weight_kg(&self) -> Option<f64> {
        let raw = self.goal_weight?;
        if !raw.is_finite() || raw <= 0.0 {
            return None;
        }
        if raw > 500.0 {
            grams_to_kg(raw)
        } else {
            Some(raw)
        }
    }
}

/// Nested sport-specific VO2 max reading.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminVo2MetricDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Sport name (`"RUNNING"`, `"CYCLING"`, etc.).
    pub sport: Option<String>,
    /// Exact floating-point VO2 max value (preferred over rounded `vo2MaxValue`).
    #[serde(deserialize_with = "de_opt_f64")]
    pub vo2_max_precise_value: Option<f64>,
    /// Potentially rounded integer/float VO2 max value.
    #[serde(deserialize_with = "de_opt_f64")]
    pub vo2_max_value: Option<f64>,
    /// Optional fitness age bundled with VO2 max.
    #[serde(deserialize_with = "de_opt_f64")]
    pub fitness_age: Option<f64>,
}

impl GarminVo2MetricDto {
    /// Prefers `vo2MaxPreciseValue` over rounded `vo2MaxValue`.
    #[must_use]
    pub const fn value(&self) -> Option<f64> {
        if self.vo2_max_precise_value.is_some() {
            self.vo2_max_precise_value
        } else {
            self.vo2_max_value
        }
    }
}

/// Item returned by `GET /metrics-service/metrics/maxmet/daily/{startDate}/{endDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminVo2MaxDayDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Generic (often running) VO2 max metric.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub generic: Option<GarminVo2MetricDto>,
    /// Running VO2 max metric.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub running: Option<GarminVo2MetricDto>,
    /// Cycling VO2 max metric.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub cycling: Option<GarminVo2MetricDto>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminVo2MaxDayDto {
    /// Extracts the effective calendar date from the item or its nested metric blocks.
    #[must_use]
    pub fn date(&self) -> Option<NaiveDate> {
        parse_garmin_date(
            self.calendar_date
                .as_deref()
                .or_else(|| self.generic.as_ref()?.calendar_date.as_deref())
                .or_else(|| self.running.as_ref()?.calendar_date.as_deref())
                .or_else(|| self.cycling.as_ref()?.calendar_date.as_deref()),
        )
    }

    /// Extracts `(running_vo2_max, cycling_vo2_max)`.
    #[must_use]
    pub fn values(&self) -> (Option<f64>, Option<f64>) {
        let generic_sport = self
            .generic
            .as_ref()
            .and_then(|g| g.sport.as_deref())
            .map(str::to_ascii_uppercase);
        let generic_val = self.generic.as_ref().and_then(GarminVo2MetricDto::value);

        let running = self
            .running
            .as_ref()
            .and_then(GarminVo2MetricDto::value)
            .or(
                if matches!(generic_sport.as_deref(), None | Some("RUNNING" | "GENERIC")) {
                    generic_val
                } else {
                    None
                },
            );
        let cycling = self
            .cycling
            .as_ref()
            .and_then(GarminVo2MetricDto::value)
            .or(if generic_sport.as_deref() == Some("CYCLING") {
                generic_val
            } else {
                None
            });
        (running, cycling)
    }
}

/// Response from `GET /fitnessage-service/fitnessage/v2/{calendarDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminFitnessAgeDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Chronological age in years.
    #[serde(deserialize_with = "de_opt_f64")]
    pub chronological_age: Option<f64>,
    /// Estimated fitness age in years.
    #[serde(deserialize_with = "de_opt_f64")]
    pub fitness_age: Option<f64>,
    /// Achievable fitness age in years.
    #[serde(deserialize_with = "de_opt_f64")]
    pub achievable_fitness_age: Option<f64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Item returned by `GET /biometric-service/heartRateZones/v2`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminHrZoneDto {
    /// Sport scope (e.g., `"DEFAULT"`, `"RUNNING"`, `"CYCLING"`).
    pub sport: Option<String>,
    /// Training method string.
    pub training_method: Option<String>,
    /// Resting HR used to calculate zones.
    #[serde(deserialize_with = "de_opt_i64")]
    pub resting_heart_rate_used: Option<i64>,
    /// Lactate threshold HR used to calculate zones.
    #[serde(deserialize_with = "de_opt_i64")]
    pub lactate_threshold_heart_rate_used: Option<i64>,
    /// Max HR used to calculate zones.
    #[serde(deserialize_with = "de_opt_i64")]
    pub max_heart_rate_used: Option<i64>,
    /// Zone 1 lower bound (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub zone1_floor: Option<i64>,
    /// Zone 2 lower bound (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub zone2_floor: Option<i64>,
    /// Zone 3 lower bound (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub zone3_floor: Option<i64>,
    /// Zone 4 lower bound (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub zone4_floor: Option<i64>,
    /// Zone 5 lower bound (bpm).
    #[serde(deserialize_with = "de_opt_i64")]
    pub zone5_floor: Option<i64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminHrZoneDto {
    /// Converts Garmin's 5 zone floors + max HR into canonical [`HrZone`] bands.
    #[must_use]
    pub fn to_hr_zones(&self) -> Vec<HrZone> {
        let (Some(z1), Some(z2), Some(z3), Some(z4), Some(z5)) = (
            self.zone1_floor,
            self.zone2_floor,
            self.zone3_floor,
            self.zone4_floor,
            self.zone5_floor,
        ) else {
            return Vec::new();
        };
        let z5_max = self
            .max_heart_rate_used
            .unwrap_or_else(|| z5.saturating_add(15))
            .max(z5);
        vec![
            HrZone {
                zone: 1,
                label: "Recovery".to_owned(),
                min_bpm: z1,
                max_bpm: z2.saturating_sub(1).max(z1),
            },
            HrZone {
                zone: 2,
                label: "Aerobic".to_owned(),
                min_bpm: z2,
                max_bpm: z3.saturating_sub(1).max(z2),
            },
            HrZone {
                zone: 3,
                label: "Tempo".to_owned(),
                min_bpm: z3,
                max_bpm: z4.saturating_sub(1).max(z3),
            },
            HrZone {
                zone: 4,
                label: "Threshold".to_owned(),
                min_bpm: z4,
                max_bpm: z5.saturating_sub(1).max(z4),
            },
            HrZone {
                zone: 5,
                label: "VO2 Max".to_owned(),
                min_bpm: z5,
                max_bpm: z5_max,
            },
        ]
    }
}

/// Item returned by `GET /wellnessactivity-service/activity/summary/range/{startDate}/{endDate}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminWellnessActivityDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub calendar_date: Option<String>,
    /// Upstream activity type key.
    pub activity_type: Option<String>,
    /// Duration (seconds).
    #[serde(deserialize_with = "de_opt_f64")]
    pub duration: Option<f64>,
    /// Distance (meters).
    #[serde(deserialize_with = "de_opt_f64")]
    pub distance: Option<f64>,
    /// Calories burned.
    #[serde(deserialize_with = "de_opt_f64")]
    pub calories: Option<f64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Item returned by `GET /activity-service/activity/activityTypes/simple`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminActivityTypeDto {
    /// Numeric type identifier.
    #[serde(deserialize_with = "de_opt_i64")]
    pub type_id: Option<i64>,
    /// Upstream type key.
    pub type_key: Option<String>,
    /// Parent type identifier.
    #[serde(deserialize_with = "de_opt_i64")]
    pub parent_type_id: Option<i64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl From<GarminActivityTypeDto> for Option<ActivityTypeInfo> {
    fn from(dto: GarminActivityTypeDto) -> Self {
        let type_key = dto.type_key?.trim().to_owned();
        if type_key.is_empty() {
            return None;
        }
        Some(ActivityTypeInfo {
            type_id: dto.type_id,
            type_key,
            parent_type_id: dto.parent_type_id,
        })
    }
}

/// Activity type sub-object inside activity summaries and details.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminActivityTypeRefDto {
    /// Type key (e.g., `"trail_running"`).
    pub type_key: Option<String>,
    /// Numeric type ID.
    #[serde(deserialize_with = "de_opt_i64")]
    pub type_id: Option<i64>,
}

/// Permissive activity summary DTO used by search responses.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminActivitySummaryDto {
    /// Numeric Garmin activity ID.
    #[serde(deserialize_with = "de_opt_i64")]
    pub activity_id: Option<i64>,
    /// Activity display name.
    pub activity_name: Option<String>,
    /// Nested activity type descriptor.
    #[serde(deserialize_with = "de_opt_lenient")]
    pub activity_type: Option<GarminActivityTypeRefDto>,
    /// Optional description.
    pub description: Option<String>,
    /// Start timestamp in GMT.
    #[serde(rename = "startTimeGMT")]
    pub start_time_gmt: Option<Value>,
    /// Start timestamp in local time.
    pub start_time_local: Option<Value>,
    /// Duration (seconds).
    #[serde(deserialize_with = "de_opt_f64")]
    pub duration: Option<f64>,
    /// Elapsed duration (seconds).
    #[serde(deserialize_with = "de_opt_f64")]
    pub elapsed_duration: Option<f64>,
    /// Moving duration (seconds).
    #[serde(deserialize_with = "de_opt_f64")]
    pub moving_duration: Option<f64>,
    /// Distance (meters).
    #[serde(deserialize_with = "de_opt_f64")]
    pub distance: Option<f64>,
    /// Elevation gain (meters).
    #[serde(deserialize_with = "de_opt_f64")]
    pub elevation_gain: Option<f64>,
    /// Average heart rate (bpm).
    #[serde(rename = "averageHR", deserialize_with = "de_opt_f64")]
    pub average_hr: Option<f64>,
    /// Max heart rate (bpm).
    #[serde(rename = "maxHR", deserialize_with = "de_opt_f64")]
    pub max_hr: Option<f64>,
    /// Average power (W).
    #[serde(alias = "averagePower", deserialize_with = "de_opt_f64")]
    pub avg_power: Option<f64>,
    /// Normalized power (W).
    #[serde(alias = "normalizedPower", deserialize_with = "de_opt_f64")]
    pub norm_power: Option<f64>,
    /// Max power (W).
    #[serde(deserialize_with = "de_opt_f64")]
    pub max_power: Option<f64>,
    /// Average speed (m/s).
    #[serde(deserialize_with = "de_opt_f64")]
    pub average_speed: Option<f64>,
    /// Running cadence (spm).
    #[serde(deserialize_with = "de_opt_f64")]
    pub average_running_cadence_in_steps_per_minute: Option<f64>,
    /// Cycling cadence (rpm).
    #[serde(deserialize_with = "de_opt_f64")]
    pub average_biking_cadence_in_rev_per_minute: Option<f64>,
    /// Swim cadence (strokes/min).
    #[serde(deserialize_with = "de_opt_f64")]
    pub average_swim_cadence_in_strokes_per_minute: Option<f64>,
    /// Calories burned (kcal).
    #[serde(deserialize_with = "de_opt_f64")]
    pub calories: Option<f64>,
    /// Aerobic training effect.
    #[serde(deserialize_with = "de_opt_f64")]
    pub aerobic_training_effect: Option<f64>,
    /// Anaerobic training effect.
    #[serde(deserialize_with = "de_opt_f64")]
    pub anaerobic_training_effect: Option<f64>,
    /// Provider-reported training load.
    #[serde(alias = "activityTrainingLoad", deserialize_with = "de_opt_f64")]
    pub training_load: Option<f64>,
    /// Seconds in HR zone 1.
    #[serde(rename = "hrTimeInZone_1", deserialize_with = "de_opt_f64")]
    pub hr_time_in_zone_1: Option<f64>,
    /// Seconds in HR zone 2.
    #[serde(rename = "hrTimeInZone_2", deserialize_with = "de_opt_f64")]
    pub hr_time_in_zone_2: Option<f64>,
    /// Seconds in HR zone 3.
    #[serde(rename = "hrTimeInZone_3", deserialize_with = "de_opt_f64")]
    pub hr_time_in_zone_3: Option<f64>,
    /// Seconds in HR zone 4.
    #[serde(rename = "hrTimeInZone_4", deserialize_with = "de_opt_f64")]
    pub hr_time_in_zone_4: Option<f64>,
    /// Seconds in HR zone 5.
    #[serde(rename = "hrTimeInZone_5", deserialize_with = "de_opt_f64")]
    pub hr_time_in_zone_5: Option<f64>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GarminActivitySummaryDto {
    /// Converts this DTO into the canonical [`Activity`] domain struct.
    #[must_use]
    pub fn into_domain(self, now_utc: DateTime<Utc>) -> Option<Activity> {
        let numeric_id = self.activity_id?;
        if numeric_id <= 0 {
            return None;
        }
        let provider_activity_id = numeric_id.to_string();
        let doc_id =
            ActivityId::new(format!("garmin_personal_api__{provider_activity_id}")).ok()?;
        let provider_activity_type = self
            .activity_type
            .as_ref()
            .and_then(|t| t.type_key.as_deref())
            .unwrap_or("other")
            .to_owned();
        let sport_category = map_garmin_sport_category(&provider_activity_type);
        let start_time = parse_garmin_timestamp(self.start_time_gmt.as_ref())
            .or_else(|| parse_garmin_timestamp(self.start_time_local.as_ref()))
            .unwrap_or(now_utc);
        let local_date = self
            .start_time_local
            .as_ref()
            .and_then(Value::as_str)
            .and_then(|s| parse_garmin_date(Some(s)))
            .unwrap_or_else(|| start_time.date_naive());
        let duration_sec = opt_f64_to_i64(self.duration.or(self.elapsed_duration)).unwrap_or(0);
        let end_time =
            (duration_sec > 0).then(|| start_time + chrono::Duration::seconds(duration_sec));
        let (avg_pace_sec_per_km, avg_swim_pace_sec_per_100m) =
            derive_paces(sport_category, self.average_speed);
        let hr_zones_sec = collect_hr_zones(&self);
        let name = self
            .activity_name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| provider_activity_type.clone());
        let avg_cadence = self
            .average_running_cadence_in_steps_per_minute
            .or(self.average_biking_cadence_in_rev_per_minute)
            .or(self.average_swim_cadence_in_strokes_per_minute);
        let tss_source = if self.training_load.is_some() {
            TssSource::Provider
        } else {
            TssSource::Estimated
        };

        Some(Activity {
            id: doc_id,
            source: ActivitySource::GarminPersonalApi,
            provider_activity_id,
            dedup_fingerprint: activity_dedup_fingerprint(sport_category, start_time, duration_sec),
            name,
            sport_category,
            provider_activity_type,
            start_time,
            end_time,
            local_date,
            duration_sec,
            moving_time_sec: opt_f64_to_i64(self.moving_duration),
            distance_m: self.distance,
            elevation_gain_m: self.elevation_gain,
            avg_hr_bpm: opt_f64_to_i64(self.average_hr),
            max_hr_bpm: opt_f64_to_i64(self.max_hr),
            avg_power_w: opt_f64_to_i64(self.avg_power),
            normalized_power_w: opt_f64_to_i64(self.norm_power),
            max_power_w: opt_f64_to_i64(self.max_power),
            avg_pace_sec_per_km,
            avg_swim_pace_sec_per_100m,
            avg_cadence,
            calories: opt_f64_to_i64(self.calories),
            training_load: self.training_load,
            intensity_factor: None,
            tss_source,
            strength_volume_kg: None,
            strength_sets: None,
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
            created_at: now_utc,
            updated_at: now_utc,
        })
    }
}

/// Search endpoint returns either a bare JSON array or `{ "activities": [...] }`.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum GarminActivitySearchResponse {
    /// Bare array response shape.
    Array(#[serde(deserialize_with = "de_vec_or_null")] Vec<GarminActivitySummaryDto>),
    /// Wrapped object response shape.
    Wrapped {
        /// Matching activity summaries.
        #[serde(default, deserialize_with = "de_vec_or_null")]
        activities: Vec<GarminActivitySummaryDto>,
    },
}

impl GarminActivitySearchResponse {
    /// Consumes the wrapper and returns the list of activity summaries.
    #[must_use]
    pub fn into_items(self) -> Vec<GarminActivitySummaryDto> {
        match self {
            Self::Array(items) => items,
            Self::Wrapped { activities } => activities,
        }
    }
}

/// Response from `GET /activity-service/activity/{activityId}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminActivityDetailDto {
    /// Numeric activity ID.
    #[serde(deserialize_with = "de_opt_i64")]
    pub activity_id: Option<i64>,
    /// Activity name.
    pub activity_name: Option<String>,
    /// Optional activity description.
    pub description: Option<String>,
    /// Activity type metadata.
    #[serde(rename = "activityTypeDTO", deserialize_with = "de_opt_lenient")]
    pub activity_type_dto: Option<GarminActivityTypeRefDto>,
    /// Nested summary DTO returned on detail payloads.
    #[serde(rename = "summaryDTO", deserialize_with = "de_opt_lenient")]
    pub summary_dto: Option<GarminActivitySummaryDto>,
    /// Flat fallback fields when Garmin omits `summaryDTO`.
    #[serde(flatten)]
    pub flat: GarminActivitySummaryDto,
}

impl GarminActivityDetailDto {
    /// Converts this detail payload plus linked workouts into [`ActivityDetail`].
    #[must_use]
    pub fn into_detail(
        self,
        workouts: Vec<ActivityWorkoutSummary>,
        now_utc: DateTime<Utc>,
    ) -> Option<ActivityDetail> {
        let mut summary = self.summary_dto.unwrap_or(self.flat);
        if summary.activity_id.is_none() {
            summary.activity_id = self.activity_id;
        }
        if summary.activity_name.is_none() {
            summary.activity_name = self.activity_name;
        }
        if summary.activity_type.is_none() {
            summary.activity_type = self.activity_type_dto;
        }
        let aerobic_te = summary.aerobic_training_effect;
        let anaerobic_te = summary.anaerobic_training_effect;
        let description = self.description.or_else(|| summary.description.clone());
        let activity = summary.into_domain(now_utc)?;
        Some(ActivityDetail {
            activity,
            description,
            aerobic_te,
            anaerobic_te,
            workouts,
        })
    }
}

/// Item returned by `GET /activity-service/activity/{activityId}/workouts`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GarminActivityWorkoutDto {
    /// Numeric workout identifier.
    #[serde(deserialize_with = "de_opt_i64")]
    pub workout_id: Option<i64>,
    /// Workout name.
    pub workout_name: Option<String>,
    /// Description or notes.
    pub description: Option<String>,
    /// Sport type object or string.
    pub sport_type: Option<Value>,
    /// Preserved unknown vendor fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl From<GarminActivityWorkoutDto> for ActivityWorkoutSummary {
    fn from(dto: GarminActivityWorkoutDto) -> Self {
        let sport_type = dto.sport_type.and_then(|v| match v {
            Value::String(s) => Some(s),
            Value::Object(map) => map
                .get("sportTypeKey")
                .or_else(|| map.get("typeKey"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            _ => None,
        });
        Self {
            workout_id: dto.workout_id,
            name: dto.workout_name,
            description: dto.description,
            sport_type,
        }
    }
}

fn opt_f64_to_i64(value: Option<f64>) -> Option<i64> {
    let raw = value?;
    if !raw.is_finite() {
        return None;
    }
    let rounded = raw.round();
    // ALLOW: finite rounded value explicitly checked against i64 bounds below.
    #[allow(clippy::cast_possible_truncation)]
    if (-9_007_199_254_740_992.0..=9_007_199_254_740_992.0).contains(&rounded) {
        Some(rounded as i64)
    } else {
        None
    }
}

fn derive_paces(sport: SportCategory, avg_speed_mps: Option<f64>) -> (Option<f64>, Option<f64>) {
    let Some(speed) = avg_speed_mps else {
        return (None, None);
    };
    if !speed.is_finite() || speed <= 0.0 {
        return (None, None);
    }
    match sport {
        SportCategory::Running => (Some(1000.0 / speed), None),
        SportCategory::Swimming => (None, Some(100.0 / speed)),
        _ => (None, None),
    }
}

fn collect_hr_zones(summary: &GarminActivitySummaryDto) -> Vec<i64> {
    let zones = [
        summary.hr_time_in_zone_1,
        summary.hr_time_in_zone_2,
        summary.hr_time_in_zone_3,
        summary.hr_time_in_zone_4,
        summary.hr_time_in_zone_5,
    ];
    if zones.iter().all(Option::is_none) {
        return Vec::new();
    }
    zones
        .into_iter()
        .map(|z| opt_f64_to_i64(z).unwrap_or(0).max(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_grams_to_kg_converts_and_rejects_invalid_values() {
        assert!((grams_to_kg(72_400.0).unwrap() - 72.4).abs() < 1e-9);
        assert_eq!(grams_to_kg(0.0), None);
        assert_eq!(grams_to_kg(-100.0), None);
        assert_eq!(grams_to_kg(f64::NAN), None);
        assert_eq!(grams_to_kg(f64::INFINITY), None);
    }

    #[test]
    fn test_map_garmin_sport_category_handles_known_and_unknown_types() {
        assert_eq!(
            map_garmin_sport_category("trail_running"),
            SportCategory::Running
        );
        assert_eq!(
            map_garmin_sport_category("gravel_cycling"),
            SportCategory::Cycling
        );
        assert_eq!(
            map_garmin_sport_category("lap_swimming"),
            SportCategory::Swimming
        );
        assert_eq!(
            map_garmin_sport_category("triathlon"),
            SportCategory::Triathlon
        );
        assert_eq!(
            map_garmin_sport_category("strength_training"),
            SportCategory::Strength
        );
        assert_eq!(map_garmin_sport_category("curling"), SportCategory::Other);
    }

    #[test]
    fn test_sparse_sleep_and_hrv_dtos_ignore_unknown_extras() {
        let sleep: GarminSleepDayDto = serde_json::from_str(
            r#"{"dailySleepDTO":{"calendarDate":"2026-12-31","sleepTimeSeconds":21600,"unknownDeviceField":true},"sleepScores":{"overall":{"value":78}}}"#,
        )
        .unwrap();
        let summary = sleep.to_summary();
        assert_eq!(summary.duration_sec, Some(21600));
        assert_eq!(summary.score, Some(78));

        let hrv: GarminHrvDayDto = serde_json::from_str(
            r#"{"hrvSummary":{"calendarDate":"2026-12-31","lastNightAvg":48.5,"status":"LOW","extra":"ok"},"mystery":1}"#,
        )
        .unwrap();
        let summary = hrv.hrv_summary.unwrap().to_summary();
        assert_eq!(summary.status, HrvStatus::Low);
        assert_eq!(summary.last_night_avg_ms, Some(48.5));
    }

    #[test]
    fn test_activity_search_response_accepts_array_and_wrapped_object() {
        let bare: GarminActivitySearchResponse = serde_json::from_str(
            r#"[{"activityId":101,"activityName":"Tempo","activityType":{"typeKey":"running"},"duration":1800,"averageSpeed":3.5}]"#,
        )
        .unwrap();
        assert_eq!(bare.into_items().len(), 1);

        let wrapped: GarminActivitySearchResponse = serde_json::from_str(
            r#"{"activities":[{"activityId":202,"activityName":"Ride","activityType":{"typeKey":"road_biking"}}]}"#,
        )
        .unwrap();
        let items = wrapped.into_items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].activity_id, Some(202));

        let null_wrapped: GarminActivitySearchResponse =
            serde_json::from_str(r#"{"activities":null}"#).unwrap();
        assert!(null_wrapped.into_items().is_empty());
    }

    #[test]
    fn test_hr_zones_dto_builds_five_monotonic_bands() {
        let dto = GarminHrZoneDto {
            max_heart_rate_used: Some(192),
            zone1_floor: Some(96),
            zone2_floor: Some(125),
            zone3_floor: Some(146),
            zone4_floor: Some(162),
            zone5_floor: Some(176),
            ..GarminHrZoneDto::default()
        };
        let zones = dto.to_hr_zones();
        assert_eq!(zones.len(), 5);
        assert_eq!(zones[0].max_bpm, 124);
        assert_eq!(zones[4].max_bpm, 192);
    }

    #[test]
    fn test_daily_summary_v2_accepts_resting_heart_rate_alias() {
        let primary: GarminDailySummaryV2ItemDto =
            serde_json::from_str(r#"{"calendarDate":"2026-12-31","restingHeartRate":49}"#).unwrap();
        assert_eq!(primary.resting_heart_rate, Some(49));

        let alias: GarminDailySummaryV2ItemDto = serde_json::from_str(
            r#"{"calendarDate":"2026-12-31","restingHeartRateInBeatsPerMinute":52}"#,
        )
        .unwrap();
        assert_eq!(alias.resting_heart_rate, Some(52));
    }

    #[test]
    fn test_permissive_dtos_accept_floats_numeric_strings_null_arrays_and_nested_stress() {
        let hydration: GarminHydrationDayDto = serde_json::from_str(
            r#"{"calendarDate":"2026-12-10","valueInML":1750.0,"goalInML":"2400.0"}"#,
        )
        .unwrap();
        assert_eq!(hydration.value_in_ml, Some(1750));
        assert_eq!(hydration.goal_in_ml, Some(2400));

        let v2: GarminDailySummariesV2Dto = serde_json::from_str(
            r#"{"data":[{"calendarDate":"2026-12-10","restingHeartRate":51.0,"activeKilocalories":543.6,"totalSteps":"8120"}]}"#,
        )
        .unwrap();
        assert_eq!(v2.data.len(), 1);
        assert_eq!(v2.data[0].resting_heart_rate, Some(51));
        assert_eq!(v2.data[0].active_kilocalories, Some(544));
        assert_eq!(v2.data[0].total_steps, Some(8120));

        let null_v2: GarminDailySummariesV2Dto = serde_json::from_str(r#"{"data":null}"#).unwrap();
        assert!(null_v2.data.is_empty());

        let null_hrv: GarminHrvRangeDto = serde_json::from_str(r#"{"hrvSummaries":null}"#).unwrap();
        assert!(null_hrv.hrv_summaries.is_empty());

        let null_weight: GarminWeightRangeDto = serde_json::from_str(
            r#"{"dailyWeightSummaries":null,"dateWeightList":null,"totalAverage":null}"#,
        )
        .unwrap();
        assert!(null_weight.daily_weights_kg().is_empty());

        let bb: GarminBodyBatteryDayDto = serde_json::from_str(
            r#"{"date":"2026-12-10","charged":45.0,"drained":60.0,"bodyBatteryValuesArray":null}"#,
        )
        .unwrap();
        let bb_summary = bb.to_summary();
        assert_eq!(bb_summary.charged, Some(45));
        assert_eq!(bb_summary.drained, Some(60));

        let nested_stress: GarminStressDayDto = serde_json::from_str(
            r#"{"calendarDate":"2026-12-10","values":{"overallStressLevel":34.0,"restStressDuration":30000,"highStressDuration":1200}}"#,
        )
        .unwrap();
        let stress_summary = nested_stress.to_summary();
        assert_eq!(stress_summary.avg_level, Some(34));
        assert_eq!(stress_summary.rest_sec, Some(30_000));
        assert_eq!(stress_summary.high_sec, Some(1200));

        let empty_obj_list: GarminListResponse<GarminStressDayDto> =
            serde_json::from_str("{}").unwrap();
        assert!(empty_obj_list.items.is_empty());

        let null_list: GarminListResponse<GarminStressDayDto> =
            serde_json::from_str("null").unwrap();
        assert!(null_list.items.is_empty());
    }
}
