//! Workout-to-plan matching, adherence scoring, and unified recovery budget scaling.
//!
//! When fatigue rises across parallel training plans, [`scale_recovery_budget`] preserves
//! [`PlanPriority::Primary`] sessions by trimming [`PlanPriority::Supporting`] volume first.

use serde::{Deserialize, Serialize};
use switchback_domain::{
    Activity, ActivityId, AdherenceStatus, PlanId, PlanPriority, PlannedWorkout, ReadinessBand,
    SportCategory, WorkoutId, WorkoutStatus, WorkoutType,
};

use crate::load::sanitize_non_negative;

/// Tolerance settings controlling activity-to-workout matching.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchConfig {
    /// Maximum calendar-day distance between activity and planned session (`0..=7`).
    pub max_date_diff_days: i64,
    /// Minimum composite adherence score required to link an activity (`0.0..=1.0`).
    pub min_match_score: f64,
    /// Ratio threshold above which a matched workout is classified as [`AdherenceStatus::Exceeded`].
    pub exceeded_ratio_threshold: f64,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            max_date_diff_days: 2,
            min_match_score: 0.45,
            exceeded_ratio_threshold: 1.25,
        }
    }
}

/// Deterministic match outcome linking a completed activity to a scheduled workout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkoutMatch {
    /// Matched completed activity identifier.
    pub activity_id: ActivityId,
    /// Matched planned workout identifier.
    pub workout_id: WorkoutId,
    /// Owning plan identifier of the matched workout.
    pub plan_id: PlanId,
    /// Calendar day offset (`activity_date - workout_date`).
    pub date_diff_days: i64,
    /// Composite adherence score (`0.0..=1.0`).
    pub score: f64,
    /// Resulting adherence status.
    pub status: AdherenceStatus,
}

/// Per-workout recommendation produced by unified recovery budget scaling.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScaledWorkoutRecommendation {
    /// Scheduled workout identifier.
    pub workout_id: WorkoutId,
    /// Owning plan identifier.
    pub plan_id: PlanId,
    /// Plan priority at evaluation time.
    pub plan_priority: PlanPriority,
    /// Originally prescribed load (`TSS`).
    pub original_tss: f64,
    /// Recommended load (`TSS`) after fatigue scaling.
    pub recommended_tss: f64,
    /// Originally prescribed duration (seconds).
    pub original_duration_sec: i64,
    /// Recommended duration (seconds) after fatigue scaling.
    pub recommended_duration_sec: i64,
    /// Multiplicative scale factor applied (`0.0..=1.0`).
    pub scale_factor: f64,
    /// `true` when the session was trimmed small enough to recommend skipping/swapping to rest.
    pub recommend_skip: bool,
    /// Concise human-readable reason for the adjustment (or `"unchanged"`).
    pub reason: String,
}

/// Unified multi-plan recovery budget allocation result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecoveryBudgetPlan {
    /// Base unadjusted load budget (`TSS`).
    pub base_budget_tss: f64,
    /// Fatigue-adjusted load budget (`TSS`).
    pub effective_budget_tss: f64,
    /// Sum of originally planned active workout loads (`TSS`).
    pub original_total_tss: f64,
    /// Sum of recommended loads after scaling (`TSS`).
    pub scaled_total_tss: f64,
    /// Total load trimmed from `Supporting` plans (`TSS`).
    pub supporting_reduction_tss: f64,
    /// Total load trimmed from `Primary` plans (`TSS`).
    pub primary_reduction_tss: f64,
    /// Per-workout scaling recommendations sorted deterministically by priority and sort order.
    pub workouts: Vec<ScaledWorkoutRecommendation>,
}

/// Scores how well a single `activity` matches a single `workout`.
///
/// Returns `None` if the workout is rest/skipped, sports are incompatible, or the date distance
/// exceeds `config.max_date_diff_days`.
#[must_use]
pub fn score_activity_match(
    activity: &Activity,
    workout: &PlannedWorkout,
    config: MatchConfig,
) -> Option<WorkoutMatch> {
    if matches!(workout.status, WorkoutStatus::Rest | WorkoutStatus::Skipped) {
        return None;
    }

    let sport_score = sport_compatibility(activity.sport_category, workout.sport_category)?;
    let date_diff = (activity.local_date - workout.date).num_days();
    if date_diff.abs() > config.max_date_diff_days.max(0) {
        return None;
    }
    let date_score = match date_diff.abs() {
        0 => 1.0,
        1 => 0.85,
        2 => 0.65,
        other => {
            // ALLOW: small day counts (<= 7) are exact in f64.
            #[allow(clippy::cast_precision_loss)]
            let decay = 0.65 - 0.15 * ((other - 2) as f64);
            decay.max(0.20)
        }
    };

    let duration_ratio = ratio_score(
        positive_i64_as_f64(activity.duration_sec),
        positive_i64_as_f64(workout.planned_duration_sec),
    );
    let tss_ratio = ratio_score(
        activity.training_load.filter(|v| v.is_finite() && *v > 0.0),
        (workout.planned_tss.is_finite() && workout.planned_tss > 0.0)
            .then_some(workout.planned_tss),
    );

    let volume_score = match (tss_ratio, duration_ratio) {
        (Some((_, tss_s)), Some((_, dur_s))) => 0.60 * tss_s + 0.40 * dur_s,
        (Some((_, tss_s)), None) => tss_s,
        (None, Some((_, dur_s))) => dur_s,
        (None, None) => 0.70,
    };
    let primary_ratio = tss_ratio.or(duration_ratio).map_or(1.0, |(ratio, _)| ratio);

    let score = (sport_score * (0.40 * date_score + 0.60 * volume_score)).clamp(0.0, 1.0);
    if score < config.min_match_score {
        return None;
    }

    let status = if primary_ratio > config.exceeded_ratio_threshold {
        AdherenceStatus::Exceeded
    } else if score >= 0.75 {
        AdherenceStatus::Matched
    } else {
        AdherenceStatus::Partial
    };

    Some(WorkoutMatch {
        activity_id: activity.id.clone(),
        workout_id: workout.id.clone(),
        plan_id: workout.plan_id.clone(),
        date_diff_days: date_diff,
        score,
        status,
    })
}

/// Performs deterministic greedy 1-to-1 matching between completed activities and planned workouts.
///
/// Candidates are ordered by descending score, ascending absolute date offset, then canonical IDs.
#[must_use]
pub fn match_activities_to_workouts(
    activities: &[Activity],
    workouts: &[PlannedWorkout],
    config: MatchConfig,
) -> Vec<WorkoutMatch> {
    let mut candidates = Vec::new();
    for activity in activities {
        for workout in workouts {
            if let Some(candidate) = score_activity_match(activity, workout, config) {
                candidates.push(candidate);
            }
        }
    }

    candidates.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.date_diff_days.abs().cmp(&b.date_diff_days.abs()))
            .then_with(|| a.activity_id.cmp(&b.activity_id))
            .then_with(|| a.workout_id.cmp(&b.workout_id))
    });

    let mut used_activities = Vec::new();
    let mut used_workouts = Vec::new();
    let mut matches = Vec::new();

    for candidate in candidates {
        if used_activities.contains(&candidate.activity_id)
            || used_workouts.contains(&candidate.workout_id)
        {
            continue;
        }
        used_activities.push(candidate.activity_id.clone());
        used_workouts.push(candidate.workout_id.clone());
        matches.push(candidate);
    }

    matches
}

/// Scales parallel planned workouts down to fit the athlete's unified fatigue-adjusted budget.
///
/// Reductions always target [`PlanPriority::Supporting`] sessions **first**.
/// [`PlanPriority::Primary`] sessions are scaled only if removing all supporting volume still
/// leaves the day or week above `effective_budget_tss`.
#[must_use]
pub fn scale_recovery_budget(
    base_budget_tss: f64,
    readiness_band: ReadinessBand,
    acwr: Option<f64>,
    workouts: &[PlannedWorkout],
) -> RecoveryBudgetPlan {
    let base = sanitize_non_negative(base_budget_tss);
    let band_multiplier = match readiness_band {
        ReadinessBand::Ready => {
            if acwr.is_some_and(|v| v.is_finite() && v > 1.3) {
                0.90
            } else {
                1.0
            }
        }
        ReadinessBand::Caution => 0.75,
        ReadinessBand::Rest => 0.45,
    };
    let effective_budget = base * band_multiplier;

    let mut active: Vec<&PlannedWorkout> = workouts
        .iter()
        .filter(|w| !matches!(w.status, WorkoutStatus::Rest | WorkoutStatus::Skipped))
        .collect();
    active.sort_by(|a, b| {
        a.plan_priority
            .rank()
            .cmp(&b.plan_priority.rank())
            .then_with(|| a.date.cmp(&b.date))
            .then_with(|| a.sort_order.cmp(&b.sort_order))
            .then_with(|| a.id.cmp(&b.id))
    });

    let original_total: f64 = active
        .iter()
        .map(|w| sanitize_non_negative(w.planned_tss))
        .sum();
    let mut excess = (original_total - effective_budget).max(0.0);

    let mut recs: Vec<ScaledWorkoutRecommendation> = active
        .iter()
        .map(|w| {
            let tss = sanitize_non_negative(w.planned_tss);
            ScaledWorkoutRecommendation {
                workout_id: w.id.clone(),
                plan_id: w.plan_id.clone(),
                plan_priority: w.plan_priority,
                original_tss: tss,
                recommended_tss: tss,
                original_duration_sec: w.planned_duration_sec.max(0),
                recommended_duration_sec: w.planned_duration_sec.max(0),
                scale_factor: 1.0,
                recommend_skip: false,
                reason: "unchanged".to_owned(),
            }
        })
        .collect();

    let supporting_reduction = reduce_priority_tier(
        &mut recs,
        &active,
        PlanPriority::Supporting,
        &mut excess,
        "trimmed supporting plan first to protect recovery budget",
    );
    let primary_reduction = reduce_primary_tier(&mut recs, &active, readiness_band, &mut excess);

    let scaled_total: f64 = recs.iter().map(|r| r.recommended_tss).sum();
    RecoveryBudgetPlan {
        base_budget_tss: base,
        effective_budget_tss: effective_budget,
        original_total_tss: original_total,
        scaled_total_tss: scaled_total,
        supporting_reduction_tss: supporting_reduction,
        primary_reduction_tss: primary_reduction,
        workouts: recs,
    }
}

fn reduce_priority_tier(
    recs: &mut [ScaledWorkoutRecommendation],
    active: &[&PlannedWorkout],
    priority: PlanPriority,
    excess: &mut f64,
    reason: &str,
) -> f64 {
    if *excess <= 0.0 {
        return 0.0;
    }
    let tier_tss: f64 = recs
        .iter()
        .zip(active.iter())
        .filter(|(r, _)| r.plan_priority == priority)
        .map(|(r, _)| r.recommended_tss)
        .sum();
    if tier_tss <= 0.0 {
        return 0.0;
    }

    let reduction_target = (*excess).min(tier_tss);
    let keep_ratio = ((tier_tss - reduction_target) / tier_tss).clamp(0.0, 1.0);
    let mut reduced = 0.0;

    for rec in recs.iter_mut() {
        if rec.plan_priority != priority || rec.recommended_tss <= 0.0 {
            continue;
        }
        let delta = apply_scale(rec, keep_ratio, reason);
        reduced += delta;
    }
    *excess = (*excess - reduced).max(0.0);
    reduced
}

fn reduce_primary_tier(
    recs: &mut [ScaledWorkoutRecommendation],
    active: &[&PlannedWorkout],
    readiness_band: ReadinessBand,
    excess: &mut f64,
) -> f64 {
    if *excess <= 0.0 {
        return 0.0;
    }
    let reducible_tss: f64 = recs
        .iter()
        .zip(active.iter())
        .filter(|(r, w)| {
            r.plan_priority == PlanPriority::Primary
                && (readiness_band == ReadinessBand::Rest || w.workout_type != WorkoutType::Race)
        })
        .map(|(r, _)| r.recommended_tss)
        .sum();
    if reducible_tss <= 0.0 {
        return 0.0;
    }

    let reduction_target = (*excess).min(reducible_tss);
    let keep_ratio = ((reducible_tss - reduction_target) / reducible_tss).clamp(0.0, 1.0);
    let mut reduced = 0.0;

    for (rec, workout) in recs.iter_mut().zip(active.iter()) {
        if rec.plan_priority != PlanPriority::Primary || rec.recommended_tss <= 0.0 {
            continue;
        }
        if readiness_band != ReadinessBand::Rest && workout.workout_type == WorkoutType::Race {
            continue;
        }
        reduced += apply_scale(
            rec,
            keep_ratio,
            "scaled primary plan after exhausting supporting plan reductions",
        );
    }
    *excess = (*excess - reduced).max(0.0);
    reduced
}

fn apply_scale(rec: &mut ScaledWorkoutRecommendation, keep_ratio: f64, reason: &str) -> f64 {
    let old_tss = rec.recommended_tss;
    rec.recommended_tss = (old_tss * keep_ratio).max(0.0);
    rec.scale_factor = if rec.original_tss > 0.0 {
        (rec.recommended_tss / rec.original_tss).clamp(0.0, 1.0)
    } else {
        keep_ratio
    };
    // ALLOW: workout durations in seconds fit cleanly in f64 precision.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let scaled_duration = ((rec.original_duration_sec as f64) * rec.scale_factor).round() as i64;
    rec.recommended_duration_sec = scaled_duration.max(0);
    rec.recommend_skip = rec.scale_factor < 0.35 || rec.recommended_duration_sec < 900;
    reason.clone_into(&mut rec.reason);
    (old_tss - rec.recommended_tss).max(0.0)
}

fn sport_compatibility(actual: SportCategory, planned: SportCategory) -> Option<f64> {
    if actual == planned {
        return Some(1.0);
    }
    let endurance_match = matches!(
        (actual, planned),
        (
            SportCategory::Running | SportCategory::Cycling | SportCategory::Swimming,
            SportCategory::Triathlon
        ) | (
            SportCategory::Triathlon,
            SportCategory::Running | SportCategory::Cycling | SportCategory::Swimming
        )
    );
    endurance_match.then_some(0.80)
}

fn positive_i64_as_f64(value: i64) -> Option<f64> {
    if value > 0 {
        // ALLOW: duration seconds are well within exact f64 range.
        #[allow(clippy::cast_precision_loss)]
        Some(value as f64)
    } else {
        None
    }
}

fn ratio_score(actual: Option<f64>, planned: Option<f64>) -> Option<(f64, f64)> {
    let act = actual?;
    let plan = planned?;
    if plan <= 0.0 || !act.is_finite() || !plan.is_finite() {
        return None;
    }
    let ratio = act / plan;
    let score = if (0.85..=1.15).contains(&ratio) {
        1.0
    } else if ratio < 0.85 {
        (ratio / 0.85).clamp(0.0, 1.0)
    } else {
        (1.0 - ((ratio - 1.15) * 0.70)).clamp(0.15, 1.0)
    };
    Some((ratio, score))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, NaiveDate, TimeZone, Utc};
    use switchback_domain::{ActivitySource, TssSource, WorkoutIntensity};

    fn test_activity(
        id: &str,
        sport: SportCategory,
        date: NaiveDate,
        duration_sec: i64,
        tss: f64,
    ) -> Activity {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        Activity {
            id: ActivityId::new(id).unwrap(),
            source: ActivitySource::Mock,
            provider_activity_id: id.to_owned(),
            dedup_fingerprint: "0000000000000000".to_owned(),
            name: "Session".to_owned(),
            sport_category: sport,
            provider_activity_type: sport.as_str().to_owned(),
            start_time: now,
            end_time: Some(now),
            local_date: date,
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
            training_load: Some(tss),
            intensity_factor: None,
            tss_source: TssSource::Hr,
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
            created_at: now,
            updated_at: now,
        }
    }

    #[derive(Clone, Copy)]
    struct TestWorkoutSpec<'a> {
        id: &'a str,
        plan_id: &'a str,
        priority: PlanPriority,
        sport: SportCategory,
        date: NaiveDate,
        duration_sec: i64,
        tss: f64,
    }

    fn test_workout(spec: TestWorkoutSpec<'_>) -> PlannedWorkout {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        PlannedWorkout {
            id: WorkoutId::new(spec.id).unwrap(),
            plan_id: PlanId::new(spec.plan_id).unwrap(),
            plan_priority: spec.priority,
            date: spec.date,
            sort_order: 0,
            title: "Planned".to_owned(),
            description: String::new(),
            sport_category: spec.sport,
            workout_type: WorkoutType::Threshold,
            intensity: WorkoutIntensity::Threshold,
            status: WorkoutStatus::Scheduled,
            planned_duration_sec: spec.duration_sec,
            planned_distance_m: None,
            planned_tss: spec.tss,
            matched_activity_id: None,
            actual_duration_sec: None,
            actual_tss: None,
            adherence_score: None,
            modified_by_proposal_id: None,
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn test_match_activities_exact_exceeded_partial_and_greedy_dedup() {
        let d0 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let d1 = d0 + Duration::days(1);
        let activities = vec![
            test_activity("a-run-exact", SportCategory::Running, d0, 3550, 62.0),
            test_activity("a-run-big", SportCategory::Running, d1, 5400, 120.0),
            test_activity("a-swim", SportCategory::Swimming, d0, 1800, 30.0),
        ];
        let workouts = vec![
            test_workout(TestWorkoutSpec {
                id: "w-run-1",
                plan_id: "plan-hm",
                priority: PlanPriority::Primary,
                sport: SportCategory::Running,
                date: d0,
                duration_sec: 3600,
                tss: 60.0,
            }),
            test_workout(TestWorkoutSpec {
                id: "w-run-2",
                plan_id: "plan-hm",
                priority: PlanPriority::Primary,
                sport: SportCategory::Running,
                date: d1,
                duration_sec: 3600,
                tss: 60.0,
            }),
            test_workout(TestWorkoutSpec {
                id: "w-bike",
                plan_id: "plan-bike",
                priority: PlanPriority::Supporting,
                sport: SportCategory::Cycling,
                date: d0,
                duration_sec: 3600,
                tss: 60.0,
            }),
        ];

        let matches = match_activities_to_workouts(&activities, &workouts, MatchConfig::default());
        assert_eq!(matches.len(), 2);
        let exact = matches
            .iter()
            .find(|m| m.workout_id.as_str() == "w-run-1")
            .unwrap();
        assert_eq!(exact.activity_id.as_str(), "a-run-exact");
        assert_eq!(exact.status, AdherenceStatus::Matched);
        assert!(exact.score > 0.95);

        let exceeded = matches
            .iter()
            .find(|m| m.workout_id.as_str() == "w-run-2")
            .unwrap();
        assert_eq!(exceeded.activity_id.as_str(), "a-run-big");
        assert_eq!(exceeded.status, AdherenceStatus::Exceeded);
    }

    #[test]
    fn test_score_activity_match_rejects_rest_and_out_of_window() {
        let d0 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let activity = test_activity("a1", SportCategory::Running, d0, 3600, 60.0);
        let mut rest = test_workout(TestWorkoutSpec {
            id: "w-rest",
            plan_id: "p1",
            priority: PlanPriority::Primary,
            sport: SportCategory::Running,
            date: d0,
            duration_sec: 0,
            tss: 0.0,
        });
        rest.status = WorkoutStatus::Rest;
        assert!(score_activity_match(&activity, &rest, MatchConfig::default()).is_none());

        let far = test_workout(TestWorkoutSpec {
            id: "w-far",
            plan_id: "p1",
            priority: PlanPriority::Primary,
            sport: SportCategory::Running,
            date: d0 + Duration::days(5),
            duration_sec: 3600,
            tss: 60.0,
        });
        assert!(score_activity_match(&activity, &far, MatchConfig::default()).is_none());
    }

    #[test]
    fn test_scale_recovery_budget_trims_supporting_before_primary() {
        let d0 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let workouts = vec![
            test_workout(TestWorkoutSpec {
                id: "w-primary",
                plan_id: "plan-hm",
                priority: PlanPriority::Primary,
                sport: SportCategory::Running,
                date: d0,
                duration_sec: 3600,
                tss: 60.0,
            }),
            test_workout(TestWorkoutSpec {
                id: "w-supporting",
                plan_id: "plan-strength",
                priority: PlanPriority::Supporting,
                sport: SportCategory::Strength,
                date: d0,
                duration_sec: 3600,
                tss: 40.0,
            }),
        ];

        // Caution scales 100 base budget -> 75 effective; excess is 25, absorbed wholly by supporting.
        let plan = scale_recovery_budget(100.0, ReadinessBand::Caution, Some(1.42), &workouts);
        assert!((plan.effective_budget_tss - 75.0).abs() < 1e-6);
        assert!((plan.supporting_reduction_tss - 25.0).abs() < 1e-6);
        assert!((plan.primary_reduction_tss - 0.0).abs() < 1e-6);
        assert!((plan.workouts[0].recommended_tss - 60.0).abs() < 1e-6);
        assert!((plan.workouts[1].recommended_tss - 15.0).abs() < 1e-6);
        assert!(!plan.workouts[0].recommend_skip);

        // Rest scales 100 base budget -> 45 effective; wipes supporting (40) then trims primary by 15.
        let rest_plan = scale_recovery_budget(100.0, ReadinessBand::Rest, Some(1.55), &workouts);
        assert!((rest_plan.supporting_reduction_tss - 40.0).abs() < 1e-6);
        assert!((rest_plan.primary_reduction_tss - 15.0).abs() < 1e-6);
        assert!((rest_plan.workouts[0].recommended_tss - 45.0).abs() < 1e-6);
        assert!(rest_plan.workouts[1].recommend_skip);
    }

    #[test]
    fn test_scale_recovery_budget_ready_with_high_acwr_applies_modest_trim() {
        let d0 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let workouts = vec![test_workout(TestWorkoutSpec {
            id: "w-primary",
            plan_id: "plan-hm",
            priority: PlanPriority::Primary,
            sport: SportCategory::Running,
            date: d0,
            duration_sec: 3600,
            tss: 100.0,
        })];
        let plan = scale_recovery_budget(100.0, ReadinessBand::Ready, Some(1.35), &workouts);
        assert!((plan.effective_budget_tss - 90.0).abs() < 1e-6);
        assert!((plan.primary_reduction_tss - 10.0).abs() < 1e-6);
    }
}
