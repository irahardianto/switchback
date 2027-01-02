//! Daily physiological baselines, sleep debt, readiness scoring, and overtraining risk triage.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use switchback_domain::{
    Activity, DailyWellness, LifeEvent, LifeEventSeverity, ReadinessBand, ReadinessSnapshot,
    ReadinessStatus, RecoverySensitivity, SportCategory,
};

use crate::load::LoadMetrics;

/// Computes the per-event readiness score deduction for an active [`LifeEventSeverity`].
#[must_use]
pub const fn life_event_severity_penalty(severity: LifeEventSeverity) -> i64 {
    match severity {
        LifeEventSeverity::Low => 2,
        LifeEventSeverity::Moderate => 6,
        LifeEventSeverity::High => 12,
    }
}

/// Computes the capped aggregate readiness score deduction across active [`LifeEvent`] records.
#[must_use]
pub fn life_event_score_penalty(active_events: &[LifeEvent]) -> f64 {
    let mut penalty = 0_i64;
    for event in active_events {
        penalty = penalty.saturating_add(life_event_severity_penalty(event.severity));
    }
    #[allow(clippy::cast_precision_loss)] // ALLOW: capped to <= 25 points.
    let capped = penalty.min(25) as f64;
    capped
}

/// Computes rolling 7-day strength training load ending on `as_of_date`.
#[must_use]
pub fn compute_strength_load_7d(activities: &[Activity], as_of_date: NaiveDate) -> Option<f64> {
    let start = as_of_date - Duration::days(6);
    let mut total = 0.0_f64;
    let mut found = false;
    for act in activities {
        if act.sport_category == SportCategory::Strength
            && act.local_date >= start
            && act.local_date <= as_of_date
            && let Some(tss) = act.training_load.filter(|v| v.is_finite() && *v >= 0.0)
        {
            total += tss;
            found = true;
        }
    }
    found.then_some(total)
}

/// Default target nightly sleep duration (8 hours in seconds).
pub const DEFAULT_TARGET_SLEEP_SEC: i64 = 28_800;

/// Short rolling baseline window in days.
pub const BASELINE_SHORT_DAYS: i64 = 7;

/// Long rolling baseline window in days.
pub const BASELINE_LONG_DAYS: i64 = 30;

/// Engine version stamped into persisted [`ReadinessSnapshot`] records.
pub const READINESS_ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Input data required to compute a deterministic readiness evaluation for `as_of_date`.
#[derive(Debug, Clone, Copy)]
pub struct ReadinessInput<'a> {
    /// Local calendar date being evaluated.
    pub as_of_date: NaiveDate,
    /// Daily wellness history (order-independent; records after `as_of_date` are ignored).
    pub wellness_history: &'a [DailyWellness],
    /// Optional Banister load metrics corresponding to `as_of_date`.
    pub load_metrics: Option<&'a LoadMetrics>,
    /// Target nightly sleep duration in seconds (defaults to 8h if `<= 0`).
    pub target_sleep_sec: i64,
    /// User-selected recovery adaptation sensitivity.
    pub sensitivity: RecoverySensitivity,
    /// Optional rolling 7-day strength load (for snapshot enrichment).
    pub strength_load_7d: Option<f64>,
}

/// Factor contributing positively or negatively to the composite readiness score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadinessFactor {
    /// Machine-readable factor code (e.g., `"hrv_suppression"`, `"sleep_debt"`).
    pub code: String,
    /// Approximate score impact in readiness points (negative = fatigue penalty).
    pub impact: f64,
    /// Concise human-readable explanation with concrete numbers.
    pub summary: String,
}

/// Deterministic heuristic evaluation of overtraining risk prior to Layer 2 Jev escalation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OvertrainingRiskEvaluation {
    /// Normalized heuristic risk score (`0.0..=1.0`).
    pub risk_score: f64,
    /// `true` when deterministic signals warrant escalating to Jev / adaptive proposal generation.
    pub should_escalate: bool,
    /// Machine-readable risk trigger flags that fired.
    pub triggers: Vec<String>,
}

/// Complete deterministic readiness evaluation result for a single date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadinessEvaluation {
    /// Local calendar date evaluated.
    pub date: NaiveDate,
    /// Composite readiness score (`0.0..=100.0`).
    pub score: f64,
    /// Coarse readiness band (`ready` / `caution` / `rest`).
    pub band: ReadinessBand,
    /// Detailed readiness status (`balanced` / `caution` / `overreaching` / `insufficient_data`).
    pub status: ReadinessStatus,
    /// Today's HRV reading (ms), when recorded.
    pub hrv_ms: Option<f64>,
    /// 7-day rolling HRV baseline (ms).
    pub hrv_baseline_7d_ms: Option<f64>,
    /// 30-day rolling HRV baseline (ms) prior to `as_of_date` (or inclusive if no prior history).
    pub hrv_baseline_30d_ms: Option<f64>,
    /// Percentage delta of today's HRV vs the 30-day baseline.
    pub hrv_delta_pct: Option<f64>,
    /// Today's resting HR (bpm), when recorded.
    pub resting_hr_bpm: Option<f64>,
    /// 7-day rolling resting HR baseline (bpm).
    pub rhr_baseline_7d_bpm: Option<f64>,
    /// 30-day rolling resting HR baseline (bpm) prior to `as_of_date`.
    pub rhr_baseline_30d_bpm: Option<f64>,
    /// Resting HR delta vs 30-day baseline (bpm).
    pub rhr_delta_bpm: Option<f64>,
    /// Resting HR percentage delta vs 30-day baseline.
    pub rhr_delta_pct: Option<f64>,
    /// Last night's sleep duration (seconds).
    pub sleep_duration_sec: Option<i64>,
    /// Last night's sleep score (`0..=100`).
    pub sleep_score: Option<i64>,
    /// Cumulative 7-day sleep debt vs target (seconds, `>= 0`).
    pub sleep_debt_sec_7d: Option<i64>,
    /// Morning Body Battery recharge high (`0..=100`).
    pub body_battery_morning: Option<i64>,
    /// Daily average stress level (`0..=100`).
    pub stress_avg: Option<i64>,
    /// Banister chronic training load (`CTL`).
    pub ctl: f64,
    /// Banister acute training load (`ATL`).
    pub atl: f64,
    /// Banister training stress balance (`TSB`).
    pub tsb: f64,
    /// Acute-to-chronic workload ratio (`ACWR`).
    pub acwr: Option<f64>,
    /// Rolling 7-day strength load.
    pub strength_load_7d: Option<f64>,
    /// Deterministic overtraining risk evaluation.
    pub overtraining: OvertrainingRiskEvaluation,
    /// Factors explaining the score deductions or boosts.
    pub factors: Vec<ReadinessFactor>,
}

/// Evaluates unified readiness, rolling baselines, sleep debt, and overtraining risk.
#[must_use]
pub fn evaluate_readiness(input: &ReadinessInput<'_>) -> ReadinessEvaluation {
    let target_sleep = if input.target_sleep_sec > 0 {
        input.target_sleep_sec
    } else {
        DEFAULT_TARGET_SLEEP_SEC
    };

    let filtered: Vec<&DailyWellness> = input
        .wellness_history
        .iter()
        .filter(|w| w.date <= input.as_of_date)
        .collect();
    let signals = compute_baseline_signals(&filtered, input.as_of_date, target_sleep);

    let (ctl, atl, tsb, acwr) = input
        .load_metrics
        .map_or((0.0, 0.0, 0.0, None), |m| (m.ctl, m.atl, m.tsb, m.acwr));

    let mut factors = Vec::new();
    let (score, has_signal) = compute_composite_score(
        &ScoreComponents {
            hrv_delta_pct: signals.hrv_delta_pct,
            hrv_today: signals.hrv_today,
            hrv_30d: signals.hrv_30d,
            rhr_delta_bpm: signals.rhr_delta_bpm,
            rhr_today: signals.rhr_today,
            rhr_30d: signals.rhr_30d,
            sleep_duration_sec: signals.sleep_duration_sec,
            sleep_score: signals.sleep_score,
            sleep_debt_sec_7d: signals.sleep_debt_sec_7d,
            target_sleep_sec: target_sleep,
            body_battery_morning: signals.body_battery_morning,
            stress_avg: signals.stress_avg,
            load_metrics: input.load_metrics,
        },
        &mut factors,
    );

    let overtraining = evaluate_overtraining_risk(&OvertrainingInput {
        hrv_delta_pct: signals.hrv_delta_pct,
        rhr_delta_bpm: signals.rhr_delta_bpm,
        sleep_duration_sec: signals.sleep_duration_sec,
        sleep_debt_sec_7d: signals.sleep_debt_sec_7d,
        body_battery_morning: signals.body_battery_morning,
        stress_avg: signals.stress_avg,
        acwr,
        tsb: input.load_metrics.map(|m| m.tsb),
        sensitivity: input.sensitivity,
    });

    let (band, status) = classify_readiness(score, has_signal, &overtraining, input.sensitivity);

    ReadinessEvaluation {
        date: input.as_of_date,
        score,
        band,
        status,
        hrv_ms: signals.hrv_today,
        hrv_baseline_7d_ms: signals.hrv_7d,
        hrv_baseline_30d_ms: signals.hrv_30d,
        hrv_delta_pct: signals.hrv_delta_pct,
        resting_hr_bpm: signals.rhr_today,
        rhr_baseline_7d_bpm: signals.rhr_7d,
        rhr_baseline_30d_bpm: signals.rhr_30d,
        rhr_delta_bpm: signals.rhr_delta_bpm,
        rhr_delta_pct: signals.rhr_delta_pct,
        sleep_duration_sec: signals.sleep_duration_sec,
        sleep_score: signals.sleep_score,
        sleep_debt_sec_7d: signals.sleep_debt_sec_7d,
        body_battery_morning: signals.body_battery_morning,
        stress_avg: signals.stress_avg,
        ctl,
        atl,
        tsb,
        acwr,
        strength_load_7d: input
            .strength_load_7d
            .filter(|v| v.is_finite() && *v >= 0.0),
        overtraining,
        factors,
    }
}

struct BaselineSignals {
    hrv_today: Option<f64>,
    hrv_7d: Option<f64>,
    hrv_30d: Option<f64>,
    hrv_delta_pct: Option<f64>,
    rhr_today: Option<f64>,
    rhr_7d: Option<f64>,
    rhr_30d: Option<f64>,
    rhr_delta_bpm: Option<f64>,
    rhr_delta_pct: Option<f64>,
    sleep_duration_sec: Option<i64>,
    sleep_score: Option<i64>,
    sleep_debt_sec_7d: Option<i64>,
    body_battery_morning: Option<i64>,
    stress_avg: Option<i64>,
}

fn compute_baseline_signals(
    filtered: &[&DailyWellness],
    as_of_date: NaiveDate,
    target_sleep: i64,
) -> BaselineSignals {
    let today = filtered.iter().copied().find(|w| w.date == as_of_date);

    let hrv_today = today.and_then(extract_hrv_ms);
    let hrv_7d = rolling_mean(
        filtered,
        as_of_date,
        BASELINE_SHORT_DAYS,
        true,
        extract_hrv_ms,
    );
    let hrv_30d = rolling_prior_mean(filtered, as_of_date, BASELINE_LONG_DAYS, extract_hrv_ms);
    let hrv_delta_pct = match (hrv_today, hrv_30d) {
        (Some(cur), Some(base)) if base > 1e-6 => Some((cur - base) / base * 100.0),
        _ => None,
    };

    let rhr_today = today.and_then(extract_rhr_bpm);
    let rhr_7d = rolling_mean(
        filtered,
        as_of_date,
        BASELINE_SHORT_DAYS,
        true,
        extract_rhr_bpm,
    );
    let rhr_30d = rolling_prior_mean(filtered, as_of_date, BASELINE_LONG_DAYS, extract_rhr_bpm);
    let (rhr_delta_bpm, rhr_delta_pct) = match (rhr_today, rhr_30d) {
        (Some(cur), Some(base)) if base > 1e-6 => {
            (Some(cur - base), Some((cur - base) / base * 100.0))
        }
        _ => (None, None),
    };

    let sleep_duration_sec = today
        .and_then(|w| w.sleep.as_ref())
        .and_then(|s| s.duration_sec)
        .filter(|&d| d > 0);
    let sleep_score = today
        .and_then(|w| w.sleep.as_ref())
        .and_then(|s| s.score)
        .filter(|&s| (0..=100).contains(&s));
    let sleep_debt_sec_7d = compute_sleep_debt_7d(filtered, as_of_date, target_sleep);

    let body_battery_morning = today
        .and_then(|w| w.body_battery)
        .and_then(|b| b.morning_high.or(b.charged))
        .filter(|&v| (0..=100).contains(&v));
    let stress_avg = today
        .and_then(|w| w.stress)
        .and_then(|s| s.avg_level)
        .filter(|&v| (0..=100).contains(&v));

    BaselineSignals {
        hrv_today,
        hrv_7d,
        hrv_30d,
        hrv_delta_pct,
        rhr_today,
        rhr_7d,
        rhr_30d,
        rhr_delta_bpm,
        rhr_delta_pct,
        sleep_duration_sec,
        sleep_score,
        sleep_debt_sec_7d,
        body_battery_morning,
        stress_avg,
    }
}

/// Converts a [`ReadinessEvaluation`] into the canonical [`ReadinessSnapshot`] stored on wellness.
#[must_use]
pub fn build_readiness_snapshot(
    eval: &ReadinessEvaluation,
    computed_at: DateTime<Utc>,
) -> ReadinessSnapshot {
    ReadinessSnapshot {
        score: eval.score,
        band: eval.band,
        ctl: eval.ctl,
        atl: eval.atl,
        tsb: eval.tsb,
        acwr: eval.acwr,
        hrv_baseline_7d_ms: eval.hrv_baseline_7d_ms,
        hrv_baseline_30d_ms: eval.hrv_baseline_30d_ms,
        hrv_delta_pct: eval.hrv_delta_pct,
        rhr_baseline_7d_bpm: eval.rhr_baseline_7d_bpm,
        rhr_baseline_30d_bpm: eval.rhr_baseline_30d_bpm,
        rhr_delta_bpm: eval.rhr_delta_bpm,
        sleep_debt_sec: eval.sleep_debt_sec_7d,
        strength_load_7d: eval.strength_load_7d,
        risk_flags: eval.overtraining.triggers.clone(),
        engine_version: READINESS_ENGINE_VERSION.to_owned(),
        computed_at,
    }
}

/// Inputs for the deterministic overtraining heuristic evaluator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OvertrainingInput {
    /// Percentage delta of HRV vs 30-day baseline.
    pub hrv_delta_pct: Option<f64>,
    /// Resting HR elevation in bpm vs 30-day baseline.
    pub rhr_delta_bpm: Option<f64>,
    /// Last night's sleep duration in seconds.
    pub sleep_duration_sec: Option<i64>,
    /// Cumulative 7-day sleep debt in seconds.
    pub sleep_debt_sec_7d: Option<i64>,
    /// Morning Body Battery score (`0..=100`).
    pub body_battery_morning: Option<i64>,
    /// Average daily stress level (`0..=100`).
    pub stress_avg: Option<i64>,
    /// Acute-to-chronic workload ratio.
    pub acwr: Option<f64>,
    /// Training stress balance (`CTL - ATL`).
    pub tsb: Option<f64>,
    /// User adaptation sensitivity setting.
    pub sensitivity: RecoverySensitivity,
}

/// Evaluates deterministic overtraining risk heuristics to decide whether to escalate to Jev.
#[must_use]
pub fn evaluate_overtraining_risk(input: &OvertrainingInput) -> OvertrainingRiskEvaluation {
    let mut risk = 0.0_f64;
    let mut triggers = Vec::new();
    let signals = [
        score_hrv_risk(input.hrv_delta_pct),
        score_rhr_risk(input.rhr_delta_bpm),
        score_acwr_risk(input.acwr),
        score_tsb_risk(input.tsb),
        score_sleep_risk(input.sleep_debt_sec_7d, input.sleep_duration_sec),
        score_body_battery_risk(input.body_battery_morning),
        score_stress_risk(input.stress_avg),
    ];

    for (weight, trigger) in signals.into_iter().flatten() {
        risk += weight;
        triggers.push(trigger.to_owned());
    }

    let clamped_risk = risk.clamp(0.0, 1.0);
    let escalate_threshold = match input.sensitivity {
        RecoverySensitivity::Conservative => 0.30,
        RecoverySensitivity::Balanced => 0.40,
        RecoverySensitivity::Aggressive => 0.55,
    };

    OvertrainingRiskEvaluation {
        risk_score: clamped_risk,
        should_escalate: !triggers.is_empty() && clamped_risk >= escalate_threshold,
        triggers,
    }
}

fn score_low_threshold(
    value: Option<f64>,
    severe: (f64, f64, &'static str),
    moderate: (f64, f64, &'static str),
) -> Option<(f64, &'static str)> {
    let v = value.filter(|x| x.is_finite())?;
    if v <= severe.0 {
        Some((severe.1, severe.2))
    } else if v <= moderate.0 {
        Some((moderate.1, moderate.2))
    } else {
        None
    }
}

fn score_hrv_risk(hrv_delta_pct: Option<f64>) -> Option<(f64, &'static str)> {
    score_low_threshold(
        hrv_delta_pct,
        (-18.0, 0.40, "hrv_severely_suppressed"),
        (-12.0, 0.30, "hrv_suppressed"),
    )
}

fn score_tsb_risk(tsb: Option<f64>) -> Option<(f64, &'static str)> {
    score_low_threshold(
        tsb,
        (-35.0, 0.25, "deep_fatigue_tsb"),
        (-25.0, 0.15, "elevated_fatigue_tsb"),
    )
}

fn score_rhr_risk(rhr_delta_bpm: Option<f64>) -> Option<(f64, &'static str)> {
    let delta = rhr_delta_bpm.filter(|v| v.is_finite())?;
    if delta >= 6.0 {
        Some((0.35, "rhr_strongly_elevated"))
    } else if delta >= 4.0 {
        Some((0.25, "rhr_elevated"))
    } else {
        None
    }
}

fn score_acwr_risk(acwr: Option<f64>) -> Option<(f64, &'static str)> {
    let ratio = acwr.filter(|v| v.is_finite() && *v >= 0.0)?;
    if ratio > 1.5 {
        Some((0.35, "acwr_high_risk"))
    } else if ratio > 1.3 {
        Some((0.20, "acwr_elevated"))
    } else {
        None
    }
}

fn score_sleep_risk(
    sleep_debt_sec_7d: Option<i64>,
    sleep_duration_sec: Option<i64>,
) -> Option<(f64, &'static str)> {
    if sleep_debt_sec_7d.is_some_and(|s| s >= 14_400) {
        Some((0.20, "sleep_debt_high"))
    } else if sleep_duration_sec.is_some_and(|s| s > 0 && s < 19_800) {
        Some((0.15, "acute_sleep_loss"))
    } else {
        None
    }
}

fn score_body_battery_risk(body_battery_morning: Option<i64>) -> Option<(f64, &'static str)> {
    body_battery_morning
        .is_some_and(|bb| bb < 40)
        .then_some((0.15, "low_body_battery"))
}

fn score_stress_risk(stress_avg: Option<i64>) -> Option<(f64, &'static str)> {
    stress_avg
        .is_some_and(|stress| stress >= 55)
        .then_some((0.15, "high_stress"))
}

struct ScoreComponents<'a> {
    hrv_delta_pct: Option<f64>,
    hrv_today: Option<f64>,
    hrv_30d: Option<f64>,
    rhr_delta_bpm: Option<f64>,
    rhr_today: Option<f64>,
    rhr_30d: Option<f64>,
    sleep_duration_sec: Option<i64>,
    sleep_score: Option<i64>,
    sleep_debt_sec_7d: Option<i64>,
    target_sleep_sec: i64,
    body_battery_morning: Option<i64>,
    stress_avg: Option<i64>,
    load_metrics: Option<&'a LoadMetrics>,
}

fn compute_composite_score(
    components: &ScoreComponents<'_>,
    factors: &mut Vec<ReadinessFactor>,
) -> (f64, bool) {
    let mut weighted_sum = 0.0_f64;
    let mut total_weight = 0.0_f64;

    if let Some(hrv_sub) = score_hrv(components, factors) {
        weighted_sum += hrv_sub * 0.30;
        total_weight += 0.30;
    }
    if let Some(sleep_sub) = score_sleep(components, factors) {
        weighted_sum += sleep_sub * 0.25;
        total_weight += 0.25;
    }
    if let Some(rhr_sub) = score_rhr(components, factors) {
        weighted_sum += rhr_sub * 0.15;
        total_weight += 0.15;
    }
    if let Some(energy_sub) = score_battery_and_stress(components, factors) {
        weighted_sum += energy_sub * 0.15;
        total_weight += 0.15;
    }
    if let Some(load_sub) = score_load_balance(components.load_metrics, factors) {
        weighted_sum += load_sub * 0.15;
        total_weight += 0.15;
    }

    if total_weight <= 0.0 {
        return (50.0, false);
    }
    ((weighted_sum / total_weight).clamp(0.0, 100.0), true)
}

fn score_hrv(components: &ScoreComponents<'_>, factors: &mut Vec<ReadinessFactor>) -> Option<f64> {
    let delta = components.hrv_delta_pct.filter(|v| v.is_finite())?;
    let sub = (85.0 + delta * 2.5).clamp(5.0, 100.0);
    if delta <= -10.0 {
        factors.push(ReadinessFactor {
            code: "hrv_suppression".to_owned(),
            impact: ((sub - 85.0) * 0.30).round(),
            summary: format!(
                "HRV {:.1}% below 30-day baseline ({:.1} vs {:.1} ms)",
                delta.abs(),
                components.hrv_today.unwrap_or(0.0),
                components.hrv_30d.unwrap_or(0.0)
            ),
        });
    } else if delta >= 8.0 {
        factors.push(ReadinessFactor {
            code: "hrv_rebound".to_owned(),
            impact: ((sub - 85.0) * 0.30).round(),
            summary: format!("HRV {delta:.1}% above 30-day baseline"),
        });
    }
    Some(sub)
}

fn score_sleep(
    components: &ScoreComponents<'_>,
    factors: &mut Vec<ReadinessFactor>,
) -> Option<f64> {
    let duration_sub = components.sleep_duration_sec.map(|sec| {
        // ALLOW: sleep durations in seconds fit cleanly in f64.
        #[allow(clippy::cast_precision_loss)]
        let ratio = (sec as f64) / (components.target_sleep_sec as f64);
        ((ratio - 0.5) / 0.5 * 60.0 + 35.0).clamp(10.0, 100.0)
    });
    #[allow(clippy::cast_precision_loss)] // ALLOW: sleep scores are bounded 0..=100.
    let score_sub = components.sleep_score.map(|s| s as f64);

    let mut base = match (duration_sub, score_sub) {
        (Some(d), Some(s)) => 0.60 * d + 0.40 * s,
        (Some(d), None) => d,
        (None, Some(s)) => s,
        (None, None) => return None,
    };

    #[allow(clippy::cast_precision_loss)] // ALLOW: sleep debt seconds are bounded by 7 * 86_400.
    let debt_hours = components.sleep_debt_sec_7d.unwrap_or(0).max(0) as f64 / 3600.0;
    let debt_penalty = (debt_hours * 3.0).min(30.0);
    base = (base - debt_penalty).clamp(5.0, 100.0);

    if debt_hours >= 3.0 || components.sleep_duration_sec.is_some_and(|s| s < 21_600) {
        // ALLOW: sleep duration seconds fit accurately in f64.
        #[allow(clippy::cast_precision_loss)]
        let last_hours = components.sleep_duration_sec.unwrap_or(0) as f64 / 3600.0;
        factors.push(ReadinessFactor {
            code: "sleep_debt".to_owned(),
            impact: ((base - 85.0) * 0.25).round(),
            summary: format!(
                "{last_hours:.1}h sleep last night; {debt_hours:.1}h cumulative 7-day debt"
            ),
        });
    }
    Some(base)
}

fn score_rhr(components: &ScoreComponents<'_>, factors: &mut Vec<ReadinessFactor>) -> Option<f64> {
    let delta = components.rhr_delta_bpm.filter(|v| v.is_finite())?;
    let sub = (85.0 - delta * 6.5).clamp(10.0, 100.0);
    if delta >= 3.0 {
        factors.push(ReadinessFactor {
            code: "rhr_elevation".to_owned(),
            impact: ((sub - 85.0) * 0.15).round(),
            summary: format!(
                "Resting HR +{delta:.1} bpm vs 30-day baseline ({:.0} vs {:.1} bpm)",
                components.rhr_today.unwrap_or(0.0),
                components.rhr_30d.unwrap_or(0.0)
            ),
        });
    }
    Some(sub)
}

fn score_battery_and_stress(
    components: &ScoreComponents<'_>,
    factors: &mut Vec<ReadinessFactor>,
) -> Option<f64> {
    #[allow(clippy::cast_precision_loss)] // ALLOW: battery and stress are bounded 0..=100.
    let battery_sub = components
        .body_battery_morning
        .map(|bb| (bb as f64 * 0.9 + 10.0).clamp(10.0, 100.0));
    #[allow(clippy::cast_precision_loss)] // ALLOW: stress level is bounded 0..=100.
    let stress_sub = components
        .stress_avg
        .map(|stress| (110.0 - stress as f64 * 1.2).clamp(10.0, 100.0));

    let combined = match (battery_sub, stress_sub) {
        (Some(b), Some(s)) => 0.55 * b + 0.45 * s,
        (Some(b), None) => b,
        (None, Some(s)) => s,
        (None, None) => return None,
    };

    if components.body_battery_morning.is_some_and(|bb| bb < 45)
        || components.stress_avg.is_some_and(|stress| stress >= 48)
    {
        factors.push(ReadinessFactor {
            code: "recovery_reserve".to_owned(),
            impact: ((combined - 85.0) * 0.15).round(),
            summary: format!(
                "Morning Body Battery {:?}, avg stress {:?}",
                components.body_battery_morning, components.stress_avg
            ),
        });
    }
    Some(combined)
}

fn score_load_balance(
    load_metrics: Option<&LoadMetrics>,
    factors: &mut Vec<ReadinessFactor>,
) -> Option<f64> {
    let load = load_metrics?;
    let mut sub: f64 = match load.acwr {
        Some(acwr) if acwr.is_finite() && acwr > 1.5 => 25.0,
        Some(acwr) if acwr.is_finite() && acwr > 1.3 => 55.0,
        Some(acwr) if acwr.is_finite() && acwr >= 0.8 => 85.0,
        Some(acwr) if acwr.is_finite() && acwr >= 0.0 => 90.0,
        _ => 75.0,
    };
    if load.tsb.is_finite() {
        if load.tsb <= -25.0 {
            sub -= 15.0;
        } else if load.tsb >= 5.0 {
            sub += 8.0;
        }
    }
    let clamped = sub.clamp(10.0, 100.0);

    if let Some(acwr) = load.acwr.filter(|v| v.is_finite() && *v > 1.3) {
        factors.push(ReadinessFactor {
            code: "high_acwr".to_owned(),
            impact: ((clamped - 85.0) * 0.15).round(),
            summary: format!("ACWR at {acwr:.2} (elevated fatigue ramp)"),
        });
    }
    Some(clamped)
}

fn classify_readiness(
    score: f64,
    has_signal: bool,
    overtraining: &OvertrainingRiskEvaluation,
    sensitivity: RecoverySensitivity,
) -> (ReadinessBand, ReadinessStatus) {
    if !has_signal {
        return (ReadinessBand::Caution, ReadinessStatus::InsufficientData);
    }

    let (ready_min, caution_min) = match sensitivity {
        RecoverySensitivity::Conservative => (75.0, 55.0),
        RecoverySensitivity::Balanced => (70.0, 45.0),
        RecoverySensitivity::Aggressive => (62.0, 38.0),
    };

    let band = if score >= ready_min && overtraining.risk_score < 0.70 {
        ReadinessBand::Ready
    } else if score >= caution_min && overtraining.risk_score < 0.85 {
        ReadinessBand::Caution
    } else {
        ReadinessBand::Rest
    };

    let status = match band {
        ReadinessBand::Ready => ReadinessStatus::Balanced,
        ReadinessBand::Caution => {
            if overtraining.should_escalate && overtraining.risk_score >= 0.70 {
                ReadinessStatus::Overreaching
            } else {
                ReadinessStatus::Caution
            }
        }
        ReadinessBand::Rest => ReadinessStatus::Overreaching,
    };

    (band, status)
}

fn extract_hrv_ms(w: &DailyWellness) -> Option<f64> {
    let hrv = w.hrv.as_ref()?;
    hrv.last_night_avg_ms
        .or(hrv.weekly_avg_ms)
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn extract_rhr_bpm(w: &DailyWellness) -> Option<f64> {
    let rhr = w.rhr_bpm?;
    if (25..=140).contains(&rhr) {
        // ALLOW: resting HR is a small positive integer (25..=140).
        #[allow(clippy::cast_precision_loss)]
        Some(rhr as f64)
    } else {
        None
    }
}

fn rolling_mean(
    history: &[&DailyWellness],
    as_of_date: NaiveDate,
    window_days: i64,
    include_today: bool,
    extractor: impl Fn(&DailyWellness) -> Option<f64>,
) -> Option<f64> {
    let start_date = as_of_date - Duration::days(window_days.saturating_sub(1).max(0));
    let end_date = if include_today {
        as_of_date
    } else {
        as_of_date - Duration::days(1)
    };
    mean_in_range(history, start_date, end_date, extractor)
}

fn rolling_prior_mean(
    history: &[&DailyWellness],
    as_of_date: NaiveDate,
    window_days: i64,
    extractor: impl Fn(&DailyWellness) -> Option<f64>,
) -> Option<f64> {
    let prior_start = as_of_date - Duration::days(window_days.max(1));
    let prior_end = as_of_date - Duration::days(1);
    mean_in_range(history, prior_start, prior_end, &extractor)
        .or_else(|| rolling_mean(history, as_of_date, window_days, true, extractor))
}

fn mean_in_range(
    history: &[&DailyWellness],
    start_date: NaiveDate,
    end_date: NaiveDate,
    extractor: impl Fn(&DailyWellness) -> Option<f64>,
) -> Option<f64> {
    if end_date < start_date {
        return None;
    }
    let mut sum = 0.0_f64;
    let mut count = 0_usize;
    for day in history {
        if day.date >= start_date
            && day.date <= end_date
            && let Some(val) = extractor(day)
        {
            sum += val;
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)] // ALLOW: wellness window sample count is small (<= 30).
    let mean = sum / (count as f64);
    mean.is_finite().then_some(mean)
}

fn compute_sleep_debt_7d(
    history: &[&DailyWellness],
    as_of_date: NaiveDate,
    target_sleep_sec: i64,
) -> Option<i64> {
    let start_date = as_of_date - Duration::days(BASELINE_SHORT_DAYS - 1);
    let mut debt = 0_i64;
    let mut saw_any = false;
    for day in history {
        if day.date < start_date || day.date > as_of_date {
            continue;
        }
        if let Some(dur) = day
            .sleep
            .as_ref()
            .and_then(|s| s.duration_sec)
            .filter(|&d| d > 0)
        {
            saw_any = true;
            debt = debt.saturating_add((target_sleep_sec - dur).max(0));
        }
    }
    saw_any.then_some(debt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use switchback_domain::{
        AcwrZone, BodyBatterySummary, HrvStatus, HrvSummary, SleepSummary, StressSummary,
    };

    #[derive(Clone, Copy)]
    struct WellnessFixture {
        date: NaiveDate,
        hrv: Option<f64>,
        rhr: Option<i64>,
        sleep_sec: Option<i64>,
        sleep_score: Option<i64>,
        battery_morning: Option<i64>,
        stress_avg: Option<i64>,
    }

    fn make_wellness(fixture: WellnessFixture) -> DailyWellness {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 6, 0, 0).unwrap();
        DailyWellness {
            date: fixture.date,
            sleep: fixture.sleep_sec.map(|d| SleepSummary {
                duration_sec: Some(d),
                score: fixture.sleep_score,
                ..SleepSummary::default()
            }),
            hrv: fixture.hrv.map(|v| HrvSummary {
                last_night_avg_ms: Some(v),
                status: HrvStatus::Balanced,
                ..HrvSummary::default()
            }),
            rhr_bpm: fixture.rhr,
            body_battery: fixture.battery_morning.map(|m| BodyBatterySummary {
                morning_high: Some(m),
                ..BodyBatterySummary::default()
            }),
            stress: fixture.stress_avg.map(|s| StressSummary {
                avg_level: Some(s),
                ..StressSummary::default()
            }),
            spo2: None,
            weight_kg: None,
            steps: None,
            hydration_ml: None,
            active_kcal: None,
            vo2_max: None,
            fitness_age: None,
            total_daily_tss: 50.0,
            readiness: None,
            sources: vec!["mock".to_owned()],
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn test_evaluate_readiness_empty_history_returns_insufficient_data() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let eval = evaluate_readiness(&ReadinessInput {
            as_of_date: today,
            wellness_history: &[],
            load_metrics: None,
            target_sleep_sec: DEFAULT_TARGET_SLEEP_SEC,
            sensitivity: RecoverySensitivity::Balanced,
            strength_load_7d: None,
        });
        assert_eq!(eval.status, ReadinessStatus::InsufficientData);
        assert_eq!(eval.band, ReadinessBand::Caution);
        assert!((eval.score - 50.0).abs() < 1e-6);
        assert!(!eval.overtraining.should_escalate);
    }

    #[test]
    fn test_evaluate_readiness_detects_suppression_sleep_debt_and_overtraining() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut history = Vec::new();
        for offset in 1..=30 {
            let sleep = if offset <= 6 { 25_200 } else { 28_800 };
            history.push(make_wellness(WellnessFixture {
                date: today - Duration::days(offset),
                hrv: Some(60.0),
                rhr: Some(50),
                sleep_sec: Some(sleep),
                sleep_score: Some(82),
                battery_morning: Some(85),
                stress_avg: Some(24),
            }));
        }
        history.push(make_wellness(WellnessFixture {
            date: today,
            hrv: Some(48.0), // -20% vs 60.0 baseline
            rhr: Some(56),   // +6 bpm vs 50.0 baseline
            sleep_sec: Some(19_080),
            sleep_score: Some(58),
            battery_morning: Some(36),
            stress_avg: Some(58),
        }));

        let load = LoadMetrics {
            date: today,
            daily_tss: 95.0,
            ctl: 58.0,
            atl: 90.0,
            tsb: -32.0,
            acwr: Some(1.52),
            acwr_zone: Some(AcwrZone::HighRisk),
            ctl_delta_28d: Some(8.0),
        };

        let eval = evaluate_readiness(&ReadinessInput {
            as_of_date: today,
            wellness_history: &history,
            load_metrics: Some(&load),
            target_sleep_sec: DEFAULT_TARGET_SLEEP_SEC,
            sensitivity: RecoverySensitivity::Balanced,
            strength_load_7d: Some(42.0),
        });

        assert!((eval.hrv_baseline_30d_ms.unwrap() - 60.0).abs() < 1e-6);
        assert!((eval.hrv_delta_pct.unwrap() - (-20.0)).abs() < 1e-6);
        assert!((eval.rhr_delta_bpm.unwrap() - 6.0).abs() < 1e-6);
        assert!(eval.sleep_debt_sec_7d.unwrap() > 14_400);
        assert_eq!(eval.band, ReadinessBand::Rest);
        assert_eq!(eval.status, ReadinessStatus::Overreaching);
        assert!(eval.overtraining.should_escalate);
        assert!(eval.overtraining.risk_score >= 0.85);
        assert!(eval.score < 45.0);

        let snap =
            build_readiness_snapshot(&eval, Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap());
        assert_eq!(snap.band, ReadinessBand::Rest);
        assert_eq!(snap.strength_load_7d, Some(42.0));
        assert!(!snap.risk_flags.is_empty());
    }

    #[test]
    fn test_evaluate_readiness_well_recovered_athlete_scores_ready() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut history = Vec::new();
        for offset in 0..=30 {
            history.push(make_wellness(WellnessFixture {
                date: today - Duration::days(offset),
                hrv: Some(62.0),
                rhr: Some(49),
                sleep_sec: Some(29_400),
                sleep_score: Some(88),
                battery_morning: Some(90),
                stress_avg: Some(20),
            }));
        }
        let load = LoadMetrics {
            date: today,
            daily_tss: 55.0,
            ctl: 58.0,
            atl: 52.0,
            tsb: 6.0,
            acwr: Some(1.02),
            acwr_zone: Some(AcwrZone::Optimal),
            ctl_delta_28d: Some(4.0),
        };

        let eval = evaluate_readiness(&ReadinessInput {
            as_of_date: today,
            wellness_history: &history,
            load_metrics: Some(&load),
            target_sleep_sec: DEFAULT_TARGET_SLEEP_SEC,
            sensitivity: RecoverySensitivity::Balanced,
            strength_load_7d: None,
        });

        assert_eq!(eval.band, ReadinessBand::Ready);
        assert_eq!(eval.status, ReadinessStatus::Balanced);
        assert!(eval.score >= 80.0);
        assert!(!eval.overtraining.should_escalate);
    }

    #[test]
    fn test_evaluate_overtraining_risk_respects_sensitivity() {
        let input = OvertrainingInput {
            hrv_delta_pct: Some(-13.0),
            rhr_delta_bpm: None,
            sleep_duration_sec: None,
            sleep_debt_sec_7d: None,
            body_battery_morning: None,
            stress_avg: None,
            acwr: None,
            tsb: None,
            sensitivity: RecoverySensitivity::Conservative,
        };
        let conservative = evaluate_overtraining_risk(&input);
        assert!(conservative.should_escalate);

        let balanced = evaluate_overtraining_risk(&OvertrainingInput {
            sensitivity: RecoverySensitivity::Balanced,
            ..input
        });
        assert!(!balanced.should_escalate);
    }
}
