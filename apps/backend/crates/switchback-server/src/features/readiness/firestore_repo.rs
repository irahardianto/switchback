//! Cloud Firestore v1 REST implementation of [`ReadinessRepo`].

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use switchback_domain::{
    LifeEvent, LifeEventId, LifeEventKind, LifeEventSeverity, ProposalId, UserId, validate_date_str,
};

use crate::features::readiness::error::ReadinessError;
use crate::features::readiness::models::enum_to_wire;
use crate::features::readiness::repo::ReadinessRepo;
use crate::firestore::{FirestoreClient, FirestoreDocument, FsValue};

/// Firestore-backed repository storing life events at `/users/{uid}/life_events/{eventId}`.
#[derive(Clone)]
pub struct FirestoreReadinessRepo {
    client: Arc<FirestoreClient>,
}

impl FirestoreReadinessRepo {
    /// Constructs a new [`FirestoreReadinessRepo`].
    #[must_use]
    pub fn new(client: Arc<FirestoreClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl ReadinessRepo for FirestoreReadinessRepo {
    async fn list_life_events(
        &self,
        uid: &UserId,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
        active_only: bool,
    ) -> Result<Vec<LifeEvent>, ReadinessError> {
        let parent = format!("users/{uid}");
        let query = build_life_events_query(start_date, active_only);
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut events = Vec::with_capacity(docs.len());
        for doc in &docs {
            let event = decode_life_event(doc)?;
            if matches_life_event_filter(&event, start_date, end_date, active_only) {
                events.push(event);
            }
        }
        Ok(events)
    }

    async fn get_life_event(
        &self,
        uid: &UserId,
        event_id: &LifeEventId,
    ) -> Result<Option<LifeEvent>, ReadinessError> {
        let path = format!("users/{uid}/life_events/{event_id}");
        let doc = self.client.get_document(&path).await?;
        match doc {
            Some(found) => decode_life_event(&found).map(Some),
            None => Ok(None),
        }
    }

    async fn upsert_life_event(
        &self,
        uid: &UserId,
        event: &LifeEvent,
    ) -> Result<(), ReadinessError> {
        let path = format!("users/{uid}/life_events/{}", event.id);
        let fields = encode_life_event(event);
        let mask = [
            "id",
            "kind",
            "title",
            "notes",
            "start_date",
            "end_date",
            "severity",
            "impact_tags",
            "active",
            "triggered_proposal_id",
            "schema_version",
            "created_at",
            "updated_at",
        ];
        self.client
            .upsert_document(&path, &fields, Some(&mask))
            .await?;
        Ok(())
    }
}

/// Encodes a [`LifeEvent`] into Firestore document fields matching `db_contracts.md` §2.10.
#[must_use]
pub fn encode_life_event(event: &LifeEvent) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert(
        "id".to_owned(),
        FsValue::String(event.id.as_str().to_owned()),
    );
    f.insert(
        "kind".to_owned(),
        FsValue::String(enum_to_wire(&event.kind)),
    );
    f.insert("title".to_owned(), FsValue::String(event.title.clone()));
    f.insert("notes".to_owned(), FsValue::String(event.notes.clone()));
    f.insert(
        "start_date".to_owned(),
        FsValue::String(event.start_date.format("%Y-%m-%d").to_string()),
    );
    f.insert(
        "end_date".to_owned(),
        FsValue::String(event.end_date.format("%Y-%m-%d").to_string()),
    );
    f.insert(
        "severity".to_owned(),
        FsValue::String(enum_to_wire(&event.severity)),
    );
    f.insert(
        "impact_tags".to_owned(),
        FsValue::Array(
            event
                .impact_tags
                .iter()
                .cloned()
                .map(FsValue::String)
                .collect(),
        ),
    );
    f.insert("active".to_owned(), FsValue::Boolean(event.active));
    f.insert(
        "triggered_proposal_id".to_owned(),
        event
            .triggered_proposal_id
            .as_ref()
            .map_or(FsValue::Null, |id| FsValue::String(id.as_str().to_owned())),
    );
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert(
        "created_at".to_owned(),
        FsValue::Timestamp(event.created_at),
    );
    f.insert(
        "updated_at".to_owned(),
        FsValue::Timestamp(event.updated_at),
    );
    f
}

/// Decodes a [`LifeEvent`] from a Firestore document.
///
/// # Errors
/// Returns [`ReadinessError::Internal`] if required fields are missing or malformed.
pub fn decode_life_event(doc: &FirestoreDocument) -> Result<LifeEvent, ReadinessError> {
    let f = &doc.fields;
    let id_raw = field_str(f, "id")
        .ok_or_else(|| ReadinessError::Internal(anyhow::anyhow!("life_event missing id")))?;
    let id = LifeEventId::new(id_raw)
        .map_err(|e| ReadinessError::Internal(anyhow::anyhow!("invalid life_event id: {e}")))?;
    let start_date = parse_req_date(f, "start_date")?;
    let end_date = parse_req_date(f, "end_date").unwrap_or(start_date);
    let now = Utc::now();
    let kind = field_str(f, "kind")
        .and_then(from_wire::<LifeEventKind>)
        .unwrap_or(LifeEventKind::Other);
    let severity = field_str(f, "severity")
        .and_then(from_wire::<LifeEventSeverity>)
        .unwrap_or(LifeEventSeverity::Moderate);
    let triggered_proposal_id =
        field_str(f, "triggered_proposal_id").and_then(|raw| ProposalId::new(raw).ok());
    let impact_tags = f
        .get("impact_tags")
        .and_then(FsValue::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(FsValue::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    Ok(LifeEvent {
        id,
        kind,
        title: field_str(f, "title").unwrap_or_default().to_owned(),
        start_date,
        end_date,
        severity,
        notes: field_str(f, "notes").unwrap_or_default().to_owned(),
        impact_tags,
        active: f.get("active").and_then(FsValue::as_bool).unwrap_or(true),
        triggered_proposal_id,
        created_at: field_ts(f, "created_at").unwrap_or(now),
        updated_at: field_ts(f, "updated_at").unwrap_or(now),
    })
}

fn parse_req_date(f: &BTreeMap<String, FsValue>, key: &str) -> Result<NaiveDate, ReadinessError> {
    let raw = field_str(f, key)
        .ok_or_else(|| ReadinessError::Internal(anyhow::anyhow!("life_event missing '{key}'")))?;
    validate_date_str(raw)
        .map_err(|e| ReadinessError::Internal(anyhow::anyhow!("invalid '{key}': {e}")))
}

fn field_str<'a>(map: &'a BTreeMap<String, FsValue>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(FsValue::as_str)
}

fn field_ts(map: &BTreeMap<String, FsValue>, key: &str) -> Option<DateTime<Utc>> {
    map.get(key).and_then(FsValue::as_timestamp)
}

fn from_wire<T: serde::de::DeserializeOwned>(raw: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(raw.to_owned())).ok()
}

fn build_life_events_query(start_date: Option<NaiveDate>, active_only: bool) -> serde_json::Value {
    let mut query = json!({
        "from": [{ "collectionId": "life_events" }],
        "orderBy": [{ "field": { "fieldPath": "end_date" }, "direction": "ASCENDING" }]
    });

    let mut filters = Vec::new();
    if active_only {
        filters.push(json!({
            "fieldFilter": {
                "field": { "fieldPath": "active" },
                "op": "EQUAL",
                "value": { "booleanValue": true }
            }
        }));
    }
    if let Some(q_start) = start_date {
        filters.push(json!({
            "fieldFilter": {
                "field": { "fieldPath": "end_date" },
                "op": "GREATER_THAN_OR_EQUAL",
                "value": { "stringValue": q_start.format("%Y-%m-%d").to_string() }
            }
        }));
    }
    match filters.len() {
        1 => {
            if let Some(only) = filters.pop() {
                query["where"] = only;
            }
        }
        2.. => {
            query["where"] = json!({
                "compositeFilter": {
                    "op": "AND",
                    "filters": filters
                }
            });
        }
        _ => {}
    }
    query
}

fn matches_life_event_filter(
    event: &LifeEvent,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    active_only: bool,
) -> bool {
    if active_only && !event.active {
        return false;
    }
    if let Some(q_start) = start_date
        && event.end_date < q_start
    {
        return false;
    }
    if let Some(q_end) = end_date
        && event.start_date > q_end
    {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_life_event_firestore_codec_roundtrip() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 15, 0).unwrap();
        let event = LifeEvent {
            id: LifeEventId::new("evt-001").unwrap(),
            kind: LifeEventKind::Travel,
            title: "Red-eye flight".to_owned(),
            start_date: NaiveDate::from_ymd_opt(2026, 12, 30).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            severity: LifeEventSeverity::Moderate,
            notes: "Cabin sleep".to_owned(),
            impact_tags: vec!["sleep_disruption".to_owned()],
            active: true,
            triggered_proposal_id: Some(ProposalId::new("prop-001").unwrap()),
            created_at: now,
            updated_at: now,
        };
        let doc = FirestoreDocument {
            name: "projects/p/databases/(default)/documents/users/u1/life_events/evt-001"
                .to_owned(),
            fields: encode_life_event(&event),
        };
        let decoded = decode_life_event(&doc).unwrap();
        assert_eq!(decoded, event);
    }
}

#[cfg(test)]
#[path = "firestore_repo_test.rs"]
mod extra_tests;
