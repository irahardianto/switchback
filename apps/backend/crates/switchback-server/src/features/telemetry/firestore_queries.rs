//! Firestore query builders, paginated collectors, and FIT enrichment encoding for [`FirestoreTelemetryRepo`].

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde_json::{Value, json};
use switchback_domain::{Activity, DailyWellness, UserId};

use crate::features::telemetry::error::TelemetryError;
use crate::features::telemetry::firestore_repo::{
    FirestoreTelemetryRepo, decode_activity, decode_wellness, encode_laps,
};
use crate::features::telemetry::repo::{
    ActivityCursor, ActivityPage, ActivityQueryFilter, ParsedFitEnrichment,
};
use crate::firestore::{FirestoreClient, FirestoreDocument, FsValue};

pub(super) const WELLNESS_PAGE_SIZE: usize = 400;
pub(super) const MAX_RANGE_WELLNESS_DAYS: usize = 3_660;
pub(super) const ACTIVITY_RANGE_PAGE_SIZE: usize = 500;
pub(super) const MAX_RANGE_ACTIVITIES: usize = 5_000;
pub(super) const ACTIVITY_SEARCH_PAGE_SIZE: usize = 100;
pub(super) const MAX_ACTIVITY_SEARCH_PAGES: usize = 25;

impl FirestoreTelemetryRepo {
    pub(super) async fn list_activities_no_search(
        &self,
        uid: &UserId,
        filter: &ActivityQueryFilter,
    ) -> Result<ActivityPage, TelemetryError> {
        let parent = format!("users/{uid}");
        let page_limit = filter.limit.saturating_add(1);
        let query = build_activity_query_json(
            &self.client,
            uid,
            filter,
            page_limit,
            filter.cursor.as_ref(),
        );
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let items: Vec<Activity> = docs.iter().filter_map(decode_activity).collect();
        let has_more = items.len() > filter.limit;
        let page_items: Vec<Activity> = items.into_iter().take(filter.limit).collect();
        let next_cursor = has_more
            .then(|| page_items.last().map(activity_cursor))
            .flatten();
        Ok(ActivityPage {
            items: page_items,
            next_cursor,
            has_more,
            total_count: None,
        })
    }

    pub(super) async fn list_activities_with_search(
        &self,
        uid: &UserId,
        filter: &ActivityQueryFilter,
    ) -> Result<ActivityPage, TelemetryError> {
        let parent = format!("users/{uid}");
        let mut cursor = filter.cursor.clone();
        let mut matched = Vec::new();
        let mut pages_fetched: usize = 0;
        let mut last_raw_cursor: Option<ActivityCursor> = None;
        let mut exhausted = false;
        let target_len = filter.limit.saturating_add(1);

        loop {
            let query = build_activity_query_json(
                &self.client,
                uid,
                filter,
                ACTIVITY_SEARCH_PAGE_SIZE,
                cursor.as_ref(),
            );
            let docs = self.client.run_query(Some(&parent), &query).await?;
            pages_fetched += 1;
            let raw_len = docs.len();
            let page_last_cursor =
                collect_matching_activities(&docs, filter.search.as_deref(), &mut matched);

            if matched.len() >= target_len {
                let page_items: Vec<Activity> = matched.into_iter().take(filter.limit).collect();
                let next_cursor = page_items.last().map(activity_cursor);
                return Ok(ActivityPage {
                    items: page_items,
                    next_cursor,
                    has_more: true,
                    total_count: None,
                });
            }
            if raw_len < ACTIVITY_SEARCH_PAGE_SIZE
                || page_last_cursor.is_none()
                || page_last_cursor == cursor
            {
                exhausted = true;
                break;
            }
            last_raw_cursor.clone_from(&page_last_cursor);
            cursor = page_last_cursor;
            if pages_fetched >= MAX_ACTIVITY_SEARCH_PAGES {
                break;
            }
        }

        let has_more = !exhausted && last_raw_cursor.is_some();
        Ok(ActivityPage {
            items: matched,
            next_cursor: has_more.then_some(last_raw_cursor).flatten(),
            has_more,
            total_count: None,
        })
    }
}

pub(super) fn matches_search(act: &Activity, search: Option<&str>) -> bool {
    let Some(term) = search else {
        return true;
    };
    act.name.to_ascii_lowercase().contains(term)
        || act
            .provider_activity_type
            .to_ascii_lowercase()
            .contains(term)
}

fn activity_cursor(act: &Activity) -> ActivityCursor {
    ActivityCursor {
        local_date: act.local_date,
        id: act.id.as_str().to_owned(),
    }
}

fn activity_cursor_start_at(
    client: &FirestoreClient,
    uid: &UserId,
    cursor: &ActivityCursor,
) -> Value {
    let doc_path = format!("users/{uid}/activities/{}", cursor.id);
    json!({
        "before": false,
        "values": [
            { "stringValue": cursor.local_date.to_string() },
            { "referenceValue": client.resource_name(&doc_path) }
        ]
    })
}

pub(super) fn build_wellness_query_json(
    start_date: NaiveDate,
    end_date: NaiveDate,
    cursor_date: Option<NaiveDate>,
) -> Value {
    let mut query = json!({
        "from": [{ "collectionId": "wellness" }],
        "where": {
            "compositeFilter": {
                "op": "AND",
                "filters": [
                    { "fieldFilter": { "field": { "fieldPath": "date" }, "op": "GREATER_THAN_OR_EQUAL", "value": { "stringValue": start_date.to_string() } } },
                    { "fieldFilter": { "field": { "fieldPath": "date" }, "op": "LESS_THAN_OR_EQUAL", "value": { "stringValue": end_date.to_string() } } }
                ]
            }
        },
        "orderBy": [{ "field": { "fieldPath": "date" }, "direction": "ASCENDING" }],
        "limit": WELLNESS_PAGE_SIZE
    });
    if let Some(last_date) = cursor_date {
        query["startAt"] = json!({
            "before": false,
            "values": [{ "stringValue": last_date.to_string() }]
        });
    }
    query
}

pub(super) fn build_activity_query_json(
    client: &FirestoreClient,
    uid: &UserId,
    filter: &ActivityQueryFilter,
    page_limit: usize,
    cursor: Option<&ActivityCursor>,
) -> Value {
    let mut filters = Vec::new();
    if let Some(start) = filter.start_date {
        filters.push(json!({ "fieldFilter": { "field": { "fieldPath": "local_date" }, "op": "GREATER_THAN_OR_EQUAL", "value": { "stringValue": start.to_string() } } }));
    }
    if let Some(end) = filter.end_date {
        filters.push(json!({ "fieldFilter": { "field": { "fieldPath": "local_date" }, "op": "LESS_THAN_OR_EQUAL", "value": { "stringValue": end.to_string() } } }));
    }
    if let Some(sport) = filter.sport {
        filters.push(json!({ "fieldFilter": { "field": { "fieldPath": "sport_category" }, "op": "EQUAL", "value": { "stringValue": sport.as_str() } } }));
    }
    let mut query = json!({
        "from": [{ "collectionId": "activities" }],
        "orderBy": [
            { "field": { "fieldPath": "local_date" }, "direction": "DESCENDING" },
            { "field": { "fieldPath": "__name__" }, "direction": "DESCENDING" }
        ],
        "limit": page_limit
    });
    apply_where_filters(&mut query, filters);
    if let Some(c) = cursor {
        query["startAt"] = activity_cursor_start_at(client, uid, c);
    }
    query
}

pub(super) fn build_benchmarks_query_json(
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
) -> Value {
    let mut filters = Vec::new();
    if let Some(start) = start_date {
        filters.push(json!({ "fieldFilter": { "field": { "fieldPath": "recorded_date" }, "op": "GREATER_THAN_OR_EQUAL", "value": { "stringValue": start.to_string() } } }));
    }
    if let Some(end) = end_date {
        filters.push(json!({ "fieldFilter": { "field": { "fieldPath": "recorded_date" }, "op": "LESS_THAN_OR_EQUAL", "value": { "stringValue": end.to_string() } } }));
    }
    let mut query = json!({
        "from": [{ "collectionId": "benchmarks" }],
        "orderBy": [{ "field": { "fieldPath": "recorded_date" }, "direction": "ASCENDING" }],
        "limit": 500
    });
    apply_where_filters(&mut query, filters);
    query
}

fn apply_where_filters(query: &mut Value, mut filters: Vec<Value>) {
    if filters.len() == 1 {
        query["where"] = filters.remove(0);
    } else if filters.len() > 1 {
        query["where"] = json!({ "compositeFilter": { "op": "AND", "filters": filters } });
    }
}

pub(super) fn collect_wellness_page(
    docs: &[FirestoreDocument],
    out: &mut Vec<DailyWellness>,
) -> (Option<NaiveDate>, bool) {
    let mut page_last_date = None;
    for doc in docs {
        if let Some(w) = decode_wellness(doc) {
            page_last_date = Some(w.date);
            if out.len() >= MAX_RANGE_WELLNESS_DAYS {
                return (page_last_date, true);
            }
            out.push(w);
        }
    }
    (page_last_date, false)
}

fn collect_matching_activities(
    docs: &[FirestoreDocument],
    search: Option<&str>,
    matched: &mut Vec<Activity>,
) -> Option<ActivityCursor> {
    let mut page_last_cursor = None;
    for doc in docs {
        if let Some(act) = decode_activity(doc) {
            page_last_cursor = Some(activity_cursor(&act));
            if matches_search(&act, search) {
                matched.push(act);
            }
        }
    }
    page_last_cursor
}

pub(super) fn collect_range_activities(
    docs: &[FirestoreDocument],
    start_date: NaiveDate,
    end_date: NaiveDate,
    out: &mut Vec<Activity>,
) -> (Option<ActivityCursor>, bool) {
    let mut page_last_cursor = None;
    for doc in docs {
        if let Some(act) = decode_activity(doc) {
            page_last_cursor = Some(activity_cursor(&act));
            if act.local_date >= start_date && act.local_date <= end_date {
                if out.len() >= MAX_RANGE_ACTIVITIES {
                    return (page_last_cursor, true);
                }
                out.push(act);
            }
        }
    }
    (page_last_cursor, false)
}

pub(super) fn encode_parsed_fit_enrichment(
    enrichment: &ParsedFitEnrichment<'_>,
    total_samples: i64,
    resolution: String,
) -> Result<(BTreeMap<String, FsValue>, Vec<&'static str>), TelemetryError> {
    let new_count = i64::try_from(enrichment.chunks.len()).unwrap_or(0);
    let mut fields = BTreeMap::new();
    let mut mask = vec![
        "fit_parsed",
        "fit_parse_error",
        "stream_chunk_count",
        "stream_sample_count",
        "stream_resolution",
        "laps",
        "hr_zones_sec",
        "updated_at",
    ];
    fields.insert("fit_parsed".to_owned(), FsValue::Boolean(true));
    fields.insert("fit_parse_error".to_owned(), FsValue::Null);
    fields.insert("stream_chunk_count".to_owned(), FsValue::Integer(new_count));
    fields.insert(
        "stream_sample_count".to_owned(),
        FsValue::Integer(total_samples),
    );
    fields.insert("stream_resolution".to_owned(), FsValue::String(resolution));
    fields.insert("laps".to_owned(), encode_laps(enrichment.laps)?);
    fields.insert(
        "hr_zones_sec".to_owned(),
        FsValue::Array(
            enrichment
                .hr_zones_sec
                .iter()
                .copied()
                .map(FsValue::Integer)
                .collect(),
        ),
    );
    fields.insert(
        "updated_at".to_owned(),
        FsValue::Timestamp(enrichment.updated_at),
    );
    if let Some(pz) = enrichment.power_zones_sec {
        fields.insert(
            "power_zones_sec".to_owned(),
            FsValue::Array(pz.iter().copied().map(FsValue::Integer).collect()),
        );
        mask.push("power_zones_sec");
    }
    if let Some(np) = enrichment.normalized_power_w {
        fields.insert("normalized_power_w".to_owned(), FsValue::Integer(np));
        mask.push("normalized_power_w");
    }
    if let Some(mp) = enrichment.max_power_w {
        fields.insert("max_power_w".to_owned(), FsValue::Integer(mp));
        mask.push("max_power_w");
    }
    Ok((fields, mask))
}
