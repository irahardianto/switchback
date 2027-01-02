//! Exact `TypeSafe` Jev `OpenAPI` 3.1.0 request, question, answer, and response types.
//!
//! Matches `.agentwork/scout-tech.md` §1 (`v0.2.0`):
//! - `POST /v1/systemone` with `model: "jev-latest"`
//! - `Answer::Noul` intentionally contains **no** `confidence` field.
//! - Rejects non-finite floats (`NaN`/`Infinity`), nesting deeper than 64 levels, and
//!   out-of-range option/level counts before transmitting over HTTP.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::error::AiError;

/// Default HTTPS base URL for the `TypeSafe` Jev API.
pub const DEFAULT_JEV_BASE_URL: &str = "https://api.typesafe.ai";

/// Recommended rolling model alias for `TypeSafe` Jev System One.
pub const DEFAULT_JEV_MODEL: &str = "jev-latest";

/// Maximum request payload size accepted by Jev (32 MiB).
pub const MAX_JEV_BODY_BYTES: usize = 32 * 1024 * 1024;

/// Maximum JSON object/array nesting depth accepted by Jev.
pub const MAX_JEV_JSON_DEPTH: usize = 64;

/// Maximum option count allowed in a `choice` question.
pub const MAX_JEV_CHOICE_OPTIONS: usize = 255;

/// Maximum level count allowed in a `score` question.
pub const MAX_JEV_SCORE_LEVELS: usize = 10;

/// Request body sent to `POST /v1/systemone`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemOneRequest {
    /// Model name or alias (e.g., `"jev-latest"`).
    pub model: String,
    /// Structured JSON state (`string | object | array`) evaluated by all questions.
    pub state: Value,
    /// Caller-keyed map of self-contained questions evaluated in parallel.
    pub questions: BTreeMap<String, Question>,
}

/// Optional explicit true/false criteria attached to a `noul` question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoulCriteria {
    /// Condition defining a `true` (1.0) answer.
    #[serde(rename = "true", skip_serializing_if = "Option::is_none")]
    pub when_true: Option<Value>,
    /// Condition defining a `false` (0.0) answer.
    #[serde(rename = "false", skip_serializing_if = "Option::is_none")]
    pub when_false: Option<Value>,
}

/// Tagged System One question primitive (`noul`, `choice`, or `score`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Question {
    /// Binary probability judgment returning `0.0..=1.0` without a separate confidence field.
    Noul {
        /// Self-contained yes/no evaluation instructions.
        instructions: Value,
        /// Optional explicit criteria for `true` and `false`.
        #[serde(skip_serializing_if = "Option::is_none")]
        criteria: Option<NoulCriteria>,
    },
    /// Mutually exclusive categorical selection over `1..=255` options.
    Choice {
        /// Optional self-contained selection instructions.
        #[serde(skip_serializing_if = "Option::is_none")]
        instructions: Option<Value>,
        /// Map of option name -> option description (or `null`).
        criteria: BTreeMap<String, Value>,
    },
    /// Ordered rubric rating returning expected level index across `1..=10` levels.
    Score {
        /// Optional self-contained rating instructions.
        #[serde(skip_serializing_if = "Option::is_none")]
        instructions: Option<Value>,
        /// Ordered concrete level descriptions indexed `0..n-1`.
        criteria: Vec<Value>,
    },
}

impl Question {
    /// Constructs a `noul` question from plain-text instructions.
    #[must_use]
    pub fn noul(instructions: impl Into<String>) -> Self {
        Self::Noul {
            instructions: Value::String(instructions.into()),
            criteria: None,
        }
    }

    /// Constructs a `noul` question with explicit true/false criteria.
    #[must_use]
    pub fn noul_with_criteria(
        instructions: impl Into<String>,
        when_true: impl Into<String>,
        when_false: impl Into<String>,
    ) -> Self {
        Self::Noul {
            instructions: Value::String(instructions.into()),
            criteria: Some(NoulCriteria {
                when_true: Some(Value::String(when_true.into())),
                when_false: Some(Value::String(when_false.into())),
            }),
        }
    }

    /// Constructs a `choice` question with instructions and labeled option criteria.
    #[must_use]
    pub fn choice(instructions: impl Into<String>, criteria: BTreeMap<String, Value>) -> Self {
        Self::Choice {
            instructions: Some(Value::String(instructions.into())),
            criteria,
        }
    }

    /// Constructs a `score` question with ordered level descriptions.
    #[must_use]
    pub fn score(instructions: impl Into<String>, criteria: Vec<Value>) -> Self {
        Self::Score {
            instructions: Some(Value::String(instructions.into())),
            criteria,
        }
    }
}

/// Tagged System One answer primitive (`noul`, `choice`, or `score`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Answer {
    /// Probability of yes/true (`0.0..=1.0`). Per `OpenAPI` 3.1.0, `noul` has NO `confidence` field.
    Noul {
        /// Probability that the predicate holds (`0.0..=1.0`).
        noul: f64,
    },
    /// Selected option with normalized confidence and full probability distribution.
    Choice {
        /// Winning option key.
        choice: String,
        /// Normalized distance from uniform (`0.0..=1.0`).
        confidence: f64,
        /// Probability assigned to each candidate option.
        probabilities: BTreeMap<String, f64>,
    },
    /// Probability-weighted expected level with confidence, legend, and distribution.
    Score {
        /// Expected score (`sum(i * p_i)`).
        score: f64,
        /// Confidence metric (`0.0..=1.0`).
        confidence: f64,
        /// Map of stringified level index (`"0"`, `"1"`, ...) to description.
        legend: BTreeMap<String, Value>,
        /// Map of stringified level index (`"0"`, `"1"`, ...) to probability.
        probabilities: BTreeMap<String, f64>,
    },
}

impl Answer {
    /// Extracts the `noul` probability when this answer is [`Answer::Noul`].
    #[must_use]
    pub const fn as_noul(&self) -> Option<f64> {
        match self {
            Self::Noul { noul } => Some(*noul),
            Self::Choice { .. } | Self::Score { .. } => None,
        }
    }

    /// Extracts `(choice, confidence, probabilities)` when this answer is [`Answer::Choice`].
    #[must_use]
    pub fn as_choice(&self) -> Option<(&str, f64, &BTreeMap<String, f64>)> {
        match self {
            Self::Choice {
                choice,
                confidence,
                probabilities,
            } => Some((choice.as_str(), *confidence, probabilities)),
            Self::Noul { .. } | Self::Score { .. } => None,
        }
    }

    /// Extracts `(score, confidence, probabilities)` when this answer is [`Answer::Score`].
    #[must_use]
    pub const fn as_score(&self) -> Option<(f64, f64, &BTreeMap<String, f64>)> {
        match self {
            Self::Score {
                score,
                confidence,
                probabilities,
                ..
            } => Some((*score, *confidence, probabilities)),
            Self::Noul { .. } | Self::Choice { .. } => None,
        }
    }
}

/// Token usage reported by `POST /v1/systemone`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JevUsage {
    /// Prompt/state/question input tokens billed.
    pub input_tokens: u64,
    /// Output evaluation tokens billed.
    pub output_tokens: u64,
}

/// Response body returned by `POST /v1/systemone`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemOneResponse {
    /// Concrete model version that evaluated the request (e.g., `"jev-1.14.0"`).
    pub model: String,
    /// Map of caller `question_id` -> typed [`Answer`].
    pub answers: BTreeMap<String, Answer>,
    /// Token usage accounting for the request.
    pub usage: JevUsage,
}

/// Model metadata entry returned by `GET /v1/models`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JevModelInfo {
    /// Model identifier or alias.
    pub name: String,
    /// Optional human-readable description.
    #[serde(default)]
    pub description: Option<String>,
    /// Optional release date string.
    #[serde(default)]
    pub release_date: Option<String>,
}

/// Response body returned by `GET /v1/models`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JevModelsResponse {
    /// Available Jev models.
    #[serde(default)]
    pub models: Vec<JevModelInfo>,
}

/// Converts a finite `f64` into a JSON number, rejecting `NaN` and `Infinity`.
///
/// # Errors
/// Returns [`AiError::BadRequest`] when `value` is `NaN`, `+inf`, or `-inf`.
pub fn json_finite_f64(value: f64, field: &str) -> Result<Value, AiError> {
    if !value.is_finite() {
        return Err(AiError::BadRequest(format!(
            "field '{field}' must be a finite number (got {value})"
        )));
    }
    let num = Number::from_f64(value).ok_or_else(|| {
        AiError::BadRequest(format!(
            "field '{field}' could not be encoded as JSON number"
        ))
    })?;
    Ok(Value::Number(num))
}

/// Converts an optional `f64` into a JSON number or `null`, rejecting non-finite values.
///
/// # Errors
/// Returns [`AiError::BadRequest`] when `value` is `Some(v)` and `v` is not finite.
pub fn json_opt_finite_f64(value: Option<f64>, field: &str) -> Result<Value, AiError> {
    match value {
        Some(v) => json_finite_f64(v, field),
        None => Ok(Value::Null),
    }
}

/// Validates a [`SystemOneRequest`] against Jev `OpenAPI` 3.1.0 constraints prior to send.
///
/// # Errors
/// Returns [`AiError::BadRequest`] if the model or question set is empty, nesting depth
/// exceeds 64, option/level counts are out of range, or the serialized body exceeds 32 MiB.
pub fn validate_system_one_request(request: &SystemOneRequest) -> Result<(), AiError> {
    if request.model.trim().is_empty() {
        return Err(AiError::BadRequest("jev model cannot be empty".to_owned()));
    }
    if request.questions.is_empty() {
        return Err(AiError::BadRequest(
            "jev request requires at least one question".to_owned(),
        ));
    }
    check_json_depth(&request.state, 1, "state")?;
    for (id, question) in &request.questions {
        if id.trim().is_empty() {
            return Err(AiError::BadRequest(
                "jev question id cannot be empty".to_owned(),
            ));
        }
        validate_question(id, question)?;
    }
    let encoded = serde_json::to_vec(request)
        .map_err(|err| AiError::BadRequest(format!("jev request json encode failed: {err}")))?;
    if encoded.len() > MAX_JEV_BODY_BYTES {
        return Err(AiError::BadRequest(format!(
            "jev request body exceeds {MAX_JEV_BODY_BYTES} byte limit"
        )));
    }
    Ok(())
}

/// Validates a [`SystemOneResponse`] ensuring all probabilities, scores, and confidences are finite.
///
/// # Errors
/// Returns [`AiError::InvalidResponse`] if any numeric field is non-finite or out of range.
pub fn validate_system_one_response(response: &SystemOneResponse) -> Result<(), AiError> {
    for (id, answer) in &response.answers {
        match answer {
            Answer::Noul { noul } => ensure_unit_interval(*noul, id, "noul")?,
            Answer::Choice {
                choice,
                confidence,
                probabilities,
            } => validate_choice_answer(id, choice, *confidence, probabilities)?,
            Answer::Score {
                score,
                confidence,
                probabilities,
                ..
            } => validate_score_answer(id, *score, *confidence, probabilities)?,
        }
    }
    Ok(())
}

fn validate_choice_answer(
    id: &str,
    choice: &str,
    confidence: f64,
    probabilities: &BTreeMap<String, f64>,
) -> Result<(), AiError> {
    if choice.trim().is_empty() {
        return Err(AiError::InvalidResponse(format!(
            "jev choice answer '{id}' had empty choice"
        )));
    }
    validate_confidence_and_probs(id, confidence, probabilities)
}

fn validate_score_answer(
    id: &str,
    score: f64,
    confidence: f64,
    probabilities: &BTreeMap<String, f64>,
) -> Result<(), AiError> {
    if !score.is_finite() || score < 0.0 {
        return Err(AiError::InvalidResponse(format!(
            "jev score answer '{id}' had invalid score {score}"
        )));
    }
    validate_confidence_and_probs(id, confidence, probabilities)
}

fn validate_confidence_and_probs(
    id: &str,
    confidence: f64,
    probabilities: &BTreeMap<String, f64>,
) -> Result<(), AiError> {
    ensure_unit_interval(confidence, id, "confidence")?;
    for (label, prob) in probabilities {
        ensure_unit_interval(*prob, id, label)?;
    }
    Ok(())
}

fn validate_question(id: &str, question: &Question) -> Result<(), AiError> {
    match question {
        Question::Noul {
            instructions,
            criteria,
        } => validate_noul_question(id, instructions, criteria.as_ref()),
        Question::Choice {
            instructions,
            criteria,
        } => validate_choice_question(id, instructions.as_ref(), criteria),
        Question::Score {
            instructions,
            criteria,
        } => validate_score_question(id, instructions.as_ref(), criteria),
    }
}

fn validate_optional_depth(value: Option<&Value>, id: &str) -> Result<(), AiError> {
    if let Some(val) = value {
        check_json_depth(val, 1, id)?;
    }
    Ok(())
}

fn validate_noul_question(
    id: &str,
    instructions: &Value,
    criteria: Option<&NoulCriteria>,
) -> Result<(), AiError> {
    check_json_depth(instructions, 1, id)?;
    if let Some(c) = criteria {
        validate_optional_depth(c.when_true.as_ref(), id)?;
        validate_optional_depth(c.when_false.as_ref(), id)?;
    }
    Ok(())
}

fn validate_choice_question(
    id: &str,
    instructions: Option<&Value>,
    criteria: &BTreeMap<String, Value>,
) -> Result<(), AiError> {
    validate_optional_depth(instructions, id)?;
    if criteria.is_empty() || criteria.len() > MAX_JEV_CHOICE_OPTIONS {
        return Err(AiError::BadRequest(format!(
            "choice question '{id}' must declare 1..={MAX_JEV_CHOICE_OPTIONS} options"
        )));
    }
    for desc in criteria.values() {
        check_json_depth(desc, 1, id)?;
    }
    Ok(())
}

fn validate_score_question(
    id: &str,
    instructions: Option<&Value>,
    criteria: &[Value],
) -> Result<(), AiError> {
    validate_optional_depth(instructions, id)?;
    if criteria.is_empty() || criteria.len() > MAX_JEV_SCORE_LEVELS {
        return Err(AiError::BadRequest(format!(
            "score question '{id}' must declare 1..={MAX_JEV_SCORE_LEVELS} levels"
        )));
    }
    for level in criteria {
        check_json_depth(level, 1, id)?;
    }
    Ok(())
}

fn check_json_depth(value: &Value, depth: usize, field: &str) -> Result<(), AiError> {
    if depth > MAX_JEV_JSON_DEPTH {
        return Err(AiError::BadRequest(format!(
            "field '{field}' exceeds max JSON nesting depth of {MAX_JEV_JSON_DEPTH}"
        )));
    }
    match value {
        Value::Array(items) => {
            for item in items {
                check_json_depth(item, depth + 1, field)?;
            }
        }
        Value::Object(map) => {
            for nested in map.values() {
                check_json_depth(nested, depth + 1, field)?;
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
    Ok(())
}

fn ensure_unit_interval(value: f64, question_id: &str, field: &str) -> Result<(), AiError> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(AiError::InvalidResponse(format!(
            "jev answer '{question_id}.{field}' must be finite in 0.0..=1.0 (got {value})"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn test_noul_answer_serializes_without_confidence_field() {
        let answer = Answer::Noul { noul: 0.78 };
        let encoded = serde_json::to_value(&answer).unwrap();
        assert_eq!(encoded, json!({ "type": "noul", "noul": 0.78 }));
        assert!(encoded.get("confidence").is_none());

        let decoded: Answer = serde_json::from_str(r#"{"type":"noul","noul":0.42}"#).unwrap();
        assert_eq!(decoded.as_noul(), Some(0.42));
    }

    #[test]
    fn test_choice_and_score_answers_match_openapi_schema() {
        let raw = json!({
            "model": "jev-1.14.0",
            "answers": {
                "overtraining_risk": { "type": "noul", "noul": 0.81 },
                "action_triage": {
                    "type": "choice",
                    "choice": "downgrade_today",
                    "confidence": 0.86,
                    "probabilities": {
                        "keep_plan": 0.04,
                        "downgrade_today": 0.86,
                        "swap_rest": 0.08,
                        "restructure_week": 0.02
                    }
                },
                "session_readiness_fit": {
                    "type": "score",
                    "score": 1.4,
                    "confidence": 0.72,
                    "legend": { "0": "unsafe", "1": "poor", "2": "fair", "3": "good", "4": "ideal" },
                    "probabilities": { "0": 0.05, "1": 0.55, "2": 0.35, "3": 0.05, "4": 0.0 }
                }
            },
            "usage": { "input_tokens": 312, "output_tokens": 48 }
        });

        let parsed: SystemOneResponse = serde_json::from_value(raw).unwrap();
        assert!(validate_system_one_response(&parsed).is_ok());
        assert_eq!(parsed.answers["overtraining_risk"].as_noul(), Some(0.81));
        assert_eq!(
            parsed.answers["action_triage"].as_choice().map(|c| c.0),
            Some("downgrade_today")
        );
        assert_eq!(
            parsed.answers["session_readiness_fit"]
                .as_score()
                .map(|s| s.0),
            Some(1.4)
        );
    }

    #[test]
    fn test_json_finite_f64_rejects_nan_and_infinities() {
        assert!(json_finite_f64(f64::NAN, "hrv").is_err());
        assert!(json_finite_f64(f64::INFINITY, "acwr").is_err());
        assert!(json_finite_f64(f64::NEG_INFINITY, "tsb").is_err());
        assert_eq!(json_opt_finite_f64(None, "hrv").unwrap(), Value::Null);
        assert_eq!(json_finite_f64(54.2, "hrv").unwrap(), json!(54.2));
    }

    #[test]
    fn test_validate_system_one_request_rejects_depth_and_cardinality_violations() {
        let mut deep = json!(1);
        for _ in 0..=MAX_JEV_JSON_DEPTH {
            deep = json!([deep]);
        }
        let mut questions = BTreeMap::new();
        questions.insert("q".to_owned(), Question::noul("ok?"));
        let req = SystemOneRequest {
            model: DEFAULT_JEV_MODEL.to_owned(),
            state: deep,
            questions,
        };
        assert!(validate_system_one_request(&req).is_err());

        let mut too_many_levels = Vec::new();
        for i in 0..=MAX_JEV_SCORE_LEVELS {
            too_many_levels.push(Value::String(format!("level {i}")));
        }
        let mut qs = BTreeMap::new();
        qs.insert("s".to_owned(), Question::score("rate", too_many_levels));
        let bad_score = SystemOneRequest {
            model: DEFAULT_JEV_MODEL.to_owned(),
            state: json!({}),
            questions: qs,
        };
        assert!(validate_system_one_request(&bad_score).is_err());
    }

    #[test]
    fn test_validate_system_one_response_rejects_out_of_range_probability() {
        let mut answers = BTreeMap::new();
        answers.insert("bad".to_owned(), Answer::Noul { noul: 1.2 });
        let resp = SystemOneResponse {
            model: "jev-1.14.0".to_owned(),
            answers,
            usage: JevUsage {
                input_tokens: 10,
                output_tokens: 5,
            },
        };
        assert!(validate_system_one_response(&resp).is_err());
    }
}
