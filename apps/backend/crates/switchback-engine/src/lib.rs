//! Switchback pure deterministic sports-science engine and FIT/ZIP parser.
//!
//! This crate contains zero network, filesystem, database, clock, or async runtime dependencies.
//! Callers inside async services should dispatch large FIT/ZIP archives onto a blocking worker
//! pool (`tokio::task::spawn_blocking`).

pub mod benchmarks;
pub mod comparisons;
pub mod error;
pub mod fit;
pub mod load;
pub mod matching;
pub mod readiness;
pub mod zones;

pub use benchmarks::{
    BenchmarkSnapshotInput, CyclingBenchmarks, GeneralHealthBenchmarks, POWER_CURVE_DURATIONS,
    PowerCurvePoint, RACE_DISTANCES, RacePrediction, RunningBenchmarks, SwimmingBenchmarks,
    Vo2MaxTrend, build_benchmark_snapshots, compute_css_sec_per_100m, compute_hrv_stability_index,
    compute_power_duration_curve, compute_vdot, compute_vo2_max_trend_slope,
    derive_cycling_benchmarks, derive_general_health_benchmarks, derive_running_benchmarks,
    derive_swimming_benchmarks, estimate_ftp_watts, project_race_times,
};
pub use comparisons::{
    ComparisonInput, HistoryCoverage, MetricDelta, MomComparison, PeriodBenchmarks, PeriodDeltas,
    PeriodLoadMetrics, PeriodSnapshot, PeriodWellnessAverages, SportVolumeSummary,
    TrainingComparisons, YtdComparison, compute_comparisons, format_coach_history_digest,
};
pub use error::EngineError;
pub use fit::{
    FitImportContext, MAX_COMPRESSED_BYTES, MAX_COMPRESSION_RATIO, MAX_LAPS,
    MAX_STREAM_CHUNK_BYTES, MAX_STREAM_CHUNK_SAMPLES, MAX_UNCOMPRESSED_BYTES, MAX_ZIP_ENTRIES,
    ParsedFitActivity, chunk_stream_series, compute_dedup_fingerprint, extract_single_fit_from_zip,
    fit_crc16, infer_sample_interval_sec, is_fit_magic, is_zip_magic, parse_fit_bytes,
    parse_fit_or_zip,
};
pub use load::{
    ACWR_ACUTE_DAYS, ACWR_CAUTION_MAX, ACWR_CHRONIC_DAYS, ACWR_SWEET_SPOT_MAX, ACWR_UNDERLOAD_MAX,
    ATL_TIME_CONSTANT_DAYS, CTL_TIME_CONSTANT_DAYS, DailyLoadPoint, LoadMetrics,
    MAX_SINGLE_SESSION_TSS, SessionLoadEstimate, SessionLoadInput, classify_acwr, compute_acwr,
    compute_load_series, compute_normalized_power, estimate_session_tss,
};
pub use matching::{
    MatchConfig, RecoveryBudgetPlan, ScaledWorkoutRecommendation, WorkoutMatch,
    match_activities_to_workouts, scale_recovery_budget, score_activity_match,
};
pub use readiness::{
    BASELINE_LONG_DAYS, BASELINE_SHORT_DAYS, DEFAULT_TARGET_SLEEP_SEC, OvertrainingInput,
    OvertrainingRiskEvaluation, READINESS_ENGINE_VERSION, ReadinessEvaluation, ReadinessFactor,
    ReadinessInput, build_readiness_snapshot, compute_strength_load_7d, evaluate_overtraining_risk,
    evaluate_readiness, life_event_score_penalty, life_event_severity_penalty,
};
pub use zones::{
    ZoneDistribution, compute_hr_zone_distribution, compute_power_zone_distribution,
    compute_power_zone_distribution_with_zones, compute_zone2_minutes_in_window,
    compute_zone2_weekly_minutes, default_hr_zones, default_power_zones,
};

/// Returns the crate version stamped into engine outputs.
#[must_use]
pub const fn engine_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::engine_version;

    #[test]
    fn test_engine_version_is_non_empty() {
        assert!(!engine_version().is_empty());
    }
}
