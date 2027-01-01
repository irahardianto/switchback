//! Daily wellness, readiness snapshot, activity, stream, zone, and benchmark types.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::enums::{
    ActivitySource, AdherenceStatus, BenchmarkConfidence, BenchmarkMethod, HrvStatus, MetricKey,
    ReadinessBand, SportCategory, TssSource,
};
use crate::ids::{ActivityId, PlanId, WorkoutId};

/// Daily sleep stage and quality summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SleepSummary {
    /// Total sleep duration in seconds.
    pub duration_sec: Option<i64>,
    /// Deep sleep duration in seconds.
    pub deep_sec: Option<i64>,
    /// Light sleep duration in seconds.
    pub light_sec: Option<i64>,
    /// REM sleep duration in seconds.
    pub rem_sec: Option<i64>,
    /// Awake duration during the sleep window in seconds.
    pub awake_sec: Option<i64>,
    /// Sleep score (`0..=100`).
    pub score: Option<i64>,
    /// Sleep efficiency percentage.
    pub efficiency_pct: Option<f64>,
    /// Sleep start timestamp (UTC).
    pub start_at: Option<DateTime<Utc>>,
    /// Sleep end timestamp (UTC).
    pub end_at: Option<DateTime<Utc>>,
}

/// Overnight HRV summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct HrvSummary {
    /// Weekly average HRV (ms).
    pub weekly_avg_ms: Option<f64>,
    /// Last night average HRV (ms).
    pub last_night_avg_ms: Option<f64>,
    /// Peak 5-minute HRV overnight (ms).
    pub last_night_5min_high_ms: Option<f64>,
    /// Lower edge of personal baseline (ms).
    pub baseline_low_ms: Option<f64>,
    /// Upper edge of personal baseline (ms).
    pub baseline_high_ms: Option<f64>,
    /// Provider HRV classification.
    pub status: HrvStatus,
}

/// Daily Body Battery energy summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BodyBatterySummary {
    /// Total charged points.
    pub charged: Option<i64>,
    /// Total drained points.
    pub drained: Option<i64>,
    /// Morning high level (`0..=100`).
    pub morning_high: Option<i64>,
    /// Evening low level (`0..=100`).
    pub evening_low: Option<i64>,
    /// Latest reading (`0..=100`).
    pub current: Option<i64>,
}

/// Daily stress summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StressSummary {
    /// Average stress level (`0..=100`).
    pub avg_level: Option<i64>,
    /// Maximum stress level (`0..=100`).
    pub max_level: Option<i64>,
    /// Time in rest stress zone (seconds).
    pub rest_sec: Option<i64>,
    /// Time in low stress zone (seconds).
    pub low_sec: Option<i64>,
    /// Time in medium stress zone (seconds).
    pub medium_sec: Option<i64>,
    /// Time in high stress zone (seconds).
    pub high_sec: Option<i64>,
}

/// Daily `SpO2` blood oxygen saturation summary.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Spo2Summary {
    /// Average `SpO2` percentage.
    pub avg_pct: Option<f64>,
    /// Lowest `SpO2` percentage.
    pub lowest_pct: Option<f64>,
    /// Latest `SpO2` percentage.
    pub latest_pct: Option<f64>,
}

/// Daily VO2 max estimates by sport.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Vo2MaxSummary {
    /// Running VO2 max estimate.
    pub running: Option<f64>,
    /// Cycling VO2 max estimate.
    pub cycling: Option<f64>,
}

/// Engine-computed readiness snapshot embedded inside daily wellness records.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadinessSnapshot {
    /// Composite readiness score (`0.0..=100.0`).
    pub score: f64,
    /// Readiness band.
    pub band: ReadinessBand,
    /// Chronic training load (42-day EWMA).
    pub ctl: f64,
    /// Acute training load (7-day EWMA).
    pub atl: f64,
    /// Training stress balance (`CTL - ATL`).
    pub tsb: f64,
    /// Acute-to-chronic workload ratio.
    pub acwr: Option<f64>,
    /// 7-day HRV baseline (ms).
    pub hrv_baseline_7d_ms: Option<f64>,
    /// 30-day HRV baseline (ms).
    pub hrv_baseline_30d_ms: Option<f64>,
    /// HRV percentage delta vs 30-day baseline.
    pub hrv_delta_pct: Option<f64>,
    /// 7-day resting HR baseline (bpm).
    pub rhr_baseline_7d_bpm: Option<f64>,
    /// 30-day resting HR baseline (bpm).
    pub rhr_baseline_30d_bpm: Option<f64>,
    /// Resting HR delta vs 30-day baseline (bpm).
    pub rhr_delta_bpm: Option<f64>,
    /// Rolling 7-day sleep debt (seconds).
    pub sleep_debt_sec: Option<i64>,
    /// Rolling 7-day strength load.
    pub strength_load_7d: Option<f64>,
    /// Active engine risk flags.
    pub risk_flags: Vec<String>,
    /// Engine version identifier.
    pub engine_version: String,
    /// Computation timestamp (UTC).
    pub computed_at: DateTime<Utc>,
}

/// Daily wellness aggregate stored at `/users/{uid}/wellness/{YYYY-MM-DD}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyWellness {
    /// Local calendar date.
    pub date: NaiveDate,
    /// Sleep summary, if available.
    pub sleep: Option<SleepSummary>,
    /// Overnight HRV summary, if available.
    pub hrv: Option<HrvSummary>,
    /// Resting heart rate (bpm).
    pub rhr_bpm: Option<i64>,
    /// Body Battery summary, if available.
    pub body_battery: Option<BodyBatterySummary>,
    /// Stress summary, if available.
    pub stress: Option<StressSummary>,
    /// `SpO2` summary, if available.
    pub spo2: Option<Spo2Summary>,
    /// Body weight (kg).
    pub weight_kg: Option<f64>,
    /// Daily step count.
    pub steps: Option<i64>,
    /// Daily hydration intake (mL).
    pub hydration_ml: Option<i64>,
    /// Active calories burned.
    pub active_kcal: Option<i64>,
    /// Sport-specific VO2 max estimates.
    pub vo2_max: Option<Vo2MaxSummary>,
    /// Estimated fitness age (years).
    pub fitness_age: Option<i64>,
    /// Total daily training stress score across all activities.
    pub total_daily_tss: f64,
    /// Embedded readiness snapshot produced by `switchback-engine`.
    pub readiness: Option<ReadinessSnapshot>,
    /// Contributing provider identifiers.
    pub sources: Vec<String>,
    /// Record creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Record update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Summary metrics for an activity lap.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LapSummary {
    /// 1-based lap number.
    pub lap_number: i64,
    /// Offset from activity start (seconds).
    pub start_offset_sec: i64,
    /// Lap duration (seconds).
    pub duration_sec: i64,
    /// Lap distance (meters).
    pub distance_m: Option<f64>,
    /// Average heart rate (bpm).
    pub avg_hr_bpm: Option<i64>,
    /// Average power (W).
    pub avg_power_w: Option<i64>,
    /// Average pace (sec / km).
    pub avg_pace_sec_per_km: Option<f64>,
    /// Average cadence (spm or rpm).
    pub avg_cadence: Option<f64>,
}

/// Canonical activity summary stored at `/users/{uid}/activities/{activityId}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    /// Deterministic document ID (`{provider}__{provider_activity_id}`).
    pub id: ActivityId,
    /// Source ecosystem.
    pub source: ActivitySource,
    /// Upstream provider activity identifier.
    pub provider_activity_id: String,
    /// 16-hex deduplication fingerprint.
    pub dedup_fingerprint: String,
    /// Display name.
    pub name: String,
    /// Canonical Switchback sport bucket.
    pub sport_category: SportCategory,
    /// Raw upstream sport/sub-sport identifier.
    pub provider_activity_type: String,
    /// Activity start timestamp (UTC).
    pub start_time: DateTime<Utc>,
    /// Optional end timestamp (UTC).
    pub end_time: Option<DateTime<Utc>>,
    /// Local calendar date of the activity.
    pub local_date: NaiveDate,
    /// Elapsed duration (seconds).
    pub duration_sec: i64,
    /// Moving duration (seconds).
    pub moving_time_sec: Option<i64>,
    /// Distance (meters).
    pub distance_m: Option<f64>,
    /// Total elevation gain (meters).
    pub elevation_gain_m: Option<f64>,
    /// Average heart rate (bpm).
    pub avg_hr_bpm: Option<i64>,
    /// Peak heart rate (bpm).
    pub max_hr_bpm: Option<i64>,
    /// Average power (W).
    pub avg_power_w: Option<i64>,
    /// Normalized power (W).
    pub normalized_power_w: Option<i64>,
    /// Peak power (W).
    pub max_power_w: Option<i64>,
    /// Running average pace (sec / km).
    pub avg_pace_sec_per_km: Option<f64>,
    /// Swim average pace (sec / 100m).
    pub avg_swim_pace_sec_per_100m: Option<f64>,
    /// Average cadence (spm or rpm).
    pub avg_cadence: Option<f64>,
    /// Energy expenditure (kcal).
    pub calories: Option<i64>,
    /// Canonical training load (TSS / hrTSS / rTSS / sTSS).
    pub training_load: Option<f64>,
    /// Intensity factor.
    pub intensity_factor: Option<f64>,
    /// Provenance of `training_load`.
    pub tss_source: TssSource,
    /// Total lifted strength volume (kg).
    pub strength_volume_kg: Option<f64>,
    /// Total working sets for strength sessions.
    pub strength_sets: Option<i64>,
    /// Time spent per HR zone (seconds).
    pub hr_zones_sec: Vec<i64>,
    /// Time spent per power zone (seconds).
    pub power_zones_sec: Option<Vec<i64>>,
    /// Bounded lap summaries (max 200).
    pub laps: Vec<LapSummary>,
    /// Matched plan identifier, if linked.
    pub matched_plan_id: Option<PlanId>,
    /// Matched workout identifier, if linked.
    pub matched_workout_id: Option<WorkoutId>,
    /// Workout matching outcome.
    pub adherence_status: AdherenceStatus,
    /// Workout matching score (`0.0..=1.0`).
    pub adherence_score: Option<f64>,
    /// Whether all FIT telemetry stream chunks committed cleanly.
    pub fit_parsed: bool,
    /// Number of stored stream chunks.
    pub stream_chunk_count: i64,
    /// Total sample count across chunks.
    pub stream_sample_count: i64,
    /// User-supplied activity notes.
    pub user_notes: Option<String>,
    /// User-supplied RPE (`1..=10`).
    pub perceived_exertion: Option<i64>,
    /// Record creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Record update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Columnar parallel arrays stored unindexed inside a stream chunk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct StreamSeries {
    /// Elapsed offsets (seconds).
    pub t_s: Vec<i64>,
    /// Heart rate samples (bpm).
    pub hr_bpm: Vec<Option<i64>>,
    /// Power samples (W).
    pub power_w: Vec<Option<i64>>,
    /// Cadence samples (spm/rpm).
    pub cadence: Vec<Option<f64>>,
    /// Speed samples (m/s).
    pub speed_mps: Vec<Option<f64>>,
    /// Altitude samples (m).
    pub altitude_m: Vec<Option<f64>>,
    /// Latitude samples (degrees).
    pub lat_deg: Vec<Option<f64>>,
    /// Longitude samples (degrees).
    pub lng_deg: Vec<Option<f64>>,
    /// Temperature samples (°C).
    pub temp_c: Vec<Option<f64>>,
}

/// Chunked columnar activity telemetry (`<= 600` samples per chunk).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StreamChunk {
    /// Chunk document identifier (`chunk_0000` .. `chunk_9999`).
    pub id: String,
    /// Parent activity identifier.
    pub activity_id: ActivityId,
    /// Zero-based chunk ordinal.
    pub chunk_index: i64,
    /// Offset of first sample (seconds).
    pub start_offset_sec: i64,
    /// Offset of last sample (seconds).
    pub end_offset_sec: i64,
    /// Sample count matching every present array length.
    pub sample_count: i64,
    /// Sampling resolution (`raw`, `1hz`, or `5s`).
    pub resolution: String,
    /// Columnar time-series payload.
    pub series: StreamSeries,
}

/// Heart rate training zone bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HrZone {
    /// Zone index (`1..=5` or `1..=7`).
    pub zone: i64,
    /// Human-readable label (e.g., `"Aerobic"`).
    pub label: String,
    /// Minimum inclusive heart rate (bpm).
    pub min_bpm: i64,
    /// Maximum inclusive heart rate (bpm).
    pub max_bpm: i64,
}

/// Power training zone bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerZone {
    /// Zone index (`1..=7`).
    pub zone: i64,
    /// Human-readable label.
    pub label: String,
    /// Minimum inclusive power (W).
    pub min_w: i64,
    /// Maximum inclusive power (W).
    pub max_w: i64,
}

/// Current physiological zones and baseline biometrics singleton.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysioZones {
    /// As-of date for the snapshot.
    pub as_of_date: NaiveDate,
    /// Body weight (kg).
    pub weight_kg: Option<f64>,
    /// Running VO2 max.
    pub vo2_max_running: Option<f64>,
    /// Cycling VO2 max.
    pub vo2_max_cycling: Option<f64>,
    /// Estimated fitness age (years).
    pub fitness_age: Option<f64>,
    /// Latest resting HR (bpm).
    pub resting_hr_bpm: Option<i64>,
    /// 30-day resting HR baseline (bpm).
    pub resting_hr_baseline_30d: Option<f64>,
    /// 7-day HRV baseline (ms).
    pub hrv_baseline_7d_ms: Option<f64>,
    /// 30-day HRV baseline (ms).
    pub hrv_baseline_30d_ms: Option<f64>,
    /// Estimated cycling FTP (W).
    pub estimated_ftp_watts: Option<i64>,
    /// Estimated cycling FTP (W/kg).
    pub estimated_ftp_w_per_kg: Option<f64>,
    /// Critical swim speed (sec / 100m).
    pub critical_swim_speed_sec_per_100m: Option<f64>,
    /// Heart rate training zones.
    pub hr_zones: Vec<HrZone>,
    /// Power training zones.
    pub power_zones: Vec<PowerZone>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Historical deterministic benchmark snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Benchmark {
    /// Snapshot identifier (`{date}__{metric_key}`).
    pub id: String,
    /// Local calendar date recorded.
    pub recorded_date: NaiveDate,
    /// Sport grouping bucket.
    pub sport_category: SportCategory,
    /// Metric key identifier.
    pub metric_key: MetricKey,
    /// Computed finite float64 value.
    pub value: f64,
    /// Display unit (e.g., `"sec"`, `"W"`, `"W/kg"`).
    pub unit: String,
    /// Evidence confidence tier.
    pub confidence: BenchmarkConfidence,
    /// Optional triggering activity identifier.
    pub source_activity_id: Option<ActivityId>,
    /// Optional associated plan identifier.
    pub plan_id: Option<PlanId>,
    /// Calculation method provenance.
    pub method: BenchmarkMethod,
    /// Record creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Record update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}
