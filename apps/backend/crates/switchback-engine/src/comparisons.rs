//! Deterministic multi-year training comparisons (`MoM`, `YoY`, `YTD`, and calendar years).
//!
//! All calculations are pure, zero-I/O, clock-free, and sanitize non-finite floating-point values.
//! Banister `CTL` continuity is preserved across period boundaries by running
//! [`crate::load::compute_load_series`] once over the full filtered activity history up to
//! `as_of_date`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use switchback_domain::{Activity, DailyWellness, SportCategory};

use crate::benchmarks::compute_vdot;
use crate::load::{DailyLoadPoint, LoadMetrics, compute_load_series, sanitize_non_negative};

/// Minimum allowed comparison horizon in years.
const MIN_COMPARISON_YEARS: u32 = 1;

/// Maximum allowed comparison horizon in years.
const MAX_COMPARISON_YEARS: u32 = 5;

/// Fixed vector pre-allocation capacity for bounded comparison year series.
const MAX_COMPARISON_YEARS_CAP: usize = 5;

/// Strict character ceiling for [`format_coach_history_digest`] output.
const MAX_COACH_DIGEST_CHARS: usize = 1_200;

/// Baselines at or below this absolute magnitude omit percentage deltas to avoid blow-up.
const DELTA_ZERO_EPSILON: f64 = 1e-9;

/// Minimum qualifying running duration (seconds) for `VDOT` estimation.
const MIN_VDOT_DURATION_SEC: i64 = 480;

/// Minimum qualifying running distance (meters) for `VDOT` estimation.
const MIN_VDOT_DISTANCE_M: f64 = 1_500.0;

/// Minimum qualifying cycling duration (seconds) for the summary-level `FTP` proxy.
const MIN_FTP_DURATION_SEC: i64 = 1_200;

/// Factor converting best 20+ minute power proxy to estimated `FTP`.
const FTP_PROXY_FACTOR: f64 = 0.95;

/// Minimum qualifying swim distance (meters) for `CSS` pace extraction.
const MIN_SWIM_DISTANCE_M: f64 = 400.0;

/// Fastest physiologically plausible swim pace bound (`sec / 100m`).
const MIN_SWIM_PACE_SEC_PER_100M: f64 = 45.0;

/// Slowest physiologically plausible swim pace bound (`sec / 100m`).
const MAX_SWIM_PACE_SEC_PER_100M: f64 = 300.0;

/// Borrowed inputs for [`compute_comparisons`].
#[derive(Debug, Clone, Copy)]
pub struct ComparisonInput<'a> {
    /// Anchor local calendar date for matched elapsed-day windows.
    pub as_of_date: NaiveDate,
    /// Number of years to include in `ytd.series` and `calendar_years` (clamped to `1..=5`).
    pub years: u32,
    /// Optional sport filter applied to activities, load, breakdowns, and benchmarks.
    pub sport_filter: Option<SportCategory>,
    /// Unfiltered activity slice covering the athlete's fetched history.
    pub activities: &'a [Activity],
    /// Unfiltered daily wellness slice covering the athlete's fetched history.
    pub wellness: &'a [DailyWellness],
}

/// Unfiltered historical depth metadata reported across the input slices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = HistoryCoverageDto))]
pub struct HistoryCoverage {
    /// Earliest `local_date` present in the unfiltered activity slice.
    pub earliest_activity_date: Option<NaiveDate>,
    /// Earliest `date` present in the unfiltered wellness slice.
    pub earliest_wellness_date: Option<NaiveDate>,
    /// Total count of activities in the unfiltered input slice.
    pub total_activities: u64,
    /// Total count of wellness records in the unfiltered input slice.
    pub total_wellness_days: u64,
    /// Distinct calendar years covered across unfiltered activities and wellness, descending.
    pub years_covered: Vec<i32>,
}

/// Per-sport volume rollup within a single comparison period.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SportVolumeSummaryDto))]
pub struct SportVolumeSummary {
    /// Canonical sport category.
    pub sport: SportCategory,
    /// Number of activities recorded for this sport in the period.
    pub sessions: u32,
    /// Cumulative elapsed duration in seconds.
    pub duration_sec: i64,
    /// Cumulative distance in meters.
    pub distance_m: f64,
    /// Cumulative elevation gain in meters.
    pub elevation_gain_m: f64,
    /// Cumulative sanitized training stress score (`TSS`).
    pub total_tss: f64,
}

/// Period-level training load and continuous Banister `CTL` metrics.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PeriodLoadMetricsDto))]
pub struct PeriodLoadMetrics {
    /// Cumulative sanitized `TSS` for activities in the period.
    pub total_tss: f64,
    /// Mean `CTL` across load-series days within `[start_date, end_date]`.
    pub avg_ctl: Option<f64>,
    /// `CTL` on the latest load-series day on or before `end_date`.
    pub end_ctl: Option<f64>,
    /// Count of distinct calendar days with at least one filtered activity in the period.
    pub active_days: u32,
}

/// Athlete-wide daily wellness averages across a comparison period.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PeriodWellnessAveragesDto))]
pub struct PeriodWellnessAverages {
    /// Mean overnight `last_night_avg_ms` HRV (ms).
    pub avg_hrv_ms: Option<f64>,
    /// Mean resting heart rate (bpm).
    pub avg_rhr_bpm: Option<f64>,
    /// Mean total sleep duration (seconds).
    pub avg_sleep_sec: Option<f64>,
    /// Mean sleep score (`0..=100`).
    pub avg_sleep_score: Option<f64>,
    /// Mean running VO2 max estimate.
    pub avg_vo2_max_running: Option<f64>,
    /// Mean cycling VO2 max estimate.
    pub avg_vo2_max_cycling: Option<f64>,
    /// Number of wellness records falling within `[start_date, end_date]`.
    pub wellness_days: u32,
}

/// Summary-level best performance benchmarks observed inside a comparison period.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PeriodBenchmarksDto))]
pub struct PeriodBenchmarks {
    /// Highest Jack Daniels `VDOT` across running efforts with `duration >= 480s` and `distance >= 1500m`.
    pub best_vdot: Option<f64>,
    /// Summary-level `FTP` proxy: `max(normalized_power_w or avg_power_w) * 0.95` on cycling `>= 1200s`.
    pub best_ftp_watts: Option<i64>,
    /// Fastest valid swim pace (`45.0..=300.0 sec/100m`) on swimming efforts `>= 400m`.
    pub best_css_sec_per_100m: Option<f64>,
}

/// Aggregated activity, load, sport, wellness, and benchmark snapshot for one date window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PeriodSnapshotDto))]
pub struct PeriodSnapshot {
    /// Human-readable label (e.g., `"2027-01 MTD"`, `"2026 YTD"`, `"2026"`).
    pub label: String,
    /// Inclusive start date of the window.
    pub start_date: NaiveDate,
    /// Inclusive end date of the window.
    pub end_date: NaiveDate,
    /// Whether at least one filtered activity or wellness record falls inside the window.
    pub has_data: bool,
    /// Total count of filtered activities in the window.
    pub total_sessions: u32,
    /// Total elapsed duration (seconds) across filtered activities in the window.
    pub total_duration_sec: i64,
    /// Total distance (meters) across filtered activities in the window.
    pub total_distance_m: f64,
    /// Total elevation gain (meters) across filtered activities in the window.
    pub total_elevation_gain_m: f64,
    /// Training load and continuous Banister `CTL` metrics.
    pub load: PeriodLoadMetrics,
    /// Non-empty sport rollups (`sessions > 0`) in [`SportCategory::ALL`] order.
    pub by_sport: Vec<SportVolumeSummary>,
    /// Athlete-wide wellness averages for the window.
    pub wellness: PeriodWellnessAverages,
    /// Period-best summary-level benchmarks.
    pub benchmarks: PeriodBenchmarks,
}

/// Safe comparison between a current metric value and a baseline value.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = MetricDeltaDto))]
pub struct MetricDelta {
    /// Sanitized finite current value, if present.
    pub current: Option<f64>,
    /// Sanitized finite baseline value, if present.
    pub baseline: Option<f64>,
    /// Signed difference (`current - baseline`), when both values are present and finite.
    pub abs: Option<f64>,
    /// Percentage delta (`(current - baseline) / |baseline| * 100`), omitted when `|baseline| <= 1e-9`.
    pub pct: Option<f64>,
}

/// Full suite of metric deltas comparing two [`PeriodSnapshot`] instances.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PeriodDeltasDto))]
pub struct PeriodDeltas {
    /// Delta in session count.
    pub sessions: MetricDelta,
    /// Delta in total elapsed duration (seconds).
    pub duration_sec: MetricDelta,
    /// Delta in total distance (meters).
    pub distance_m: MetricDelta,
    /// Delta in total elevation gain (meters).
    pub elevation_gain_m: MetricDelta,
    /// Delta in total `TSS`.
    pub total_tss: MetricDelta,
    /// Delta in average `CTL`.
    pub avg_ctl: MetricDelta,
    /// Delta in ending `CTL`.
    pub end_ctl: MetricDelta,
    /// Delta in active training days.
    pub active_days: MetricDelta,
    /// Delta in mean overnight HRV (ms).
    pub avg_hrv_ms: MetricDelta,
    /// Delta in mean resting heart rate (bpm).
    pub avg_rhr_bpm: MetricDelta,
    /// Delta in mean sleep duration (seconds).
    pub avg_sleep_sec: MetricDelta,
    /// Delta in mean sleep score.
    pub avg_sleep_score: MetricDelta,
    /// Delta in mean running VO2 max.
    pub avg_vo2_max_running: MetricDelta,
    /// Delta in mean cycling VO2 max.
    pub avg_vo2_max_cycling: MetricDelta,
    /// Delta in best `VDOT`.
    pub best_vdot: MetricDelta,
    /// Delta in best summary-level `FTP` proxy (watts).
    pub best_ftp_watts: MetricDelta,
    /// Delta in fastest `CSS` pace (`sec / 100m`).
    pub best_css_sec_per_100m: MetricDelta,
}

/// Month-over-month and same-month year-over-year comparison using matched elapsed days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = MomComparisonDto))]
pub struct MomComparison {
    /// Current month-to-date snapshot.
    pub current: PeriodSnapshot,
    /// Prior calendar month matched to `min(as_of.day(), days_in_prev_month)`.
    pub previous_month: PeriodSnapshot,
    /// Same calendar month one year earlier matched to `min(as_of.day(), days_in_month)`.
    pub prior_year_month: PeriodSnapshot,
    /// Deltas comparing `current` against `previous_month`.
    pub vs_previous_month: PeriodDeltas,
    /// Deltas comparing `current` against `prior_year_month`.
    pub vs_prior_year_month: PeriodDeltas,
}

/// Multi-year year-to-date comparison series using matched elapsed day-of-year windows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = YtdComparisonDto))]
pub struct YtdComparison {
    /// YTD snapshots ordered newest year first (`len == years`).
    pub series: Vec<PeriodSnapshot>,
    /// Deltas comparing current YTD against prior-year YTD when prior-year data exists.
    pub vs_prior_year: Option<PeriodDeltas>,
}

/// Complete deterministic multi-year comparison report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = TrainingComparisonsResponse))]
pub struct TrainingComparisons {
    /// Anchor local calendar date used for all matched windows.
    pub as_of_date: NaiveDate,
    /// Clamped year horizon (`1..=5`).
    pub years: u32,
    /// Optional sport filter applied to activity-derived metrics.
    pub sport: Option<SportCategory>,
    /// Unfiltered historical coverage across the full input slices.
    pub coverage: HistoryCoverage,
    /// Matched month-to-date `MoM` and `YoY` comparison.
    pub mom: MomComparison,
    /// Matched year-to-date comparison series.
    pub ytd: YtdComparison,
    /// Calendar-year snapshots ordered newest year first (current year capped at `as_of_date`).
    pub calendar_years: Vec<PeriodSnapshot>,
}

struct PeriodSpec {
    label: String,
    start_date: NaiveDate,
    end_date: NaiveDate,
}

struct BuildContext<'a> {
    as_of_date: NaiveDate,
    activities: &'a [&'a Activity],
    wellness: &'a [DailyWellness],
    load_series: &'a [LoadMetrics],
}

#[derive(Default)]
struct SportTotals {
    sessions: u32,
    duration_sec: i64,
    distance_m: f64,
    elevation_gain_m: f64,
    total_tss: f64,
}

/// Computes deterministic `MoM`, same-month `YoY`, `YTD`, and calendar-year comparisons.
///
/// `years` is clamped to `1..=5`. When `sport_filter` is `Some(sport)`, activities, load metrics,
/// sport breakdowns, and benchmarks are filtered to that sport while `coverage` always reflects
/// the unfiltered input slices and `wellness` remains athlete-wide.
#[must_use]
pub fn compute_comparisons(input: &ComparisonInput<'_>) -> TrainingComparisons {
    let years = input
        .years
        .clamp(MIN_COMPARISON_YEARS, MAX_COMPARISON_YEARS);
    let coverage = compute_coverage(input.activities, input.wellness);

    let filtered_activities: Vec<&Activity> = input
        .activities
        .iter()
        .filter(|act| {
            act.local_date <= input.as_of_date
                && input
                    .sport_filter
                    .is_none_or(|sport| act.sport_category == sport)
        })
        .collect();
    let load_series = build_continuous_load_series(&filtered_activities, input.as_of_date);

    let ctx = BuildContext {
        as_of_date: input.as_of_date,
        activities: &filtered_activities,
        wellness: input.wellness,
        load_series: &load_series,
    };

    let mom = build_mom_comparison(&ctx);
    let ytd = build_ytd_comparison(&ctx, years);
    let calendar_years = build_calendar_years(&ctx, years);

    TrainingComparisons {
        as_of_date: input.as_of_date,
        years,
        sport: input.sport_filter,
        coverage,
        mom,
        ytd,
        calendar_years,
    }
}

/// Formats a compact, deterministic plain-text digest for the AI coach prompt.
///
/// Returns `None` when both `coverage.total_activities` and `coverage.total_wellness_days` are
/// zero. The returned string is guaranteed to contain at most `1_200` Unicode scalar characters.
#[must_use]
pub fn format_coach_history_digest(report: &TrainingComparisons) -> Option<String> {
    if report.coverage.total_activities == 0 && report.coverage.total_wellness_days == 0 {
        return None;
    }

    let mut lines = Vec::with_capacity(4);
    lines.push(format_coverage_line(report));
    lines.push(format_mom_line(&report.mom));
    if let Some(ytd_line) = format_ytd_line(&report.ytd) {
        lines.push(ytd_line);
    }

    let prefix = lines.join("\n");
    let remaining = MAX_COACH_DIGEST_CHARS.saturating_sub(prefix.chars().count() + 1);
    let years_line = format_years_line(&report.calendar_years, remaining);

    let combined = if years_line.is_empty() {
        prefix
    } else {
        format!("{prefix}\n{years_line}")
    };
    Some(truncate_chars(&combined, MAX_COACH_DIGEST_CHARS))
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year.saturating_add(1), 1)
    } else {
        (year, month.saturating_add(1))
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|d| d.pred_opt())
        .map_or(28, |d| d.day())
}

fn shift_date_months(date: NaiveDate, delta_months: i32) -> NaiveDate {
    let total_months =
        i64::from(date.year()) * 12 + i64::from(date.month0()) + i64::from(delta_months);
    let Ok(new_year) = i32::try_from(total_months.div_euclid(12)) else {
        return date;
    };
    let new_month = u32::try_from(total_months.rem_euclid(12))
        .unwrap_or(0)
        .saturating_add(1);
    let clamped_day = date.day().min(days_in_month(new_year, new_month));
    NaiveDate::from_ymd_opt(new_year, new_month, clamped_day).unwrap_or(date)
}

fn shift_date_years(date: NaiveDate, delta_years: i32) -> NaiveDate {
    let new_year = date.year().saturating_add(delta_years);
    let clamped_day = date.day().min(days_in_month(new_year, date.month()));
    NaiveDate::from_ymd_opt(new_year, date.month(), clamped_day).unwrap_or(date)
}

fn compute_coverage(activities: &[Activity], wellness: &[DailyWellness]) -> HistoryCoverage {
    let mut years = BTreeSet::new();
    let mut earliest_activity_date: Option<NaiveDate> = None;
    for act in activities {
        years.insert(act.local_date.year());
        earliest_activity_date =
            Some(earliest_activity_date.map_or(act.local_date, |d| d.min(act.local_date)));
    }

    let mut earliest_wellness_date: Option<NaiveDate> = None;
    for day in wellness {
        years.insert(day.date.year());
        earliest_wellness_date = Some(earliest_wellness_date.map_or(day.date, |d| d.min(day.date)));
    }

    HistoryCoverage {
        earliest_activity_date,
        earliest_wellness_date,
        total_activities: u64::try_from(activities.len()).unwrap_or(u64::MAX),
        total_wellness_days: u64::try_from(wellness.len()).unwrap_or(u64::MAX),
        years_covered: years.into_iter().rev().collect(),
    }
}

fn build_continuous_load_series(
    activities: &[&Activity],
    as_of_date: NaiveDate,
) -> Vec<LoadMetrics> {
    if activities.is_empty() {
        return Vec::new();
    }

    let mut points = Vec::with_capacity(activities.len() + 1);
    let mut max_date: Option<NaiveDate> = None;
    for act in activities {
        let tss = sanitize_non_negative(act.training_load.unwrap_or(0.0));
        points.push(DailyLoadPoint {
            date: act.local_date,
            tss,
        });
        max_date = Some(max_date.map_or(act.local_date, |d| d.max(act.local_date)));
    }

    if max_date.is_some_and(|d| d < as_of_date) {
        points.push(DailyLoadPoint {
            date: as_of_date,
            tss: 0.0,
        });
    }

    compute_load_series(&points)
}

fn build_mom_comparison(ctx: &BuildContext<'_>) -> MomComparison {
    let as_of = ctx.as_of_date;
    let cur_start = month_start(as_of);
    let prev_end = shift_date_months(as_of, -1);
    let prev_start = month_start(prev_end);
    let py_end = shift_date_years(as_of, -1);
    let py_start = month_start(py_end);

    let current = build_period_snapshot(
        &PeriodSpec {
            label: format!("{:04}-{:02} MTD", cur_start.year(), cur_start.month()),
            start_date: cur_start,
            end_date: as_of,
        },
        ctx,
    );
    let previous_month = build_period_snapshot(
        &PeriodSpec {
            label: format!("{:04}-{:02} MTD", prev_start.year(), prev_start.month()),
            start_date: prev_start,
            end_date: prev_end,
        },
        ctx,
    );
    let prior_year_month = build_period_snapshot(
        &PeriodSpec {
            label: format!("{:04}-{:02} MTD", py_start.year(), py_start.month()),
            start_date: py_start,
            end_date: py_end,
        },
        ctx,
    );

    let vs_previous_month = compute_period_deltas(&current, &previous_month);
    let vs_prior_year_month = compute_period_deltas(&current, &prior_year_month);

    MomComparison {
        current,
        previous_month,
        prior_year_month,
        vs_previous_month,
        vs_prior_year_month,
    }
}

fn build_ytd_comparison(ctx: &BuildContext<'_>, years: u32) -> YtdComparison {
    let bounded_years = years.clamp(MIN_COMPARISON_YEARS, MAX_COMPARISON_YEARS);
    let mut series = Vec::with_capacity(MAX_COMPARISON_YEARS_CAP);
    for offset in 0..bounded_years {
        series.push(build_ytd_snapshot(ctx, offset));
    }

    let fallback_prior = if series.len() == 1 {
        Some(build_ytd_snapshot(ctx, 1)).filter(|snap| snap.has_data)
    } else {
        None
    };
    let prior_ref = series
        .get(1)
        .filter(|snap| snap.has_data)
        .or(fallback_prior.as_ref());
    let vs_prior_year = match (series.first(), prior_ref) {
        (Some(cur), Some(base)) => Some(compute_period_deltas(cur, base)),
        _ => None,
    };

    YtdComparison {
        series,
        vs_prior_year,
    }
}

fn build_ytd_snapshot(ctx: &BuildContext<'_>, offset: u32) -> PeriodSnapshot {
    let delta = i32::try_from(offset).unwrap_or(0);
    let end_date = shift_date_years(ctx.as_of_date, -delta);
    let year = end_date.year();
    let start_date = NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or(end_date);
    build_period_snapshot(
        &PeriodSpec {
            label: format!("{year:04} YTD"),
            start_date,
            end_date,
        },
        ctx,
    )
}

fn build_calendar_years(ctx: &BuildContext<'_>, years: u32) -> Vec<PeriodSnapshot> {
    let bounded_years = years.clamp(MIN_COMPARISON_YEARS, MAX_COMPARISON_YEARS);
    let mut out = Vec::with_capacity(MAX_COMPARISON_YEARS_CAP);
    for offset in 0..bounded_years {
        let delta = i32::try_from(offset).unwrap_or(0);
        let year = ctx.as_of_date.year().saturating_sub(delta);
        let start_date = NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or(ctx.as_of_date);
        let year_end = NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or(ctx.as_of_date);
        out.push(build_period_snapshot(
            &PeriodSpec {
                label: format!("{year:04}"),
                start_date,
                end_date: year_end.min(ctx.as_of_date),
            },
            ctx,
        ));
    }
    out
}

fn build_period_snapshot(spec: &PeriodSpec, ctx: &BuildContext<'_>) -> PeriodSnapshot {
    let period_acts: Vec<&Activity> = ctx
        .activities
        .iter()
        .copied()
        .filter(|act| act.local_date >= spec.start_date && act.local_date <= spec.end_date)
        .collect();
    let period_wellness: Vec<&DailyWellness> = ctx
        .wellness
        .iter()
        .filter(|w| w.date >= spec.start_date && w.date <= spec.end_date)
        .collect();

    let (totals, by_sport) = summarize_by_sport(&period_acts);
    let load = summarize_load(
        &period_acts,
        ctx.load_series,
        spec.start_date,
        spec.end_date,
    );
    let wellness = summarize_wellness(&period_wellness);
    let benchmarks = summarize_benchmarks(&period_acts);
    let has_data = !period_acts.is_empty() || !period_wellness.is_empty();

    PeriodSnapshot {
        label: spec.label.clone(),
        start_date: spec.start_date,
        end_date: spec.end_date,
        has_data,
        total_sessions: totals.sessions,
        total_duration_sec: totals.duration_sec,
        total_distance_m: totals.distance_m,
        total_elevation_gain_m: totals.elevation_gain_m,
        load,
        by_sport,
        wellness,
        benchmarks,
    }
}

fn summarize_by_sport(activities: &[&Activity]) -> (SportTotals, Vec<SportVolumeSummary>) {
    let mut totals = SportTotals::default();
    let mut by_sport = Vec::with_capacity(SportCategory::ALL.len());

    for sport in SportCategory::ALL {
        let mut entry = SportVolumeSummary {
            sport,
            sessions: 0,
            duration_sec: 0,
            distance_m: 0.0,
            elevation_gain_m: 0.0,
            total_tss: 0.0,
        };
        for act in activities.iter().filter(|a| a.sport_category == sport) {
            entry.sessions = entry.sessions.saturating_add(1);
            entry.duration_sec = entry.duration_sec.saturating_add(act.duration_sec.max(0));
            entry.distance_m += sanitize_non_negative(act.distance_m.unwrap_or(0.0));
            entry.elevation_gain_m += sanitize_non_negative(act.elevation_gain_m.unwrap_or(0.0));
            entry.total_tss += sanitize_non_negative(act.training_load.unwrap_or(0.0));
        }
        if entry.sessions > 0 {
            totals.sessions = totals.sessions.saturating_add(entry.sessions);
            totals.duration_sec = totals.duration_sec.saturating_add(entry.duration_sec);
            totals.distance_m += entry.distance_m;
            totals.elevation_gain_m += entry.elevation_gain_m;
            totals.total_tss += entry.total_tss;
            by_sport.push(entry);
        }
    }

    (totals, by_sport)
}

fn summarize_load(
    activities: &[&Activity],
    load_series: &[LoadMetrics],
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> PeriodLoadMetrics {
    let total_tss: f64 = activities
        .iter()
        .map(|act| sanitize_non_negative(act.training_load.unwrap_or(0.0)))
        .sum();
    let active_dates: BTreeSet<NaiveDate> = activities.iter().map(|act| act.local_date).collect();
    let active_days = u32::try_from(active_dates.len()).unwrap_or(u32::MAX);

    let lo = load_series.partition_point(|m| m.date < start_date);
    let hi = load_series.partition_point(|m| m.date <= end_date);
    let avg_ctl = mean_of(&load_series[lo..hi], |m| m.ctl.is_finite().then_some(m.ctl));
    let end_ctl = hi
        .checked_sub(1)
        .and_then(|idx| load_series.get(idx))
        .map(|m| m.ctl)
        .filter(|v| v.is_finite());

    PeriodLoadMetrics {
        total_tss,
        avg_ctl,
        end_ctl,
        active_days,
    }
}

fn summarize_wellness(wellness: &[&DailyWellness]) -> PeriodWellnessAverages {
    PeriodWellnessAverages {
        avg_hrv_ms: mean_of(wellness, |w| {
            w.hrv
                .as_ref()
                .and_then(|h| h.last_night_avg_ms)
                .filter(|v| v.is_finite() && *v > 0.0)
        }),
        avg_rhr_bpm: mean_of(wellness, |w| w.rhr_bpm.filter(|&v| v > 0).map(i64_to_f64)),
        avg_sleep_sec: mean_of(wellness, |w| {
            w.sleep
                .as_ref()
                .and_then(|s| s.duration_sec)
                .filter(|&v| v > 0)
                .map(i64_to_f64)
        }),
        avg_sleep_score: mean_of(wellness, |w| {
            w.sleep
                .as_ref()
                .and_then(|s| s.score)
                .filter(|&v| (0..=100).contains(&v))
                .map(i64_to_f64)
        }),
        avg_vo2_max_running: mean_of(wellness, |w| {
            w.vo2_max
                .and_then(|v| v.running)
                .filter(|v| v.is_finite() && *v > 0.0)
        }),
        avg_vo2_max_cycling: mean_of(wellness, |w| {
            w.vo2_max
                .and_then(|v| v.cycling)
                .filter(|v| v.is_finite() && *v > 0.0)
        }),
        wellness_days: u32::try_from(wellness.len()).unwrap_or(u32::MAX),
    }
}

fn summarize_benchmarks(activities: &[&Activity]) -> PeriodBenchmarks {
    PeriodBenchmarks {
        best_vdot: best_vdot_for_period(activities),
        best_ftp_watts: best_ftp_for_period(activities),
        best_css_sec_per_100m: best_css_for_period(activities),
    }
}

fn best_vdot_for_period(activities: &[&Activity]) -> Option<f64> {
    activities
        .iter()
        .filter(|act| {
            act.sport_category == SportCategory::Running
                && act.duration_sec >= MIN_VDOT_DURATION_SEC
        })
        .filter_map(|act| {
            let dist = act
                .distance_m
                .filter(|d| d.is_finite() && *d >= MIN_VDOT_DISTANCE_M)?;
            compute_vdot(dist, i64_to_f64(act.duration_sec))
        })
        .max_by(f64::total_cmp)
}

fn best_ftp_for_period(activities: &[&Activity]) -> Option<i64> {
    let best_power = activities
        .iter()
        .filter(|act| {
            act.sport_category == SportCategory::Cycling && act.duration_sec >= MIN_FTP_DURATION_SEC
        })
        .filter_map(|act| {
            act.normalized_power_w
                .filter(|&w| w > 0)
                .or_else(|| act.avg_power_w.filter(|&w| w > 0))
        })
        .max()?;
    rounded_positive_i64(i64_to_f64(best_power) * FTP_PROXY_FACTOR)
}

fn best_css_for_period(activities: &[&Activity]) -> Option<f64> {
    activities
        .iter()
        .filter(|act| {
            act.sport_category == SportCategory::Swimming
                && act
                    .distance_m
                    .is_some_and(|d| d.is_finite() && d >= MIN_SWIM_DISTANCE_M)
        })
        .filter_map(|act| extract_valid_swim_pace(act))
        .min_by(f64::total_cmp)
}

fn extract_valid_swim_pace(act: &Activity) -> Option<f64> {
    let pace_range = MIN_SWIM_PACE_SEC_PER_100M..=MAX_SWIM_PACE_SEC_PER_100M;
    act.avg_swim_pace_sec_per_100m
        .filter(|p| p.is_finite() && pace_range.contains(p))
        .or_else(|| {
            let dist = act.distance_m?;
            if act.duration_sec <= 0 {
                return None;
            }
            let pace = i64_to_f64(act.duration_sec) / (dist / 100.0);
            (pace.is_finite() && pace_range.contains(&pace)).then_some(pace)
        })
}

fn compute_delta(current: Option<f64>, baseline: Option<f64>) -> MetricDelta {
    let current = current.filter(|v| v.is_finite());
    let baseline = baseline.filter(|v| v.is_finite());
    let (abs, pct) = match (current, baseline) {
        (Some(cur), Some(base)) => {
            let diff = cur - base;
            let abs_val = diff.is_finite().then_some(diff);
            let pct_val = if base.abs() > DELTA_ZERO_EPSILON {
                let ratio = diff / base.abs() * 100.0;
                ratio.is_finite().then_some(ratio)
            } else {
                None
            };
            (abs_val, pct_val)
        }
        _ => (None, None),
    };

    MetricDelta {
        current,
        baseline,
        abs,
        pct,
    }
}

fn compute_period_deltas(current: &PeriodSnapshot, baseline: &PeriodSnapshot) -> PeriodDeltas {
    PeriodDeltas {
        sessions: compute_delta(
            Some(f64::from(current.total_sessions)),
            Some(f64::from(baseline.total_sessions)),
        ),
        duration_sec: compute_delta(
            Some(i64_to_f64(current.total_duration_sec)),
            Some(i64_to_f64(baseline.total_duration_sec)),
        ),
        distance_m: compute_delta(
            Some(current.total_distance_m),
            Some(baseline.total_distance_m),
        ),
        elevation_gain_m: compute_delta(
            Some(current.total_elevation_gain_m),
            Some(baseline.total_elevation_gain_m),
        ),
        total_tss: compute_delta(Some(current.load.total_tss), Some(baseline.load.total_tss)),
        avg_ctl: compute_delta(current.load.avg_ctl, baseline.load.avg_ctl),
        end_ctl: compute_delta(current.load.end_ctl, baseline.load.end_ctl),
        active_days: compute_delta(
            Some(f64::from(current.load.active_days)),
            Some(f64::from(baseline.load.active_days)),
        ),
        avg_hrv_ms: compute_delta(current.wellness.avg_hrv_ms, baseline.wellness.avg_hrv_ms),
        avg_rhr_bpm: compute_delta(current.wellness.avg_rhr_bpm, baseline.wellness.avg_rhr_bpm),
        avg_sleep_sec: compute_delta(
            current.wellness.avg_sleep_sec,
            baseline.wellness.avg_sleep_sec,
        ),
        avg_sleep_score: compute_delta(
            current.wellness.avg_sleep_score,
            baseline.wellness.avg_sleep_score,
        ),
        avg_vo2_max_running: compute_delta(
            current.wellness.avg_vo2_max_running,
            baseline.wellness.avg_vo2_max_running,
        ),
        avg_vo2_max_cycling: compute_delta(
            current.wellness.avg_vo2_max_cycling,
            baseline.wellness.avg_vo2_max_cycling,
        ),
        best_vdot: compute_delta(current.benchmarks.best_vdot, baseline.benchmarks.best_vdot),
        best_ftp_watts: compute_delta(
            current.benchmarks.best_ftp_watts.map(i64_to_f64),
            baseline.benchmarks.best_ftp_watts.map(i64_to_f64),
        ),
        best_css_sec_per_100m: compute_delta(
            current.benchmarks.best_css_sec_per_100m,
            baseline.benchmarks.best_css_sec_per_100m,
        ),
    }
}

fn format_coverage_line(report: &TrainingComparisons) -> String {
    let earliest = match (
        report.coverage.earliest_activity_date,
        report.coverage.earliest_wellness_date,
    ) {
        (Some(a), Some(w)) => a.min(w),
        (Some(a), None) => a,
        (None, Some(w)) => w,
        (None, None) => report.as_of_date,
    };
    let years_csv: Vec<String> = report
        .coverage
        .years_covered
        .iter()
        .map(ToString::to_string)
        .collect();
    format!(
        "Coverage: {earliest}..{} | {} acts | {} wellness days | yrs: {}",
        report.as_of_date,
        report.coverage.total_activities,
        report.coverage.total_wellness_days,
        years_csv.join(",")
    )
}

fn format_mom_line(mom: &MomComparison) -> String {
    let hours = i64_to_f64(mom.current.total_duration_sec) / 3_600.0;
    let mom_pct = format_signed_pct(mom.vs_previous_month.duration_sec.pct);
    let yoy_pct = format_signed_pct(mom.vs_prior_year_month.duration_sec.pct);
    let ctl = mom
        .current
        .load
        .end_ctl
        .map_or_else(|| "n/a".to_owned(), |v| format!("{v:.1}"));
    let hrv = mom
        .current
        .wellness
        .avg_hrv_ms
        .map_or_else(|| "n/a".to_owned(), |v| format!("{v:.1}ms"));
    let rhr = mom
        .current
        .wellness
        .avg_rhr_bpm
        .map_or_else(|| "n/a".to_owned(), |v| format!("{v:.0}bpm"));
    let prev_label = mom.previous_month.label.trim_end_matches(" MTD");
    let py_label = mom.prior_year_month.label.trim_end_matches(" MTD");
    format!(
        "MoM ({} vs {prev_label} / {py_label}): {hours:.1}h (MoM {mom_pct}, YoY {yoy_pct}), {:.0} TSS, endCTL {ctl}, HRV {hrv}, RHR {rhr}",
        mom.current.label, mom.current.load.total_tss
    )
}

fn format_ytd_line(ytd: &YtdComparison) -> Option<String> {
    let current = ytd.series.first()?;
    let cur_hours = i64_to_f64(current.total_duration_sec) / 3_600.0;
    let cur_year = current.start_date.year();
    let prior_year = ytd
        .series
        .get(1)
        .map_or(cur_year.saturating_sub(1), |p| p.start_date.year());

    let (dur_pct, tss_pct, ctl_delta) = ytd.vs_prior_year.map_or_else(
        || ("n/a".to_owned(), "n/a".to_owned(), "n/a".to_owned()),
        |d| {
            (
                format_signed_pct(d.duration_sec.pct),
                format_signed_pct(d.total_tss.pct),
                d.end_ctl
                    .abs
                    .map_or_else(|| "n/a".to_owned(), |v| format!("{v:+.1}")),
            )
        },
    );
    let ctl = current
        .load
        .end_ctl
        .map_or_else(|| "n/a".to_owned(), |v| format!("{v:.1}"));
    let sports = format_sport_hours(&current.by_sport);
    Some(format!(
        "YTD ({cur_year} vs {prior_year}): {cur_hours:.1}h ({dur_pct}), {:.0} TSS ({tss_pct}), endCTL {ctl} ({ctl_delta}){sports}",
        current.load.total_tss
    ))
}

fn format_sport_hours(by_sport: &[SportVolumeSummary]) -> String {
    if by_sport.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = by_sport
        .iter()
        .take(3)
        .map(|s| {
            format!(
                "{} {:.1}h",
                s.sport.as_str(),
                i64_to_f64(s.duration_sec) / 3_600.0
            )
        })
        .collect();
    format!(", {}", parts.join(" / "))
}

fn format_years_line(calendar_years: &[PeriodSnapshot], budget: usize) -> String {
    const PREFIX: &str = "Years: ";
    if budget <= PREFIX.len() || calendar_years.is_empty() {
        return String::new();
    }

    let mut out = String::from(PREFIX);
    let mut added = 0_usize;
    for year in calendar_years {
        let entry = format_year_entry(year);
        let sep_len = if added == 0 { 0 } else { 3 };
        if out.chars().count() + sep_len + entry.chars().count() > budget {
            break;
        }
        if added > 0 {
            out.push_str(" | ");
        }
        out.push_str(&entry);
        added += 1;
    }

    if added == 0 { String::new() } else { out }
}

fn format_year_entry(year: &PeriodSnapshot) -> String {
    let hours = i64_to_f64(year.total_duration_sec) / 3_600.0;
    let mut entry = format!(
        "{}: {hours:.1}h, {:.0} TSS",
        year.label, year.load.total_tss
    );
    if let Some(ctl) = year.load.end_ctl {
        let _ = write!(entry, ", endCTL {ctl:.1}");
    }
    if let Some(hrv) = year.wellness.avg_hrv_ms {
        let _ = write!(entry, ", HRV {hrv:.1}ms");
    }
    if let Some(vdot) = year.benchmarks.best_vdot {
        let _ = write!(entry, ", VDOT {vdot:.1}");
    }
    if let Some(ftp) = year.benchmarks.best_ftp_watts {
        let _ = write!(entry, ", FTP {ftp}W");
    }
    entry
}

fn format_signed_pct(pct: Option<f64>) -> String {
    pct.filter(|v| v.is_finite())
        .map_or_else(|| "n/a".to_owned(), |v| format!("{v:+.1}%"))
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else {
        text.chars().take(max_chars).collect()
    }
}

fn month_start(date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap_or(date)
}

fn mean_of<T>(items: &[T], extract: impl Fn(&T) -> Option<f64>) -> Option<f64> {
    let mut sum = 0.0_f64;
    let mut count = 0_u32;
    for item in items {
        if let Some(val) = extract(item).filter(|v| v.is_finite()) {
            sum += val;
            count = count.saturating_add(1);
        }
    }
    if count == 0 {
        return None;
    }
    let avg = sum / f64::from(count);
    avg.is_finite().then_some(avg)
}

// ALLOW: workout durations, power, and biometric integers fit cleanly in IEEE-754 f64 mantissa.
#[allow(clippy::cast_precision_loss)]
const fn i64_to_f64(value: i64) -> f64 {
    value as f64
}

fn rounded_positive_i64(value: f64) -> Option<i64> {
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let rounded = value.round();
    if rounded <= 0.0 || rounded > f64::from(u32::MAX) {
        return None;
    }
    // ALLOW: value is verified finite and within (0, u32::MAX], strictly inside i64 range.
    #[allow(clippy::cast_possible_truncation)]
    Some(rounded as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use switchback_domain::{
        ActivityId, ActivitySource, AdherenceStatus, HrvSummary, SleepSummary, TssSource,
        Vo2MaxSummary,
    };

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn make_activity(
        id: &str,
        local_date: NaiveDate,
        sport: SportCategory,
        duration_sec: i64,
        tss: Option<f64>,
    ) -> Activity {
        let ts = chrono::Utc
            .with_ymd_and_hms(
                local_date.year(),
                local_date.month(),
                local_date.day(),
                7,
                0,
                0,
            )
            .unwrap();
        Activity {
            id: ActivityId::new(id).unwrap(),
            source: ActivitySource::Mock,
            provider_activity_id: id.to_owned(),
            dedup_fingerprint: "0123456789abcdef".to_owned(),
            name: id.to_owned(),
            sport_category: sport,
            provider_activity_type: sport.as_str().to_owned(),
            start_time: ts,
            end_time: None,
            local_date,
            duration_sec,
            moving_time_sec: Some(duration_sec),
            distance_m: None,
            elevation_gain_m: None,
            avg_hr_bpm: None,
            max_hr_bpm: None,
            avg_power_w: None,
            normalized_power_w: None,
            max_power_w: None,
            avg_pace_sec_per_km: None,
            avg_swim_pace_sec_per_100m: None,
            avg_cadence: None,
            calories: None,
            training_load: tss,
            intensity_factor: None,
            tss_source: TssSource::Estimated,
            strength_volume_kg: None,
            strength_sets: None,
            hr_zones_sec: Vec::new(),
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
            created_at: ts,
            updated_at: ts,
        }
    }

    fn make_wellness(
        local_date: NaiveDate,
        hrv_ms: Option<f64>,
        rhr_bpm: Option<i64>,
        sleep_sec: Option<i64>,
        sleep_score: Option<i64>,
    ) -> DailyWellness {
        let ts = chrono::Utc
            .with_ymd_and_hms(
                local_date.year(),
                local_date.month(),
                local_date.day(),
                6,
                0,
                0,
            )
            .unwrap();
        DailyWellness {
            date: local_date,
            sleep: Some(SleepSummary {
                duration_sec: sleep_sec,
                score: sleep_score,
                ..SleepSummary::default()
            }),
            hrv: Some(HrvSummary {
                last_night_avg_ms: hrv_ms,
                ..HrvSummary::default()
            }),
            rhr_bpm,
            body_battery: None,
            stress: None,
            spo2: None,
            weight_kg: None,
            steps: None,
            hydration_ml: None,
            active_kcal: None,
            vo2_max: None,
            fitness_age: None,
            total_daily_tss: 0.0,
            readiness: None,
            sources: vec!["mock".to_owned()],
            created_at: ts,
            updated_at: ts,
        }
    }

    fn seed_multi_year_history() -> (Vec<Activity>, Vec<DailyWellness>) {
        let mut activities = Vec::new();
        let mut wellness = Vec::new();
        for (idx, year) in [2023_i32, 2024, 2025, 2026, 2027].into_iter().enumerate() {
            let scale = f64::from(u32::try_from(idx).unwrap());
            let mut run = make_activity(
                &format!("mock__{year}0101_run"),
                date(year, 1, 1),
                SportCategory::Running,
                3_600,
                Some(60.0 + scale * 10.0),
            );
            run.distance_m = Some(10_000.0 + scale * 300.0);
            run.elevation_gain_m = Some(50.0 + scale * 10.0);
            activities.push(run);

            let mut bike = make_activity(
                &format!("mock__{year}0102_bike"),
                date(year, 1, 2),
                SportCategory::Cycling,
                3_600,
                Some(70.0 + scale * 5.0),
            );
            bike.distance_m = Some(30_000.0);
            bike.normalized_power_w = Some(240 + i64::try_from(idx).unwrap() * 10);
            bike.avg_power_w = Some(220);
            activities.push(bike);

            if year < 2027 {
                let mut swim = make_activity(
                    &format!("mock__{year}0615_swim"),
                    date(year, 6, 15),
                    SportCategory::Swimming,
                    1_800,
                    Some(45.0),
                );
                swim.distance_m = Some(1_500.0);
                swim.avg_swim_pace_sec_per_100m = Some(115.0 - scale * 2.0);
                activities.push(swim);

                let dec_run = make_activity(
                    &format!("mock__{year}1201_run"),
                    date(year, 12, 1),
                    SportCategory::Running,
                    1_800,
                    Some(40.0),
                );
                activities.push(dec_run);

                let dec_late = make_activity(
                    &format!("mock__{year}1220_run"),
                    date(year, 12, 20),
                    SportCategory::Running,
                    5_400,
                    Some(100.0),
                );
                activities.push(dec_late);
            }

            let mut day = make_wellness(
                date(year, 1, 2),
                Some(50.0 + scale * 2.0),
                Some(54 - i64::try_from(idx).unwrap()),
                Some(27_000 + i64::try_from(idx).unwrap() * 300),
                Some(80 + i64::try_from(idx).unwrap()),
            );
            day.vo2_max = Some(Vo2MaxSummary {
                running: Some(50.0 + scale),
                cycling: Some(48.0 + scale),
            });
            wellness.push(day);
        }
        (activities, wellness)
    }

    #[test]
    fn test_compute_comparisons_multi_year_coverage_and_mtd_windows() {
        let (activities, wellness) = seed_multi_year_history();
        let report = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 2),
            years: 99, // clamped to 5
            sport_filter: None,
            activities: &activities,
            wellness: &wellness,
        });

        assert_eq!(report.years, 5);
        assert_eq!(
            report.coverage.years_covered,
            vec![2027, 2026, 2025, 2024, 2023]
        );
        assert_eq!(
            report.coverage.earliest_activity_date,
            Some(date(2023, 1, 1))
        );
        assert_eq!(
            report.coverage.earliest_wellness_date,
            Some(date(2023, 1, 2))
        );
        assert_eq!(
            report.coverage.total_activities,
            u64::try_from(activities.len()).unwrap()
        );
        assert_eq!(report.coverage.total_wellness_days, 5);

        // Matched MTD windows exclude 2026-12-20 from previous_month.
        assert_eq!(report.mom.current.label, "2027-01 MTD");
        assert_eq!(report.mom.previous_month.label, "2026-12 MTD");
        assert_eq!(report.mom.previous_month.end_date, date(2026, 12, 2));
        assert_eq!(report.mom.previous_month.total_sessions, 1);
        assert_eq!(report.mom.prior_year_month.label, "2026-01 MTD");
        assert_eq!(report.mom.prior_year_month.total_sessions, 2);
    }

    #[test]
    fn test_compute_comparisons_multi_year_ytd_benchmarks_and_ctl_continuity() {
        let (activities, wellness) = seed_multi_year_history();
        let report = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 2),
            years: 5,
            sport_filter: None,
            activities: &activities,
            wellness: &wellness,
        });

        assert_eq!(report.ytd.series.len(), 5);
        assert_eq!(report.calendar_years.len(), 5);
        assert_eq!(report.calendar_years[0].end_date, date(2027, 1, 2));
        assert_eq!(report.calendar_years[1].end_date, date(2026, 12, 31));

        let ytd_delta = report.ytd.vs_prior_year.unwrap();
        assert!((ytd_delta.total_tss.abs.unwrap() - 15.0).abs() < 1e-6);
        assert!((ytd_delta.avg_hrv_ms.abs.unwrap() - 2.0).abs() < 1e-6);
        assert!((ytd_delta.avg_rhr_bpm.abs.unwrap() - (-1.0)).abs() < 1e-6);
        assert!(ytd_delta.best_vdot.abs.unwrap() > 0.0);

        // 2027 NP 280 * 0.95 = 266; 2026 NP 270 * 0.95 = 256.5 -> 257.
        assert_eq!(report.mom.current.benchmarks.best_ftp_watts, Some(266));
        assert_eq!(
            report.mom.prior_year_month.benchmarks.best_ftp_watts,
            Some(257)
        );
        let swim_css = report.calendar_years[1]
            .benchmarks
            .best_css_sec_per_100m
            .unwrap();
        assert!((swim_css - 109.0).abs() < 1e-6);

        // CTL carries continuously from 2026-12-20 into 2027-01 MTD.
        assert!(report.mom.current.load.end_ctl.unwrap() > 5.0);
        assert!(report.mom.current.load.avg_ctl.unwrap() > 0.0);
        let sports: Vec<SportCategory> = report
            .mom
            .current
            .by_sport
            .iter()
            .map(|s| s.sport)
            .collect();
        assert_eq!(sports, vec![SportCategory::Running, SportCategory::Cycling]);
    }

    #[test]
    fn test_compute_comparisons_leap_year_and_month_end_clamping() {
        let mut activities = vec![
            make_activity(
                "leap_2024",
                date(2024, 2, 29),
                SportCategory::Running,
                1_800,
                Some(50.0),
            ),
            make_activity(
                "nonleap_2023",
                date(2023, 2, 28),
                SportCategory::Running,
                1_200,
                Some(30.0),
            ),
        ];
        activities.push(make_activity(
            "mar_2026",
            date(2026, 3, 31),
            SportCategory::Cycling,
            3_600,
            Some(80.0),
        ));

        let leap_report = compute_comparisons(&ComparisonInput {
            as_of_date: date(2024, 2, 29),
            years: 2,
            sport_filter: None,
            activities: &activities,
            wellness: &[],
        });
        assert_eq!(leap_report.mom.previous_month.end_date, date(2024, 1, 29));
        assert_eq!(leap_report.mom.prior_year_month.end_date, date(2023, 2, 28));
        assert_eq!(leap_report.ytd.series[1].end_date, date(2023, 2, 28));
        assert_eq!(leap_report.mom.prior_year_month.total_sessions, 1);

        let mar_report = compute_comparisons(&ComparisonInput {
            as_of_date: date(2026, 3, 31),
            years: 1,
            sport_filter: None,
            activities: &activities,
            wellness: &[],
        });
        assert_eq!(mar_report.years, 1);
        assert_eq!(mar_report.mom.previous_month.end_date, date(2026, 2, 28));
        assert_eq!(mar_report.ytd.series.len(), 1);
        assert_eq!(mar_report.calendar_years.len(), 1);
    }

    #[test]
    fn test_compute_comparisons_years_one_still_computes_prior_ytd_delta_when_present() {
        let activities = vec![
            make_activity(
                "a26",
                date(2026, 1, 10),
                SportCategory::Running,
                1_800,
                Some(50.0),
            ),
            make_activity(
                "a27",
                date(2027, 1, 10),
                SportCategory::Running,
                3_600,
                Some(100.0),
            ),
        ];
        let report = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 15),
            years: 0, // clamped to 1
            sport_filter: None,
            activities: &activities,
            wellness: &[],
        });

        assert_eq!(report.years, 1);
        assert_eq!(report.ytd.series.len(), 1);
        assert_eq!(report.calendar_years.len(), 1);
        let delta = report.ytd.vs_prior_year.unwrap();
        assert!((delta.total_tss.pct.unwrap() - 100.0).abs() < 1e-6);
    }

    #[test]
    fn test_compute_comparisons_sport_filter_preserves_coverage_and_wellness() {
        let (activities, wellness) = seed_multi_year_history();
        let unfiltered = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 2),
            years: 5,
            sport_filter: None,
            activities: &activities,
            wellness: &wellness,
        });
        let running_only = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 2),
            years: 5,
            sport_filter: Some(SportCategory::Running),
            activities: &activities,
            wellness: &wellness,
        });

        assert_eq!(running_only.sport, Some(SportCategory::Running));
        assert_eq!(running_only.coverage, unfiltered.coverage);
        assert_eq!(running_only.mom.current.total_sessions, 1);
        assert_eq!(running_only.mom.current.by_sport.len(), 1);
        assert_eq!(
            running_only.mom.current.by_sport[0].sport,
            SportCategory::Running
        );
        assert_eq!(running_only.mom.current.benchmarks.best_ftp_watts, None);
        assert_eq!(
            running_only.mom.current.wellness,
            unfiltered.mom.current.wellness
        );
        assert!(running_only.mom.current.load.total_tss < unfiltered.mom.current.load.total_tss);
    }

    #[test]
    fn test_compute_comparisons_empty_and_single_month_histories() {
        let empty = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 2),
            years: 5,
            sport_filter: None,
            activities: &[],
            wellness: &[],
        });
        assert_eq!(empty.coverage.total_activities, 0);
        assert_eq!(empty.coverage.total_wellness_days, 0);
        assert!(empty.coverage.years_covered.is_empty());
        assert!(!empty.mom.current.has_data);
        assert_eq!(empty.mom.current.load.avg_ctl, None);
        assert_eq!(empty.mom.current.load.end_ctl, None);
        assert_eq!(empty.mom.vs_previous_month.sessions.pct, None);
        assert_eq!(empty.ytd.vs_prior_year, None);
        assert_eq!(format_coach_history_digest(&empty), None);

        let single_month = vec![make_activity(
            "only_one",
            date(2027, 1, 1),
            SportCategory::Running,
            1_800,
            Some(50.0),
        )];
        let report = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 2),
            years: 3,
            sport_filter: None,
            activities: &single_month,
            wellness: &[],
        });
        assert!(report.mom.current.has_data);
        assert!(!report.mom.previous_month.has_data);
        assert_eq!(report.ytd.vs_prior_year, None);
        assert_eq!(report.mom.vs_previous_month.total_tss.pct, None);
        // Zero-TSS sentinel extends continuous series to as_of_date.
        assert!(
            report.mom.current.load.end_ctl.unwrap() < report.mom.current.load.avg_ctl.unwrap()
        );
    }

    #[test]
    fn test_benchmarks_and_sanitization_handle_edge_values() {
        let mut short_run = make_activity(
            "short_run",
            date(2026, 5, 1),
            SportCategory::Running,
            400,
            Some(20.0),
        );
        short_run.distance_m = Some(1_600.0);

        let mut short_bike = make_activity(
            "short_bike",
            date(2026, 5, 2),
            SportCategory::Cycling,
            900,
            Some(30.0),
        );
        short_bike.avg_power_w = Some(300);

        let mut fallback_bike = make_activity(
            "fb_bike",
            date(2026, 5, 3),
            SportCategory::Cycling,
            1_500,
            Some(50.0),
        );
        fallback_bike.normalized_power_w = Some(0);
        fallback_bike.avg_power_w = Some(200);

        let mut short_swim = make_activity(
            "short_swim",
            date(2026, 5, 4),
            SportCategory::Swimming,
            300,
            Some(10.0),
        );
        short_swim.distance_m = Some(300.0);
        short_swim.avg_swim_pace_sec_per_100m = Some(90.0);

        let mut derived_swim = make_activity(
            "der_swim",
            date(2026, 5, 5),
            SportCategory::Swimming,
            1_000,
            Some(25.0),
        );
        derived_swim.distance_m = Some(1_000.0);
        derived_swim.avg_swim_pace_sec_per_100m = Some(400.0); // invalid -> falls back to 100s/100m

        let mut bad_tss = make_activity(
            "nan_run",
            date(2026, 5, 6),
            SportCategory::Running,
            -10,
            Some(f64::NAN),
        );
        bad_tss.distance_m = Some(f64::INFINITY);
        bad_tss.elevation_gain_m = Some(-5.0);

        let report = compute_comparisons(&ComparisonInput {
            as_of_date: date(2026, 5, 10),
            years: 1,
            sport_filter: None,
            activities: &[
                short_run,
                short_bike,
                fallback_bike,
                short_swim,
                derived_swim,
                bad_tss,
            ],
            wellness: &[],
        });
        assert_eq!(report.mom.current.benchmarks.best_vdot, None);
        assert_eq!(report.mom.current.benchmarks.best_ftp_watts, Some(190));
        let swim_css = report.mom.current.benchmarks.best_css_sec_per_100m.unwrap();
        assert!((swim_css - 100.0).abs() < 1e-6);
        assert!((report.mom.current.load.total_tss - 135.0).abs() < 1e-6);
        assert!(report.mom.current.total_elevation_gain_m.abs() < 1e-6);
    }

    #[test]
    fn test_delta_and_rounding_guards_handle_non_finite_and_zero_baselines() {
        let nan_delta = compute_delta(Some(f64::NAN), Some(10.0));
        assert_eq!(nan_delta.current, None);
        assert_eq!(nan_delta.abs, None);
        assert_eq!(nan_delta.pct, None);

        let inf_delta = compute_delta(Some(10.0), Some(f64::INFINITY));
        assert_eq!(inf_delta.baseline, None);
        assert_eq!(inf_delta.pct, None);

        let zero_base = compute_delta(Some(10.0), Some(0.0));
        assert!((zero_base.abs.unwrap() - 10.0).abs() < 1e-6);
        assert_eq!(zero_base.pct, None);

        assert_eq!(rounded_positive_i64(f64::NAN), None);
        assert_eq!(rounded_positive_i64(0.0), None);
        assert_eq!(rounded_positive_i64(f64::from(u32::MAX) + 10.0), None);
    }

    #[test]
    fn test_format_coach_history_digest_compact_deterministic_and_capped() {
        let (activities, wellness) = seed_multi_year_history();
        let report = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 2),
            years: 5,
            sport_filter: None,
            activities: &activities,
            wellness: &wellness,
        });

        let digest = format_coach_history_digest(&report).unwrap();
        let digest_again = format_coach_history_digest(&report).unwrap();
        assert_eq!(digest, digest_again);
        assert!(digest.chars().count() <= MAX_COACH_DIGEST_CHARS);
        assert!(digest.starts_with("Coverage: 2023-01-01..2027-01-02"));
        assert!(digest.contains("MoM (2027-01 MTD vs 2026-12 / 2026-01):"));
        assert!(digest.contains("YTD (2027 vs 2026):"));
        assert!(digest.contains("Years: "));
        assert!(digest.contains("FTP 266W"));

        // Ensure wellness-only history produces a digest and enforces truncation budget.
        let wellness_only = compute_comparisons(&ComparisonInput {
            as_of_date: date(2027, 1, 2),
            years: 5,
            sport_filter: None,
            activities: &[],
            wellness: &wellness,
        });
        let w_digest = format_coach_history_digest(&wellness_only).unwrap();
        assert!(w_digest.chars().count() <= MAX_COACH_DIGEST_CHARS);
        assert!(w_digest.contains("0 acts | 5 wellness days"));

        let huge = "a".repeat(2_000);
        assert_eq!(
            truncate_chars(&huge, MAX_COACH_DIGEST_CHARS)
                .chars()
                .count(),
            MAX_COACH_DIGEST_CHARS
        );
        assert_eq!(format_years_line(&report.calendar_years, 3), "");
    }

    #[test]
    fn test_shift_date_helpers_handle_december_and_boundaries() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2025, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(shift_date_months(date(2027, 1, 31), -1), date(2026, 12, 31));
        assert_eq!(shift_date_months(date(2026, 5, 31), -1), date(2026, 4, 30));
        assert_eq!(shift_date_months(date(2024, 3, 31), -1), date(2024, 2, 29));
        assert_eq!(shift_date_years(date(2024, 2, 29), -1), date(2023, 2, 28));
        assert_eq!(shift_date_years(date(2024, 2, 29), -4), date(2020, 2, 29));
        assert_eq!(shift_date_months(date(2026, 12, 15), 1), date(2027, 1, 15));
    }
}
