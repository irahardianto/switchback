//! Deterministic performance benchmarks for running, cycling, swimming, and general health.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use switchback_domain::{
    Activity, Benchmark, BenchmarkConfidence, BenchmarkMethod, MetricKey, SportCategory,
};

use crate::zones::compute_zone2_weekly_minutes;

/// Standard race projection distances matching the Switchback API contract.
pub const RACE_DISTANCES: [(&str, f64); 4] = [
    ("5K", 5_000.0),
    ("10K", 10_000.0),
    ("Half Marathon", 21_097.0),
    ("Marathon", 42_195.0),
];

/// Canonical power duration curve points in seconds (`5s`, `1m`, `5m`, `20m`, `60m`).
pub const POWER_CURVE_DURATIONS: [(i64, &str); 5] = [
    (5, "5s"),
    (60, "1m"),
    (300, "5m"),
    (1_200, "20m"),
    (3_600, "60m"),
];

/// Projected race finish time and pace for a canonical distance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RacePrediction {
    /// Human-readable distance label (`"5K"`, `"10K"`, `"Half Marathon"`, `"Marathon"`).
    pub distance_label: String,
    /// Race distance in meters.
    pub distance_m: f64,
    /// Projected finish time in seconds.
    pub projected_time_sec: i64,
    /// Projected average pace in seconds per kilometer.
    pub pace_sec_per_km: f64,
}

/// Running benchmark bundle (`VDOT` + Riegel projections).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunningBenchmarks {
    /// Estimated Jack Daniels `VDOT`.
    pub vdot: f64,
    /// Calculation provenance string matching API contract.
    pub source_method: String,
    /// Projected finish times across canonical distances.
    pub predictions: Vec<RacePrediction>,
}

/// Single duration point on the cycling power duration curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerCurvePoint {
    /// Window length in seconds.
    pub duration_sec: i64,
    /// Display label (`"5s"`, `"1m"`, `"5m"`, `"20m"`, `"60m"`).
    pub label: String,
    /// Best average wattage for the window.
    pub watts: i64,
    /// Best watts per kilogram when body weight is known.
    pub w_per_kg: Option<f64>,
}

/// Cycling benchmark bundle (`FTP`, `W/kg`, power duration curve).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CyclingBenchmarks {
    /// Estimated functional threshold power in watts.
    pub estimated_ftp_watts: Option<i64>,
    /// Power-to-weight ratio at estimated FTP (`W/kg`).
    pub w_per_kg: Option<f64>,
    /// Peak mean-maximal power curve across canonical durations.
    pub power_curve: Vec<PowerCurvePoint>,
}

/// Swimming benchmark bundle (`CSS` and projected race splits).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwimmingBenchmarks {
    /// Critical Swim Speed expressed as seconds per 100 meters.
    pub critical_swim_speed_sec_per_100m: Option<f64>,
    /// Projected 400m time in seconds.
    pub projected_400m_sec: Option<i64>,
    /// Projected 1500m time in seconds.
    pub projected_1500m_sec: Option<i64>,
    /// Projected 1900m (Half Ironman) time in seconds.
    pub projected_1900m_sec: Option<i64>,
}

/// VO2 max linear regression trend summary.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vo2MaxTrend {
    /// Latest recorded VO2 max reading.
    pub latest: f64,
    /// Regression slope in `mL/kg/min` per day.
    pub slope_per_day: f64,
    /// Extrapolated 30-day delta (`slope_per_day * 30.0`).
    pub delta_30d: f64,
}

/// General endurance health benchmarks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GeneralHealthBenchmarks {
    /// Latest VO2 max reading.
    pub vo2_max_latest: Option<f64>,
    /// Linear-trend 30-day VO2 max delta.
    pub vo2_max_delta_30d: Option<f64>,
    /// VO2 max regression slope per day.
    pub vo2_max_slope_per_day: Option<f64>,
    /// Trailing 7-day Zone 2 minutes.
    pub zone2_weekly_minutes: f64,
    /// HRV stability index (`0.0..=1.0`, higher = steadier autonomic baseline).
    pub hrv_stability_index: Option<f64>,
}

/// Computes Jack Daniels & Gilbert (1979) `VDOT` from a single effort.
///
/// Returns `None` for non-positive, non-finite, or physiologically implausible inputs.
#[must_use]
pub fn compute_vdot(distance_m: f64, duration_sec: f64) -> Option<f64> {
    if !distance_m.is_finite()
        || !duration_sec.is_finite()
        || distance_m <= 0.0
        || duration_sec <= 0.0
    {
        return None;
    }
    let time_min = duration_sec / 60.0;
    let velocity_m_per_min = distance_m / time_min;
    let vo2_cost = -4.60
        + 0.182_258 * velocity_m_per_min
        + 0.000_104 * velocity_m_per_min * velocity_m_per_min;
    let pct_max = 0.8
        + 0.189_439_3 * (-0.012_778 * time_min).exp()
        + 0.298_955_8 * (-0.193_260_5 * time_min).exp();
    if !pct_max.is_finite() || pct_max <= 0.1 {
        return None;
    }
    let vdot = vo2_cost / pct_max;
    (vdot.is_finite() && (10.0..=95.0).contains(&vdot)).then_some(vdot)
}

/// Projects race finish times using the Riegel formula adjusted conservatively by `CTL` trend.
///
/// A positive `ctl_delta_28d` slightly lowers the fatigue exponent (down to `1.045`), while a
/// negative trend raises it conservatively (up to `1.085`).
#[must_use]
pub fn project_race_times(
    reference_distance_m: f64,
    reference_time_sec: f64,
    ctl_delta_28d: Option<f64>,
) -> Vec<RacePrediction> {
    if !reference_distance_m.is_finite()
        || !reference_time_sec.is_finite()
        || reference_distance_m <= 0.0
        || reference_time_sec <= 0.0
    {
        return Vec::new();
    }

    let exponent = adjusted_riegel_exponent(ctl_delta_28d);
    let trend_multiplier = ctl_delta_28d
        .filter(|v| v.is_finite())
        .map_or(1.0, |delta| (1.0 - (delta * 0.001_5)).clamp(0.98, 1.04));

    RACE_DISTANCES
        .iter()
        .map(|&(label, distance_m)| {
            let raw_time = reference_time_sec
                * (distance_m / reference_distance_m).powf(exponent)
                * trend_multiplier;
            // ALLOW: projected race times in seconds are positive and well under i64::MAX.
            #[allow(clippy::cast_possible_truncation)]
            let projected_time_sec = raw_time.round().max(1.0) as i64;
            let pace_sec_per_km = raw_time / (distance_m / 1_000.0);
            RacePrediction {
                distance_label: label.to_owned(),
                distance_m,
                projected_time_sec,
                pace_sec_per_km,
            }
        })
        .collect()
}

/// Derives running `VDOT` and race projections from the strongest qualifying running activity.
#[must_use]
pub fn derive_running_benchmarks(
    activities: &[Activity],
    ctl_delta_28d: Option<f64>,
) -> Option<RunningBenchmarks> {
    let best = activities
        .iter()
        .filter(|act| act.sport_category == SportCategory::Running && act.duration_sec >= 480)
        .filter_map(|act| {
            let dist = act.distance_m.filter(|d| d.is_finite() && *d >= 1_500.0)?;
            #[allow(clippy::cast_precision_loss)] // ALLOW: workout durations fit cleanly in f64.
            let time_sec = act.duration_sec as f64;
            let vdot = compute_vdot(dist, time_sec)?;
            Some((vdot, dist, time_sec))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?;

    let (vdot, ref_dist, ref_time) = best;
    Some(RunningBenchmarks {
        vdot,
        source_method: if ctl_delta_28d.is_some() {
            "recent_best_effort_plus_ctl".to_owned()
        } else {
            "recent_best_effort".to_owned()
        },
        predictions: project_race_times(ref_dist, ref_time, ctl_delta_28d),
    })
}

/// Computes peak mean-maximal power across `5s`, `1m`, `5m`, `20m`, and `60m` windows.
#[must_use]
pub fn compute_power_duration_curve(
    power_samples: &[Option<i64>],
    sample_interval_sec: i64,
    weight_kg: Option<f64>,
) -> Vec<PowerCurvePoint> {
    let step_sec = sample_interval_sec.max(1);
    let valid_weight = weight_kg.filter(|w| w.is_finite() && *w > 0.0);

    POWER_CURVE_DURATIONS
        .iter()
        .filter_map(|&(duration_sec, label)| {
            let window_samples = usize::try_from((duration_sec / step_sec).max(1)).ok()?;
            let peak_watts = peak_window_average(power_samples, window_samples)?;
            // ALLOW: wattage is small non-negative integer.
            #[allow(clippy::cast_possible_truncation)]
            let watts = peak_watts.round().max(0.0) as i64;
            let w_per_kg = valid_weight.map(|w| peak_watts / w);
            Some(PowerCurvePoint {
                duration_sec,
                label: label.to_owned(),
                watts,
                w_per_kg,
            })
        })
        .collect()
}

/// Estimates cycling `FTP` (watts) from a power duration curve.
///
/// Uses `95%` of the 20-minute peak when available, falling back to `60m`, Monod/Scherrer
/// critical power modeling from `5m`/`20m` or `5m`/`60m`, or `75%` of `5m`.
#[must_use]
pub fn estimate_ftp_watts(power_curve: &[PowerCurvePoint]) -> Option<f64> {
    let peak = |dur: i64| -> Option<f64> {
        power_curve
            .iter()
            .find(|p| p.duration_sec == dur && p.watts > 0)
            .map(|p| {
                // ALLOW: cycling wattage fits accurately in f64.
                #[allow(clippy::cast_precision_loss)]
                let watts = p.watts as f64;
                watts
            })
    };

    let p5 = peak(300);
    let p20 = peak(1_200);
    let p60 = peak(3_600);

    if let Some(w20) = p20 {
        return Some(w20 * 0.95);
    }
    if let (Some(w5), Some(w60)) = (p5, p60) {
        let modeled = (w60 * 3_600.0 - w5 * 300.0) / (3_600.0 - 300.0);
        if modeled.is_finite() && modeled > 0.0 {
            return Some(modeled.max(w60));
        }
    }
    p60.or_else(|| p5.map(|w5| w5 * 0.75))
}

/// Aggregates peak cycling benchmarks across multiple power streams.
#[must_use]
pub fn derive_cycling_benchmarks(
    power_streams: &[(&[Option<i64>], i64)],
    weight_kg: Option<f64>,
) -> CyclingBenchmarks {
    let valid_weight = weight_kg.filter(|w| w.is_finite() && *w > 0.0);
    let mut best_by_duration: Vec<(i64, &'static str, f64)> = Vec::new();

    for &(duration_sec, label) in &POWER_CURVE_DURATIONS {
        let mut best: Option<f64> = None;
        for &(samples, interval) in power_streams {
            let step = interval.max(1);
            if let Ok(window_len) = usize::try_from((duration_sec / step).max(1))
                && let Some(avg) = peak_window_average(samples, window_len)
            {
                best = Some(best.map_or(avg, |prev| prev.max(avg)));
            }
        }
        if let Some(watts) = best {
            best_by_duration.push((duration_sec, label, watts));
        }
    }

    let power_curve: Vec<PowerCurvePoint> = best_by_duration
        .into_iter()
        .map(|(duration_sec, label, watts_f)| {
            #[allow(clippy::cast_possible_truncation)] // ALLOW: cycling power fits safely in i64.
            let watts = watts_f.round().max(0.0) as i64;
            PowerCurvePoint {
                duration_sec,
                label: label.to_owned(),
                watts,
                w_per_kg: valid_weight.map(|w| watts_f / w),
            }
        })
        .collect();

    let ftp_f = estimate_ftp_watts(&power_curve);
    #[allow(clippy::cast_possible_truncation)] // ALLOW: FTP fits safely in i64.
    let estimated_ftp_watts = ftp_f.map(|v| v.round().max(0.0) as i64);
    let w_per_kg = match (ftp_f, valid_weight) {
        (Some(ftp), Some(weight)) => Some(ftp / weight),
        _ => None,
    };

    CyclingBenchmarks {
        estimated_ftp_watts,
        w_per_kg,
        power_curve,
    }
}

/// Computes Critical Swim Speed (`CSS`) in seconds per 100m from 200m and 400m time trials.
///
/// Formula: `CSS (m/s) = (400 - 200) / (t_400 - t_200)`, so `pace_per_100m = (t_400 - t_200) / 2`.
#[must_use]
pub fn compute_css_sec_per_100m(t_200m_sec: f64, t_400m_sec: f64) -> Option<f64> {
    if !t_200m_sec.is_finite()
        || !t_400m_sec.is_finite()
        || t_200m_sec <= 0.0
        || t_400m_sec <= t_200m_sec
    {
        return None;
    }
    let pace = (t_400m_sec - t_200m_sec) / 2.0;
    (pace.is_finite() && (45.0..=300.0).contains(&pace)).then_some(pace)
}

/// Builds swimming benchmarks from explicit `CSS` or best swimming activity efforts.
#[must_use]
pub fn derive_swimming_benchmarks(
    explicit_css_sec_per_100m: Option<f64>,
    activities: &[Activity],
) -> SwimmingBenchmarks {
    let css = explicit_css_sec_per_100m
        .filter(|v| v.is_finite() && (45.0..=300.0).contains(v))
        .or_else(|| derive_css_from_activities(activities));

    let project = |distance_m: f64, factor: f64| -> Option<i64> {
        let sec = css? * (distance_m / 100.0) * factor;
        // ALLOW: projected swim times are bounded positive seconds.
        #[allow(clippy::cast_possible_truncation)]
        Some(sec.round().max(1.0) as i64)
    };

    SwimmingBenchmarks {
        critical_swim_speed_sec_per_100m: css,
        projected_400m_sec: project(400.0, 0.98),
        projected_1500m_sec: project(1_500.0, 1.02),
        projected_1900m_sec: project(1_900.0, 1.03),
    }
}

/// Computes the ordinary least squares linear trend slope of VO2 max over time.
///
/// Returns `None` if fewer than 2 valid readings exist or all readings share the same date.
#[must_use]
pub fn compute_vo2_max_trend_slope(points: &[(NaiveDate, f64)]) -> Option<Vo2MaxTrend> {
    let mut valid: Vec<(NaiveDate, f64)> = points
        .iter()
        .copied()
        .filter(|&(_, v)| v.is_finite() && v > 0.0)
        .collect();
    if valid.len() < 2 {
        return None;
    }
    valid.sort_by_key(|&(d, _)| d);
    let origin = valid[0].0;
    let latest = valid[valid.len() - 1].1;

    // ALLOW: sample count and day offsets are small integers exact in f64.
    #[allow(clippy::cast_precision_loss)]
    let n = valid.len() as f64;
    let xs: Vec<f64> = valid
        .iter()
        .map(|&(d, _)| {
            // ALLOW: day offsets within history fit accurately in f64.
            #[allow(clippy::cast_precision_loss)]
            let days = (d - origin).num_days() as f64;
            days
        })
        .collect();
    let ys: Vec<f64> = valid.iter().map(|&(_, v)| v).collect();

    let mean_x = xs.iter().sum::<f64>() / n;
    let mean_y = ys.iter().sum::<f64>() / n;

    let mut cov = 0.0_f64;
    let mut var_x = 0.0_f64;
    for (x, y) in xs.iter().zip(ys.iter()) {
        let dx = x - mean_x;
        cov += dx * (y - mean_y);
        var_x += dx * dx;
    }
    if var_x <= 1e-9 {
        return None;
    }
    let slope_per_day = cov / var_x;
    slope_per_day.is_finite().then_some(Vo2MaxTrend {
        latest,
        slope_per_day,
        delta_30d: slope_per_day * 30.0,
    })
}

/// Computes an HRV stability index (`0.0..=1.0`) from the coefficient of variation of RMSSD values.
///
/// Requires at least 3 positive finite readings. Low day-to-day CV maps near `1.0`, while a CV of
/// `0.50` or higher maps to `0.0`.
#[must_use]
pub fn compute_hrv_stability_index(hrv_values_ms: &[f64]) -> Option<f64> {
    let valid: Vec<f64> = hrv_values_ms
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .collect();
    if valid.len() < 3 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)] // ALLOW: HRV sample counts are small.
    let n = valid.len() as f64;
    let mean = valid.iter().sum::<f64>() / n;
    if mean <= 1e-6 {
        return None;
    }
    let variance = valid.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    let cv = variance.sqrt() / mean;
    let stability = (1.0 - (cv / 0.50)).clamp(0.0, 1.0);
    stability.is_finite().then_some(stability)
}

/// Assembles general health benchmark metrics for `as_of_date`.
#[must_use]
pub fn derive_general_health_benchmarks(
    vo2_points: &[(NaiveDate, f64)],
    hrv_values_ms: &[f64],
    activities: &[Activity],
    as_of_date: NaiveDate,
) -> GeneralHealthBenchmarks {
    let vo2_trend = compute_vo2_max_trend_slope(vo2_points);
    let vo2_latest = vo2_trend.map(|t| t.latest).or_else(|| {
        vo2_points
            .iter()
            .filter(|(_, v)| v.is_finite() && *v > 0.0)
            .max_by_key(|(d, _)| *d)
            .map(|(_, v)| *v)
    });

    GeneralHealthBenchmarks {
        vo2_max_latest: vo2_latest,
        vo2_max_delta_30d: vo2_trend.map(|t| t.delta_30d),
        vo2_max_slope_per_day: vo2_trend.map(|t| t.slope_per_day),
        zone2_weekly_minutes: compute_zone2_weekly_minutes(activities, as_of_date),
        hrv_stability_index: compute_hrv_stability_index(hrv_values_ms),
    }
}

/// Inputs required to materialize canonical daily [`Benchmark`] snapshot records.
#[derive(Debug, Clone, Copy)]
pub struct BenchmarkSnapshotInput<'a> {
    /// Calendar date associated with the snapshot IDs (`{recorded_date}__{slug}`).
    pub recorded_date: NaiveDate,
    /// Optional running benchmarks derived from recent race or threshold efforts.
    pub running: Option<&'a RunningBenchmarks>,
    /// Cycling benchmarks (power curve, FTP, W/kg).
    pub cycling: &'a CyclingBenchmarks,
    /// Swimming benchmarks (CSS and distance projections).
    pub swimming: &'a SwimmingBenchmarks,
    /// General health benchmarks (VO2 max, Zone 2 volume, HRV stability).
    pub health: &'a GeneralHealthBenchmarks,
    /// Timestamp stamped onto `created_at` and `updated_at` (UTC).
    pub computed_at: DateTime<Utc>,
}

/// Materializes canonical [`Benchmark`] snapshot records for daily persistence.
#[must_use]
pub fn build_benchmark_snapshots(input: &BenchmarkSnapshotInput<'_>) -> Vec<Benchmark> {
    let mut items = Vec::new();
    let push = |out: &mut Vec<Benchmark>,
                sport: SportCategory,
                key: MetricKey,
                slug: &str,
                value: f64,
                unit: &str,
                method: BenchmarkMethod| {
        if !value.is_finite() {
            return;
        }
        out.push(Benchmark {
            id: format!("{}__{slug}", input.recorded_date),
            recorded_date: input.recorded_date,
            sport_category: sport,
            metric_key: key,
            value,
            unit: unit.to_owned(),
            confidence: BenchmarkConfidence::Medium,
            source_activity_id: None,
            plan_id: None,
            method,
            created_at: input.computed_at,
            updated_at: input.computed_at,
        });
    };

    if let Some(run) = input.running {
        push(
            &mut items,
            SportCategory::Running,
            MetricKey::Vdot,
            "vdot",
            run.vdot,
            "score",
            BenchmarkMethod::Vdot,
        );
    }
    if let Some(ftp) = input.cycling.estimated_ftp_watts {
        #[allow(clippy::cast_precision_loss)] // ALLOW: cycling FTP is a small positive integer.
        let ftp_val = ftp as f64;
        push(
            &mut items,
            SportCategory::Cycling,
            MetricKey::FtpW,
            "ftp_w",
            ftp_val,
            "W",
            BenchmarkMethod::PowerCurve,
        );
    }
    if let Some(w_kg) = input.cycling.w_per_kg {
        push(
            &mut items,
            SportCategory::Cycling,
            MetricKey::WPerKg,
            "w_per_kg",
            w_kg,
            "W/kg",
            BenchmarkMethod::PowerCurve,
        );
    }
    if let Some(css) = input.swimming.critical_swim_speed_sec_per_100m {
        push(
            &mut items,
            SportCategory::Swimming,
            MetricKey::CssSecPer100m,
            "css_sec_per_100m",
            css,
            "s/100m",
            BenchmarkMethod::Css,
        );
    }
    push(
        &mut items,
        SportCategory::Other,
        MetricKey::Zone2WeeklyMin,
        "zone2_weekly_min",
        input.health.zone2_weekly_minutes,
        "min",
        BenchmarkMethod::RollingStats,
    );
    if let Some(stability) = input.health.hrv_stability_index {
        push(
            &mut items,
            SportCategory::Other,
            MetricKey::HrvStabilityIndex,
            "hrv_stability_index",
            stability,
            "score",
            BenchmarkMethod::RollingStats,
        );
    }
    items
}

fn adjusted_riegel_exponent(ctl_delta_28d: Option<f64>) -> f64 {
    let base = 1.06_f64;
    let Some(delta) = ctl_delta_28d.filter(|v| v.is_finite()) else {
        return base;
    };
    (base - delta * 0.001).clamp(1.045, 1.085)
}

fn peak_window_average(samples: &[Option<i64>], window_len: usize) -> Option<f64> {
    if window_len == 0 || samples.len() < window_len {
        return None;
    }
    let values: Vec<f64> = samples
        .iter()
        .map(|s| match *s {
            Some(w) if w >= 0 => {
                #[allow(clippy::cast_precision_loss)] // ALLOW: sensor wattage is far below 2^52.
                let watts = w as f64;
                watts
            }
            _ => 0.0,
        })
        .collect();

    let mut rolling_sum: f64 = values[..window_len].iter().sum();
    let mut best_sum = rolling_sum;
    for idx in window_len..values.len() {
        rolling_sum += values[idx] - values[idx - window_len];
        if rolling_sum > best_sum {
            best_sum = rolling_sum;
        }
    }

    #[allow(clippy::cast_precision_loss)] // ALLOW: stream window sizes fit cleanly in f64.
    let avg = best_sum / (window_len as f64);
    (avg.is_finite() && avg > 0.0).then_some(avg)
}

fn derive_css_from_activities(activities: &[Activity]) -> Option<f64> {
    activities
        .iter()
        .filter(|act| act.sport_category == SportCategory::Swimming)
        .filter_map(|act| {
            act.avg_swim_pace_sec_per_100m
                .filter(|v| v.is_finite() && (45.0..=300.0).contains(v))
                .or_else(|| {
                    let dist = act.distance_m.filter(|d| d.is_finite() && *d >= 400.0)?;
                    if act.duration_sec <= 0 {
                        return None;
                    }
                    // ALLOW: swim duration fits accurately in f64.
                    #[allow(clippy::cast_precision_loss)]
                    let pace = (act.duration_sec as f64) / (dist / 100.0);
                    (pace.is_finite() && (45.0..=300.0).contains(&pace)).then_some(pace)
                })
        })
        .min_by(f64::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_compute_vdot_known_5k_and_invalid_guards() {
        // A 20:00 5K corresponds closely to Jack Daniels VDOT ~49.8.
        let vdot = compute_vdot(5_000.0, 1_200.0).unwrap();
        assert!((vdot - 49.8).abs() < 1.0, "unexpected vdot: {vdot}");

        assert_eq!(compute_vdot(0.0, 1_200.0), None);
        assert_eq!(compute_vdot(5_000.0, -10.0), None);
        assert_eq!(compute_vdot(f64::NAN, 1_200.0), None);
    }

    #[test]
    fn test_project_race_times_applies_conservative_ctl_trend() {
        let neutral = project_race_times(5_000.0, 1_200.0, None);
        let rising = project_race_times(5_000.0, 1_200.0, Some(10.0));
        let falling = project_race_times(5_000.0, 1_200.0, Some(-10.0));

        assert_eq!(neutral.len(), 4);
        assert!(rising[3].projected_time_sec < neutral[3].projected_time_sec);
        assert!(falling[3].projected_time_sec > neutral[3].projected_time_sec);
        assert!(project_race_times(0.0, 1_200.0, None).is_empty());
    }

    #[test]
    fn test_cycling_power_curve_and_ftp_estimation() {
        let mut samples = vec![Some(200); 3_600];
        for sample in &mut samples[100..1_300] {
            *sample = Some(300); // 20m peak = 300W -> FTP = 285W
        }
        for sample in &mut samples[1_500..1_800] {
            *sample = Some(340); // 5m peak = 340W
        }
        for sample in &mut samples[2_000..2_005] {
            *sample = Some(850); // 5s peak = 850W
        }

        let curve = compute_power_duration_curve(&samples, 1, Some(75.0));
        assert_eq!(curve.len(), 5);
        assert_eq!(curve[0].watts, 850);
        assert_eq!(curve[2].watts, 340);
        assert_eq!(curve[3].watts, 300);

        let ftp = estimate_ftp_watts(&curve).unwrap();
        assert!((ftp - 285.0).abs() < 1e-6);

        let bundle = derive_cycling_benchmarks(&[(&samples, 1)], Some(75.0));
        assert_eq!(bundle.estimated_ftp_watts, Some(285));
        assert!((bundle.w_per_kg.unwrap() - 3.8).abs() < 1e-6);
    }

    #[test]
    fn test_compute_css_and_invalid_inputs() {
        // 200m in 3:00 (180s), 400m in 6:24 (384s) -> CSS pace = (384-180)/2 = 102 s/100m
        let css = compute_css_sec_per_100m(180.0, 384.0).unwrap();
        assert!((css - 102.0).abs() < 1e-6);
        assert_eq!(compute_css_sec_per_100m(200.0, 180.0), None);
        assert_eq!(compute_css_sec_per_100m(0.0, 384.0), None);

        let swim = derive_swimming_benchmarks(Some(102.0), &[]);
        assert!(swim.projected_400m_sec.unwrap() < swim.projected_1500m_sec.unwrap());
        assert!(swim.projected_1500m_sec.unwrap() < swim.projected_1900m_sec.unwrap());
    }

    #[test]
    fn test_vo2_max_trend_slope_and_hrv_stability() {
        let d0 = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let points = vec![
            (d0, 50.0),
            (d0 + chrono::Duration::days(15), 51.0),
            (d0 + chrono::Duration::days(30), 52.0),
        ];
        let trend = compute_vo2_max_trend_slope(&points).unwrap();
        assert!((trend.delta_30d - 2.0).abs() < 1e-6);
        assert_eq!(compute_vo2_max_trend_slope(&[(d0, 50.0)]), None);
        assert_eq!(compute_vo2_max_trend_slope(&[(d0, 50.0), (d0, 52.0)]), None);

        let steady = compute_hrv_stability_index(&[60.0, 61.0, 59.0, 60.5]).unwrap();
        let erratic = compute_hrv_stability_index(&[30.0, 90.0, 35.0, 85.0]).unwrap();
        assert!(steady > 0.90);
        assert!(erratic < 0.20);
        assert_eq!(compute_hrv_stability_index(&[60.0, 61.0]), None);
    }

    #[test]
    fn test_build_benchmark_snapshots_emits_contract_ids() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let run = RunningBenchmarks {
            vdot: 49.0,
            source_method: "recent_best_effort".to_owned(),
            predictions: Vec::new(),
        };
        let cycle = CyclingBenchmarks {
            estimated_ftp_watts: Some(270),
            w_per_kg: Some(3.6),
            power_curve: Vec::new(),
        };
        let swim = SwimmingBenchmarks {
            critical_swim_speed_sec_per_100m: Some(105.0),
            projected_400m_sec: None,
            projected_1500m_sec: None,
            projected_1900m_sec: None,
        };
        let health = GeneralHealthBenchmarks {
            vo2_max_latest: Some(53.0),
            vo2_max_delta_30d: Some(0.8),
            vo2_max_slope_per_day: Some(0.026),
            zone2_weekly_minutes: 180.0,
            hrv_stability_index: Some(0.84),
        };
        let snaps = build_benchmark_snapshots(&BenchmarkSnapshotInput {
            recorded_date: today,
            running: Some(&run),
            cycling: &cycle,
            swimming: &swim,
            health: &health,
            computed_at: now,
        });
        assert_eq!(snaps.len(), 6);
        assert!(snaps.iter().any(|b| b.id == "2026-12-31__vdot"));
        assert!(snaps.iter().any(|b| b.id == "2026-12-31__css_sec_per_100m"));
    }
}
