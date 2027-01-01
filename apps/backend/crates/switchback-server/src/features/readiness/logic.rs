//! Pure validation, aggregation, and triage-summary logic for `readiness` (ZERO I/O).

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use switchback_domain::{
    Activity, DailyWellness, LifeEvent, LifeEventKind, LifeEventSeverity, RecommendedAction,
    validate_date_str,
};
use switchback_engine::{
    DailyLoadPoint, LoadMetrics, ReadinessEvaluation, ReadinessInput, compute_load_series,
    evaluate_readiness,
};

use crate::features::readiness::error::ReadinessError;
use crate::features::readiness::models::{
    ActiveLifeEventSummaryDto, ReadinessFactorDto, ReadinessOverviewResponse, ReadinessSignalsDto,
    ReadinessTrendPointDto, ReadinessTriageDto, TrainingLoadSummaryDto, enum_to_wire,
};

/// Minimum allowed `?days=` parameter on `/readiness/trends`.
pub const MIN_TREND_DAYS: i64 = 7;
/// Maximum allowed `?days=` parameter on `/readiness/trends`.
pub const MAX_TREND_DAYS: i64 = 365;
/// Default `?days=` parameter on `/readiness/trends`.
pub const DEFAULT_TREND_DAYS: i64 = 30;
/// Warmup history fetched prior to evaluation dates for 30d baselines and 28d ACWR.
pub const BASELINE_WARMUP_DAYS: i64 = 69;

/// Parses and validates a `YYYY-MM-DD` date field into [`NaiveDate`].
///
/// # Errors
/// Returns [`ReadinessError::Validation`] if `raw` does not strictly match `YYYY-MM-DD`.
pub fn parse_date_field(field: &str, raw: &str) -> Result<NaiveDate, ReadinessError> {
    validate_date_str(raw.trim()).map_err(|_| ReadinessError::Validation {
        field: field.to_owned(),
        code: "invalid_date".to_owned(),
        message: format!("{field} must be formatted as YYYY-MM-DD"),
    })
}

/// Validates the `?days=` query parameter on `/readiness/trends` (`7..=365`).
///
/// # Errors
/// Returns [`ReadinessError::Validation`] if outside `7..=365`.
pub fn validate_trend_days(days: Option<i64>) -> Result<i64, ReadinessError> {
    let resolved = days.unwrap_or(DEFAULT_TREND_DAYS);
    if !(MIN_TREND_DAYS..=MAX_TREND_DAYS).contains(&resolved) {
        return Err(ReadinessError::Validation {
            field: "days".to_owned(),
            code: "range".to_owned(),
            message: format!("days must be between {MIN_TREND_DAYS} and {MAX_TREND_DAYS}"),
        });
    }
    Ok(resolved)
}

/// Validates that `end_date >= start_date`.
///
/// # Errors
/// Returns [`ReadinessError::Validation`] on field `end_date`.
pub fn validate_date_order(
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> Result<(), ReadinessError> {
    if end_date < start_date {
        return Err(ReadinessError::Validation {
            field: "end_date".to_owned(),
            code: "end_before_start".to_owned(),
            message: "end_date must be greater than or equal to start_date".to_owned(),
        });
    }
    Ok(())
}

/// Parses a wire `kind` string into [`LifeEventKind`].
///
/// # Errors
/// Returns [`ReadinessError::Validation`] on field `kind`.
pub fn parse_life_event_kind(raw: &str) -> Result<LifeEventKind, ReadinessError> {
    match raw.trim() {
        "travel" => Ok(LifeEventKind::Travel),
        "illness" => Ok(LifeEventKind::Illness),
        "injury" => Ok(LifeEventKind::Injury),
        "late_night" => Ok(LifeEventKind::LateNight),
        "high_work_stress" => Ok(LifeEventKind::HighWorkStress),
        "poor_sleep" => Ok(LifeEventKind::PoorSleep),
        "altitude" => Ok(LifeEventKind::Altitude),
        "note" => Ok(LifeEventKind::Note),
        "other" => Ok(LifeEventKind::Other),
        _ => Err(ReadinessError::Validation {
            field: "kind".to_owned(),
            code: "invalid_kind".to_owned(),
            message: "kind must be one of: travel, illness, injury, late_night, high_work_stress, poor_sleep, altitude, note, other".to_owned(),
        }),
    }
}

/// Parses a wire `severity` string into [`LifeEventSeverity`].
///
/// # Errors
/// Returns [`ReadinessError::Validation`] on field `severity`.
pub fn parse_life_event_severity(raw: &str) -> Result<LifeEventSeverity, ReadinessError> {
    match raw.trim() {
        "low" => Ok(LifeEventSeverity::Low),
        "moderate" => Ok(LifeEventSeverity::Moderate),
        "high" => Ok(LifeEventSeverity::High),
        _ => Err(ReadinessError::Validation {
            field: "severity".to_owned(),
            code: "invalid_severity".to_owned(),
            message: "severity must be one of: low, moderate, high".to_owned(),
        }),
    }
}

/// Validates and trims a life event title (`1..=120` chars, no control chars).
///
/// # Errors
/// Returns [`ReadinessError::Validation`] on field `title`.
pub fn validate_title(raw: &str) -> Result<String, ReadinessError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 120 {
        return Err(ReadinessError::Validation {
            field: "title".to_owned(),
            code: "length".to_owned(),
            message: "title must be between 1 and 120 characters".to_owned(),
        });
    }
    if trimmed.chars().any(char::is_control) {
        return Err(ReadinessError::Validation {
            field: "title".to_owned(),
            code: "control_char".to_owned(),
            message: "title must not contain control characters".to_owned(),
        });
    }
    Ok(trimmed.to_owned())
}

/// Validates and trims life event notes (`0..=2000` chars).
///
/// # Errors
/// Returns [`ReadinessError::Validation`] on field `notes`.
pub fn validate_notes(raw: &str) -> Result<String, ReadinessError> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > 2_000 {
        return Err(ReadinessError::Validation {
            field: "notes".to_owned(),
            code: "length".to_owned(),
            message: "notes must not exceed 2000 characters".to_owned(),
        });
    }
    Ok(trimmed.to_owned())
}

/// Derives deterministic impact tags for Layer 2 triage from a [`LifeEventKind`].
#[must_use]
pub fn default_impact_tags(kind: LifeEventKind) -> Vec<String> {
    match kind {
        LifeEventKind::Travel => vec!["sleep_disruption".to_owned(), "time_zone".to_owned()],
        LifeEventKind::Illness => vec!["immune_load".to_owned(), "recovery_priority".to_owned()],
        LifeEventKind::Injury => vec!["load_restriction".to_owned(), "pain_monitoring".to_owned()],
        LifeEventKind::LateNight | LifeEventKind::PoorSleep => {
            vec!["sleep_disruption".to_owned()]
        }
        LifeEventKind::HighWorkStress => vec!["autonomic_stress".to_owned()],
        LifeEventKind::Altitude => vec!["hypoxic_load".to_owned()],
        LifeEventKind::Note | LifeEventKind::Other => Vec::new(),
    }
}

/// Merges daily wellness `total_daily_tss` and activity loads into a single series without double counting.
#[must_use]
pub fn build_daily_load_points(
    wellness: &[DailyWellness],
    activities: &[Activity],
) -> Vec<DailyLoadPoint> {
    let mut activity_totals: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    for act in activities {
        if let Some(tss) = act.training_load.filter(|v| v.is_finite() && *v > 0.0) {
            *activity_totals.entry(act.local_date).or_insert(0.0) += tss;
        }
    }

    let mut merged: BTreeMap<NaiveDate, f64> = activity_totals;
    for day in wellness {
        if day.total_daily_tss.is_finite() && day.total_daily_tss > 0.0 {
            let entry = merged.entry(day.date).or_insert(0.0);
            *entry = (*entry).max(day.total_daily_tss);
        }
    }

    merged
        .into_iter()
        .map(|(date, tss)| DailyLoadPoint { date, tss })
        .collect()
}

pub use switchback_engine::{
    compute_strength_load_7d, life_event_score_penalty, life_event_severity_penalty,
};

/// Returns `true` when `day` contains at least one core physiological wellness signal.
#[must_use]
pub const fn has_physiological_reading(day: &DailyWellness) -> bool {
    day.hrv.is_some()
        || day.sleep.is_some()
        || day.rhr_bpm.is_some()
        || day.body_battery.is_some()
        || day.stress.is_some()
}

/// Returns `today` if it already has a physiological wellness reading; otherwise falls back to
/// the most recent day within `[today - 7d, today)` that has at least one reading.
#[must_use]
pub fn resolve_effective_overview_date(today: NaiveDate, wellness: &[DailyWellness]) -> NaiveDate {
    let today_has_reading = wellness
        .iter()
        .any(|day| day.date == today && has_physiological_reading(day));
    if today_has_reading {
        return today;
    }
    let earliest = today - Duration::days(7);
    wellness
        .iter()
        .filter(|day| day.date >= earliest && day.date < today && has_physiological_reading(day))
        .map(|day| day.date)
        .max()
        .unwrap_or(today)
}

/// Builds a complete [`ReadinessOverviewResponse`] purely from fetched inputs.
#[must_use]
pub fn build_overview_response(
    eval: &ReadinessEvaluation,
    load_metrics: Option<&LoadMetrics>,
    active_events: &[LifeEvent],
    pending_proposal_count: i64,
    computed_at: DateTime<Utc>,
) -> ReadinessOverviewResponse {
    let event_penalty = life_event_score_penalty(active_events);
    let adjusted_score = round_i64((eval.score - event_penalty).clamp(0.0, 100.0));

    let mut factors: Vec<ReadinessFactorDto> = eval
        .factors
        .iter()
        .map(|f| ReadinessFactorDto {
            code: f.code.clone(),
            impact: round_i64(f.impact),
            summary: f.summary.clone(),
        })
        .collect();

    for event in active_events {
        let impact = life_event_severity_penalty(event.severity);
        if impact > 0 {
            factors.push(ReadinessFactorDto {
                code: format!("life_event_{}", enum_to_wire(&event.kind)),
                impact: -impact,
                summary: format!(
                    "Active {} event: {} ({} severity)",
                    enum_to_wire(&event.kind),
                    event.title,
                    enum_to_wire(&event.severity)
                ),
            });
        }
    }

    let triage = build_triage_summary(eval, active_events, adjusted_score);

    ReadinessOverviewResponse {
        date: eval.date,
        score: adjusted_score,
        status: enum_to_wire(&eval.status),
        training_load: TrainingLoadSummaryDto {
            ctl: round_1dp(eval.ctl),
            atl: round_1dp(eval.atl),
            tsb: round_1dp(eval.tsb),
            acwr: eval.acwr.map(round_2dp),
            acwr_zone: load_metrics
                .and_then(|m| m.acwr_zone)
                .map(|z| enum_to_wire(&z)),
        },
        signals: ReadinessSignalsDto {
            hrv_ms: eval.hrv_ms.map(round_1dp),
            hrv_baseline_7d_ms: eval.hrv_baseline_7d_ms.map(round_1dp),
            hrv_baseline_30d_ms: eval.hrv_baseline_30d_ms.map(round_1dp),
            hrv_delta_pct: eval.hrv_delta_pct.map(round_1dp),
            resting_hr_bpm: eval.resting_hr_bpm.map(round_i64),
            resting_hr_baseline_30d: eval.rhr_baseline_30d_bpm.map(round_1dp),
            resting_hr_delta_bpm: eval.rhr_delta_bpm.map(round_1dp),
            sleep_duration_min: eval.sleep_duration_sec.map(|s| s / 60),
            sleep_debt_hours_7d: eval.sleep_debt_sec_7d.map(|s| {
                // ALLOW: 7-day sleep debt seconds fit accurately in f64.
                #[allow(clippy::cast_precision_loss)]
                let hours = (s as f64) / 3_600.0;
                round_1dp(hours)
            }),
            body_battery_morning: eval.body_battery_morning,
            stress_avg: eval.stress_avg,
        },
        triage,
        active_life_events: active_events
            .iter()
            .map(ActiveLifeEventSummaryDto::from)
            .collect(),
        factors,
        pending_proposal_count,
        computed_at,
    }
}

/// Computes ascending trend points across `[start_date, end_date]`.
#[must_use]
pub fn build_trend_points(
    start_date: NaiveDate,
    end_date: NaiveDate,
    wellness: &[DailyWellness],
    activities: &[Activity],
    sensitivity: switchback_domain::RecoverySensitivity,
) -> Vec<ReadinessTrendPointDto> {
    let load_points = build_daily_load_points(wellness, activities);
    let load_series = compute_load_series(&load_points);
    let load_by_date: BTreeMap<NaiveDate, LoadMetrics> =
        load_series.into_iter().map(|m| (m.date, m)).collect();
    let daily_tss_by_date: BTreeMap<NaiveDate, f64> =
        load_points.into_iter().map(|p| (p.date, p.tss)).collect();

    let mut points = Vec::new();
    let mut cursor = start_date;
    while cursor <= end_date {
        let load_metrics = load_by_date.get(&cursor);
        let eval = evaluate_readiness(&ReadinessInput {
            as_of_date: cursor,
            wellness_history: wellness,
            load_metrics,
            target_sleep_sec: switchback_engine::DEFAULT_TARGET_SLEEP_SEC,
            sensitivity,
            strength_load_7d: compute_strength_load_7d(activities, cursor),
        });
        points.push(ReadinessTrendPointDto {
            date: cursor,
            readiness_score: round_i64(eval.score.clamp(0.0, 100.0)),
            status: enum_to_wire(&eval.status),
            ctl: round_1dp(eval.ctl),
            atl: round_1dp(eval.atl),
            tsb: round_1dp(eval.tsb),
            acwr: eval.acwr.map(round_2dp),
            daily_load: round_1dp(daily_tss_by_date.get(&cursor).copied().unwrap_or(0.0)),
            hrv_ms: eval.hrv_ms.map(round_1dp),
            hrv_baseline_7d_ms: eval.hrv_baseline_7d_ms.map(round_1dp),
            hrv_baseline_30d_ms: eval.hrv_baseline_30d_ms.map(round_1dp),
            resting_hr_bpm: eval.resting_hr_bpm.map(round_i64),
            sleep_duration_min: eval.sleep_duration_sec.map(|s| s / 60),
            stress_avg: eval.stress_avg,
        });
        cursor += Duration::days(1);
    }
    points
}

fn build_triage_summary(
    eval: &ReadinessEvaluation,
    active_events: &[LifeEvent],
    adjusted_score: i64,
) -> ReadinessTriageDto {
    let event_bump = active_events
        .iter()
        .map(|e| match e.severity {
            LifeEventSeverity::Low => 0.04,
            LifeEventSeverity::Moderate => 0.10,
            LifeEventSeverity::High => 0.20,
        })
        .fold(0.0_f64, f64::max);

    let overtraining_risk = (eval.overtraining.risk_score + event_bump).clamp(0.0, 1.0);
    let recommended_action = if overtraining_risk >= 0.85 || adjusted_score < 40 {
        RecommendedAction::SwapRest
    } else if overtraining_risk >= 0.65 || adjusted_score < 62 {
        RecommendedAction::DowngradeToday
    } else if active_events
        .iter()
        .any(|e| e.severity == LifeEventSeverity::High)
    {
        RecommendedAction::RestructureWeek
    } else {
        RecommendedAction::KeepPlan
    };

    let missed_key_session = if eval.tsb < -20.0 { 0.22 } else { 0.08 };
    let schedule_conflict = if active_events.is_empty() { 0.08 } else { 0.25 };
    let confidence = if eval.status == switchback_domain::ReadinessStatus::InsufficientData {
        0.35
    } else {
        0.78
    };
    // ALLOW: adjusted_score is clamped to 0..=100.
    #[allow(clippy::cast_precision_loss)]
    let session_readiness_fit = round_1dp(((adjusted_score as f64) / 20.0).clamp(0.0, 5.0));

    ReadinessTriageDto {
        decision_layer: "deterministic".to_owned(),
        overtraining_risk: round_2dp(overtraining_risk),
        missed_key_session: round_2dp(missed_key_session),
        schedule_conflict: round_2dp(schedule_conflict),
        recommended_action: enum_to_wire(&recommended_action),
        confidence: round_2dp(confidence),
        session_readiness_fit,
    }
}

fn round_1dp(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value * 10.0).round() / 10.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn round_2dp(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn round_i64(value: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    // ALLOW: readiness score/impact/bpm values are tightly bounded small numbers.
    #[allow(clippy::cast_possible_truncation)]
    let rounded = value.round() as i64;
    rounded
}

#[cfg(test)]
mod tests {
    use super::*;
    use switchback_domain::{LifeEventId, RecoverySensitivity};

    #[test]
    fn test_validate_trend_days_bounds() {
        assert_eq!(validate_trend_days(None).unwrap(), 30);
        assert_eq!(validate_trend_days(Some(7)).unwrap(), 7);
        assert_eq!(validate_trend_days(Some(365)).unwrap(), 365);
        assert!(validate_trend_days(Some(6)).is_err());
        assert!(validate_trend_days(Some(366)).is_err());
    }

    #[test]
    fn test_parse_life_event_kind_and_severity_validation() {
        assert_eq!(
            parse_life_event_kind("travel").unwrap(),
            LifeEventKind::Travel
        );
        assert_eq!(
            parse_life_event_kind("high_work_stress").unwrap(),
            LifeEventKind::HighWorkStress
        );
        assert!(parse_life_event_kind("vacation").is_err());
        assert_eq!(
            parse_life_event_severity("high").unwrap(),
            LifeEventSeverity::High
        );
        assert!(parse_life_event_severity("extreme").is_err());
    }

    #[test]
    fn test_validate_date_order_rejects_end_before_start() {
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        assert!(validate_date_order(d1, d1).is_ok());
        assert!(validate_date_order(d2, d1).is_ok());
        assert!(validate_date_order(d1, d2).is_err());
    }

    #[test]
    fn test_build_overview_applies_life_event_penalty_and_factors() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let now = Utc::now();
        let eval = evaluate_readiness(&ReadinessInput {
            as_of_date: date,
            wellness_history: &[],
            load_metrics: None,
            target_sleep_sec: switchback_engine::DEFAULT_TARGET_SLEEP_SEC,
            sensitivity: RecoverySensitivity::Balanced,
            strength_load_7d: None,
        });
        let event = LifeEvent {
            id: LifeEventId::new("evt-1").unwrap(),
            kind: LifeEventKind::Travel,
            title: "Red-eye".to_owned(),
            start_date: date,
            end_date: date,
            severity: LifeEventSeverity::Moderate,
            notes: String::new(),
            impact_tags: default_impact_tags(LifeEventKind::Travel),
            active: true,
            triggered_proposal_id: None,
            created_at: now,
            updated_at: now,
        };
        let overview = build_overview_response(&eval, None, &[event], 2, now);
        assert_eq!(overview.score, 44);
        assert_eq!(overview.pending_proposal_count, 2);
        assert_eq!(overview.active_life_events.len(), 1);
        assert!(
            overview
                .factors
                .iter()
                .any(|f| f.code == "life_event_travel")
        );
    }
}
