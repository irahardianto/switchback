//! Pure state-transition, idempotency, cursor, and validation logic for `proposals` (ZERO I/O).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use switchback_domain::{Proposal, ProposalId, ProposalStatus, RecommendedAction};

use crate::features::plans::MAX_PROPOSAL_DIFFS;
use crate::features::proposals::error::ProposalsError;

/// Default pagination size for `GET /api/v1/proposals`.
pub const DEFAULT_PAGE_LIMIT: u32 = 20;
/// Maximum allowed pagination size.
pub const MAX_PAGE_LIMIT: u32 = 100;
/// Maximum allowed note or dismiss reason length.
pub const MAX_NOTE_LEN: usize = 500;
/// Maximum allowed `Idempotency-Key` header length.
pub const MAX_IDEMPOTENCY_KEY_LEN: usize = 128;

/// Decoded opaque keyset pagination cursor for proposals (`created_at DESC, id DESC`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalCursor {
    /// Cursor schema version (`1`).
    pub v: u8,
    /// RFC 3339 UTC timestamp of the last item on the previous page.
    pub sort: DateTime<Utc>,
    /// Document ID tie-breaker of the last item on the previous page.
    pub id: String,
}

/// Decision produced by pure proposal-accept validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptDecision {
    /// Proceed to apply diffs and mark the proposal accepted.
    Apply,
    /// Return `200 OK` immediately without re-mutating schedules (matching `Idempotency-Key`).
    IdempotentReplay,
}

/// Parses a wire status filter into [`ProposalStatus`].
///
/// # Errors
/// Returns [`ProposalsError::Validation`] on field `status`.
pub fn parse_proposal_status(raw: &str) -> Result<ProposalStatus, ProposalsError> {
    match raw.trim() {
        "pending" => Ok(ProposalStatus::Pending),
        "accepted" => Ok(ProposalStatus::Accepted),
        "dismissed" => Ok(ProposalStatus::Dismissed),
        "escalated" => Ok(ProposalStatus::Escalated),
        "superseded" => Ok(ProposalStatus::Superseded),
        "expired" => Ok(ProposalStatus::Expired),
        _ => Err(ProposalsError::Validation {
            field: "status".to_owned(),
            code: "invalid_status".to_owned(),
            message: "status must be one of: pending, accepted, dismissed, escalated, superseded, expired".to_owned(),
        }),
    }
}

/// Validates optional page limit (`1..=100`, default `20`).
///
/// # Errors
/// Returns [`ProposalsError::Validation`] on field `limit`.
pub fn validate_page_limit(raw: Option<u32>) -> Result<u32, ProposalsError> {
    let limit = raw.unwrap_or(DEFAULT_PAGE_LIMIT);
    if !(1..=MAX_PAGE_LIMIT).contains(&limit) {
        return Err(ProposalsError::Validation {
            field: "limit".to_owned(),
            code: "range".to_owned(),
            message: format!("limit must be between 1 and {MAX_PAGE_LIMIT}"),
        });
    }
    Ok(limit)
}

/// Encodes an opaque keyset pagination cursor.
#[must_use]
pub fn encode_cursor(sort: DateTime<Utc>, id: &ProposalId) -> String {
    let payload = ProposalCursor {
        v: 1,
        sort,
        id: id.as_str().to_owned(),
    };
    let bytes = serde_json::to_vec(&payload).unwrap_or_default();
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Decodes and validates an opaque keyset pagination cursor.
///
/// # Errors
/// Returns [`ProposalsError::Validation`] on field `cursor`.
pub fn decode_cursor(raw: &str) -> Result<ProposalCursor, ProposalsError> {
    let bytes =
        URL_SAFE_NO_PAD
            .decode(raw.trim().as_bytes())
            .map_err(|_| ProposalsError::Validation {
                field: "cursor".to_owned(),
                code: "invalid_cursor".to_owned(),
                message: "cursor is malformed".to_owned(),
            })?;
    let parsed: ProposalCursor =
        serde_json::from_slice(&bytes).map_err(|_| ProposalsError::Validation {
            field: "cursor".to_owned(),
            code: "invalid_cursor".to_owned(),
            message: "cursor payload is invalid".to_owned(),
        })?;
    if parsed.v != 1 || parsed.id.is_empty() {
        return Err(ProposalsError::Validation {
            field: "cursor".to_owned(),
            code: "invalid_cursor".to_owned(),
            message: "unsupported cursor version or identifier".to_owned(),
        });
    }
    Ok(parsed)
}

/// Validates and trims an optional `Idempotency-Key` header.
///
/// Empty/whitespace-only keys collapse to `None`. Control characters or oversized values fail with `422`.
///
/// # Errors
/// Returns [`ProposalsError::Validation`] on field `Idempotency-Key`.
pub fn validate_idempotency_key(raw: Option<&str>) -> Result<Option<String>, ProposalsError> {
    let Some(text) = raw else {
        return Ok(None);
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > MAX_IDEMPOTENCY_KEY_LEN
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return Err(ProposalsError::Validation {
            field: "Idempotency-Key".to_owned(),
            code: "invalid_header".to_owned(),
            message: "Idempotency-Key must be 1..=128 safe ASCII characters".to_owned(),
        });
    }
    Ok(Some(trimmed.to_owned()))
}

/// Validates an optional note or dismiss reason (`<= 500` chars).
///
/// # Errors
/// Returns [`ProposalsError::Validation`] on `field`.
pub fn validate_optional_note(
    field: &str,
    raw: Option<String>,
) -> Result<Option<String>, ProposalsError> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_NOTE_LEN {
        return Err(ProposalsError::Validation {
            field: field.to_owned(),
            code: "length".to_owned(),
            message: format!("{field} must not exceed {MAX_NOTE_LEN} characters"),
        });
    }
    Ok(Some(trimmed.to_owned()))
}

/// Pure acceptance decision check enforcing state transitions, expiry, diff bounds, and idempotent replay.
///
/// # Errors
/// Returns [`ProposalsError::Conflict`] for resolved/expired proposals or [`ProposalsError::Validation`]
/// if the proposal exceeds [`MAX_PROPOSAL_DIFFS`].
pub fn decide_accept(
    proposal: &Proposal,
    accepted_request_id: Option<&str>,
    idempotency_key: Option<&str>,
    now: DateTime<Utc>,
) -> Result<AcceptDecision, ProposalsError> {
    if proposal.status == ProposalStatus::Accepted {
        if let (Some(req_key), Some(winner_key)) = (idempotency_key, accepted_request_id)
            && !req_key.is_empty()
            && req_key == winner_key
        {
            return Ok(AcceptDecision::IdempotentReplay);
        }
        return Err(ProposalsError::Conflict(
            "proposal has already been accepted".to_owned(),
        ));
    }

    if !matches!(
        proposal.status,
        ProposalStatus::Pending | ProposalStatus::Escalated
    ) {
        return Err(ProposalsError::Conflict(
            "proposal can no longer be accepted in its current status".to_owned(),
        ));
    }

    if proposal.expires_at <= now {
        return Err(ProposalsError::Conflict("proposal has expired".to_owned()));
    }

    if proposal.diffs.len() > MAX_PROPOSAL_DIFFS {
        return Err(ProposalsError::Validation {
            field: "diffs".to_owned(),
            code: "too_many_diffs".to_owned(),
            message: format!("proposal cannot exceed {MAX_PROPOSAL_DIFFS} diff operations"),
        });
    }

    Ok(AcceptDecision::Apply)
}

/// Pure check verifying a proposal may be dismissed (`pending | escalated`).
///
/// # Errors
/// Returns [`ProposalsError::Conflict`] for any other status.
pub fn ensure_can_dismiss(proposal: &Proposal) -> Result<(), ProposalsError> {
    if matches!(
        proposal.status,
        ProposalStatus::Pending | ProposalStatus::Escalated
    ) {
        Ok(())
    } else {
        Err(ProposalsError::Conflict(
            "proposal can only be dismissed while pending or escalated".to_owned(),
        ))
    }
}

/// Pure check verifying a proposal may be escalated (`pending | escalated`).
///
/// # Errors
/// Returns [`ProposalsError::Conflict`] if already accepted, dismissed, expired, or superseded.
pub fn ensure_can_escalate(proposal: &Proposal) -> Result<(), ProposalsError> {
    if matches!(
        proposal.status,
        ProposalStatus::Pending | ProposalStatus::Escalated
    ) {
        Ok(())
    } else {
        Err(ProposalsError::Conflict(
            "proposal cannot be escalated in its current status".to_owned(),
        ))
    }
}

/// Derives the wire severity label (`"info"`, `"caution"`, `"rest"`) from risk score and action.
#[must_use]
pub fn derive_proposal_severity(overtraining_risk: f64, action: RecommendedAction) -> &'static str {
    if overtraining_risk >= 0.80 || action == RecommendedAction::SwapRest {
        "rest"
    } else if overtraining_risk >= 0.50
        || matches!(
            action,
            RecommendedAction::DowngradeToday | RecommendedAction::RestructureWeek
        )
    {
        "caution"
    } else {
        "info"
    }
}

/// Collects distinct session IDs referenced by `proposal.diffs`.
#[must_use]
pub fn diff_session_ids(proposal: &Proposal) -> Vec<String> {
    let mut ids = Vec::new();
    for diff in &proposal.diffs {
        if let Some(sid) = &diff.session_id {
            let s = sid.as_str().to_owned();
            if !ids.contains(&s) {
                ids.push(s);
            }
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};
    use switchback_domain::{DecisionLayer, PlanId, ProposalTrigger};

    fn sample_proposal(status: ProposalStatus, expires_at: DateTime<Utc>) -> Proposal {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        Proposal {
            id: ProposalId::new("prop-001").unwrap(),
            status,
            trigger: ProposalTrigger::Sync,
            decision_layer: DecisionLayer::Jev,
            recommended_action: RecommendedAction::DowngradeToday,
            title: "Swap to Z2".to_owned(),
            situational_brief: "HRV down".to_owned(),
            rationale: "Protect HM".to_owned(),
            overtraining_risk: 0.78,
            missed_key_session: 0.12,
            schedule_conflict: 0.22,
            confidence: 0.86,
            affected_plan_ids: vec![PlanId::new("plan-1").unwrap()],
            diffs: Vec::new(),
            sync_job_id: None,
            life_event_id: None,
            conversation_id: None,
            idempotency_token: "tok-create".to_owned(),
            decision_note: None,
            decided_at: None,
            expires_at,
            version: 1,
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn test_decide_accept_handles_states_expiry_and_idempotent_replay() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let future = now + Duration::hours(24);
        let past = now - Duration::minutes(1);

        let pending = sample_proposal(ProposalStatus::Pending, future);
        assert_eq!(
            decide_accept(&pending, None, Some("k1"), now).unwrap(),
            AcceptDecision::Apply
        );

        let escalated = sample_proposal(ProposalStatus::Escalated, future);
        assert_eq!(
            decide_accept(&escalated, None, None, now).unwrap(),
            AcceptDecision::Apply
        );

        let expired = sample_proposal(ProposalStatus::Pending, past);
        assert!(matches!(
            decide_accept(&expired, None, None, now),
            Err(ProposalsError::Conflict(_))
        ));

        let accepted = sample_proposal(ProposalStatus::Accepted, future);
        assert_eq!(
            decide_accept(&accepted, Some("key-win"), Some("key-win"), now).unwrap(),
            AcceptDecision::IdempotentReplay
        );
        assert!(matches!(
            decide_accept(&accepted, Some("key-win"), Some("key-other"), now),
            Err(ProposalsError::Conflict(_))
        ));
        assert!(matches!(
            decide_accept(&accepted, Some("key-win"), None, now),
            Err(ProposalsError::Conflict(_))
        ));

        let dismissed = sample_proposal(ProposalStatus::Dismissed, future);
        assert!(matches!(
            decide_accept(&dismissed, None, None, now),
            Err(ProposalsError::Conflict(_))
        ));
    }

    #[test]
    fn test_cursor_roundtrip_and_invalid_cursor_rejected() {
        let ts = Utc.with_ymd_and_hms(2026, 12, 31, 8, 10, 3).unwrap();
        let id = ProposalId::new("prop-123").unwrap();
        let encoded = encode_cursor(ts, &id);
        let decoded = decode_cursor(&encoded).unwrap();
        assert_eq!(decoded.sort, ts);
        assert_eq!(decoded.id, "prop-123");
        assert!(decode_cursor("not-valid-base64!!!").is_err());
    }

    #[test]
    fn test_derive_proposal_severity_covers_all_bands() {
        assert_eq!(
            derive_proposal_severity(0.20, RecommendedAction::KeepPlan),
            "info"
        );
        assert_eq!(
            derive_proposal_severity(0.49, RecommendedAction::KeepPlan),
            "info"
        );
        assert_eq!(
            derive_proposal_severity(0.50, RecommendedAction::KeepPlan),
            "caution"
        );
        assert_eq!(
            derive_proposal_severity(0.79, RecommendedAction::KeepPlan),
            "caution"
        );
        assert_eq!(
            derive_proposal_severity(0.10, RecommendedAction::DowngradeToday),
            "caution"
        );
        assert_eq!(
            derive_proposal_severity(0.10, RecommendedAction::RestructureWeek),
            "caution"
        );
        assert_eq!(
            derive_proposal_severity(0.80, RecommendedAction::KeepPlan),
            "rest"
        );
        assert_eq!(
            derive_proposal_severity(0.95, RecommendedAction::DowngradeToday),
            "rest"
        );
        assert_eq!(
            derive_proposal_severity(0.10, RecommendedAction::SwapRest),
            "rest"
        );
    }
}
