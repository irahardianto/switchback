//! Wire DTOs (`snake_case`) for the `proposals` vertical slice matching `api_contracts.md` §9.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use switchback_domain::{Proposal, ProposalDiff};
use utoipa::ToSchema;
use validator::Validate;

/// Query parameters for `GET /api/v1/proposals`.
#[derive(Debug, Default, Clone, Deserialize, ToSchema)]
pub struct ListProposalsQuery {
    /// Optional status filter (`pending`, `accepted`, `dismissed`, `escalated`, `superseded`, `expired`).
    pub status: Option<String>,
    /// Optional affected plan ID filter.
    pub plan_id: Option<String>,
    /// Page size (`1..=100`, default `20`).
    pub limit: Option<u32>,
    /// Opaque base64url keyset cursor returned by a previous page.
    pub cursor: Option<String>,
}

/// Risk probability summary embedded in [`ProposalResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ProposalRiskScoresDto {
    /// Overtraining risk probability (`0.0..=1.0`).
    pub overtraining_risk: f64,
    /// Missed key session probability (`0.0..=1.0`).
    pub missed_key_session: f64,
    /// Schedule conflict probability (`0.0..=1.0`).
    pub schedule_conflict: f64,
    /// Decision confidence (`0.0..=1.0`).
    pub confidence: f64,
}

/// Allowlisted diff item inside [`ProposalResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ProposalDiffDto {
    /// Diff item identifier.
    pub diff_id: String,
    /// Allowlisted mutation operation (`modify_session`, `move_session`, `skip_session`, `add_session`, `scale_load`).
    pub operation: String,
    /// Affected plan identifier.
    pub plan_id: String,
    /// Priority of affected plan at proposal time.
    pub plan_priority: String,
    /// Optional affected session identifier.
    pub session_id: Option<String>,
    /// Previous values snapshot (JSON object or `null`).
    #[schema(value_type = Option<Object>)]
    pub before: Option<Value>,
    /// Proposed values snapshot (JSON object or `null`).
    #[schema(value_type = Option<Object>)]
    pub after: Option<Value>,
}

impl From<&ProposalDiff> for ProposalDiffDto {
    fn from(diff: &ProposalDiff) -> Self {
        Self {
            diff_id: diff.diff_id.clone(),
            operation: enum_to_wire(&diff.operation),
            plan_id: diff.plan_id.as_str().to_owned(),
            plan_priority: enum_to_wire(&diff.plan_priority),
            session_id: diff.session_id.as_ref().map(|id| id.as_str().to_owned()),
            before: parse_json_snapshot(diff.before.as_deref()),
            after: parse_json_snapshot(diff.after.as_deref()),
        }
    }
}

/// Full proposal wire representation matching `api_contracts.md` §9.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ProposalResponse {
    /// Proposal identifier.
    pub proposal_id: String,
    /// Lifecycle status.
    pub status: String,
    /// Creation trigger (`sync`, `life_event`, `coach`, `manual`).
    pub trigger: String,
    /// Derived severity badge (`info`, `caution`, `rest`).
    pub severity: String,
    /// Concise headline.
    pub title: String,
    /// Data-backed situational brief.
    pub situational_brief: String,
    /// Trade-off explanation.
    pub rationale: String,
    /// Recommended triage action.
    pub recommended_action: String,
    /// Intelligence layer that produced the proposal.
    pub decision_layer: String,
    /// Risk probabilities and confidence.
    pub risk_scores: ProposalRiskScoresDto,
    /// Plans affected by this proposal.
    pub affected_plan_ids: Vec<String>,
    /// Allowlisted mutation diffs.
    pub diffs: Vec<ProposalDiffDto>,
    /// Coach conversation linked via escalation or creation.
    pub escalated_conversation_id: Option<String>,
    /// Optional user note or dismiss reason.
    pub decision_note: Option<String>,
    /// Resolution timestamp (UTC).
    pub decided_at: Option<DateTime<Utc>>,
    /// Expiration timestamp (UTC).
    pub expires_at: DateTime<Utc>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

impl From<&Proposal> for ProposalResponse {
    fn from(p: &Proposal) -> Self {
        let severity = crate::features::proposals::logic::derive_proposal_severity(
            p.overtraining_risk,
            p.recommended_action,
        );
        Self {
            proposal_id: p.id.as_str().to_owned(),
            status: enum_to_wire(&p.status),
            trigger: enum_to_wire(&p.trigger),
            severity: severity.to_owned(),
            title: p.title.clone(),
            situational_brief: p.situational_brief.clone(),
            rationale: p.rationale.clone(),
            recommended_action: enum_to_wire(&p.recommended_action),
            decision_layer: enum_to_wire(&p.decision_layer),
            risk_scores: ProposalRiskScoresDto {
                overtraining_risk: round_2dp(p.overtraining_risk),
                missed_key_session: round_2dp(p.missed_key_session),
                schedule_conflict: round_2dp(p.schedule_conflict),
                confidence: round_2dp(p.confidence),
            },
            affected_plan_ids: p
                .affected_plan_ids
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            diffs: p.diffs.iter().map(ProposalDiffDto::from).collect(),
            escalated_conversation_id: p.conversation_id.as_ref().map(|id| id.as_str().to_owned()),
            decision_note: p.decision_note.clone(),
            decided_at: p.decided_at,
            expires_at: p.expires_at,
            created_at: p.created_at,
            updated_at: p.updated_at,
        }
    }
}

/// Paginated response envelope returned by `GET /api/v1/proposals`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ProposalListResponse {
    /// Proposals on this page.
    pub items: Vec<ProposalResponse>,
    /// Opaque continuation cursor, or `null` when no more items remain.
    pub next_cursor: Option<String>,
    /// Whether additional items remain after this page.
    pub has_more: bool,
    /// Optional total matching count.
    pub total_count: Option<i64>,
}

/// Optional request body for `POST /api/v1/proposals/{proposal_id}/accept`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct AcceptProposalRequest {
    /// Optional athlete note persisted with the decision.
    pub note: Option<String>,
}

/// Response returned by `POST /api/v1/proposals/{proposal_id}/accept`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AcceptProposalResponse {
    /// Updated proposal (`status: "accepted"`).
    pub proposal: ProposalResponse,
    /// Distinct plan IDs affected by the accepted diff batch.
    pub updated_plan_ids: Vec<String>,
    /// Distinct session IDs affected or added by the accepted diff batch.
    pub updated_session_ids: Vec<String>,
}

/// Optional request body for `POST /api/v1/proposals/{proposal_id}/dismiss`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct DismissProposalRequest {
    /// Optional reason explaining why the proposal was dismissed.
    pub reason: Option<String>,
}

/// Optional request body for `POST /api/v1/proposals/{proposal_id}/escalate`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct EscalateProposalRequest {
    /// Optional initial message seeded into the coach escalation thread.
    pub message: Option<String>,
}

/// Response returned by `POST /api/v1/proposals/{proposal_id}/escalate`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct EscalateProposalResponse {
    /// Updated proposal (`status: "escalated"`).
    pub proposal: ProposalResponse,
    /// Created or reused coach conversation ID.
    pub conversation_id: String,
}

fn parse_json_snapshot(raw: Option<&str>) -> Option<Value> {
    let text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(text)
        .ok()
        .or_else(|| Some(Value::String(text.to_owned())))
}

/// Helper converting a serde enum to its lowercase `snake_case` wire string.
#[must_use]
pub fn enum_to_wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn round_2dp(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (value * 100.0).round() / 100.0
}
