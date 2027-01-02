//! OpenAPI-ready DTO aliases (`snake_case`) for deterministic multi-year training comparisons.

use serde::Deserialize;
use switchback_engine::{
    HistoryCoverage, MetricDelta, MomComparison, PeriodBenchmarks, PeriodDeltas, PeriodLoadMetrics,
    PeriodSnapshot, PeriodWellnessAverages, SportVolumeSummary, TrainingComparisons, YtdComparison,
};
use utoipa::{IntoParams, ToSchema};

/// Query parameters for `GET /api/v1/telemetry/comparisons`.
#[derive(Debug, Default, Clone, Deserialize, IntoParams, ToSchema)]
pub struct ComparisonsQuery {
    /// Anchor local calendar date (`YYYY-MM-DD`); defaults to today in the user's timezone.
    pub as_of_date: Option<String>,
    /// Number of years to include (`1..=5`, default `5`).
    pub years: Option<u32>,
    /// Optional canonical sport filter (`running`, `cycling`, `swimming`, `triathlon`, `strength`, `other`).
    pub sport: Option<String>,
}

/// Unfiltered historical depth metadata across fetched activities and wellness records.
pub type HistoryCoverageDto = HistoryCoverage;

/// Per-sport volume rollup within a comparison period.
pub type SportVolumeSummaryDto = SportVolumeSummary;

/// Period-level training load and continuous Banister `CTL` metrics.
pub type PeriodLoadMetricsDto = PeriodLoadMetrics;

/// Athlete-wide daily wellness averages across a comparison period.
pub type PeriodWellnessAveragesDto = PeriodWellnessAverages;

/// Summary-level best performance benchmarks observed inside a comparison period.
pub type PeriodBenchmarksDto = PeriodBenchmarks;

/// Aggregated activity, load, sport, wellness, and benchmark snapshot for one date window.
pub type PeriodSnapshotDto = PeriodSnapshot;

/// Safe signed and percentage comparison between a current metric value and a baseline value.
pub type MetricDeltaDto = MetricDelta;

/// Full suite of metric deltas comparing two [`PeriodSnapshotDto`] instances.
pub type PeriodDeltasDto = PeriodDeltas;

/// Month-over-month and same-month year-over-year comparison using matched elapsed days.
pub type MomComparisonDto = MomComparison;

/// Multi-year year-to-date comparison series using matched elapsed day-of-year windows.
pub type YtdComparisonDto = YtdComparison;

/// Response returned by `GET /api/v1/telemetry/comparisons`.
pub type TrainingComparisonsResponse = TrainingComparisons;
