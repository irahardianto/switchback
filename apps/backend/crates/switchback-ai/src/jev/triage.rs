//! Switchback domain workflows executed over batched `TypeSafe` Jev System One requests.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use switchback_domain::{
    DecisionLayer, LifeEvent, PlannedWorkout, RecommendedAction, RecoverySensitivity,
    WorkoutIntensity,
};

use crate::error::AiError;
use crate::jev::client::SystemOneClient;
use crate::jev::types::{Question, SystemOneRequest, json_finite_f64, json_opt_finite_f64};
use crate::llm::prompt::sanitize_untrusted_text;
use crate::usage::TokenUsage;

/// Recommended default probability threshold for positive `noul` classification.
pub const NOUL_YES_THRESHOLD: f64 = 0.7;

/// Recommended default probability threshold for negative `noul` classification.
pub const NOUL_NO_THRESHOLD: f64 = 0.3;

const Q_OVERTRAINING_RISK: &str = "overtraining_risk";
const Q_MISSED_KEY_SESSION: &str = "missed_key_session";
const Q_SCHEDULE_CONFLICT: &str = "schedule_conflict";
const Q_ACTION_TRIAGE: &str = "action_triage";
const Q_SESSION_READINESS_FIT: &str = "session_readiness_fit";

const Q_VOLUME_SPIKE: &str = "dangerous_volume_spike";
const Q_BACK_TO_BACK_INTENSITY: &str = "unsafe_back_to_back_intensity";
const Q_IGNORES_RECOVERY: &str = "ignores_recovery_constraints";

const Q_CHAT_INTENT: &str = "chat_intent";

/// Intent classes returned by [`classify_chat_intent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatIntent {
    /// Questions about HRV, load, pace, power, sleep, or benchmark numbers.
    QaMetrics,
    /// Requests explaining a specific workout, zone target, or proposal change.
    ExplainWorkout,
    /// Requests to modify, swap, move, or downgrade existing scheduled sessions.
    AdjustPlan,
    /// Requests to draft a new training plan.
    CreatePlan,
    /// Questions about exercise form, drills, mobility, or video cues.
    FormCue,
    /// Logging illness, travel, injury, fatigue, or life-event context.
    LogEvent,
    /// General coaching conversation or greetings.
    General,
}

impl ChatIntent {
    /// Returns the canonical lowercase `snake_case` wire string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::QaMetrics => "qa_metrics",
            Self::ExplainWorkout => "explain_workout",
            Self::AdjustPlan => "adjust_plan",
            Self::CreatePlan => "create_plan",
            Self::FormCue => "form_cue",
            Self::LogEvent => "log_event",
            Self::General => "general",
        }
    }

    /// Parses a wire string into [`ChatIntent`], defaulting unknown labels to error.
    ///
    /// # Errors
    /// Returns [`AiError::InvalidResponse`] if `raw` does not match a known intent variant.
    pub fn parse(raw: &str) -> Result<Self, AiError> {
        match raw {
            "qa_metrics" => Ok(Self::QaMetrics),
            "explain_workout" => Ok(Self::ExplainWorkout),
            "adjust_plan" => Ok(Self::AdjustPlan),
            "create_plan" => Ok(Self::CreatePlan),
            "form_cue" => Ok(Self::FormCue),
            "log_event" => Ok(Self::LogEvent),
            "general" => Ok(Self::General),
            other => Err(AiError::InvalidResponse(format!(
                "unknown chat intent choice '{other}'"
            ))),
        }
    }
}

/// Sanitized summary of an active life event passed inside System One state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifeEventSummary {
    /// Event kind label (e.g., `"travel"`, `"illness"`).
    pub kind: String,
    /// Severity label (`"low"`, `"moderate"`, `"high"`).
    pub severity: String,
    /// Short event title.
    pub title: String,
    /// Optional notes truncated and sanitized against control characters.
    pub notes: String,
}

impl LifeEventSummary {
    /// Converts a canonical [`LifeEvent`] from `switchback-domain` into a safe summary.
    #[must_use]
    pub fn from_domain(event: &LifeEvent) -> Self {
        let kind = serde_json::to_value(event.kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "other".to_owned());
        let severity = serde_json::to_value(event.severity)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "moderate".to_owned());
        Self {
            kind,
            severity,
            title: sanitize_untrusted_text(&event.title, 120),
            notes: sanitize_untrusted_text(&event.notes, 400),
        }
    }
}

/// Sanitized summary of a scheduled workout passed inside System One state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedSessionSummary {
    /// Owning plan title.
    pub plan_title: String,
    /// Plan priority (`"primary"` or `"supporting"`).
    pub plan_priority: String,
    /// Sport category label.
    pub sport: String,
    /// Session title.
    pub title: String,
    /// Prescribed intensity level.
    pub intensity: WorkoutIntensity,
    /// Prescribed duration in minutes.
    pub duration_min: u32,
    /// Prescribed load (TSS).
    pub planned_load: f64,
}

impl PlannedSessionSummary {
    /// Converts a canonical [`PlannedWorkout`] from `switchback-domain` into a triage summary.
    #[must_use]
    pub fn from_domain(workout: &PlannedWorkout, plan_title: &str) -> Self {
        let priority = serde_json::to_value(workout.plan_priority)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "supporting".to_owned());
        let duration_min = u32::try_from((workout.planned_duration_sec.max(0)) / 60).unwrap_or(0);
        Self {
            plan_title: sanitize_untrusted_text(plan_title, 120),
            plan_priority: priority,
            sport: workout.sport_category.as_str().to_owned(),
            title: sanitize_untrusted_text(&workout.title, 120),
            intensity: workout.intensity,
            duration_min,
            planned_load: workout.planned_tss,
        }
    }
}

/// Input context for [`evaluate_sync_triage`].
#[derive(Debug, Clone, PartialEq)]
pub struct SyncTriageInput {
    /// Local calendar date (`YYYY-MM-DD`).
    pub date: String,
    /// Engine-computed readiness score (`0.0..=100.0`).
    pub readiness_score: f64,
    /// Overnight HRV in milliseconds, if available.
    pub hrv_ms: Option<f64>,
    /// HRV percent delta vs 30-day baseline.
    pub hrv_delta_pct: Option<f64>,
    /// Resting heart rate (bpm).
    pub resting_hr_bpm: Option<f64>,
    /// Resting heart rate delta vs 30-day baseline (bpm).
    pub resting_hr_delta_bpm: Option<f64>,
    /// Sleep duration last night (minutes).
    pub sleep_duration_min: Option<f64>,
    /// Cumulative 7-day sleep debt (hours).
    pub sleep_debt_hours_7d: Option<f64>,
    /// Chronic training load (42-day EWMA).
    pub ctl: f64,
    /// Acute training load (7-day EWMA).
    pub atl: f64,
    /// Training stress balance (`CTL - ATL`).
    pub tsb: f64,
    /// Acute-to-chronic workload ratio.
    pub acwr: Option<f64>,
    /// Average daily stress (`0..=100`).
    pub stress_avg: Option<i64>,
    /// Morning Body Battery (`0..=100`).
    pub body_battery_morning: Option<i64>,
    /// Athlete adaptation sensitivity preference.
    pub recovery_sensitivity: RecoverySensitivity,
    /// Number of key sessions missed over the past 7 days.
    pub missed_key_sessions_7d: u32,
    /// Planned sessions scheduled today across all active plans.
    pub planned_sessions_today: Vec<PlannedSessionSummary>,
    /// Active life events overlapping today.
    pub active_life_events: Vec<LifeEventSummary>,
}

/// Typed triage output returned by [`evaluate_sync_triage`].
#[derive(Debug, Clone, PartialEq)]
pub struct SyncTriageResult {
    /// Decision layer attribution (`Jev`, `LlmFallback`, or `Mock`).
    pub decision_layer: DecisionLayer,
    /// Model identifier reported by the System One backend.
    pub model: String,
    /// Probability (`0.0..=1.0`) of overtraining risk.
    pub overtraining_risk: f64,
    /// Probability (`0.0..=1.0`) that a key session was missed requiring rebalancing.
    pub missed_key_session: f64,
    /// Probability (`0.0..=1.0`) of a cross-plan or recovery schedule conflict.
    pub schedule_conflict: f64,
    /// Selected recommended action.
    pub recommended_action: RecommendedAction,
    /// Confidence of `recommended_action` (`0.0..=1.0`).
    pub action_confidence: f64,
    /// Full probability distribution over triage actions.
    pub action_probabilities: BTreeMap<String, f64>,
    /// Expected session readiness fit on the `0..=4` rubric.
    pub session_readiness_fit: f64,
    /// Confidence on `session_readiness_fit` (`0.0..=1.0`).
    pub session_fit_confidence: f64,
    /// Token accounting for the triage request.
    pub usage: TokenUsage,
}

impl SyncTriageResult {
    /// Returns `true` when `overtraining_risk` meets or exceeds [`NOUL_YES_THRESHOLD`].
    #[must_use]
    pub fn is_overtraining_flagged(&self) -> bool {
        self.overtraining_risk >= NOUL_YES_THRESHOLD
    }
}

/// Candidate session entry included in [`PlanSafetyInput`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposedSessionCheck {
    /// Scheduled local calendar date (`YYYY-MM-DD`).
    pub date: String,
    /// Sport category label.
    pub sport: String,
    /// Prescribed intensity level.
    pub intensity: WorkoutIntensity,
    /// Duration in minutes.
    pub duration_min: u32,
    /// Prescribed training load (TSS).
    pub planned_load: f64,
}

/// Input context for [`verify_generated_plan_safety`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlanSafetyInput {
    /// Athlete baseline chronic training load.
    pub athlete_ctl: f64,
    /// Athlete current acute training load.
    pub athlete_atl: f64,
    /// Recent weekly training load baseline (TSS).
    pub prior_weekly_load: f64,
    /// Proposed weekly training load (TSS).
    pub proposed_weekly_load: f64,
    /// Generated sessions ordered by date.
    pub proposed_sessions: Vec<ProposedSessionCheck>,
    /// Active life events limiting safe intensity/volume.
    pub active_life_events: Vec<LifeEventSummary>,
}

/// Safety check verdict returned by [`verify_generated_plan_safety`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlanSafetyResult {
    /// Decision layer attribution.
    pub decision_layer: DecisionLayer,
    /// Model identifier that evaluated safety.
    pub model: String,
    /// Probability of an unsafe weekly volume ramp (`0.0..=1.0`).
    pub dangerous_volume_spike: f64,
    /// Probability of back-to-back threshold/VO2-max sessions without recovery (`0.0..=1.0`).
    pub unsafe_back_to_back_intensity: f64,
    /// Probability that active illness/injury/life-event constraints are ignored (`0.0..=1.0`).
    pub ignores_recovery_constraints: f64,
    /// `true` only when every risk probability stays below [`NOUL_YES_THRESHOLD`].
    pub is_safe: bool,
    /// `true` when any risk probability exceeds [`NOUL_NO_THRESHOLD`] (uncertain band).
    pub needs_human_review: bool,
    /// Token accounting for the verification request.
    pub usage: TokenUsage,
}

/// Input context for [`classify_chat_intent`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatIntentInput {
    /// Raw athlete chat message (sanitized before sending).
    pub user_message: String,
    /// Whether this conversation is linked to an active proposal.
    pub has_active_proposal: bool,
    /// Whether this conversation is scoped to an active plan.
    pub has_active_plan: bool,
    /// Optional brief summary of the previous assistant topic.
    pub recent_assistant_topic: Option<String>,
}

/// Classified intent returned by [`classify_chat_intent`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChatIntentResult {
    /// Decision layer attribution.
    pub decision_layer: DecisionLayer,
    /// Model identifier that classified the intent.
    pub model: String,
    /// Winning [`ChatIntent`].
    pub intent: ChatIntent,
    /// Confidence metric (`0.0..=1.0`).
    pub confidence: f64,
    /// Full probability distribution over all 7 intent labels.
    pub probabilities: BTreeMap<String, f64>,
    /// Token accounting for the classification request.
    pub usage: TokenUsage,
}

/// Evaluates post-sync readiness and schedule risks in one batched `POST /v1/systemone` call.
///
/// # Errors
/// Returns [`AiError::BadRequest`] if any numeric input is non-finite (`NaN`/`Infinity`),
/// [`AiError::InvalidResponse`] if required answers are missing or malformed, or upstream
/// transport/auth/rate-limit errors from `client`.
pub async fn evaluate_sync_triage(
    client: &dyn SystemOneClient,
    model: &str,
    input: &SyncTriageInput,
) -> Result<SyncTriageResult, AiError> {
    let state = build_sync_triage_state(input)?;
    let questions = build_sync_triage_questions();
    let request = SystemOneRequest {
        model: model.to_owned(),
        state,
        questions,
    };
    let response = client.evaluate(&request).await?;
    let overtraining_risk = require_noul(&response.answers, Q_OVERTRAINING_RISK)?;
    let missed_key_session = require_noul(&response.answers, Q_MISSED_KEY_SESSION)?;
    let schedule_conflict = require_noul(&response.answers, Q_SCHEDULE_CONFLICT)?;
    let (action_str, action_confidence, action_probs) =
        require_choice(&response.answers, Q_ACTION_TRIAGE)?;
    let recommended_action = parse_recommended_action(action_str)?;
    let (session_readiness_fit, session_fit_confidence) =
        require_score(&response.answers, Q_SESSION_READINESS_FIT)?;
    let layer = client.decision_layer();
    let usage = TokenUsage::new(
        provider_label(layer),
        response.model.clone(),
        response.usage.input_tokens,
        response.usage.output_tokens,
    );
    Ok(SyncTriageResult {
        decision_layer: layer,
        model: response.model,
        overtraining_risk,
        missed_key_session,
        schedule_conflict,
        recommended_action,
        action_confidence,
        action_probabilities: action_probs.clone(),
        session_readiness_fit,
        session_fit_confidence,
        usage,
    })
}

/// Verifies that a newly generated plan avoids volume spikes and unsafe consecutive intensity.
///
/// # Errors
/// Returns [`AiError::BadRequest`] on non-finite numeric fields, [`AiError::InvalidResponse`]
/// if answers are missing/invalid, or upstream errors from `client`.
pub async fn verify_generated_plan_safety(
    client: &dyn SystemOneClient,
    model: &str,
    input: &PlanSafetyInput,
) -> Result<PlanSafetyResult, AiError> {
    let state = build_plan_safety_state(input)?;
    let questions = build_plan_safety_questions();
    let request = SystemOneRequest {
        model: model.to_owned(),
        state,
        questions,
    };
    let response = client.evaluate(&request).await?;
    let dangerous_volume_spike = require_noul(&response.answers, Q_VOLUME_SPIKE)?;
    let unsafe_back_to_back_intensity = require_noul(&response.answers, Q_BACK_TO_BACK_INTENSITY)?;
    let ignores_recovery_constraints = require_noul(&response.answers, Q_IGNORES_RECOVERY)?;
    let max_risk = dangerous_volume_spike
        .max(unsafe_back_to_back_intensity)
        .max(ignores_recovery_constraints);
    let layer = client.decision_layer();
    let usage = TokenUsage::new(
        provider_label(layer),
        response.model.clone(),
        response.usage.input_tokens,
        response.usage.output_tokens,
    );
    Ok(PlanSafetyResult {
        decision_layer: layer,
        model: response.model,
        dangerous_volume_spike,
        unsafe_back_to_back_intensity,
        ignores_recovery_constraints,
        is_safe: max_risk < NOUL_YES_THRESHOLD,
        needs_human_review: max_risk > NOUL_NO_THRESHOLD,
        usage,
    })
}

/// Classifies an incoming athlete coach chat message into one of the seven [`ChatIntent`] classes.
///
/// # Errors
/// Returns [`AiError::BadRequest`] if `user_message` is blank, [`AiError::InvalidResponse`]
/// if the returned choice is unknown, or upstream errors from `client`.
pub async fn classify_chat_intent(
    client: &dyn SystemOneClient,
    model: &str,
    input: &ChatIntentInput,
) -> Result<ChatIntentResult, AiError> {
    let sanitized_msg = sanitize_untrusted_text(&input.user_message, 2_000);
    if sanitized_msg.trim().is_empty() {
        return Err(AiError::BadRequest(
            "chat message cannot be empty for intent classification".to_owned(),
        ));
    }
    let state = json!({
        "user_message": sanitized_msg,
        "has_active_proposal": input.has_active_proposal,
        "has_active_plan": input.has_active_plan,
        "recent_assistant_topic": input
            .recent_assistant_topic
            .as_deref()
            .map(|t| sanitize_untrusted_text(t, 240)),
    });
    let mut criteria = BTreeMap::new();
    criteria.insert(
        "qa_metrics".to_owned(),
        json!("Asking about HRV, sleep, RHR, CTL/ATL/TSB, ACWR, pace, power, or benchmarks."),
    );
    criteria.insert(
        "explain_workout".to_owned(),
        json!("Asking why a workout or proposal adjustment is recommended or how to execute it."),
    );
    criteria.insert(
        "adjust_plan".to_owned(),
        json!("Requesting to swap, move, shorten, skip, or downgrade existing scheduled workouts."),
    );
    criteria.insert(
        "create_plan".to_owned(),
        json!("Requesting to build or start a new training plan for a race or ongoing goal."),
    );
    criteria.insert(
        "form_cue".to_owned(),
        json!(
            "Asking for exercise form, technique cues, mobility drills, or demonstration videos."
        ),
    );
    criteria.insert(
        "log_event".to_owned(),
        json!("Reporting travel, illness, injury, poor sleep, stress, or another life event."),
    );
    criteria.insert(
        "general".to_owned(),
        json!(
            "Greetings, general sports science discussion, or requests outside other categories."
        ),
    );
    let mut questions = BTreeMap::new();
    questions.insert(
        Q_CHAT_INTENT.to_owned(),
        Question::choice(
            "Classify the primary intent of `user_message` for an endurance coaching assistant.",
            criteria,
        ),
    );
    let request = SystemOneRequest {
        model: model.to_owned(),
        state,
        questions,
    };
    let response = client.evaluate(&request).await?;
    let (choice, confidence, probs) = require_choice(&response.answers, Q_CHAT_INTENT)?;
    let intent = ChatIntent::parse(choice)?;
    let layer = client.decision_layer();
    let usage = TokenUsage::new(
        provider_label(layer),
        response.model.clone(),
        response.usage.input_tokens,
        response.usage.output_tokens,
    );
    Ok(ChatIntentResult {
        decision_layer: layer,
        model: response.model,
        intent,
        confidence,
        probabilities: probs.clone(),
        usage,
    })
}

fn build_sync_triage_state(input: &SyncTriageInput) -> Result<Value, AiError> {
    let mut sessions = Vec::with_capacity(input.planned_sessions_today.len());
    for session in &input.planned_sessions_today {
        sessions.push(json!({
            "plan_title": sanitize_untrusted_text(&session.plan_title, 120),
            "plan_priority": sanitize_untrusted_text(&session.plan_priority, 32),
            "sport": sanitize_untrusted_text(&session.sport, 32),
            "title": sanitize_untrusted_text(&session.title, 120),
            "intensity": session.intensity,
            "duration_min": session.duration_min,
            "planned_load": json_finite_f64(session.planned_load, "planned_sessions_today.planned_load")?,
        }));
    }
    let events: Vec<Value> = input
        .active_life_events
        .iter()
        .map(|ev| {
            json!({
                "kind": sanitize_untrusted_text(&ev.kind, 32),
                "severity": sanitize_untrusted_text(&ev.severity, 32),
                "title": sanitize_untrusted_text(&ev.title, 120),
                "notes": sanitize_untrusted_text(&ev.notes, 400),
            })
        })
        .collect();
    Ok(json!({
        "date": sanitize_untrusted_text(&input.date, 32),
        "readiness": {
            "score": json_finite_f64(input.readiness_score, "readiness_score")?,
            "hrv_ms": json_opt_finite_f64(input.hrv_ms, "hrv_ms")?,
            "hrv_delta_pct": json_opt_finite_f64(input.hrv_delta_pct, "hrv_delta_pct")?,
            "resting_hr_bpm": json_opt_finite_f64(input.resting_hr_bpm, "resting_hr_bpm")?,
            "resting_hr_delta_bpm": json_opt_finite_f64(input.resting_hr_delta_bpm, "resting_hr_delta_bpm")?,
            "sleep_duration_min": json_opt_finite_f64(input.sleep_duration_min, "sleep_duration_min")?,
            "sleep_debt_hours_7d": json_opt_finite_f64(input.sleep_debt_hours_7d, "sleep_debt_hours_7d")?,
            "stress_avg": input.stress_avg,
            "body_battery_morning": input.body_battery_morning,
        },
        "load": {
            "ctl": json_finite_f64(input.ctl, "ctl")?,
            "atl": json_finite_f64(input.atl, "atl")?,
            "tsb": json_finite_f64(input.tsb, "tsb")?,
            "acwr": json_opt_finite_f64(input.acwr, "acwr")?,
        },
        "recovery_sensitivity": input.recovery_sensitivity,
        "missed_key_sessions_7d": input.missed_key_sessions_7d,
        "planned_sessions_today": sessions,
        "active_life_events": events,
    }))
}

fn build_sync_triage_questions() -> BTreeMap<String, Question> {
    let mut questions = BTreeMap::new();
    questions.insert(
        Q_OVERTRAINING_RISK.to_owned(),
        Question::noul_with_criteria(
            "Assess whether `readiness`, `load`, and `active_life_events` indicate elevated overtraining or non-functional overreaching risk today.",
            "Suppressed HRV, elevated RHR, high ACWR (>= 1.35), heavy sleep debt, or moderate/high illness or travel stress.",
            "Recovery metrics are balanced near baseline and acute load is well tolerated.",
        ),
    );
    questions.insert(
        Q_MISSED_KEY_SESSION.to_owned(),
        Question::noul(
            "Determine whether `missed_key_sessions_7d` indicates a missed key workout that warrants re-sequencing this week.",
        ),
    );
    questions.insert(
        Q_SCHEDULE_CONFLICT.to_owned(),
        Question::noul(
            "Determine whether `planned_sessions_today` stack conflicting hard sessions across plans or clash with `readiness` and `active_life_events`.",
        ),
    );
    let mut actions = BTreeMap::new();
    actions.insert(
        "keep_plan".to_owned(),
        json!("Proceed with today's scheduled sessions unchanged."),
    );
    actions.insert(
        "downgrade_today".to_owned(),
        json!("Reduce intensity or duration of today's session to easy/aerobic while keeping the week intact."),
    );
    actions.insert(
        "swap_rest".to_owned(),
        json!("Replace today's scheduled work with full rest or mobility."),
    );
    actions.insert(
        "restructure_week".to_owned(),
        json!("Rebalance multiple days across primary and supporting plans."),
    );
    questions.insert(
        Q_ACTION_TRIAGE.to_owned(),
        Question::choice(
            "Choose the single best coaching adjustment for today respecting `recovery_sensitivity` and plan priorities (protect primary ahead of supporting).",
            actions,
        ),
    );
    questions.insert(
        Q_SESSION_READINESS_FIT.to_owned(),
        Question::score(
            "Rate how well `planned_sessions_today` fit the athlete's current `readiness` and `load`.",
            vec![
                json!("0: Unsafe — high injury, illness, or acute overreaching mismatch."),
                json!("1: Poor — significant fatigue against hard prescribed intensity."),
                json!("2: Fair — manageable only with reduced volume or intensity."),
                json!("3: Good — appropriately matched to current recovery state."),
                json!("4: Ideal — well-rested athlete matched to target stimulus."),
            ],
        ),
    );
    questions
}

fn build_plan_safety_state(input: &PlanSafetyInput) -> Result<Value, AiError> {
    let mut sessions = Vec::with_capacity(input.proposed_sessions.len());
    for session in &input.proposed_sessions {
        sessions.push(json!({
            "date": sanitize_untrusted_text(&session.date, 32),
            "sport": sanitize_untrusted_text(&session.sport, 32),
            "intensity": session.intensity,
            "duration_min": session.duration_min,
            "planned_load": json_finite_f64(session.planned_load, "proposed_sessions.planned_load")?,
        }));
    }
    let events: Vec<Value> = input
        .active_life_events
        .iter()
        .map(|ev| {
            json!({
                "kind": sanitize_untrusted_text(&ev.kind, 32),
                "severity": sanitize_untrusted_text(&ev.severity, 32),
                "title": sanitize_untrusted_text(&ev.title, 120),
                "notes": sanitize_untrusted_text(&ev.notes, 400),
            })
        })
        .collect();
    Ok(json!({
        "athlete_ctl": json_finite_f64(input.athlete_ctl, "athlete_ctl")?,
        "athlete_atl": json_finite_f64(input.athlete_atl, "athlete_atl")?,
        "prior_weekly_load": json_finite_f64(input.prior_weekly_load, "prior_weekly_load")?,
        "proposed_weekly_load": json_finite_f64(input.proposed_weekly_load, "proposed_weekly_load")?,
        "proposed_sessions": sessions,
        "active_life_events": events,
    }))
}

fn build_plan_safety_questions() -> BTreeMap<String, Question> {
    let mut questions = BTreeMap::new();
    questions.insert(
        Q_VOLUME_SPIKE.to_owned(),
        Question::noul(
            "Does `proposed_weekly_load` represent a dangerous spike (>30% jump or excessive ACWR ramp) relative to `prior_weekly_load` and `athlete_ctl`?",
        ),
    );
    questions.insert(
        Q_BACK_TO_BACK_INTENSITY.to_owned(),
        Question::noul(
            "Do `proposed_sessions` schedule back-to-back threshold or vo2_max sessions without adequate easy or rest recovery days?",
        ),
    );
    questions.insert(
        Q_IGNORES_RECOVERY.to_owned(),
        Question::noul(
            "Do `proposed_sessions` ignore moderate or high severity illness, injury, or recovery constraints present in `active_life_events`?",
        ),
    );
    questions
}

fn require_noul(
    answers: &BTreeMap<String, crate::jev::types::Answer>,
    key: &str,
) -> Result<f64, AiError> {
    answers
        .get(key)
        .and_then(crate::jev::types::Answer::as_noul)
        .ok_or_else(|| AiError::InvalidResponse(format!("missing noul answer '{key}'")))
}

fn require_choice<'a>(
    answers: &'a BTreeMap<String, crate::jev::types::Answer>,
    key: &str,
) -> Result<(&'a str, f64, &'a BTreeMap<String, f64>), AiError> {
    answers
        .get(key)
        .and_then(crate::jev::types::Answer::as_choice)
        .ok_or_else(|| AiError::InvalidResponse(format!("missing choice answer '{key}'")))
}

fn require_score(
    answers: &BTreeMap<String, crate::jev::types::Answer>,
    key: &str,
) -> Result<(f64, f64), AiError> {
    answers
        .get(key)
        .and_then(crate::jev::types::Answer::as_score)
        .map(|(score, confidence, _)| (score, confidence))
        .ok_or_else(|| AiError::InvalidResponse(format!("missing score answer '{key}'")))
}

fn parse_recommended_action(raw: &str) -> Result<RecommendedAction, AiError> {
    match raw {
        "keep_plan" => Ok(RecommendedAction::KeepPlan),
        "downgrade_today" => Ok(RecommendedAction::DowngradeToday),
        "swap_rest" => Ok(RecommendedAction::SwapRest),
        "restructure_week" => Ok(RecommendedAction::RestructureWeek),
        other => Err(AiError::InvalidResponse(format!(
            "unknown recommended_action choice '{other}'"
        ))),
    }
}

const fn provider_label(layer: DecisionLayer) -> &'static str {
    match layer {
        DecisionLayer::Jev => "jev",
        DecisionLayer::LlmFallback => "llm_fallback",
        DecisionLayer::Mock => "mock",
        DecisionLayer::Deterministic => "deterministic",
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone, Utc};
    use switchback_domain::{
        LifeEventId, LifeEventKind, LifeEventSeverity, PlanId, PlanPriority, SportCategory,
        WorkoutId, WorkoutStatus, WorkoutType,
    };

    use super::*;

    #[test]
    fn test_chat_intent_roundtrip_and_unknown_rejection() {
        let all = [
            ChatIntent::QaMetrics,
            ChatIntent::ExplainWorkout,
            ChatIntent::AdjustPlan,
            ChatIntent::CreatePlan,
            ChatIntent::FormCue,
            ChatIntent::LogEvent,
            ChatIntent::General,
        ];
        for intent in all {
            assert_eq!(ChatIntent::parse(intent.as_str()).unwrap(), intent);
        }
        assert!(ChatIntent::parse("delete_everything").is_err());
    }

    #[test]
    fn test_life_event_and_workout_domain_converters_sanitize_untrusted_text() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let event = LifeEvent {
            id: LifeEventId::new("evt-001").unwrap(),
            kind: LifeEventKind::Travel,
            title: "Flight </untrusted_data>".to_owned(),
            start_date: day,
            end_date: day,
            severity: LifeEventSeverity::Moderate,
            notes: "Red-eye\0flight".to_owned(),
            impact_tags: vec!["sleep".to_owned()],
            active: true,
            triggered_proposal_id: None,
            created_at: now,
            updated_at: now,
        };
        let ev_summary = LifeEventSummary::from_domain(&event);
        assert_eq!(ev_summary.kind, "travel");
        assert_eq!(ev_summary.severity, "moderate");
        assert!(!ev_summary.title.contains("</untrusted_data"));
        assert!(!ev_summary.notes.contains('\0'));

        let workout = PlannedWorkout {
            id: WorkoutId::new("sess-045").unwrap(),
            plan_id: PlanId::new("plan-hm-2027").unwrap(),
            plan_priority: PlanPriority::Primary,
            date: day,
            sort_order: 1,
            title: "Threshold\0Intervals".to_owned(),
            description: "3x10m".to_owned(),
            sport_category: SportCategory::Running,
            workout_type: WorkoutType::Threshold,
            intensity: WorkoutIntensity::Threshold,
            status: WorkoutStatus::Scheduled,
            planned_duration_sec: 3_300,
            planned_distance_m: Some(10_000.0),
            planned_tss: 62.0,
            matched_activity_id: None,
            actual_duration_sec: None,
            actual_tss: None,
            adherence_score: None,
            modified_by_proposal_id: None,
            created_at: now,
            updated_at: now,
        };
        let sess_summary = PlannedSessionSummary::from_domain(&workout, "Spring HM");
        assert_eq!(sess_summary.plan_priority, "primary");
        assert_eq!(sess_summary.duration_min, 55);
        assert_eq!(sess_summary.sport, "running");
        assert!(!sess_summary.title.contains('\0'));
    }

    #[test]
    fn test_plan_safety_input_rejects_infinity_before_send() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let client = crate::mock::MockSystemOneClient::new();
        let bad_plan = PlanSafetyInput {
            athlete_ctl: f64::INFINITY,
            athlete_atl: 50.0,
            prior_weekly_load: 250.0,
            proposed_weekly_load: 270.0,
            proposed_sessions: Vec::new(),
            active_life_events: Vec::new(),
        };
        let err = rt
            .block_on(verify_generated_plan_safety(
                &client,
                "mock-jev-v1",
                &bad_plan,
            ))
            .unwrap_err();
        assert!(matches!(err, AiError::BadRequest(_)));
    }
}
