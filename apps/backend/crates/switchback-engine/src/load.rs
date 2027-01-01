//! Banister impulse-response load modeling (`CTL`, `ATL`, `TSB`), `ACWR`, and session TSS.
//!
//! All calculations are pure, deterministic, and guard against `NaN`, infinite, zero, and
//! negative inputs without panicking or dividing by zero.

use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use switchback_domain::{AcwrZone, SportCategory, TssSource};

/// Banister chronic training load (fitness) time constant in days.
pub const CTL_TIME_CONSTANT_DAYS: f64 = 42.0;

/// Banister acute training load (fatigue) time constant in days.
pub const ATL_TIME_CONSTANT_DAYS: f64 = 7.0;

/// Rolling window length for acute workload in `ACWR` (days).
pub const ACWR_ACUTE_DAYS: usize = 7;

/// Rolling window length for chronic workload in `ACWR` (days).
pub const ACWR_CHRONIC_DAYS: usize = 28;

/// Upper bound of the `underload` / `undertraining` `ACWR` band (`< 0.8`).
pub const ACWR_UNDERLOAD_MAX: f64 = 0.8;

/// Upper bound of the `sweet_spot` / `optimal` `ACWR` band (`0.8..=1.3`).
pub const ACWR_SWEET_SPOT_MAX: f64 = 1.3;

/// Upper bound of the `caution` / `elevated` `ACWR` band (`(1.3, 1.5]`).
pub const ACWR_CAUTION_MAX: f64 = 1.5;

/// Sanity cap for any single session's training stress score.
pub const MAX_SINGLE_SESSION_TSS: f64 = 1000.0;

/// Maximum calendar span expanded day-by-day to bound memory on sparse histories.
const MAX_EXPANDED_SPAN_DAYS: i64 = 3_660;

/// Default resting heart rate used when only `avg_hr_bpm` and `max_hr_bpm` are known.
const DEFAULT_RESTING_HR_BPM: f64 = 55.0;

/// Minimum chronic load required before emitting a finite `ACWR` ratio.
const MIN_CHRONIC_LOAD_EPSILON: f64 = 1e-6;

/// Single calendar-day aggregate training load entry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DailyLoadPoint {
    /// Local calendar date of the load.
    pub date: NaiveDate,
    /// Aggregate daily training stress score (`TSS`).
    pub tss: f64,
}

/// Computed Banister and rolling workload metrics for a single calendar date.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LoadMetrics {
    /// Local calendar date.
    pub date: NaiveDate,
    /// Sanitized aggregate `TSS` completed on `date`.
    pub daily_tss: f64,
    /// Chronic training load (`42`-day EWMA fitness).
    pub ctl: f64,
    /// Acute training load (`7`-day EWMA fatigue).
    pub atl: f64,
    /// Training stress balance (`CTL - ATL`, freshness/form).
    pub tsb: f64,
    /// Acute-to-chronic workload ratio (`7d` rolling mean / `28d` rolling mean).
    pub acwr: Option<f64>,
    /// Risk band corresponding to `acwr`, when available.
    pub acwr_zone: Option<AcwrZone>,
    /// Change in `CTL` over the prior `28` days, when available.
    pub ctl_delta_28d: Option<f64>,
}

/// Input parameters for estimating a single workout's training load (`TSS`/`hrTSS`/`rTSS`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SessionLoadInput {
    /// Canonical Switchback sport bucket.
    pub sport: SportCategory,
    /// Workout duration in seconds.
    pub duration_sec: i64,
    /// Normalized power in watts (preferred over `avg_power_w` when present).
    pub normalized_power_w: Option<f64>,
    /// Average power in watts.
    pub avg_power_w: Option<f64>,
    /// Functional threshold power in watts.
    pub ftp_w: Option<f64>,
    /// Average pace in seconds per kilometer (running/swimming).
    pub avg_pace_sec_per_km: Option<f64>,
    /// Threshold pace in seconds per kilometer (running/swimming).
    pub threshold_pace_sec_per_km: Option<f64>,
    /// Average heart rate in beats per minute.
    pub avg_hr_bpm: Option<f64>,
    /// Resting heart rate in beats per minute.
    pub resting_hr_bpm: Option<f64>,
    /// Maximum heart rate in beats per minute.
    pub max_hr_bpm: Option<f64>,
    /// Lactate threshold heart rate in beats per minute.
    pub lthr_bpm: Option<f64>,
    /// Biological sex hint for Banister TRIMP coefficients (`None` uses neutral midpoint).
    pub is_female: Option<bool>,
    /// Session rating of perceived exertion (`1.0..=10.0`).
    pub perceived_exertion: Option<f64>,
    /// Total strength volume lifted in kilograms.
    pub strength_volume_kg: Option<f64>,
}

impl Default for SessionLoadInput {
    fn default() -> Self {
        Self {
            sport: SportCategory::Other,
            duration_sec: 0,
            normalized_power_w: None,
            avg_power_w: None,
            ftp_w: None,
            avg_pace_sec_per_km: None,
            threshold_pace_sec_per_km: None,
            avg_hr_bpm: None,
            resting_hr_bpm: None,
            max_hr_bpm: None,
            lthr_bpm: None,
            is_female: None,
            perceived_exertion: None,
            strength_volume_kg: None,
        }
    }
}

/// Estimated training stress score and provenance method for a session.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SessionLoadEstimate {
    /// Clamped non-negative training load (`0.0..=1000.0`).
    pub tss: f64,
    /// Intensity factor (`0.0..=3.0`) when derivable from power, pace, or HR.
    pub intensity_factor: Option<f64>,
    /// Calculation method used to produce `tss`.
    pub source: TssSource,
}

/// Returns `value` if finite and non-negative, otherwise `0.0`.
#[must_use]
pub const fn sanitize_non_negative(value: f64) -> f64 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        0.0
    }
}

/// Returns `Some(value)` if finite and strictly positive, otherwise `None`.
#[must_use]
pub const fn positive_finite(value: Option<f64>) -> Option<f64> {
    match value {
        Some(v) if v.is_finite() && v > 0.0 => Some(v),
        _ => None,
    }
}

/// Classifies an `ACWR` value into the canonical [`AcwrZone`] risk band.
///
/// Risk bands:
/// - `< 0.8`: [`AcwrZone::Undertraining`] (underload)
/// - `0.8..=1.3`: [`AcwrZone::Optimal`] (sweet spot)
/// - `(1.3, 1.5]`: [`AcwrZone::Elevated`] (caution)
/// - `> 1.5`: [`AcwrZone::HighRisk`] (high risk)
///
/// Returns `None` for negative, `NaN`, or infinite inputs.
#[must_use]
pub fn classify_acwr(acwr: f64) -> Option<AcwrZone> {
    if !acwr.is_finite() || acwr < 0.0 {
        return None;
    }
    if acwr < ACWR_UNDERLOAD_MAX {
        Some(AcwrZone::Undertraining)
    } else if acwr <= ACWR_SWEET_SPOT_MAX {
        Some(AcwrZone::Optimal)
    } else if acwr <= ACWR_CAUTION_MAX {
        Some(AcwrZone::Elevated)
    } else {
        Some(AcwrZone::HighRisk)
    }
}

/// Computes `ACWR` as the 7-day acute rolling mean divided by the 28-day chronic rolling mean.
///
/// Returns `None` if fewer than 28 days are supplied or the chronic average is effectively zero.
#[must_use]
pub fn compute_acwr(daily_tss_ascending: &[f64]) -> Option<f64> {
    let len = daily_tss_ascending.len();
    if len < ACWR_CHRONIC_DAYS {
        return None;
    }
    let acute_slice = &daily_tss_ascending[len - ACWR_ACUTE_DAYS..];
    let chronic_slice = &daily_tss_ascending[len - ACWR_CHRONIC_DAYS..];

    let acute_sum: f64 = acute_slice.iter().copied().map(sanitize_non_negative).sum();
    let chronic_sum: f64 = chronic_slice
        .iter()
        .copied()
        .map(sanitize_non_negative)
        .sum();

    // ALLOW: fixed small integer constants (7, 28) are exact in IEEE-754 f64.
    #[allow(clippy::cast_precision_loss)]
    let acute_avg = acute_sum / (ACWR_ACUTE_DAYS as f64);
    // ALLOW: fixed small integer constant (28) is exact in IEEE-754 f64.
    #[allow(clippy::cast_precision_loss)]
    let chronic_avg = chronic_sum / (ACWR_CHRONIC_DAYS as f64);

    if !chronic_avg.is_finite() || chronic_avg <= MIN_CHRONIC_LOAD_EPSILON {
        return None;
    }
    let ratio = acute_avg / chronic_avg;
    ratio.is_finite().then_some(ratio)
}

/// Computes the Banister `CTL`/`ATL`/`TSB` and rolling `ACWR` series for a daily load history.
///
/// Duplicate entries on the same date are summed. Calendar gaps between `min_date` and `max_date`
/// are treated as zero-TSS rest days so decay and 7d/28d rolling windows remain accurate.
///
/// Uses the exact discrete exponential filter `x_t = x_{t-1} + (tss_t - x_{t-1}) * (1 - e^{-1/tau})`
/// with `tau = 42` for `CTL` and `tau = 7` for `ATL`.
#[must_use]
pub fn compute_load_series(points: &[DailyLoadPoint]) -> Vec<LoadMetrics> {
    if points.is_empty() {
        return Vec::new();
    }

    let mut daily_totals: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    for point in points {
        let entry = daily_totals.entry(point.date).or_insert(0.0);
        *entry += sanitize_non_negative(point.tss);
    }

    let (Some((&first_date, _)), Some((&last_date, _))) = (
        daily_totals.first_key_value(),
        daily_totals.last_key_value(),
    ) else {
        return Vec::new();
    };

    let span_days = (last_date - first_date).num_days();
    if span_days > MAX_EXPANDED_SPAN_DAYS {
        return compute_sparse_load_series(&daily_totals);
    }

    let chronic_alpha = 1.0 - (-1.0 / CTL_TIME_CONSTANT_DAYS).exp();
    let acute_alpha = 1.0 - (-1.0 / ATL_TIME_CONSTANT_DAYS).exp();
    let capacity = usize::try_from(span_days.max(0))
        .unwrap_or(0)
        .saturating_add(1);
    let mut results = Vec::with_capacity(capacity);
    let mut tss_history = Vec::with_capacity(capacity);
    let mut ctl_history = Vec::with_capacity(capacity);
    let mut ctl = 0.0;
    let mut atl = 0.0;
    let mut date = first_date;

    while date <= last_date {
        let daily_tss = daily_totals.get(&date).copied().unwrap_or(0.0);
        ctl += (daily_tss - ctl) * chronic_alpha;
        atl += (daily_tss - atl) * acute_alpha;
        let tsb = ctl - atl;

        tss_history.push(daily_tss);
        let acwr = compute_acwr(&tss_history);
        let acwr_zone = acwr.and_then(classify_acwr);
        let ctl_delta_28d = ctl_history
            .len()
            .checked_sub(ACWR_CHRONIC_DAYS)
            .map(|idx| ctl - ctl_history[idx]);
        ctl_history.push(ctl);

        results.push(LoadMetrics {
            date,
            daily_tss,
            ctl,
            atl,
            tsb,
            acwr,
            acwr_zone,
            ctl_delta_28d,
        });
        date += Duration::days(1);
    }

    results
}

fn compute_sparse_load_series(daily_totals: &BTreeMap<NaiveDate, f64>) -> Vec<LoadMetrics> {
    let chronic_alpha = 1.0 - (-1.0 / CTL_TIME_CONSTANT_DAYS).exp();
    let acute_alpha = 1.0 - (-1.0 / ATL_TIME_CONSTANT_DAYS).exp();
    let mut results = Vec::with_capacity(daily_totals.len());
    let mut prev_date: Option<NaiveDate> = None;
    let mut ctl = 0.0;
    let mut atl = 0.0;

    for (&date, &daily_tss) in daily_totals {
        if let Some(prev) = prev_date {
            let gap_days = (date - prev).num_days().saturating_sub(1).max(0);
            if gap_days > 0 {
                // ALLOW: calendar day gaps <= i32 range are safely approximated in f64 for decay.
                #[allow(clippy::cast_precision_loss)]
                let gap = gap_days as f64;
                ctl *= (-gap / CTL_TIME_CONSTANT_DAYS).exp();
                atl *= (-gap / ATL_TIME_CONSTANT_DAYS).exp();
            }
        }
        ctl += (daily_tss - ctl) * chronic_alpha;
        atl += (daily_tss - atl) * acute_alpha;
        results.push(LoadMetrics {
            date,
            daily_tss,
            ctl,
            atl,
            tsb: ctl - atl,
            acwr: None,
            acwr_zone: None,
            ctl_delta_28d: None,
        });
        prev_date = Some(date);
    }

    results
}

/// Computes Coggan Normalized Power (`NP`) from 1 Hz power samples using a 30-second rolling mean.
///
/// Falls back to the simple average of valid non-negative samples when fewer than 30 valid samples
/// exist. Returns `None` if no valid positive readings are present.
#[must_use]
pub fn compute_normalized_power(power_samples: &[Option<i64>]) -> Option<f64> {
    let valid: Vec<f64> = power_samples
        .iter()
        .filter_map(|sample| *sample)
        .filter(|&w| w >= 0)
        .map(|w| {
            // ALLOW: sensor wattage is bounded well below 2^52.
            #[allow(clippy::cast_precision_loss)]
            let watts = w as f64;
            watts
        })
        .collect();

    if valid.is_empty() {
        return None;
    }
    if valid.len() < 30 {
        let sum: f64 = valid.iter().sum();
        // ALLOW: slice length fits cleanly in f64 precision for telemetry streams.
        #[allow(clippy::cast_precision_loss)]
        let avg = sum / (valid.len() as f64);
        return (avg > 0.0 && avg.is_finite()).then_some(avg);
    }

    let mut rolling_sum = valid[..30].iter().sum::<f64>();
    let mut pow4_sum = (rolling_sum / 30.0).powi(4);
    let mut window_count = 1.0_f64;

    for idx in 30..valid.len() {
        rolling_sum += valid[idx] - valid[idx - 30];
        let avg_30 = (rolling_sum / 30.0).max(0.0);
        pow4_sum += avg_30.powi(4);
        window_count += 1.0;
    }

    let np = (pow4_sum / window_count).powf(0.25);
    (np > 0.0 && np.is_finite()).then_some(np)
}

/// Estimates session training load (`TSS`) using the highest-fidelity available signal.
///
/// Priority order:
/// 1. Power-based `TSS` (`normalized_power_w` or `avg_power_w` + `ftp_w`)
/// 2. Pace-based `rTSS` / `sTSS` (`avg_pace_sec_per_km` + `threshold_pace_sec_per_km`)
/// 3. Heart-rate Banister `TRIMP` normalized to `LTHR` (`avg_hr_bpm` + `max_hr_bpm`)
/// 4. Session-RPE estimate (`perceived_exertion`)
/// 5. Sport-specific duration fallback (incorporating strength volume when available)
#[must_use]
pub fn estimate_session_tss(input: &SessionLoadInput) -> SessionLoadEstimate {
    if input.duration_sec <= 0 {
        return SessionLoadEstimate {
            tss: 0.0,
            intensity_factor: None,
            source: TssSource::Estimated,
        };
    }

    // ALLOW: realistic workout durations fit exactly in f64 mantissa.
    #[allow(clippy::cast_precision_loss)]
    let hours = (input.duration_sec as f64) / 3600.0;

    if let Some(est) = estimate_power_tss(input, hours) {
        return est;
    }
    if let Some(est) = estimate_pace_tss(input, hours) {
        return est;
    }
    if let Some(est) = estimate_hr_tss(input, hours) {
        return est;
    }
    if let Some(est) = estimate_rpe_tss(input, hours) {
        return est;
    }
    estimate_duration_fallback_tss(input, hours)
}

fn clamp_estimate(
    tss: f64,
    intensity_factor: Option<f64>,
    source: TssSource,
) -> SessionLoadEstimate {
    let clamped_tss = sanitize_non_negative(tss).min(MAX_SINGLE_SESSION_TSS);
    let clamped_if = intensity_factor
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v.min(3.0));
    SessionLoadEstimate {
        tss: clamped_tss,
        intensity_factor: clamped_if,
        source,
    }
}

fn estimate_power_tss(input: &SessionLoadInput, hours: f64) -> Option<SessionLoadEstimate> {
    let ftp = positive_finite(input.ftp_w)?;
    let power =
        positive_finite(input.normalized_power_w).or_else(|| positive_finite(input.avg_power_w))?;
    let intensity_factor = power / ftp;
    let tss = hours * intensity_factor * intensity_factor * 100.0;
    Some(clamp_estimate(
        tss,
        Some(intensity_factor),
        TssSource::Power,
    ))
}

fn estimate_pace_tss(input: &SessionLoadInput, hours: f64) -> Option<SessionLoadEstimate> {
    if !matches!(
        input.sport,
        SportCategory::Running | SportCategory::Swimming | SportCategory::Triathlon
    ) {
        return None;
    }
    let avg_pace = positive_finite(input.avg_pace_sec_per_km)?;
    let threshold_pace = positive_finite(input.threshold_pace_sec_per_km)?;
    let intensity_factor = threshold_pace / avg_pace;
    let exponent = if input.sport == SportCategory::Swimming {
        3
    } else {
        2
    };
    let tss = hours * intensity_factor.powi(exponent) * 100.0;
    Some(clamp_estimate(tss, Some(intensity_factor), TssSource::Pace))
}

fn estimate_hr_tss(input: &SessionLoadInput, hours: f64) -> Option<SessionLoadEstimate> {
    let avg_hr = positive_finite(input.avg_hr_bpm)?;
    let max_hr = positive_finite(input.max_hr_bpm)?;
    let rhr = positive_finite(input.resting_hr_bpm).unwrap_or(DEFAULT_RESTING_HR_BPM);
    let hr_reserve = max_hr - rhr;
    if !hr_reserve.is_finite() || hr_reserve <= 10.0 {
        return None;
    }

    let hr_ratio = ((avg_hr - rhr) / hr_reserve).clamp(0.0, 1.0);
    let (factor, k) = match input.is_female {
        Some(true) => (0.86, 1.67),
        Some(false) => (0.64, 1.92),
        None => (0.75, 1.795),
    };

    let duration_min = hours * 60.0;
    let trimp = duration_min * hr_ratio * factor * (k * hr_ratio).exp();
    let lthr = positive_finite(input.lthr_bpm).unwrap_or(rhr + 0.88 * hr_reserve);
    let lthr_ratio = ((lthr - rhr) / hr_reserve).clamp(0.5, 0.95);
    let trimp_threshold_hour = 60.0 * lthr_ratio * factor * (k * lthr_ratio).exp();
    if trimp_threshold_hour <= MIN_CHRONIC_LOAD_EPSILON {
        return None;
    }

    let tss = (trimp / trimp_threshold_hour) * 100.0;
    let intensity_factor = hr_ratio / lthr_ratio;
    Some(clamp_estimate(tss, Some(intensity_factor), TssSource::Hr))
}

fn estimate_rpe_tss(input: &SessionLoadInput, hours: f64) -> Option<SessionLoadEstimate> {
    let rpe = positive_finite(input.perceived_exertion)?.clamp(1.0, 10.0);
    let base_tss = hours * (rpe / 10.0) * 100.0;
    Some(clamp_estimate(base_tss, Some(rpe / 10.0), TssSource::Rpe))
}

fn estimate_duration_fallback_tss(input: &SessionLoadInput, hours: f64) -> SessionLoadEstimate {
    let hourly_rate = match input.sport {
        SportCategory::Running | SportCategory::Swimming => 60.0,
        SportCategory::Cycling => 55.0,
        SportCategory::Triathlon => 65.0,
        SportCategory::Strength => 45.0,
        SportCategory::Other => 40.0,
    };
    let volume_bonus = if input.sport == SportCategory::Strength {
        positive_finite(input.strength_volume_kg)
            .map_or(0.0, |kg| (kg / 5_000.0).min(1.0) * 15.0 * hours.min(1.5))
    } else {
        0.0
    };
    clamp_estimate(
        hours * hourly_rate + volume_bonus,
        None,
        TssSource::Estimated,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn test_compute_load_series_empty_returns_empty() {
        assert!(compute_load_series(&[]).is_empty());
    }

    #[test]
    fn test_compute_load_series_converges_under_constant_daily_tss() {
        let start = date(2026, 1, 1);
        let points: Vec<DailyLoadPoint> = (0..180)
            .map(|offset| DailyLoadPoint {
                date: start + Duration::days(offset),
                tss: 60.0,
            })
            .collect();

        let series = compute_load_series(&points);
        assert_eq!(series.len(), 180);
        let last = series.last().unwrap();
        assert!((last.ctl - 60.0).abs() < 1.5);
        assert!((last.atl - 60.0).abs() < 0.01);
        assert!(last.tsb.abs() < 1.5);
        assert!((last.acwr.unwrap() - 1.0).abs() < 1e-6);
        assert_eq!(last.acwr_zone, Some(AcwrZone::Optimal));
        assert!(last.ctl_delta_28d.unwrap() > 0.0);
    }

    #[test]
    fn test_compute_load_series_overreach_then_taper_bands() {
        let start = date(2026, 10, 1);
        let mut points = Vec::new();
        for day in 0..35 {
            points.push(DailyLoadPoint {
                date: start + Duration::days(day),
                tss: 50.0,
            });
        }
        for day in 35..42 {
            points.push(DailyLoadPoint {
                date: start + Duration::days(day),
                tss: 110.0,
            });
        }
        for day in 42..56 {
            points.push(DailyLoadPoint {
                date: start + Duration::days(day),
                tss: 20.0,
            });
        }

        let series = compute_load_series(&points);
        let peak_overreach = &series[41];
        assert!(peak_overreach.acwr.unwrap() > 1.5);
        assert_eq!(peak_overreach.acwr_zone, Some(AcwrZone::HighRisk));
        assert!(peak_overreach.tsb < -25.0);

        let tapered = &series[55];
        assert!(tapered.acwr.unwrap() < 0.8);
        assert_eq!(tapered.acwr_zone, Some(AcwrZone::Undertraining));
        assert!(tapered.tsb > 5.0);
        assert!(tapered.tsb > peak_overreach.tsb + 45.0);
    }

    #[test]
    fn test_compute_load_series_aggregates_same_day_and_sanitizes_invalid_values() {
        let d1 = date(2026, 12, 1);
        let d3 = date(2026, 12, 3);
        let points = vec![
            DailyLoadPoint {
                date: d3,
                tss: 40.0,
            },
            DailyLoadPoint {
                date: d1,
                tss: f64::NAN,
            },
            DailyLoadPoint {
                date: d1,
                tss: -25.0,
            },
            DailyLoadPoint {
                date: d1,
                tss: 30.0,
            },
            DailyLoadPoint {
                date: d1,
                tss: 20.0,
            },
        ];

        let series = compute_load_series(&points);
        assert_eq!(series.len(), 3);
        assert!((series[0].daily_tss - 50.0).abs() < 1e-6);
        assert!((series[1].daily_tss - 0.0).abs() < 1e-6);
        assert!((series[2].daily_tss - 40.0).abs() < 1e-6);
        assert!(series[1].ctl < series[0].ctl);
        assert!(series[2].acwr.is_none());
    }

    #[test]
    fn test_compute_load_series_sparse_large_gap_does_not_oom() {
        let points = vec![
            DailyLoadPoint {
                date: date(2010, 1, 1),
                tss: 100.0,
            },
            DailyLoadPoint {
                date: date(2026, 1, 1),
                tss: 50.0,
            },
        ];

        let series = compute_load_series(&points);
        assert_eq!(series.len(), 2);
        assert!(series[1].ctl.is_finite());
        assert!(series[1].atl.is_finite());
        assert!(series[1].ctl < 2.0);
    }

    #[test]
    fn test_classify_acwr_covers_all_bands_and_guards() {
        assert_eq!(classify_acwr(0.5), Some(AcwrZone::Undertraining));
        assert_eq!(classify_acwr(0.8), Some(AcwrZone::Optimal));
        assert_eq!(classify_acwr(1.3), Some(AcwrZone::Optimal));
        assert_eq!(classify_acwr(1.31), Some(AcwrZone::Elevated));
        assert_eq!(classify_acwr(1.5), Some(AcwrZone::Elevated));
        assert_eq!(classify_acwr(1.51), Some(AcwrZone::HighRisk));
        assert_eq!(classify_acwr(-0.1), None);
        assert_eq!(classify_acwr(f64::NAN), None);
        assert_eq!(classify_acwr(f64::INFINITY), None);
    }

    #[test]
    fn test_compute_acwr_handles_zero_chronic_and_short_history() {
        assert_eq!(compute_acwr(&[50.0; 27]), None);
        assert_eq!(compute_acwr(&[0.0; 28]), None);
        let mut days = vec![40.0; 21];
        days.extend(vec![60.0; 7]);
        let ratio = compute_acwr(&days).unwrap();
        assert!((ratio - (60.0 / 45.0)).abs() < 1e-6);
    }

    #[test]
    fn test_estimate_session_tss_power_pace_hr_rpe_and_fallback() {
        let power = estimate_session_tss(&SessionLoadInput {
            sport: SportCategory::Cycling,
            duration_sec: 3600,
            normalized_power_w: Some(250.0),
            ftp_w: Some(250.0),
            ..SessionLoadInput::default()
        });
        assert_eq!(power.source, TssSource::Power);
        assert!((power.tss - 100.0).abs() < 1e-6);
        assert!((power.intensity_factor.unwrap() - 1.0).abs() < 1e-6);

        let pace = estimate_session_tss(&SessionLoadInput {
            sport: SportCategory::Running,
            duration_sec: 3600,
            avg_pace_sec_per_km: Some(270.0),
            threshold_pace_sec_per_km: Some(270.0),
            ..SessionLoadInput::default()
        });
        assert_eq!(pace.source, TssSource::Pace);
        assert!((pace.tss - 100.0).abs() < 1e-6);

        let swim_pace = estimate_session_tss(&SessionLoadInput {
            sport: SportCategory::Swimming,
            duration_sec: 3600,
            avg_pace_sec_per_km: Some(1200.0),
            threshold_pace_sec_per_km: Some(1000.0),
            ..SessionLoadInput::default()
        });
        assert_eq!(swim_pace.source, TssSource::Pace);
        let expected_if: f64 = 1000.0 / 1200.0;
        assert!((swim_pace.tss - expected_if.powi(3) * 100.0).abs() < 1e-4);

        let hr = estimate_session_tss(&SessionLoadInput {
            sport: SportCategory::Running,
            duration_sec: 3600,
            avg_hr_bpm: Some(170.0),
            resting_hr_bpm: Some(50.0),
            max_hr_bpm: Some(190.0),
            lthr_bpm: Some(170.0),
            is_female: Some(false),
            ..SessionLoadInput::default()
        });
        assert_eq!(hr.source, TssSource::Hr);
        assert!((hr.tss - 100.0).abs() < 1e-3);

        let rpe = estimate_session_tss(&SessionLoadInput {
            sport: SportCategory::Strength,
            duration_sec: 3600,
            perceived_exertion: Some(7.0),
            ..SessionLoadInput::default()
        });
        assert_eq!(rpe.source, TssSource::Rpe);
        assert!((rpe.tss - 70.0).abs() < 1e-6);

        let fallback = estimate_session_tss(&SessionLoadInput {
            sport: SportCategory::Strength,
            duration_sec: 3600,
            strength_volume_kg: Some(5000.0),
            ..SessionLoadInput::default()
        });
        assert_eq!(fallback.source, TssSource::Estimated);
        assert!((fallback.tss - 60.0).abs() < 1e-6);

        let zero = estimate_session_tss(&SessionLoadInput {
            sport: SportCategory::Running,
            duration_sec: 0,
            ..SessionLoadInput::default()
        });
        assert!((zero.tss - 0.0).abs() < 1e-6);
    }

    #[test]
    fn test_compute_normalized_power_constant_and_short_streams() {
        let constant: Vec<Option<i64>> = vec![Some(220); 120];
        let np = compute_normalized_power(&constant).unwrap();
        assert!((np - 220.0).abs() < 1e-6);

        let short = vec![Some(200), None, Some(300)];
        assert!((compute_normalized_power(&short).unwrap() - 250.0).abs() < 1e-6);
        assert_eq!(compute_normalized_power(&[None, Some(-10)]), None);
    }
}
