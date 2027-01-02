//! Deterministic mocks for credential-free local development, E2E suites, and unit tests.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use serde_json::{Value, json};
use switchback_domain::DecisionLayer;
use tokio::sync::mpsc;

use crate::error::AiError;
use crate::jev::client::SystemOneClient;
use crate::jev::types::{
    Answer, JevModelInfo, JevModelsResponse, JevUsage, Question, SystemOneRequest,
    SystemOneResponse, validate_system_one_request, validate_system_one_response,
};
use crate::llm::provider::LlmProvider;
use crate::llm::tools::tool_names;
use crate::llm::types::{
    LLM_STREAM_CHANNEL_CAPACITY, LlmEventStream, LlmJsonRequest, LlmRequest, LlmResponse,
    LlmStreamEvent, ToolCall, validate_llm_json_request, validate_llm_request,
};
use crate::usage::TokenUsage;

/// Default model name advertised by [`MockSystemOneClient`].
pub const MOCK_JEV_MODEL: &str = "mock-jev-v1";

/// Default model name advertised by [`MockLlmProvider`].
pub const MOCK_LLM_MODEL: &str = "mock-coach-v1";

/// Deterministic [`SystemOneClient`] returning calibrated Switchback triage answers.
#[derive(Default)]
pub struct MockSystemOneClient {
    forced_error: Mutex<Option<AiError>>,
    override_response: Mutex<Option<SystemOneResponse>>,
}

impl MockSystemOneClient {
    /// Creates a new deterministic [`MockSystemOneClient`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Configures the mock to return `err` on the next `evaluate` or `list_models` call.
    ///
    /// Note: uses poison recovery so tests never deadlock after an assertion panic.
    #[must_use]
    pub fn with_error(self, err: AiError) -> Self {
        let mut guard = self
            .forced_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(err);
        drop(guard);
        self
    }

    /// Configures the mock to return a canned [`SystemOneResponse`] from `evaluate`.
    #[must_use]
    pub fn with_response(self, response: SystemOneResponse) -> Self {
        let mut guard = self
            .override_response
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(response);
        drop(guard);
        self
    }

    fn take_error(&self) -> Option<AiError> {
        self.forced_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    fn take_override(&self) -> Option<SystemOneResponse> {
        self.override_response
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}

#[async_trait]
impl SystemOneClient for MockSystemOneClient {
    async fn evaluate(&self, request: &SystemOneRequest) -> Result<SystemOneResponse, AiError> {
        validate_system_one_request(request)?;
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        if let Some(canned) = self.take_override() {
            validate_system_one_response(&canned)?;
            return Ok(canned);
        }
        let response = evaluate_deterministically(request, MOCK_JEV_MODEL);
        validate_system_one_response(&response)?;
        Ok(response)
    }

    async fn list_models(&self) -> Result<JevModelsResponse, AiError> {
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        Ok(JevModelsResponse {
            models: vec![JevModelInfo {
                name: MOCK_JEV_MODEL.to_owned(),
                description: Some("Deterministic local mock System One evaluator.".to_owned()),
                release_date: Some("2026-12-31".to_owned()),
            }],
        })
    }

    fn decision_layer(&self) -> DecisionLayer {
        DecisionLayer::Mock
    }
}

/// Deterministic [`LlmProvider`] emitting realistic Switchback coaching briefings,
/// multi-chunk SSE streams, inline proposal diffs, safe form-cue queries, and JSON triage.
#[derive(Default)]
pub struct MockLlmProvider {
    forced_error: Mutex<Option<AiError>>,
    canned_json: Mutex<Option<String>>,
}

impl MockLlmProvider {
    /// Creates a new deterministic [`MockLlmProvider`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Forces the next call to return `err`.
    #[must_use]
    pub fn with_error(self, err: AiError) -> Self {
        let mut guard = self
            .forced_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(err);
        drop(guard);
        self
    }

    /// Forces the next `generate_json` call to return `payload`.
    #[must_use]
    pub fn with_json_response(self, payload: impl Into<String>) -> Self {
        let mut guard = self
            .canned_json
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(payload.into());
        drop(guard);
        self
    }

    fn take_error(&self) -> Option<AiError> {
        self.forced_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    fn take_canned_json(&self) -> Option<String> {
        self.canned_json
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}

#[async_trait]
impl LlmProvider for MockLlmProvider {
    fn provider_name(&self) -> &'static str {
        "mock"
    }

    fn default_model(&self) -> &str {
        MOCK_LLM_MODEL
    }

    async fn generate(&self, request: &LlmRequest) -> Result<LlmResponse, AiError> {
        validate_llm_request(request)?;
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let user_text = latest_user_text(&request.messages);
        let (content, tool_calls) = build_mock_reply(&user_text, !request.tools.is_empty());
        let finish_reason = if tool_calls.is_empty() {
            "stop"
        } else {
            "tool_calls"
        };
        Ok(LlmResponse {
            content,
            tool_calls,
            finish_reason: finish_reason.to_owned(),
            usage: TokenUsage::new("mock", MOCK_LLM_MODEL, 412, 186),
        })
    }

    async fn generate_json(&self, request: &LlmJsonRequest) -> Result<LlmResponse, AiError> {
        validate_llm_json_request(request)?;
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let content = if let Some(canned) = self.take_canned_json() {
            canned
        } else if request.schema_name.as_deref() == Some("system_one_answers") {
            synthesize_system_one_json(&latest_user_text(&request.messages))
        } else {
            json!({
                "headline": "Swap today's threshold run for Easy Zone 2",
                "situational_brief": "HRV dropped 19.2% below 30-day baseline (47.2 vs 58.4 ms), sleep was 5.3h, and ACWR reached 1.42.",
                "rationale": "Shifting intensity protects your primary Half Marathon plan while trimming supporting load.",
                "recommended_action": "downgrade_today"
            })
            .to_string()
        };
        Ok(LlmResponse {
            content,
            tool_calls: Vec::new(),
            finish_reason: "stop".to_owned(),
            usage: TokenUsage::new("mock", MOCK_LLM_MODEL, 280, 96),
        })
    }

    async fn stream_chat(&self, request: LlmRequest) -> Result<LlmEventStream, AiError> {
        validate_llm_request(&request)?;
        if let Some(err) = self.take_error() {
            return Err(err);
        }
        let user_text = latest_user_text(&request.messages);
        let (full_text, tool_calls) = build_mock_reply(&user_text, !request.tools.is_empty());
        let (tx, rx) = mpsc::channel(LLM_STREAM_CHANNEL_CAPACITY);

        tokio::spawn(async move {
            for call in tool_calls {
                if tx.send(Ok(LlmStreamEvent::ToolCall(call))).await.is_err() {
                    return;
                }
            }
            for chunk in split_into_deltas(&full_text, 4) {
                if tx
                    .send(Ok(LlmStreamEvent::Delta { text: chunk }))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            let usage = TokenUsage::new("mock", MOCK_LLM_MODEL, 412, 186);
            if tx.send(Ok(LlmStreamEvent::Usage(usage))).await.is_err() {
                return;
            }
            let _ = tx
                .send(Ok(LlmStreamEvent::Done {
                    finish_reason: "stop".to_owned(),
                }))
                .await;
        });

        Ok(rx)
    }
}

fn evaluate_deterministically(request: &SystemOneRequest, model: &str) -> SystemOneResponse {
    let answers = request
        .questions
        .iter()
        .map(|(id, q)| (id.clone(), evaluate_question(id, q, &request.state)))
        .collect();

    SystemOneResponse {
        model: model.to_owned(),
        answers,
        usage: JevUsage {
            input_tokens: 180,
            output_tokens: 42,
        },
    }
}

fn evaluate_question(id: &str, question: &Question, state: &Value) -> Answer {
    match question {
        Question::Noul { .. } => Answer::Noul {
            noul: mock_noul_probability(id, state),
        },
        Question::Choice { criteria, .. } => build_mock_choice(
            id,
            criteria,
            state,
            is_fatigued_state(state),
            has_recovery_life_event(state),
        ),
        Question::Score { criteria, .. } => build_mock_score(criteria, is_fatigued_state(state)),
    }
}

fn mock_noul_probability(id: &str, state: &Value) -> f64 {
    match id {
        "overtraining_risk" => bool_prob(is_fatigued_state(state), 0.78, 0.22),
        "missed_key_session" => bool_prob(has_missed_key_session(state), 0.74, 0.12),
        "schedule_conflict" => bool_prob(
            is_fatigued_state(state) || has_recovery_life_event(state),
            0.68,
            0.18,
        ),
        "dangerous_volume_spike" => bool_prob(is_volume_spike_state(state), 0.84, 0.11),
        "unsafe_back_to_back_intensity" => {
            bool_prob(has_back_to_back_hard_sessions(state), 0.82, 0.09)
        }
        "ignores_recovery_constraints" => bool_prob(has_recovery_life_event(state), 0.76, 0.08),
        _ => 0.25,
    }
}

const fn bool_prob(active: bool, when_true: f64, when_false: f64) -> f64 {
    if active { when_true } else { when_false }
}

fn build_mock_score(criteria: &[Value], fatigued: bool) -> Answer {
    let score: f64 = if fatigued { 1.4 } else { 3.3 };
    let max_idx = criteria.len().saturating_sub(1);
    let clamped = score.min(f64::from(u32::try_from(max_idx).unwrap_or(4)));
    let target_idx = if fatigued { 1 } else { 3.min(max_idx) };
    let mut legend = BTreeMap::new();
    let mut probabilities = BTreeMap::new();
    for (idx, desc) in criteria.iter().enumerate() {
        let key = idx.to_string();
        legend.insert(key.clone(), desc.clone());
        let prob = if idx == target_idx {
            0.68
        } else if idx.abs_diff(target_idx) == 1 {
            0.16
        } else {
            0.0
        };
        probabilities.insert(key, prob);
    }
    Answer::Score {
        score: clamped,
        confidence: 0.76,
        legend,
        probabilities,
    }
}

fn build_mock_choice(
    id: &str,
    criteria: &BTreeMap<String, Value>,
    state: &Value,
    fatigued: bool,
    has_severe_event: bool,
) -> Answer {
    let selected = if id == "chat_intent" {
        classify_message_keyword(
            state
                .get("user_message")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        )
    } else if has_severe_event && criteria.contains_key("swap_rest") {
        "swap_rest"
    } else if fatigued && criteria.contains_key("downgrade_today") {
        "downgrade_today"
    } else if criteria.contains_key("keep_plan") {
        "keep_plan"
    } else {
        criteria.keys().next().map_or("general", String::as_str)
    };

    let count = criteria.len().max(1);
    let primary_prob = if count == 1 { 1.0 } else { 0.82 };
    let remainder = if count > 1 {
        let denom = u32::try_from(count - 1).unwrap_or(1);
        (1.0 - primary_prob) / f64::from(denom)
    } else {
        0.0
    };
    let mut probabilities = BTreeMap::new();
    for key in criteria.keys() {
        probabilities.insert(
            key.clone(),
            if key == selected {
                primary_prob
            } else {
                remainder
            },
        );
    }
    Answer::Choice {
        choice: selected.to_owned(),
        confidence: 0.82,
        probabilities,
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

fn classify_message_keyword(message: &str) -> &'static str {
    const RULES: &[(&[&str], &str)] = &[
        (&["form", "drill", "glute", "mobility", "video"], "form_cue"),
        (
            &["swap", "move", "downgrade", "skip", "adjust"],
            "adjust_plan",
        ),
        (&["new plan", "create plan", "build"], "create_plan"),
        (
            &["sick", "flight", "travel", "injured", "sleep"],
            "log_event",
        ),
        (&["why", "explain", "threshold"], "explain_workout"),
        (&["hrv", "acwr", "ctl", "vo2", "pace"], "qa_metrics"),
    ];
    let lower = message.to_ascii_lowercase();
    for &(keywords, intent) in RULES {
        if contains_any(&lower, keywords) {
            return intent;
        }
    }
    "general"
}

fn is_fatigued_state(state: &Value) -> bool {
    let hrv_low = state
        .pointer("/readiness/hrv_delta_pct")
        .and_then(Value::as_f64)
        .is_some_and(|delta| delta <= -15.0);
    let acwr_high = state
        .pointer("/load/acwr")
        .and_then(Value::as_f64)
        .is_some_and(|acwr| acwr >= 1.35);
    let sleep_low = state
        .pointer("/readiness/sleep_duration_min")
        .and_then(Value::as_f64)
        .is_some_and(|mins| mins < 360.0);
    hrv_low || acwr_high || sleep_low
}

fn has_missed_key_session(state: &Value) -> bool {
    state
        .get("missed_key_sessions_7d")
        .and_then(Value::as_u64)
        .is_some_and(|count| count > 0)
}

fn is_volume_spike_state(state: &Value) -> bool {
    let prior = state.get("prior_weekly_load").and_then(Value::as_f64);
    let proposed = state.get("proposed_weekly_load").and_then(Value::as_f64);
    if let (Some(p), Some(n)) = (prior, proposed) {
        return p > 0.0 && n > p * 1.3;
    }
    false
}

fn has_back_to_back_hard_sessions(state: &Value) -> bool {
    let Some(sessions) = state.get("proposed_sessions").and_then(Value::as_array) else {
        return false;
    };
    let is_hard = |v: &Value| {
        matches!(
            v.get("intensity").and_then(Value::as_str),
            Some("threshold" | "vo2_max")
        )
    };
    sessions
        .windows(2)
        .any(|pair| is_hard(&pair[0]) && is_hard(&pair[1]))
}

fn has_recovery_life_event(state: &Value) -> bool {
    state
        .get("active_life_events")
        .and_then(Value::as_array)
        .is_some_and(|events| {
            events.iter().any(|ev| {
                let severe = matches!(
                    ev.get("severity").and_then(Value::as_str),
                    Some("high" | "moderate")
                );
                let recovery_kind = matches!(
                    ev.get("kind").and_then(Value::as_str),
                    Some("illness" | "injury")
                );
                severe && recovery_kind
            })
        })
}

fn synthesize_system_one_json(user_json: &str) -> String {
    let Ok(wrapper) = serde_json::from_str::<Value>(user_json) else {
        return json!({ "answers": {} }).to_string();
    };
    let state = wrapper.get("state").cloned().unwrap_or(Value::Null);
    let questions_val = wrapper.get("questions").cloned().unwrap_or(json!({}));
    let Ok(questions) = serde_json::from_value::<BTreeMap<String, Question>>(questions_val) else {
        return json!({ "answers": {} }).to_string();
    };
    let req = SystemOneRequest {
        model: MOCK_LLM_MODEL.to_owned(),
        state,
        questions,
    };
    let evaluated = evaluate_deterministically(&req, MOCK_LLM_MODEL);
    json!({ "answers": evaluated.answers }).to_string()
}

fn build_mock_reply(user_text: &str, tools_enabled: bool) -> (String, Vec<ToolCall>) {
    const ADJUST_KEYWORDS: &[&str] = &["swap", "downgrade", "adjust", "threshold"];
    const FORM_KEYWORDS: &[&str] = &["glute", "drill", "form", "mobility"];

    let lower = user_text.to_ascii_lowercase();
    let mut tool_calls = Vec::new();
    let mut parts = Vec::new();

    if tools_enabled && contains_any(&lower, ADJUST_KEYWORDS) {
        tool_calls.push(mock_adjust_tool_call());
        parts.push(
            "Based on your recent fatigue signals and elevated ACWR, I drafted a proposal card \
             swapping today's threshold session for a 35-minute Easy Zone 2 run so your primary \
             Half Marathon build stays on track."
                .to_owned(),
        );
    }

    if tools_enabled && contains_any(&lower, FORM_KEYWORDS) {
        tool_calls.push(mock_form_tool_call());
        parts.push(
            "Before you head out, add two controlled sets of Single-Leg Glute Bridges focusing on \
             a level pelvis and zero lumbar arch."
                .to_owned(),
        );
    }

    if parts.is_empty() {
        parts.push(
            "Your readiness trend points to favoring steady aerobic work today. Keep Zone 2 effort \
             relaxed, stay hydrated, and confirm any schedule shifts via a proposal card before \
             intensity builds back up."
                .to_owned(),
        );
    }

    (parts.join(" "), tool_calls)
}

fn mock_adjust_tool_call() -> ToolCall {
    ToolCall {
        id: "tc-adjust-1".to_owned(),
        name: tool_names::PROPOSE_SCHEDULE_ADJUSTMENT.to_owned(),
        arguments: json!({
            "title": "Swap today's threshold run for Easy Zone 2",
            "rationale": "Protects your primary Half Marathon plan while HRV is suppressed and ACWR is elevated.",
            "recommended_action": "downgrade_today",
            "diffs": [
                {
                    "operation": "modify_session",
                    "plan_id": "plan-hm-2027",
                    "session_id": "sess-045",
                    "title": "Easy Aerobic Zone 2",
                    "intensity": "easy",
                    "planned_duration_min": 35,
                    "planned_load": 26.0,
                    "summary": "Reduce 55m Threshold Intervals (62 TSS) to 35m Easy Z2 (26 TSS)."
                }
            ]
        }),
    }
}

fn mock_form_tool_call() -> ToolCall {
    ToolCall {
        id: "tc-form-1".to_owned(),
        name: tool_names::LOOKUP_FORM_CUES.to_owned(),
        arguments: json!({
            "exercise": "Single-Leg Glute Bridge",
            "cues": [
                "Press through full heel without arching lower back",
                "Hold level pelvis for 2 seconds at top",
                "Complete 2 sets x 10 reps per side before easy running"
            ],
            "search_query": "single leg glute bridge running form"
        }),
    }
}

fn latest_user_text(messages: &[crate::llm::types::LlmMessage]) -> String {
    messages
        .iter()
        .rev()
        .find(|msg| msg.role == crate::llm::types::LlmRole::User)
        .map(|msg| msg.content.clone())
        .unwrap_or_default()
}

fn split_into_deltas(text: &str, words_per_chunk: usize) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let total_chunks = words.len().div_ceil(words_per_chunk);
    words
        .chunks(words_per_chunk)
        .enumerate()
        .map(|(idx, slice)| {
            let joined = slice.join(" ");
            if idx + 1 < total_chunks {
                format!("{joined} ")
            } else {
                joined
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "mock_test.rs"]
mod tests;
