//! Wire DTOs (`snake_case`) for the `telemetry` vertical slice matching `api_contracts.md` §6.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use switchback_domain::{Activity, DailyWellness, HrZone, LapSummary};
use switchback_engine::{
    CyclingBenchmarks, GeneralHealthBenchmarks, RunningBenchmarks, SwimmingBenchmarks,
};
use utoipa::{IntoParams, ToSchema};

pub use crate::features::telemetry::comparison_models::{
    ComparisonsQuery, HistoryCoverageDto, MetricDeltaDto, MomComparisonDto, PeriodBenchmarksDto,
    PeriodDeltasDto, PeriodLoadMetricsDto, PeriodSnapshotDto, PeriodWellnessAveragesDto,
    SportVolumeSummaryDto, TrainingComparisonsResponse, YtdComparisonDto,
};

/// Query parameters for `GET /api/v1/telemetry/wellness`.
#[derive(Debug, Default, Clone, Deserialize, IntoParams, ToSchema)]
pub struct WellnessQuery {
    /// Inclusive start date (`YYYY-MM-DD`). Defaults to 29 days before `end_date`.
    pub start_date: Option<String>,
    /// Inclusive end date (`YYYY-MM-DD`). Defaults to today in the user's timezone.
    pub end_date: Option<String>,
}

/// Daily wellness record returned in wellness list and single-day responses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct DailyWellnessItem {
    /// Calendar date (`YYYY-MM-DD`) in user local timezone.
    pub date: NaiveDate,
    /// Total sleep duration in minutes.
    pub sleep_duration_min: Option<i64>,
    /// Sleep quality score (`0..=100`).
    pub sleep_score: Option<i64>,
    /// Deep sleep duration in minutes.
    pub deep_sleep_min: Option<i64>,
    /// REM sleep duration in minutes.
    pub rem_sleep_min: Option<i64>,
    /// Light sleep duration in minutes.
    pub light_sleep_min: Option<i64>,
    /// Awake duration during sleep window in minutes.
    pub awake_min: Option<i64>,
    /// Overnight average HRV (ms).
    pub hrv_overnight_ms: Option<f64>,
    /// HRV status classification (`balanced`, `unbalanced`, `low`, `poor`, `unknown`).
    pub hrv_status: String,
    /// Resting heart rate (bpm).
    pub resting_hr_bpm: Option<i64>,
    /// Body Battery charged points.
    pub body_battery_charged: Option<i64>,
    /// Body Battery drained points.
    pub body_battery_drained: Option<i64>,
    /// Body Battery morning high (`0..=100`).
    pub body_battery_morning: Option<i64>,
    /// Daily average stress score (`0..=100`).
    pub stress_avg: Option<i64>,
    /// Daily average `SpO2` percentage.
    pub spo2_avg_pct: Option<f64>,
    /// Daily total step count.
    pub steps: Option<i64>,
    /// Daily fluid intake in mL.
    pub hydration_ml: Option<i64>,
    /// Body weight in kg.
    pub weight_kg: Option<f64>,
    /// Running VO2 max estimate.
    pub vo2_max_running: Option<f64>,
    /// Cycling VO2 max estimate.
    pub vo2_max_cycling: Option<f64>,
    /// Estimated fitness age in years.
    pub fitness_age: Option<i64>,
}

impl From<&DailyWellness> for DailyWellnessItem {
    fn from(w: &DailyWellness) -> Self {
        let sleep = w.sleep.as_ref();
        let hrv = w.hrv.as_ref();
        let bb = w.body_battery.as_ref();
        let stress = w.stress.as_ref();
        let spo2 = w.spo2.as_ref();
        let vo2 = w.vo2_max.as_ref();
        Self {
            date: w.date,
            sleep_duration_min: sleep.and_then(|s| s.duration_sec).map(|s| s / 60),
            sleep_score: sleep.and_then(|s| s.score),
            deep_sleep_min: sleep.and_then(|s| s.deep_sec).map(|s| s / 60),
            rem_sleep_min: sleep.and_then(|s| s.rem_sec).map(|s| s / 60),
            light_sleep_min: sleep.and_then(|s| s.light_sec).map(|s| s / 60),
            awake_min: sleep.and_then(|s| s.awake_sec).map(|s| s / 60),
            hrv_overnight_ms: hrv.and_then(|h| h.last_night_avg_ms),
            hrv_status: hrv.map_or_else(|| "unknown".to_owned(), |h| enum_to_wire(&h.status)),
            resting_hr_bpm: w.rhr_bpm,
            body_battery_charged: bb.and_then(|b| b.charged),
            body_battery_drained: bb.and_then(|b| b.drained),
            body_battery_morning: bb.and_then(|b| b.morning_high),
            stress_avg: stress.and_then(|s| s.avg_level),
            spo2_avg_pct: spo2.and_then(|s| s.avg_pct),
            steps: w.steps,
            hydration_ml: w.hydration_ml,
            weight_kg: w.weight_kg,
            vo2_max_running: vo2.and_then(|v| v.running),
            vo2_max_cycling: vo2.and_then(|v| v.cycling),
            fitness_age: w.fitness_age,
        }
    }
}

/// Mean values across present samples in a wellness range response.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default, ToSchema)]
pub struct WellnessAverages {
    /// Mean nightly sleep duration in minutes.
    pub sleep_duration_min: Option<f64>,
    /// Mean overnight HRV (ms).
    pub hrv_overnight_ms: Option<f64>,
    /// Mean resting heart rate (bpm).
    pub resting_hr_bpm: Option<f64>,
    /// Mean daily average stress level.
    pub stress_avg: Option<f64>,
}

/// Response returned by `GET /api/v1/telemetry/wellness`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct WellnessListResponse {
    /// Inclusive query start date.
    pub start_date: NaiveDate,
    /// Inclusive query end date.
    pub end_date: NaiveDate,
    /// Daily wellness records ordered chronologically ascending.
    pub items: Vec<DailyWellnessItem>,
    /// Range averages over present fields.
    pub averages: WellnessAverages,
}

/// Heart rate zone entry returned inside [`BiometricsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HrZoneDto {
    /// 1-based zone index (`1..=5`).
    pub zone: i64,
    /// Zone display label.
    pub label: String,
    /// Minimum inclusive heart rate (bpm).
    pub min_bpm: i64,
    /// Maximum inclusive heart rate (bpm).
    pub max_bpm: i64,
}

impl From<&HrZone> for HrZoneDto {
    fn from(z: &HrZone) -> Self {
        Self {
            zone: z.zone,
            label: z.label.clone(),
            min_bpm: z.min_bpm,
            max_bpm: z.max_bpm,
        }
    }
}

/// Response returned by `GET /api/v1/telemetry/biometrics`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct BiometricsResponse {
    /// Effective date of the biometrics snapshot.
    pub as_of_date: NaiveDate,
    /// Latest recorded body weight (kg).
    pub weight_kg: Option<f64>,
    /// Latest running VO2 max estimate.
    pub vo2_max_running: Option<f64>,
    /// Latest cycling VO2 max estimate.
    pub vo2_max_cycling: Option<f64>,
    /// Estimated fitness age (years).
    pub fitness_age: Option<i64>,
    /// Latest resting HR (bpm).
    pub resting_hr_bpm: Option<i64>,
    /// 30-day rolling resting HR baseline (bpm).
    pub resting_hr_baseline_30d: Option<f64>,
    /// 7-day rolling HRV baseline (ms).
    pub hrv_baseline_7d_ms: Option<f64>,
    /// 30-day rolling HRV baseline (ms).
    pub hrv_baseline_30d_ms: Option<f64>,
    /// Estimated cycling FTP (watts).
    pub estimated_ftp_watts: Option<i64>,
    /// Estimated cycling FTP (`W/kg`).
    pub estimated_ftp_w_per_kg: Option<f64>,
    /// Critical swim speed (seconds per 100m).
    pub critical_swim_speed_sec_per_100m: Option<f64>,
    /// Heart rate training zones.
    pub hr_zones: Vec<HrZoneDto>,
}

/// Query parameters for `GET /api/v1/telemetry/activities`.
#[derive(Debug, Default, Clone, Deserialize, IntoParams, ToSchema)]
pub struct ActivitiesQuery {
    /// Optional inclusive start date (`YYYY-MM-DD`).
    pub start_date: Option<String>,
    /// Optional inclusive end date (`YYYY-MM-DD`).
    pub end_date: Option<String>,
    /// Optional canonical sport filter (`running`, `cycling`, `swimming`, `triathlon`, `strength`, `other`).
    pub sport: Option<String>,
    /// Optional case-insensitive text search across activity name and sub-sport.
    pub q: Option<String>,
    /// Page size (`1..=100`, default `20`).
    pub limit: Option<u32>,
    /// Opaque pagination cursor from a previous page's `next_cursor`.
    pub cursor: Option<String>,
}

/// Activity summary item matching `api_contracts.md` §6.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ActivitySummaryDto {
    /// Canonical Switchback activity ID.
    pub activity_id: String,
    /// Source ecosystem (`garmin_personal_api`, `mock`, `manual`).
    pub source: String,
    /// Canonical sport category.
    pub sport: String,
    /// Raw upstream sport/sub-sport type.
    pub sub_sport: String,
    /// Activity display title.
    pub name: String,
    /// Start timestamp (UTC).
    pub start_time: DateTime<Utc>,
    /// Calendar date in local timezone.
    pub local_date: NaiveDate,
    /// Elapsed duration in seconds.
    pub duration_sec: i64,
    /// Moving duration in seconds.
    pub moving_time_sec: Option<i64>,
    /// Total distance in meters.
    pub distance_m: Option<f64>,
    /// Total elevation gain in meters.
    pub elevation_gain_m: Option<f64>,
    /// Average heart rate (bpm).
    pub avg_hr_bpm: Option<i64>,
    /// Peak heart rate (bpm).
    pub max_hr_bpm: Option<i64>,
    /// Average power (watts).
    pub avg_power_watts: Option<i64>,
    /// Normalized power (watts).
    pub normalized_power_watts: Option<i64>,
    /// Average pace (seconds per km).
    pub avg_pace_sec_per_km: Option<f64>,
    /// Average cadence (spm or rpm).
    pub avg_cadence: Option<f64>,
    /// Energy expenditure (kcal).
    pub calories: Option<i64>,
    /// Canonical training stress load.
    pub training_load: Option<f64>,
    /// Training load calculation provenance.
    pub training_load_method: String,
    /// Total lifted strength volume (kg).
    pub strength_volume_kg: Option<f64>,
    /// Matched training plan ID, if linked.
    pub matched_plan_id: Option<String>,
    /// Matched workout session ID, if linked.
    pub matched_session_id: Option<String>,
    /// `true` when raw FIT telemetry has been parsed for this activity.
    pub fit_parsed: bool,
    /// `true` when telemetry stream chunks are stored and ready.
    pub has_streams: bool,
}

impl From<&Activity> for ActivitySummaryDto {
    fn from(a: &Activity) -> Self {
        Self {
            activity_id: a.id.as_str().to_owned(),
            source: enum_to_wire(&a.source),
            sport: a.sport_category.as_str().to_owned(),
            sub_sport: a.provider_activity_type.clone(),
            name: a.name.clone(),
            start_time: a.start_time,
            local_date: a.local_date,
            duration_sec: a.duration_sec,
            moving_time_sec: a.moving_time_sec,
            distance_m: a.distance_m,
            elevation_gain_m: a.elevation_gain_m,
            avg_hr_bpm: a.avg_hr_bpm,
            max_hr_bpm: a.max_hr_bpm,
            avg_power_watts: a.avg_power_w,
            normalized_power_watts: a.normalized_power_w,
            avg_pace_sec_per_km: a.avg_pace_sec_per_km,
            avg_cadence: a.avg_cadence,
            calories: a.calories,
            training_load: a.training_load,
            training_load_method: enum_to_wire(&a.tss_source),
            strength_volume_kg: a.strength_volume_kg,
            matched_plan_id: a.matched_plan_id.as_ref().map(|id| id.as_str().to_owned()),
            matched_session_id: a
                .matched_workout_id
                .as_ref()
                .map(|id| id.as_str().to_owned()),
            fit_parsed: a.fit_parsed,
            has_streams: a.fit_parsed && a.stream_chunk_count > 0,
        }
    }
}

/// Paginated response envelope for `GET /api/v1/telemetry/activities`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ActivitiesPageResponse {
    /// Page of activity summary records.
    pub items: Vec<ActivitySummaryDto>,
    /// Opaque base64url cursor for the next page, or `null` when exhausted.
    pub next_cursor: Option<String>,
    /// Whether additional records follow this page.
    pub has_more: bool,
    /// Total matching activity count when cheaply available.
    pub total_count: Option<u64>,
}

/// Average biometric and output metrics flattened into [`LapDto`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LapMetricsDto {
    /// Average heart rate (bpm).
    pub avg_hr_bpm: Option<i64>,
    /// Average power (watts).
    pub avg_power_watts: Option<i64>,
    /// Average pace (seconds per km).
    pub avg_pace_sec_per_km: Option<f64>,
    /// Average cadence (spm or rpm).
    pub avg_cadence: Option<f64>,
}

/// Per-lap summary returned inside [`ActivityDetailResponse`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LapDto {
    /// 1-based lap number.
    pub lap_number: i64,
    /// Offset from activity start (seconds).
    pub start_offset_sec: i64,
    /// Lap duration (seconds).
    pub duration_sec: i64,
    /// Lap distance (meters).
    pub distance_m: Option<f64>,
    /// Per-lap averages flattened at the top level for wire compatibility.
    #[serde(flatten)]
    pub metrics: LapMetricsDto,
}

impl From<&LapSummary> for LapDto {
    fn from(l: &LapSummary) -> Self {
        Self {
            lap_number: l.lap_number,
            start_offset_sec: l.start_offset_sec,
            duration_sec: l.duration_sec,
            distance_m: l.distance_m,
            metrics: LapMetricsDto {
                avg_hr_bpm: l.avg_hr_bpm,
                avg_power_watts: l.avg_power_w,
                avg_pace_sec_per_km: l.avg_pace_sec_per_km,
                avg_cadence: l.avg_cadence,
            },
        }
    }
}

/// Full activity detail returned by `GET /telemetry/activities/{id}` and FIT upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ActivityDetailResponse {
    /// Core activity summary fields flattened into the top-level JSON object.
    #[serde(flatten)]
    pub summary: ActivitySummaryDto,
    /// Optional provider or user activity description.
    pub description: Option<String>,
    /// Bounded lap summaries (max 200).
    pub laps: Vec<LapDto>,
    /// Seconds accumulated per HR zone.
    pub hr_zone_seconds: Vec<i64>,
    /// Seconds accumulated per power zone, if recorded.
    pub power_zone_seconds: Option<Vec<i64>>,
    /// Aerobic training effect (`0.0..=5.0`).
    pub aerobic_te: Option<f64>,
    /// Anaerobic training effect (`0.0..=5.0`).
    pub anaerobic_te: Option<f64>,
    /// Whether parsed raw FIT stream data is stored.
    pub raw_fit_available: bool,
    /// Last record update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

impl From<&Activity> for ActivityDetailResponse {
    fn from(a: &Activity) -> Self {
        Self {
            summary: ActivitySummaryDto::from(a),
            description: a.user_notes.clone(),
            laps: a.laps.iter().map(LapDto::from).collect(),
            hr_zone_seconds: a.hr_zones_sec.clone(),
            power_zone_seconds: a.power_zones_sec.clone(),
            aerobic_te: None,
            anaerobic_te: None,
            raw_fit_available: a.fit_parsed,
            updated_at: a.updated_at,
        }
    }
}

/// Query parameters for `GET /api/v1/telemetry/activities/{activity_id}/streams`.
#[derive(Debug, Default, Clone, Deserialize, IntoParams, ToSchema)]
pub struct StreamsQuery {
    /// Maximum points returned after uniform downsampling (`50..=5000`, default `500`).
    pub downsample_max_points: Option<usize>,
}

/// Columnar equal-length time-series arrays returned by `/streams`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ActivityStreamsResponse {
    /// Parent activity ID.
    pub activity_id: String,
    /// Length of every columnar array in this response.
    pub sample_count: usize,
    /// Total sample count before downsampling.
    pub original_sample_count: usize,
    /// Elapsed offsets in seconds from activity start.
    pub timestamps_sec: Vec<i64>,
    /// Heart rate samples (bpm).
    pub heart_rate_bpm: Vec<Option<i64>>,
    /// Power samples (watts).
    pub power_watts: Vec<Option<i64>>,
    /// Cadence samples (spm/rpm).
    pub cadence: Vec<Option<f64>>,
    /// Speed samples (m/s).
    pub speed_mps: Vec<Option<f64>>,
    /// Elevation samples (m).
    pub altitude_m: Vec<Option<f64>>,
    /// Latitude samples (degrees).
    pub lat: Vec<Option<f64>>,
    /// Longitude samples (degrees).
    pub lon: Vec<Option<f64>>,
    /// Ambient temperature samples (°C).
    pub temperature_c: Vec<Option<f64>>,
}

/// Race prediction entry inside [`RunningBenchmarksDto`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RacePredictionDto {
    /// Distance display label (`"5K"`, `"10K"`, `"Half Marathon"`, `"Marathon"`).
    pub distance_label: String,
    /// Distance in meters.
    pub distance_m: f64,
    /// Projected finish time in seconds.
    pub projected_time_sec: i64,
    /// Projected average pace in seconds per km.
    pub pace_sec_per_km: f64,
}

/// Running benchmarks block returned by `GET /api/v1/telemetry/benchmarks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RunningBenchmarksDto {
    /// Estimated Jack Daniels `VDOT`.
    pub vdot: f64,
    /// Deterministic derivation method identifier.
    pub source_method: String,
    /// Projected finish times for canonical race distances.
    pub predictions: Vec<RacePredictionDto>,
}

impl From<switchback_engine::RacePrediction> for RacePredictionDto {
    fn from(p: switchback_engine::RacePrediction) -> Self {
        Self {
            distance_label: p.distance_label,
            distance_m: p.distance_m,
            projected_time_sec: p.projected_time_sec,
            pace_sec_per_km: p.pace_sec_per_km,
        }
    }
}

impl From<RunningBenchmarks> for RunningBenchmarksDto {
    fn from(r: RunningBenchmarks) -> Self {
        Self {
            vdot: r.vdot,
            source_method: r.source_method,
            predictions: r
                .predictions
                .into_iter()
                .map(RacePredictionDto::from)
                .collect(),
        }
    }
}

/// Single duration point on the cycling power curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PowerCurvePointDto {
    /// Window length in seconds.
    pub duration_sec: i64,
    /// Display label (`"5s"`, `"1m"`, `"5m"`, `"20m"`, `"60m"`).
    pub label: String,
    /// Peak mean-maximal power in watts.
    pub watts: i64,
    /// Peak watts per kilogram when weight is known.
    pub w_per_kg: Option<f64>,
}

impl From<switchback_engine::PowerCurvePoint> for PowerCurvePointDto {
    fn from(p: switchback_engine::PowerCurvePoint) -> Self {
        Self {
            duration_sec: p.duration_sec,
            label: p.label,
            watts: p.watts,
            w_per_kg: p.w_per_kg,
        }
    }
}

/// Cycling benchmarks block returned by `GET /api/v1/telemetry/benchmarks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CyclingBenchmarksDto {
    /// Estimated cycling FTP (watts).
    pub estimated_ftp_watts: Option<i64>,
    /// Power-to-weight ratio at FTP (`W/kg`).
    pub w_per_kg: Option<f64>,
    /// Mean-maximal power duration curve.
    pub power_curve: Vec<PowerCurvePointDto>,
}

impl From<CyclingBenchmarks> for CyclingBenchmarksDto {
    fn from(c: CyclingBenchmarks) -> Self {
        Self {
            estimated_ftp_watts: c.estimated_ftp_watts,
            w_per_kg: c.w_per_kg,
            power_curve: c
                .power_curve
                .into_iter()
                .map(PowerCurvePointDto::from)
                .collect(),
        }
    }
}

/// Swimming benchmarks block returned by `GET /api/v1/telemetry/benchmarks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SwimmingBenchmarksDto {
    /// Critical swim speed in seconds per 100m.
    pub critical_swim_speed_sec_per_100m: Option<f64>,
    /// Projected 400m swim time in seconds.
    pub projected_400m_sec: Option<i64>,
    /// Projected 1500m swim time in seconds.
    pub projected_1500m_sec: Option<i64>,
    /// Projected 1900m swim time in seconds.
    pub projected_1900m_sec: Option<i64>,
}

impl From<SwimmingBenchmarks> for SwimmingBenchmarksDto {
    fn from(s: SwimmingBenchmarks) -> Self {
        Self {
            critical_swim_speed_sec_per_100m: s.critical_swim_speed_sec_per_100m,
            projected_400m_sec: s.projected_400m_sec,
            projected_1500m_sec: s.projected_1500m_sec,
            projected_1900m_sec: s.projected_1900m_sec,
        }
    }
}

/// General health benchmark block returned by `GET /api/v1/telemetry/benchmarks`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct GeneralHealthBenchmarksDto {
    /// Latest recorded VO2 max value.
    pub vo2_max_latest: Option<f64>,
    /// Estimated 30-day VO2 max delta via OLS trend.
    pub vo2_max_delta_30d: Option<f64>,
    /// Trailing 7-day Zone 2 training minutes.
    pub zone2_weekly_minutes: i64,
    /// HRV stability index (`0.0..=1.0`).
    pub hrv_stability_index: Option<f64>,
}

impl From<GeneralHealthBenchmarks> for GeneralHealthBenchmarksDto {
    fn from(g: GeneralHealthBenchmarks) -> Self {
        // ALLOW: weekly Zone 2 minutes are bounded positive integers (< 10_080).
        #[allow(clippy::cast_possible_truncation)]
        let z2_min = g.zone2_weekly_minutes.round().max(0.0) as i64;
        Self {
            vo2_max_latest: g.vo2_max_latest,
            vo2_max_delta_30d: g.vo2_max_delta_30d,
            zone2_weekly_minutes: z2_min,
            hrv_stability_index: g.hrv_stability_index,
        }
    }
}

/// Response returned by `GET /api/v1/telemetry/benchmarks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct BenchmarksResponse {
    /// UTC timestamp when benchmarks were computed.
    pub computed_at: DateTime<Utc>,
    /// Running VDOT and race predictions (null if no qualifying running activity).
    pub running: Option<RunningBenchmarksDto>,
    /// Cycling FTP and power curve benchmarks.
    pub cycling: CyclingBenchmarksDto,
    /// Swimming CSS and split projections.
    pub swimming: SwimmingBenchmarksDto,
    /// General aerobic health benchmarks.
    pub general_health: GeneralHealthBenchmarksDto,
}

/// Multipart upload schema metadata for `OpenAPI` documentation only.
#[derive(Debug, ToSchema)]
pub struct FitUploadFormSchema {
    /// Binary `.fit` or deflate `.zip` archive (max 10 MiB compressed, 25 MiB decompressed).
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
    /// Optional activity display name override.
    pub name: Option<String>,
}

fn enum_to_wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}
