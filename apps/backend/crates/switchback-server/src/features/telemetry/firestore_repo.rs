//! Cloud Firestore v1 REST implementation of [`TelemetryRepo`].

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use switchback_domain::{
    Activity, ActivityId, ActivitySource, AdherenceStatus, Benchmark, BenchmarkConfidence,
    BenchmarkMethod, BodyBatterySummary, DailyWellness, HrZone, HrvStatus, HrvSummary, LapSummary,
    MetricKey, PhysioZones, PlanId, PowerZone, ReadinessBand, ReadinessSnapshot, SleepSummary,
    Spo2Summary, SportCategory, StreamChunk, StreamSeries, StressSummary, TssSource, UserId,
    Vo2MaxSummary, WorkoutId,
};

use crate::features::telemetry::error::TelemetryError;
use crate::features::telemetry::firestore_queries::{
    ACTIVITY_RANGE_PAGE_SIZE, MAX_RANGE_ACTIVITIES, MAX_RANGE_WELLNESS_DAYS, WELLNESS_PAGE_SIZE,
    build_activity_query_json, build_benchmarks_query_json, build_wellness_query_json,
    collect_range_activities, collect_wellness_page, encode_parsed_fit_enrichment,
};
use crate::features::telemetry::repo::{
    ActivityCursor, ActivityPage, ActivityQueryFilter, ParsedFitEnrichment, TelemetryRepo,
};
use crate::firestore::{CommitOp, CommitWrite, FirestoreClient, FirestoreDocument, FsValue};

const STREAM_BATCH_SIZE: usize = 100;

/// Firestore-backed telemetry repository following `db_contracts.md` §2.3–2.7 and §6.2–6.4.
#[derive(Clone)]
pub struct FirestoreTelemetryRepo {
    pub(super) client: Arc<FirestoreClient>,
}

impl FirestoreTelemetryRepo {
    /// Constructs a new [`FirestoreTelemetryRepo`].
    #[must_use]
    pub fn new(client: Arc<FirestoreClient>) -> Self {
        Self { client }
    }

    async fn read_stream_chunk_count(&self, activity_path: &str) -> Result<i64, TelemetryError> {
        Ok(self
            .client
            .get_document(activity_path)
            .await?
            .and_then(|d| d.fields.get("stream_chunk_count").and_then(FsValue::as_i64))
            .unwrap_or(0))
    }

    async fn commit_stream_chunks(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
        chunks: &[StreamChunk],
        updated_at: DateTime<Utc>,
    ) -> Result<(i64, String), TelemetryError> {
        let mut writes = Vec::with_capacity(chunks.len());
        let mut total_samples: i64 = 0;
        let mut resolution = "raw".to_owned();
        for chunk in chunks {
            total_samples += chunk.sample_count;
            resolution.clone_from(&chunk.resolution);
            let chunk_path = format!("users/{uid}/activities/{activity_id}/streams/{}", chunk.id);
            writes.push(CommitWrite {
                doc_path: chunk_path,
                op: CommitOp::Upsert {
                    fields: encode_stream_chunk(chunk, updated_at)?,
                    update_mask: None,
                },
            });
        }
        for batch in writes.chunks(STREAM_BATCH_SIZE) {
            self.client.commit_writes(batch).await?;
        }
        Ok((total_samples, resolution))
    }

    async fn delete_stale_stream_chunks(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
        new_count: i64,
        old_chunk_count: i64,
    ) -> Result<(), TelemetryError> {
        if old_chunk_count <= new_count {
            return Ok(());
        }
        let mut deletes = Vec::new();
        for idx in new_count..old_chunk_count {
            deletes.push(CommitWrite {
                doc_path: format!("users/{uid}/activities/{activity_id}/streams/chunk_{idx:04}"),
                op: CommitOp::Delete,
            });
        }
        for batch in deletes.chunks(STREAM_BATCH_SIZE) {
            self.client.commit_writes(batch).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl TelemetryRepo for FirestoreTelemetryRepo {
    async fn list_wellness(
        &self,
        uid: &UserId,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<DailyWellness>, TelemetryError> {
        let parent = format!("users/{uid}");
        let mut out = Vec::new();
        let mut cursor_date: Option<NaiveDate> = None;

        loop {
            let query = build_wellness_query_json(start_date, end_date, cursor_date);
            let docs = self.client.run_query(Some(&parent), &query).await?;
            let raw_len = docs.len();
            let (page_last_date, capped) = collect_wellness_page(&docs, &mut out);
            if capped || (out.len() >= MAX_RANGE_WELLNESS_DAYS && raw_len >= WELLNESS_PAGE_SIZE) {
                tracing::warn!(
                    uid = %uid,
                    cap = MAX_RANGE_WELLNESS_DAYS,
                    start_date = %start_date,
                    end_date = %end_date,
                    "wellness range query capped at MAX_RANGE_WELLNESS_DAYS"
                );
                out.truncate(MAX_RANGE_WELLNESS_DAYS);
                break;
            }
            let Some(next_date) = page_last_date else {
                break;
            };
            if raw_len < WELLNESS_PAGE_SIZE || cursor_date == Some(next_date) {
                break;
            }
            cursor_date = Some(next_date);
        }
        Ok(out)
    }

    async fn get_wellness(
        &self,
        uid: &UserId,
        date: NaiveDate,
    ) -> Result<Option<DailyWellness>, TelemetryError> {
        let path = format!("users/{uid}/wellness/{date}");
        let doc = self.client.get_document(&path).await?;
        Ok(doc.as_ref().and_then(decode_wellness))
    }

    async fn upsert_wellness_partial(
        &self,
        uid: &UserId,
        wellness: &DailyWellness,
    ) -> Result<(), TelemetryError> {
        let path = format!("users/{uid}/wellness/{}", wellness.date);
        let (fields, mask) = encode_wellness_partial(wellness)?;
        let mask_refs: Vec<&str> = mask.iter().map(String::as_str).collect();
        self.client
            .upsert_document(&path, &fields, Some(&mask_refs))
            .await?;
        Ok(())
    }

    async fn update_wellness_readiness(
        &self,
        uid: &UserId,
        input: &crate::features::telemetry::repo::UpdateWellnessReadinessInput<'_>,
    ) -> Result<(), TelemetryError> {
        let crate::features::telemetry::repo::UpdateWellnessReadinessInput {
            date,
            total_daily_tss,
            readiness,
            updated_at,
        } = *input;
        let path = format!("users/{uid}/wellness/{date}");
        let mut fields = BTreeMap::new();
        fields.insert("id".to_owned(), FsValue::String(date.to_string()));
        fields.insert("date".to_owned(), FsValue::String(date.to_string()));
        fields.insert(
            "total_daily_tss".to_owned(),
            FsValue::finite_double(total_daily_tss)?,
        );
        fields.insert("readiness".to_owned(), encode_readiness(readiness)?);
        fields.insert("schema_version".to_owned(), FsValue::Integer(1));
        fields.insert("updated_at".to_owned(), FsValue::Timestamp(updated_at));
        self.client
            .upsert_document(
                &path,
                &fields,
                Some(&[
                    "id",
                    "date",
                    "total_daily_tss",
                    "readiness",
                    "schema_version",
                    "updated_at",
                ]),
            )
            .await?;
        Ok(())
    }

    async fn list_activities(
        &self,
        uid: &UserId,
        filter: &ActivityQueryFilter,
    ) -> Result<ActivityPage, TelemetryError> {
        if filter.search.is_some() {
            self.list_activities_with_search(uid, filter).await
        } else {
            self.list_activities_no_search(uid, filter).await
        }
    }

    async fn list_all_activities_in_range(
        &self,
        uid: &UserId,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<Activity>, TelemetryError> {
        let parent = format!("users/{uid}");
        let filter = ActivityQueryFilter {
            start_date: Some(start_date),
            end_date: Some(end_date),
            sport: None,
            search: None,
            limit: ACTIVITY_RANGE_PAGE_SIZE,
            cursor: None,
        };
        let mut out = Vec::new();
        let mut cursor: Option<ActivityCursor> = None;

        loop {
            let query = build_activity_query_json(
                &self.client,
                uid,
                &filter,
                ACTIVITY_RANGE_PAGE_SIZE,
                cursor.as_ref(),
            );
            let docs = self.client.run_query(Some(&parent), &query).await?;
            let raw_len = docs.len();
            let (page_last_cursor, capped) =
                collect_range_activities(&docs, start_date, end_date, &mut out);
            if capped || (out.len() >= MAX_RANGE_ACTIVITIES && raw_len >= ACTIVITY_RANGE_PAGE_SIZE)
            {
                tracing::warn!(
                    uid = %uid,
                    cap = MAX_RANGE_ACTIVITIES,
                    start_date = %start_date,
                    end_date = %end_date,
                    "activity range query capped at MAX_RANGE_ACTIVITIES"
                );
                out.truncate(MAX_RANGE_ACTIVITIES);
                break;
            }
            let Some(next_cursor) = page_last_cursor else {
                break;
            };
            if raw_len < ACTIVITY_RANGE_PAGE_SIZE || cursor.as_ref() == Some(&next_cursor) {
                break;
            }
            cursor = Some(next_cursor);
        }
        Ok(out)
    }

    async fn get_activity(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
    ) -> Result<Option<Activity>, TelemetryError> {
        let path = format!("users/{uid}/activities/{activity_id}");
        let doc = self.client.get_document(&path).await?;
        Ok(doc.as_ref().and_then(decode_activity))
    }

    async fn upsert_activity_from_sync(
        &self,
        uid: &UserId,
        activity: &Activity,
    ) -> Result<(), TelemetryError> {
        let path = format!("users/{uid}/activities/{}", activity.id);
        let fields = encode_activity(activity)?;
        // Preserve user notes, RPE, workout matching links, and FIT stream flags on re-sync.
        let mask = [
            "id",
            "provider",
            "provider_activity_id",
            "dedup_fingerprint",
            "name",
            "sport_category",
            "provider_activity_type",
            "started_at",
            "ended_at",
            "local_date",
            "duration_sec",
            "moving_duration_sec",
            "distance_m",
            "elevation_gain_m",
            "avg_hr_bpm",
            "max_hr_bpm",
            "avg_power_w",
            "normalized_power_w",
            "max_power_w",
            "avg_pace_sec_per_km",
            "avg_swim_pace_sec_per_100m",
            "avg_cadence",
            "calories_kcal",
            "training_load_tss",
            "intensity_factor",
            "tss_source",
            "strength_volume_kg",
            "strength_sets",
            "hr_zones_sec",
            "power_zones_sec",
            "laps",
            "schema_version",
            "updated_at",
        ];
        self.client
            .upsert_document(&path, &fields, Some(&mask))
            .await?;
        Ok(())
    }

    async fn insert_or_replace_activity(
        &self,
        uid: &UserId,
        activity: &Activity,
    ) -> Result<(), TelemetryError> {
        let path = format!("users/{uid}/activities/{}", activity.id);
        let fields = encode_activity(activity)?;
        self.client.upsert_document(&path, &fields, None).await?;
        Ok(())
    }

    async fn update_activity_match(
        &self,
        uid: &UserId,
        update: &crate::features::telemetry::repo::ActivityMatchUpdate,
    ) -> Result<(), TelemetryError> {
        let path = format!("users/{uid}/activities/{}", update.activity_id);
        let mut fields = BTreeMap::new();
        fields.insert(
            "matched_plan_id".to_owned(),
            FsValue::String(update.plan_id.as_str().to_owned()),
        );
        fields.insert(
            "matched_workout_id".to_owned(),
            FsValue::String(update.workout_id.as_str().to_owned()),
        );
        fields.insert(
            "adherence_status".to_owned(),
            FsValue::String(wire_str(&update.status)),
        );
        fields.insert(
            "adherence_score".to_owned(),
            FsValue::finite_double(update.score)?,
        );
        fields.insert(
            "updated_at".to_owned(),
            FsValue::Timestamp(update.updated_at),
        );
        self.client
            .upsert_document(
                &path,
                &fields,
                Some(&[
                    "matched_plan_id",
                    "matched_workout_id",
                    "adherence_status",
                    "adherence_score",
                    "updated_at",
                ]),
            )
            .await?;
        Ok(())
    }

    async fn replace_activity_streams(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
        chunks: &[StreamChunk],
        updated_at: DateTime<Utc>,
    ) -> Result<(), TelemetryError> {
        let activity_path = format!("users/{uid}/activities/{activity_id}");
        let old_chunk_count = self.read_stream_chunk_count(&activity_path).await?;
        let (total_samples, resolution) = self
            .commit_stream_chunks(uid, activity_id, chunks, updated_at)
            .await?;

        // Only flip `fit_parsed = true` AFTER all stream chunks committed cleanly.
        let new_count = i64::try_from(chunks.len()).unwrap_or(0);
        let mut parent_fields = BTreeMap::new();
        parent_fields.insert("fit_parsed".to_owned(), FsValue::Boolean(true));
        parent_fields.insert("fit_parse_error".to_owned(), FsValue::Null);
        parent_fields.insert("stream_chunk_count".to_owned(), FsValue::Integer(new_count));
        parent_fields.insert(
            "stream_sample_count".to_owned(),
            FsValue::Integer(total_samples),
        );
        parent_fields.insert("stream_resolution".to_owned(), FsValue::String(resolution));
        parent_fields.insert("updated_at".to_owned(), FsValue::Timestamp(updated_at));
        self.client
            .upsert_document(
                &activity_path,
                &parent_fields,
                Some(&[
                    "fit_parsed",
                    "fit_parse_error",
                    "stream_chunk_count",
                    "stream_sample_count",
                    "stream_resolution",
                    "updated_at",
                ]),
            )
            .await?;

        self.delete_stale_stream_chunks(uid, activity_id, new_count, old_chunk_count)
            .await
    }

    async fn apply_parsed_fit_enrichment(
        &self,
        uid: &UserId,
        enrichment: &ParsedFitEnrichment<'_>,
    ) -> Result<(), TelemetryError> {
        let activity_path = format!("users/{uid}/activities/{}", enrichment.activity_id);
        let old_chunk_count = self.read_stream_chunk_count(&activity_path).await?;
        let (total_samples, resolution) = self
            .commit_stream_chunks(
                uid,
                enrichment.activity_id,
                enrichment.chunks,
                enrichment.updated_at,
            )
            .await?;

        // Crash-safe invariant: commit chunks BEFORE patching parent `fit_parsed = true`.
        let new_count = i64::try_from(enrichment.chunks.len()).unwrap_or(0);
        let (parent_fields, mask) =
            encode_parsed_fit_enrichment(enrichment, total_samples, resolution)?;
        self.client
            .upsert_document(&activity_path, &parent_fields, Some(&mask))
            .await?;

        self.delete_stale_stream_chunks(uid, enrichment.activity_id, new_count, old_chunk_count)
            .await
    }

    async fn mark_activity_fit_error(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
        sanitized_error: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<(), TelemetryError> {
        let activity_path = format!("users/{uid}/activities/{activity_id}");
        let mut fields = BTreeMap::new();
        fields.insert("fit_parsed".to_owned(), FsValue::Boolean(false));
        fields.insert(
            "fit_parse_error".to_owned(),
            FsValue::String(sanitized_error.chars().take(300).collect()),
        );
        fields.insert("updated_at".to_owned(), FsValue::Timestamp(updated_at));
        self.client
            .upsert_document(
                &activity_path,
                &fields,
                Some(&["fit_parsed", "fit_parse_error", "updated_at"]),
            )
            .await?;
        Ok(())
    }

    async fn get_activity_streams(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
    ) -> Result<Vec<StreamChunk>, TelemetryError> {
        let col_path = format!("users/{uid}/activities/{activity_id}/streams");
        let mut chunks = Vec::new();
        let mut page_token: Option<String> = None;
        loop {
            let page = self
                .client
                .list_documents(&col_path, 100, page_token.as_deref())
                .await?;
            for doc in &page.documents {
                if let Some(chunk) = decode_stream_chunk(activity_id, doc) {
                    chunks.push(chunk);
                }
            }
            page_token = page.next_page_token;
            if page_token.is_none() {
                break;
            }
        }
        chunks.sort_by_key(|c| c.chunk_index);
        Ok(chunks)
    }

    async fn get_physio_zones(&self, uid: &UserId) -> Result<Option<PhysioZones>, TelemetryError> {
        let path = format!("users/{uid}/physio_zones/current");
        let doc = self.client.get_document(&path).await?;
        Ok(doc.as_ref().and_then(decode_physio_zones))
    }

    async fn upsert_physio_zones(
        &self,
        uid: &UserId,
        zones: &PhysioZones,
    ) -> Result<(), TelemetryError> {
        let path = format!("users/{uid}/physio_zones/current");
        let fields = encode_physio_zones(zones)?;
        self.client.upsert_document(&path, &fields, None).await?;
        Ok(())
    }

    async fn upsert_benchmarks(
        &self,
        uid: &UserId,
        benchmarks: &[Benchmark],
    ) -> Result<(), TelemetryError> {
        if benchmarks.is_empty() {
            return Ok(());
        }
        let mut writes = Vec::with_capacity(benchmarks.len());
        for b in benchmarks {
            writes.push(CommitWrite {
                doc_path: format!("users/{uid}/benchmarks/{}", b.id),
                op: CommitOp::Upsert {
                    fields: encode_benchmark(b)?,
                    update_mask: None,
                },
            });
        }
        for batch in writes.chunks(STREAM_BATCH_SIZE) {
            self.client.commit_writes(batch).await?;
        }
        Ok(())
    }

    async fn list_benchmarks(
        &self,
        uid: &UserId,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) -> Result<Vec<Benchmark>, TelemetryError> {
        let parent = format!("users/{uid}");
        let query = build_benchmarks_query_json(start_date, end_date);
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut out = Vec::with_capacity(docs.len());
        for doc in docs {
            if let Some(b) = decode_benchmark(&doc) {
                out.push(b);
            }
        }
        Ok(out)
    }
}

fn encode_wellness_partial(
    w: &DailyWellness,
) -> Result<(BTreeMap<String, FsValue>, Vec<String>), TelemetryError> {
    let mut f = BTreeMap::new();
    let mut mask = Vec::new();
    let mut insert = |key: &str, val: FsValue| {
        f.insert(key.to_owned(), val);
        mask.push(key.to_owned());
    };
    insert("id", FsValue::String(w.date.to_string()));
    insert("date", FsValue::String(w.date.to_string()));
    if let Some(s) = &w.sleep {
        insert("sleep", encode_sleep(s)?);
    }
    if let Some(h) = &w.hrv {
        insert("hrv", encode_hrv(h)?);
    }
    if let Some(v) = w.rhr_bpm {
        insert("rhr_bpm", FsValue::Integer(v));
    }
    if let Some(b) = &w.body_battery {
        insert("body_battery", encode_body_battery(b));
    }
    if let Some(st) = &w.stress {
        insert("stress", encode_stress(st));
    }
    if let Some(sp) = &w.spo2 {
        insert("spo2", encode_spo2(sp)?);
    }
    if let Some(wt) = w.weight_kg {
        insert("weight_kg", FsValue::finite_double(wt)?);
    }
    if let Some(steps) = w.steps {
        insert("steps", FsValue::Integer(steps));
    }
    if let Some(hyd) = w.hydration_ml {
        insert("hydration_ml", FsValue::Integer(hyd));
    }
    if let Some(kcal) = w.active_kcal {
        insert("active_kcal", FsValue::Integer(kcal));
    }
    if let Some(vo2) = &w.vo2_max {
        insert("vo2_max", encode_vo2(vo2)?);
    }
    if let Some(fa) = w.fitness_age {
        insert("fitness_age", FsValue::Integer(fa));
    }
    insert(
        "sources",
        FsValue::Array(w.sources.iter().cloned().map(FsValue::String).collect()),
    );
    insert("schema_version", FsValue::Integer(1));
    insert("updated_at", FsValue::Timestamp(w.updated_at));
    Ok((f, mask))
}

fn encode_sleep(s: &SleepSummary) -> Result<FsValue, TelemetryError> {
    let mut m = BTreeMap::new();
    m.insert("duration_sec".to_owned(), opt_int(s.duration_sec));
    m.insert("deep_sec".to_owned(), opt_int(s.deep_sec));
    m.insert("light_sec".to_owned(), opt_int(s.light_sec));
    m.insert("rem_sec".to_owned(), opt_int(s.rem_sec));
    m.insert("awake_sec".to_owned(), opt_int(s.awake_sec));
    m.insert("score".to_owned(), opt_int(s.score));
    m.insert("efficiency_pct".to_owned(), opt_f64(s.efficiency_pct)?);
    m.insert("start_at".to_owned(), opt_ts(s.start_at));
    m.insert("end_at".to_owned(), opt_ts(s.end_at));
    Ok(FsValue::Map(m))
}

fn encode_hrv(h: &HrvSummary) -> Result<FsValue, TelemetryError> {
    let mut m = BTreeMap::new();
    m.insert("weekly_avg_ms".to_owned(), opt_f64(h.weekly_avg_ms)?);
    m.insert(
        "last_night_avg_ms".to_owned(),
        opt_f64(h.last_night_avg_ms)?,
    );
    m.insert(
        "last_night_5min_high_ms".to_owned(),
        opt_f64(h.last_night_5min_high_ms)?,
    );
    m.insert("baseline_low_ms".to_owned(), opt_f64(h.baseline_low_ms)?);
    m.insert("baseline_high_ms".to_owned(), opt_f64(h.baseline_high_ms)?);
    m.insert("status".to_owned(), FsValue::String(wire_str(&h.status)));
    Ok(FsValue::Map(m))
}

fn encode_body_battery(b: &BodyBatterySummary) -> FsValue {
    let mut m = BTreeMap::new();
    m.insert("charged".to_owned(), opt_int(b.charged));
    m.insert("drained".to_owned(), opt_int(b.drained));
    m.insert("morning_high".to_owned(), opt_int(b.morning_high));
    m.insert("evening_low".to_owned(), opt_int(b.evening_low));
    m.insert("current".to_owned(), opt_int(b.current));
    FsValue::Map(m)
}

fn encode_stress(s: &StressSummary) -> FsValue {
    let mut m = BTreeMap::new();
    m.insert("avg_level".to_owned(), opt_int(s.avg_level));
    m.insert("max_level".to_owned(), opt_int(s.max_level));
    m.insert("rest_sec".to_owned(), opt_int(s.rest_sec));
    m.insert("low_sec".to_owned(), opt_int(s.low_sec));
    m.insert("medium_sec".to_owned(), opt_int(s.medium_sec));
    m.insert("high_sec".to_owned(), opt_int(s.high_sec));
    FsValue::Map(m)
}

fn encode_spo2(s: &Spo2Summary) -> Result<FsValue, TelemetryError> {
    let mut m = BTreeMap::new();
    m.insert("avg_pct".to_owned(), opt_f64(s.avg_pct)?);
    m.insert("lowest_pct".to_owned(), opt_f64(s.lowest_pct)?);
    m.insert("latest_pct".to_owned(), opt_f64(s.latest_pct)?);
    Ok(FsValue::Map(m))
}

fn encode_vo2(v: &Vo2MaxSummary) -> Result<FsValue, TelemetryError> {
    let mut m = BTreeMap::new();
    m.insert("running".to_owned(), opt_f64(v.running)?);
    m.insert("cycling".to_owned(), opt_f64(v.cycling)?);
    Ok(FsValue::Map(m))
}

fn encode_readiness(r: &ReadinessSnapshot) -> Result<FsValue, TelemetryError> {
    let mut m = BTreeMap::new();
    m.insert("score".to_owned(), FsValue::finite_double(r.score)?);
    m.insert("band".to_owned(), FsValue::String(wire_str(&r.band)));
    m.insert("ctl".to_owned(), FsValue::finite_double(r.ctl)?);
    m.insert("atl".to_owned(), FsValue::finite_double(r.atl)?);
    m.insert("tsb".to_owned(), FsValue::finite_double(r.tsb)?);
    m.insert("acwr".to_owned(), opt_f64(r.acwr)?);
    m.insert(
        "hrv_baseline_7d_ms".to_owned(),
        opt_f64(r.hrv_baseline_7d_ms)?,
    );
    m.insert(
        "hrv_baseline_30d_ms".to_owned(),
        opt_f64(r.hrv_baseline_30d_ms)?,
    );
    m.insert("hrv_delta_pct".to_owned(), opt_f64(r.hrv_delta_pct)?);
    m.insert(
        "rhr_baseline_7d_bpm".to_owned(),
        opt_f64(r.rhr_baseline_7d_bpm)?,
    );
    m.insert(
        "rhr_baseline_30d_bpm".to_owned(),
        opt_f64(r.rhr_baseline_30d_bpm)?,
    );
    m.insert("rhr_delta_bpm".to_owned(), opt_f64(r.rhr_delta_bpm)?);
    m.insert("sleep_debt_sec".to_owned(), opt_int(r.sleep_debt_sec));
    m.insert("strength_load_7d".to_owned(), opt_f64(r.strength_load_7d)?);
    m.insert(
        "risk_flags".to_owned(),
        FsValue::Array(r.risk_flags.iter().cloned().map(FsValue::String).collect()),
    );
    m.insert(
        "engine_version".to_owned(),
        FsValue::String(r.engine_version.clone()),
    );
    m.insert("computed_at".to_owned(), FsValue::Timestamp(r.computed_at));
    Ok(FsValue::Map(m))
}

pub(super) fn decode_wellness(doc: &FirestoreDocument) -> Option<DailyWellness> {
    let f = &doc.fields;
    let date_raw = field_str(f, "date").or_else(|| field_str(f, "id"))?;
    let date = NaiveDate::parse_from_str(date_raw, "%Y-%m-%d").ok()?;
    let now = Utc::now();
    let created_at = field_ts(f, "created_at").unwrap_or(now);
    let updated_at = field_ts(f, "updated_at").unwrap_or(created_at);
    Some(DailyWellness {
        date,
        sleep: f.get("sleep").and_then(FsValue::as_map).map(decode_sleep),
        hrv: f.get("hrv").and_then(FsValue::as_map).map(decode_hrv),
        rhr_bpm: field_i64(f, "rhr_bpm"),
        body_battery: f
            .get("body_battery")
            .and_then(FsValue::as_map)
            .map(decode_body_battery),
        stress: f.get("stress").and_then(FsValue::as_map).map(decode_stress),
        spo2: f.get("spo2").and_then(FsValue::as_map).map(decode_spo2),
        weight_kg: field_f64(f, "weight_kg"),
        steps: field_i64(f, "steps"),
        hydration_ml: field_i64(f, "hydration_ml"),
        active_kcal: field_i64(f, "active_kcal"),
        vo2_max: f.get("vo2_max").and_then(FsValue::as_map).map(decode_vo2),
        fitness_age: field_i64(f, "fitness_age"),
        total_daily_tss: field_f64(f, "total_daily_tss").unwrap_or(0.0),
        readiness: f
            .get("readiness")
            .and_then(FsValue::as_map)
            .and_then(decode_readiness),
        sources: field_str_vec(f, "sources"),
        created_at,
        updated_at,
    })
}

fn decode_sleep(m: &BTreeMap<String, FsValue>) -> SleepSummary {
    SleepSummary {
        duration_sec: field_i64(m, "duration_sec"),
        deep_sec: field_i64(m, "deep_sec"),
        light_sec: field_i64(m, "light_sec"),
        rem_sec: field_i64(m, "rem_sec"),
        awake_sec: field_i64(m, "awake_sec"),
        score: field_i64(m, "score"),
        efficiency_pct: field_f64(m, "efficiency_pct"),
        start_at: field_ts(m, "start_at"),
        end_at: field_ts(m, "end_at"),
    }
}

fn decode_hrv(m: &BTreeMap<String, FsValue>) -> HrvSummary {
    HrvSummary {
        weekly_avg_ms: field_f64(m, "weekly_avg_ms"),
        last_night_avg_ms: field_f64(m, "last_night_avg_ms"),
        last_night_5min_high_ms: field_f64(m, "last_night_5min_high_ms"),
        baseline_low_ms: field_f64(m, "baseline_low_ms"),
        baseline_high_ms: field_f64(m, "baseline_high_ms"),
        status: field_str(m, "status")
            .and_then(from_wire::<HrvStatus>)
            .unwrap_or_default(),
    }
}

fn decode_body_battery(m: &BTreeMap<String, FsValue>) -> BodyBatterySummary {
    BodyBatterySummary {
        charged: field_i64(m, "charged"),
        drained: field_i64(m, "drained"),
        morning_high: field_i64(m, "morning_high"),
        evening_low: field_i64(m, "evening_low"),
        current: field_i64(m, "current"),
    }
}

fn decode_stress(m: &BTreeMap<String, FsValue>) -> StressSummary {
    StressSummary {
        avg_level: field_i64(m, "avg_level"),
        max_level: field_i64(m, "max_level"),
        rest_sec: field_i64(m, "rest_sec"),
        low_sec: field_i64(m, "low_sec"),
        medium_sec: field_i64(m, "medium_sec"),
        high_sec: field_i64(m, "high_sec"),
    }
}

fn decode_spo2(m: &BTreeMap<String, FsValue>) -> Spo2Summary {
    Spo2Summary {
        avg_pct: field_f64(m, "avg_pct"),
        lowest_pct: field_f64(m, "lowest_pct"),
        latest_pct: field_f64(m, "latest_pct"),
    }
}

fn decode_vo2(m: &BTreeMap<String, FsValue>) -> Vo2MaxSummary {
    Vo2MaxSummary {
        running: field_f64(m, "running"),
        cycling: field_f64(m, "cycling"),
    }
}

fn decode_readiness(m: &BTreeMap<String, FsValue>) -> Option<ReadinessSnapshot> {
    Some(ReadinessSnapshot {
        score: field_f64(m, "score")?,
        band: field_str(m, "band").and_then(from_wire::<ReadinessBand>)?,
        ctl: field_f64(m, "ctl").unwrap_or(0.0),
        atl: field_f64(m, "atl").unwrap_or(0.0),
        tsb: field_f64(m, "tsb").unwrap_or(0.0),
        acwr: field_f64(m, "acwr"),
        hrv_baseline_7d_ms: field_f64(m, "hrv_baseline_7d_ms"),
        hrv_baseline_30d_ms: field_f64(m, "hrv_baseline_30d_ms"),
        hrv_delta_pct: field_f64(m, "hrv_delta_pct"),
        rhr_baseline_7d_bpm: field_f64(m, "rhr_baseline_7d_bpm"),
        rhr_baseline_30d_bpm: field_f64(m, "rhr_baseline_30d_bpm"),
        rhr_delta_bpm: field_f64(m, "rhr_delta_bpm"),
        sleep_debt_sec: field_i64(m, "sleep_debt_sec"),
        strength_load_7d: field_f64(m, "strength_load_7d"),
        risk_flags: field_str_vec(m, "risk_flags"),
        engine_version: field_str(m, "engine_version").unwrap_or("0.1.0").to_owned(),
        computed_at: field_ts(m, "computed_at").unwrap_or_else(Utc::now),
    })
}

fn encode_activity(a: &Activity) -> Result<BTreeMap<String, FsValue>, TelemetryError> {
    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String(a.id.as_str().to_owned()));
    f.insert("provider".to_owned(), FsValue::String(wire_str(&a.source)));
    f.insert(
        "provider_activity_id".to_owned(),
        FsValue::String(a.provider_activity_id.clone()),
    );
    f.insert(
        "dedup_fingerprint".to_owned(),
        FsValue::String(a.dedup_fingerprint.clone()),
    );
    f.insert("name".to_owned(), FsValue::String(a.name.clone()));
    f.insert(
        "sport_category".to_owned(),
        FsValue::String(a.sport_category.as_str().to_owned()),
    );
    f.insert(
        "provider_activity_type".to_owned(),
        FsValue::String(a.provider_activity_type.clone()),
    );
    f.insert("started_at".to_owned(), FsValue::Timestamp(a.start_time));
    f.insert("ended_at".to_owned(), opt_ts(a.end_time));
    f.insert(
        "local_date".to_owned(),
        FsValue::String(a.local_date.to_string()),
    );
    encode_activity_metrics(a, &mut f)?;
    f.insert("laps".to_owned(), encode_laps(&a.laps)?);
    f.insert(
        "matched_plan_id".to_owned(),
        opt_string(a.matched_plan_id.as_ref().map(|p| p.as_str().to_owned())),
    );
    f.insert(
        "matched_workout_id".to_owned(),
        opt_string(a.matched_workout_id.as_ref().map(|w| w.as_str().to_owned())),
    );
    f.insert(
        "adherence_status".to_owned(),
        FsValue::String(wire_str(&a.adherence_status)),
    );
    f.insert("adherence_score".to_owned(), opt_f64(a.adherence_score)?);
    f.insert("fit_parsed".to_owned(), FsValue::Boolean(a.fit_parsed));
    f.insert(
        "stream_chunk_count".to_owned(),
        FsValue::Integer(a.stream_chunk_count),
    );
    f.insert(
        "stream_sample_count".to_owned(),
        FsValue::Integer(a.stream_sample_count),
    );
    f.insert("user_notes".to_owned(), opt_string(a.user_notes.clone()));
    f.insert(
        "perceived_exertion".to_owned(),
        opt_int(a.perceived_exertion),
    );
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(a.created_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(a.updated_at));
    Ok(f)
}

fn encode_activity_metrics(
    a: &Activity,
    f: &mut BTreeMap<String, FsValue>,
) -> Result<(), TelemetryError> {
    f.insert("duration_sec".to_owned(), FsValue::Integer(a.duration_sec));
    f.insert("moving_duration_sec".to_owned(), opt_int(a.moving_time_sec));
    f.insert("distance_m".to_owned(), opt_f64(a.distance_m)?);
    f.insert("elevation_gain_m".to_owned(), opt_f64(a.elevation_gain_m)?);
    f.insert("avg_hr_bpm".to_owned(), opt_int(a.avg_hr_bpm));
    f.insert("max_hr_bpm".to_owned(), opt_int(a.max_hr_bpm));
    f.insert("avg_power_w".to_owned(), opt_int(a.avg_power_w));
    f.insert(
        "normalized_power_w".to_owned(),
        opt_int(a.normalized_power_w),
    );
    f.insert("max_power_w".to_owned(), opt_int(a.max_power_w));
    f.insert(
        "avg_pace_sec_per_km".to_owned(),
        opt_f64(a.avg_pace_sec_per_km)?,
    );
    f.insert(
        "avg_swim_pace_sec_per_100m".to_owned(),
        opt_f64(a.avg_swim_pace_sec_per_100m)?,
    );
    f.insert("avg_cadence".to_owned(), opt_f64(a.avg_cadence)?);
    f.insert("calories_kcal".to_owned(), opt_int(a.calories));
    f.insert("training_load_tss".to_owned(), opt_f64(a.training_load)?);
    f.insert("intensity_factor".to_owned(), opt_f64(a.intensity_factor)?);
    f.insert(
        "tss_source".to_owned(),
        FsValue::String(wire_str(&a.tss_source)),
    );
    f.insert(
        "strength_volume_kg".to_owned(),
        opt_f64(a.strength_volume_kg)?,
    );
    f.insert("strength_sets".to_owned(), opt_int(a.strength_sets));
    f.insert(
        "hr_zones_sec".to_owned(),
        FsValue::Array(
            a.hr_zones_sec
                .iter()
                .copied()
                .map(FsValue::Integer)
                .collect(),
        ),
    );
    f.insert(
        "power_zones_sec".to_owned(),
        a.power_zones_sec.as_ref().map_or(FsValue::Null, |arr| {
            FsValue::Array(arr.iter().copied().map(FsValue::Integer).collect())
        }),
    );
    Ok(())
}

pub(super) fn encode_laps(laps: &[LapSummary]) -> Result<FsValue, TelemetryError> {
    let mut out = Vec::with_capacity(laps.len().min(200));
    for l in laps.iter().take(200) {
        let mut m = BTreeMap::new();
        m.insert("lap_number".to_owned(), FsValue::Integer(l.lap_number));
        m.insert(
            "start_offset_sec".to_owned(),
            FsValue::Integer(l.start_offset_sec),
        );
        m.insert("duration_sec".to_owned(), FsValue::Integer(l.duration_sec));
        m.insert("distance_m".to_owned(), opt_f64(l.distance_m)?);
        m.insert("avg_hr_bpm".to_owned(), opt_int(l.avg_hr_bpm));
        m.insert("avg_power_w".to_owned(), opt_int(l.avg_power_w));
        m.insert(
            "avg_pace_sec_per_km".to_owned(),
            opt_f64(l.avg_pace_sec_per_km)?,
        );
        m.insert("avg_cadence".to_owned(), opt_f64(l.avg_cadence)?);
        out.push(FsValue::Map(m));
    }
    Ok(FsValue::Array(out))
}

pub(super) fn decode_activity(doc: &FirestoreDocument) -> Option<Activity> {
    let f = &doc.fields;
    let id = ActivityId::new(field_str(f, "id")?).ok()?;
    let local_date = NaiveDate::parse_from_str(field_str(f, "local_date")?, "%Y-%m-%d").ok()?;
    let start_time = field_ts(f, "started_at")?;
    let now = Utc::now();
    let created_at = field_ts(f, "created_at").unwrap_or(now);
    let updated_at = field_ts(f, "updated_at").unwrap_or(created_at);
    Some(Activity {
        id,
        source: field_str(f, "provider")
            .and_then(from_wire::<ActivitySource>)
            .unwrap_or(ActivitySource::Mock),
        provider_activity_id: field_str(f, "provider_activity_id")
            .unwrap_or_default()
            .to_owned(),
        dedup_fingerprint: field_str(f, "dedup_fingerprint")
            .unwrap_or_default()
            .to_owned(),
        name: field_str(f, "name").unwrap_or("Activity").to_owned(),
        sport_category: field_str(f, "sport_category")
            .and_then(from_wire::<SportCategory>)
            .unwrap_or(SportCategory::Other),
        provider_activity_type: field_str(f, "provider_activity_type")
            .unwrap_or("other")
            .to_owned(),
        start_time,
        end_time: field_ts(f, "ended_at"),
        local_date,
        duration_sec: field_i64(f, "duration_sec").unwrap_or(0),
        moving_time_sec: field_i64(f, "moving_duration_sec"),
        distance_m: field_f64(f, "distance_m"),
        elevation_gain_m: field_f64(f, "elevation_gain_m"),
        avg_hr_bpm: field_i64(f, "avg_hr_bpm"),
        max_hr_bpm: field_i64(f, "max_hr_bpm"),
        avg_power_w: field_i64(f, "avg_power_w"),
        normalized_power_w: field_i64(f, "normalized_power_w"),
        max_power_w: field_i64(f, "max_power_w"),
        avg_pace_sec_per_km: field_f64(f, "avg_pace_sec_per_km"),
        avg_swim_pace_sec_per_100m: field_f64(f, "avg_swim_pace_sec_per_100m"),
        avg_cadence: field_f64(f, "avg_cadence"),
        calories: field_i64(f, "calories_kcal"),
        training_load: field_f64(f, "training_load_tss"),
        intensity_factor: field_f64(f, "intensity_factor"),
        tss_source: field_str(f, "tss_source")
            .and_then(from_wire::<TssSource>)
            .unwrap_or(TssSource::Estimated),
        strength_volume_kg: field_f64(f, "strength_volume_kg"),
        strength_sets: field_i64(f, "strength_sets"),
        hr_zones_sec: field_i64_vec(f, "hr_zones_sec"),
        power_zones_sec: f.get("power_zones_sec").and_then(|v| {
            v.as_array()
                .map(|arr| arr.iter().filter_map(FsValue::as_i64).collect())
        }),
        laps: decode_laps(f),
        matched_plan_id: field_str(f, "matched_plan_id").and_then(|s| PlanId::new(s).ok()),
        matched_workout_id: field_str(f, "matched_workout_id").and_then(|s| WorkoutId::new(s).ok()),
        adherence_status: field_str(f, "adherence_status")
            .and_then(from_wire::<AdherenceStatus>)
            .unwrap_or_default(),
        adherence_score: field_f64(f, "adherence_score"),
        fit_parsed: f
            .get("fit_parsed")
            .and_then(FsValue::as_bool)
            .unwrap_or(false),
        stream_chunk_count: field_i64(f, "stream_chunk_count").unwrap_or(0),
        stream_sample_count: field_i64(f, "stream_sample_count").unwrap_or(0),
        user_notes: field_str(f, "user_notes").map(str::to_owned),
        perceived_exertion: field_i64(f, "perceived_exertion"),
        created_at,
        updated_at,
    })
}

fn decode_laps(f: &BTreeMap<String, FsValue>) -> Vec<LapSummary> {
    f.get("laps")
        .and_then(FsValue::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(FsValue::as_map)
                .map(|m| LapSummary {
                    lap_number: field_i64(m, "lap_number").unwrap_or(0),
                    start_offset_sec: field_i64(m, "start_offset_sec").unwrap_or(0),
                    duration_sec: field_i64(m, "duration_sec").unwrap_or(0),
                    distance_m: field_f64(m, "distance_m"),
                    avg_hr_bpm: field_i64(m, "avg_hr_bpm"),
                    avg_power_w: field_i64(m, "avg_power_w"),
                    avg_pace_sec_per_km: field_f64(m, "avg_pace_sec_per_km"),
                    avg_cadence: field_f64(m, "avg_cadence"),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn encode_stream_chunk(
    chunk: &StreamChunk,
    updated_at: DateTime<Utc>,
) -> Result<BTreeMap<String, FsValue>, TelemetryError> {
    let mut series = BTreeMap::new();
    series.insert(
        "t_s".to_owned(),
        FsValue::Array(
            chunk
                .series
                .t_s
                .iter()
                .copied()
                .map(FsValue::Integer)
                .collect(),
        ),
    );
    series.insert("hr_bpm".to_owned(), enc_opt_i64_vec(&chunk.series.hr_bpm));
    series.insert("power_w".to_owned(), enc_opt_i64_vec(&chunk.series.power_w));
    series.insert(
        "cadence".to_owned(),
        enc_opt_f64_vec(&chunk.series.cadence)?,
    );
    series.insert(
        "speed_mps".to_owned(),
        enc_opt_f64_vec(&chunk.series.speed_mps)?,
    );
    series.insert(
        "altitude_m".to_owned(),
        enc_opt_f64_vec(&chunk.series.altitude_m)?,
    );
    series.insert(
        "lat_deg".to_owned(),
        enc_opt_f64_vec(&chunk.series.lat_deg)?,
    );
    series.insert(
        "lng_deg".to_owned(),
        enc_opt_f64_vec(&chunk.series.lng_deg)?,
    );
    series.insert("temp_c".to_owned(), enc_opt_f64_vec(&chunk.series.temp_c)?);

    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String(chunk.id.clone()));
    f.insert(
        "activity_id".to_owned(),
        FsValue::String(chunk.activity_id.as_str().to_owned()),
    );
    f.insert(
        "chunk_index".to_owned(),
        FsValue::Integer(chunk.chunk_index),
    );
    f.insert(
        "start_offset_sec".to_owned(),
        FsValue::Integer(chunk.start_offset_sec),
    );
    f.insert(
        "end_offset_sec".to_owned(),
        FsValue::Integer(chunk.end_offset_sec),
    );
    f.insert(
        "sample_count".to_owned(),
        FsValue::Integer(chunk.sample_count),
    );
    f.insert(
        "resolution".to_owned(),
        FsValue::String(chunk.resolution.clone()),
    );
    f.insert("series".to_owned(), FsValue::Map(series));
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(updated_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(updated_at));
    Ok(f)
}

fn decode_stream_chunk(activity_id: &ActivityId, doc: &FirestoreDocument) -> Option<StreamChunk> {
    let f = &doc.fields;
    let s = f.get("series").and_then(FsValue::as_map)?;
    let series = StreamSeries {
        t_s: field_i64_vec(s, "t_s"),
        hr_bpm: dec_opt_i64_vec(s, "hr_bpm"),
        power_w: dec_opt_i64_vec(s, "power_w"),
        cadence: dec_opt_f64_vec(s, "cadence"),
        speed_mps: dec_opt_f64_vec(s, "speed_mps"),
        altitude_m: dec_opt_f64_vec(s, "altitude_m"),
        lat_deg: dec_opt_f64_vec(s, "lat_deg"),
        lng_deg: dec_opt_f64_vec(s, "lng_deg"),
        temp_c: dec_opt_f64_vec(s, "temp_c"),
    };
    Some(StreamChunk {
        id: field_str(f, "id")?.to_owned(),
        activity_id: activity_id.clone(),
        chunk_index: field_i64(f, "chunk_index").unwrap_or(0),
        start_offset_sec: field_i64(f, "start_offset_sec").unwrap_or(0),
        end_offset_sec: field_i64(f, "end_offset_sec").unwrap_or(0),
        sample_count: field_i64(f, "sample_count")
            .unwrap_or_else(|| i64::try_from(series.t_s.len()).unwrap_or(0)),
        resolution: field_str(f, "resolution").unwrap_or("raw").to_owned(),
        series,
    })
}

fn encode_physio_zones(z: &PhysioZones) -> Result<BTreeMap<String, FsValue>, TelemetryError> {
    let mut bio = BTreeMap::new();
    bio.insert("weight_kg".to_owned(), opt_f64(z.weight_kg)?);
    bio.insert("vo2_max_running".to_owned(), opt_f64(z.vo2_max_running)?);
    bio.insert("vo2_max_cycling".to_owned(), opt_f64(z.vo2_max_cycling)?);
    bio.insert("fitness_age_years".to_owned(), opt_f64(z.fitness_age)?);
    bio.insert("rhr_bpm".to_owned(), opt_int(z.resting_hr_bpm));
    bio.insert(
        "resting_hr_baseline_30d".to_owned(),
        opt_f64(z.resting_hr_baseline_30d)?,
    );
    bio.insert(
        "hrv_baseline_7d_ms".to_owned(),
        opt_f64(z.hrv_baseline_7d_ms)?,
    );
    bio.insert(
        "hrv_baseline_30d_ms".to_owned(),
        opt_f64(z.hrv_baseline_30d_ms)?,
    );
    bio.insert(
        "css_sec_per_100m".to_owned(),
        opt_f64(z.critical_swim_speed_sec_per_100m)?,
    );

    let hr_zones = z
        .hr_zones
        .iter()
        .map(|hz| {
            let mut m = BTreeMap::new();
            m.insert("zone".to_owned(), FsValue::Integer(hz.zone));
            m.insert("label".to_owned(), FsValue::String(hz.label.clone()));
            m.insert("min_bpm".to_owned(), FsValue::Integer(hz.min_bpm));
            m.insert("max_bpm".to_owned(), FsValue::Integer(hz.max_bpm));
            FsValue::Map(m)
        })
        .collect();

    let mut pwr = BTreeMap::new();
    pwr.insert("ftp_w".to_owned(), opt_int(z.estimated_ftp_watts));
    pwr.insert("w_per_kg".to_owned(), opt_f64(z.estimated_ftp_w_per_kg)?);
    pwr.insert(
        "zones".to_owned(),
        FsValue::Array(
            z.power_zones
                .iter()
                .map(|pz| {
                    let mut m = BTreeMap::new();
                    m.insert("zone".to_owned(), FsValue::Integer(pz.zone));
                    m.insert("label".to_owned(), FsValue::String(pz.label.clone()));
                    m.insert("min_w".to_owned(), FsValue::Integer(pz.min_w));
                    m.insert("max_w".to_owned(), FsValue::Integer(pz.max_w));
                    FsValue::Map(m)
                })
                .collect(),
        ),
    );

    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String("current".to_owned()));
    f.insert(
        "as_of_date".to_owned(),
        FsValue::String(z.as_of_date.to_string()),
    );
    f.insert("biometrics".to_owned(), FsValue::Map(bio));
    f.insert("hr_zones".to_owned(), FsValue::Array(hr_zones));
    f.insert("power_zones".to_owned(), FsValue::Map(pwr));
    f.insert("source".to_owned(), FsValue::String("engine".to_owned()));
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(z.updated_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(z.updated_at));
    Ok(f)
}

fn decode_physio_zones(doc: &FirestoreDocument) -> Option<PhysioZones> {
    let f = &doc.fields;
    let bio = f.get("biometrics").and_then(FsValue::as_map)?;
    let as_of_date = field_str(f, "as_of_date")
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .unwrap_or_else(|| Utc::now().date_naive());
    let hr_zones = f
        .get("hr_zones")
        .and_then(FsValue::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(FsValue::as_map)
                .map(|m| HrZone {
                    zone: field_i64(m, "zone").unwrap_or(0),
                    label: field_str(m, "label").unwrap_or_default().to_owned(),
                    min_bpm: field_i64(m, "min_bpm").unwrap_or(0),
                    max_bpm: field_i64(m, "max_bpm").unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();
    let pwr_map = f.get("power_zones").and_then(FsValue::as_map);
    let power_zones = pwr_map
        .and_then(|m| m.get("zones"))
        .and_then(FsValue::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(FsValue::as_map)
                .map(|m| PowerZone {
                    zone: field_i64(m, "zone").unwrap_or(0),
                    label: field_str(m, "label").unwrap_or_default().to_owned(),
                    min_w: field_i64(m, "min_w").unwrap_or(0),
                    max_w: field_i64(m, "max_w").unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();
    Some(PhysioZones {
        as_of_date,
        weight_kg: field_f64(bio, "weight_kg"),
        vo2_max_running: field_f64(bio, "vo2_max_running"),
        vo2_max_cycling: field_f64(bio, "vo2_max_cycling"),
        fitness_age: field_f64(bio, "fitness_age_years"),
        resting_hr_bpm: field_i64(bio, "rhr_bpm"),
        resting_hr_baseline_30d: field_f64(bio, "resting_hr_baseline_30d"),
        hrv_baseline_7d_ms: field_f64(bio, "hrv_baseline_7d_ms"),
        hrv_baseline_30d_ms: field_f64(bio, "hrv_baseline_30d_ms"),
        estimated_ftp_watts: pwr_map.and_then(|m| field_i64(m, "ftp_w")),
        estimated_ftp_w_per_kg: pwr_map.and_then(|m| field_f64(m, "w_per_kg")),
        critical_swim_speed_sec_per_100m: field_f64(bio, "css_sec_per_100m"),
        hr_zones,
        power_zones,
        updated_at: field_ts(f, "updated_at").unwrap_or_else(Utc::now),
    })
}

fn encode_benchmark(b: &Benchmark) -> Result<BTreeMap<String, FsValue>, TelemetryError> {
    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String(b.id.clone()));
    f.insert(
        "recorded_date".to_owned(),
        FsValue::String(b.recorded_date.to_string()),
    );
    f.insert(
        "sport_category".to_owned(),
        FsValue::String(b.sport_category.as_str().to_owned()),
    );
    f.insert(
        "metric_key".to_owned(),
        FsValue::String(wire_str(&b.metric_key)),
    );
    f.insert("value".to_owned(), FsValue::finite_double(b.value)?);
    f.insert("unit".to_owned(), FsValue::String(b.unit.clone()));
    f.insert(
        "confidence".to_owned(),
        FsValue::String(wire_str(&b.confidence)),
    );
    f.insert(
        "source_activity_id".to_owned(),
        opt_string(
            b.source_activity_id
                .as_ref()
                .map(|id| id.as_str().to_owned()),
        ),
    );
    f.insert(
        "plan_id".to_owned(),
        opt_string(b.plan_id.as_ref().map(|id| id.as_str().to_owned())),
    );
    f.insert("method".to_owned(), FsValue::String(wire_str(&b.method)));
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(b.created_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(b.updated_at));
    Ok(f)
}

fn decode_benchmark(doc: &FirestoreDocument) -> Option<Benchmark> {
    let f = &doc.fields;
    let recorded_date =
        NaiveDate::parse_from_str(field_str(f, "recorded_date")?, "%Y-%m-%d").ok()?;
    let now = Utc::now();
    let created_at = field_ts(f, "created_at").unwrap_or(now);
    Some(Benchmark {
        id: field_str(f, "id")?.to_owned(),
        recorded_date,
        sport_category: field_str(f, "sport_category")
            .and_then(from_wire::<SportCategory>)
            .unwrap_or(SportCategory::Other),
        metric_key: field_str(f, "metric_key").and_then(from_wire::<MetricKey>)?,
        value: field_f64(f, "value")?,
        unit: field_str(f, "unit").unwrap_or_default().to_owned(),
        confidence: field_str(f, "confidence")
            .and_then(from_wire::<BenchmarkConfidence>)
            .unwrap_or(BenchmarkConfidence::Medium),
        source_activity_id: field_str(f, "source_activity_id")
            .and_then(|s| ActivityId::new(s).ok()),
        plan_id: field_str(f, "plan_id").and_then(|s| PlanId::new(s).ok()),
        method: field_str(f, "method")
            .and_then(from_wire::<BenchmarkMethod>)
            .unwrap_or(BenchmarkMethod::RollingStats),
        created_at,
        updated_at: field_ts(f, "updated_at").unwrap_or(created_at),
    })
}

fn opt_string(val: Option<String>) -> FsValue {
    val.map_or(FsValue::Null, FsValue::String)
}

fn opt_int(val: Option<i64>) -> FsValue {
    val.map_or(FsValue::Null, FsValue::Integer)
}

fn opt_f64(val: Option<f64>) -> Result<FsValue, TelemetryError> {
    match val {
        Some(v) => Ok(FsValue::finite_double(v)?),
        None => Ok(FsValue::Null),
    }
}

fn opt_ts(val: Option<DateTime<Utc>>) -> FsValue {
    val.map_or(FsValue::Null, FsValue::Timestamp)
}

fn enc_opt_i64_vec(vals: &[Option<i64>]) -> FsValue {
    FsValue::Array(vals.iter().copied().map(opt_int).collect())
}

fn enc_opt_f64_vec(vals: &[Option<f64>]) -> Result<FsValue, TelemetryError> {
    let mut out = Vec::with_capacity(vals.len());
    for v in vals {
        out.push(opt_f64(*v)?);
    }
    Ok(FsValue::Array(out))
}

fn dec_opt_i64_vec(m: &BTreeMap<String, FsValue>, key: &str) -> Vec<Option<i64>> {
    m.get(key)
        .and_then(FsValue::as_array)
        .map(|arr| arr.iter().map(FsValue::as_i64).collect())
        .unwrap_or_default()
}

fn dec_opt_f64_vec(m: &BTreeMap<String, FsValue>, key: &str) -> Vec<Option<f64>> {
    m.get(key)
        .and_then(FsValue::as_array)
        .map(|arr| arr.iter().map(FsValue::as_f64).collect())
        .unwrap_or_default()
}

fn field_str<'a>(m: &'a BTreeMap<String, FsValue>, key: &str) -> Option<&'a str> {
    m.get(key).and_then(FsValue::as_str)
}

fn field_i64(m: &BTreeMap<String, FsValue>, key: &str) -> Option<i64> {
    m.get(key).and_then(FsValue::as_i64)
}

fn field_f64(m: &BTreeMap<String, FsValue>, key: &str) -> Option<f64> {
    m.get(key).and_then(FsValue::as_f64)
}

fn field_ts(m: &BTreeMap<String, FsValue>, key: &str) -> Option<DateTime<Utc>> {
    m.get(key).and_then(FsValue::as_timestamp)
}

fn field_str_vec(m: &BTreeMap<String, FsValue>, key: &str) -> Vec<String> {
    m.get(key)
        .and_then(FsValue::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(FsValue::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn field_i64_vec(m: &BTreeMap<String, FsValue>, key: &str) -> Vec<i64> {
    m.get(key)
        .and_then(FsValue::as_array)
        .map(|items| items.iter().filter_map(FsValue::as_i64).collect())
        .unwrap_or_default()
}

fn wire_str<T: serde::Serialize>(val: &T) -> String {
    serde_json::to_value(val)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn from_wire<T: serde::de::DeserializeOwned>(raw: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(raw.to_owned())).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    #[test]
    fn test_wellness_partial_mask_omits_absent_sleep_and_roundtrips() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
        let w = DailyWellness {
            date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            sleep: None,
            hrv: None,
            rhr_bpm: None,
            body_battery: None,
            stress: None,
            spo2: None,
            weight_kg: None,
            steps: Some(9200),
            hydration_ml: None,
            active_kcal: None,
            vo2_max: None,
            fitness_age: None,
            total_daily_tss: 0.0,
            readiness: None,
            sources: vec!["garmin_personal_api".to_owned()],
            created_at: now,
            updated_at: now,
        };
        let (fields, mask) = encode_wellness_partial(&w).unwrap();
        assert!(!mask.iter().any(|k| k == "sleep"));
        assert!(!mask.iter().any(|k| k == "hrv"));
        assert!(mask.iter().any(|k| k == "steps"));
        let decoded = decode_wellness(&FirestoreDocument {
            name: "projects/p/databases/(default)/documents/users/u1/wellness/2026-12-31"
                .to_owned(),
            fields,
        })
        .unwrap();
        assert_eq!(decoded.steps, Some(9200));
        assert!(decoded.sleep.is_none());
    }

    #[test]
    fn test_stream_chunk_codec_roundtrips_null_samples() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let aid = ActivityId::new("manual__abc").unwrap();
        let chunk = StreamChunk {
            id: "chunk_0000".to_owned(),
            activity_id: aid.clone(),
            chunk_index: 0,
            start_offset_sec: 0,
            end_offset_sec: 2,
            sample_count: 3,
            resolution: "1hz".to_owned(),
            series: StreamSeries {
                t_s: vec![0, 1, 2],
                hr_bpm: vec![Some(120), None, Some(125)],
                power_w: vec![None, Some(240), Some(250)],
                cadence: vec![Some(170.0), None, Some(172.0)],
                speed_mps: vec![Some(3.1), Some(3.2), None],
                altitude_m: vec![Some(1600.0); 3],
                lat_deg: vec![None; 3],
                lng_deg: vec![None; 3],
                temp_c: vec![Some(10.5); 3],
            },
        };
        let fields = encode_stream_chunk(&chunk, now).unwrap();
        let decoded = decode_stream_chunk(
            &aid,
            &FirestoreDocument {
                name: "x".to_owned(),
                fields,
            },
        )
        .unwrap();
        assert_eq!(decoded, chunk);
    }

    #[tokio::test]
    async fn test_replace_activity_streams_commits_chunks_before_flag_and_cleans_trailing() {
        use crate::firestore::StaticTokenProvider;
        use axum::routing::{get, patch, post};
        use axum::{Json, Router};
        use serde_json::Value;
        use std::sync::Mutex;
        use tokio::net::TcpListener;

        let ops: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let ops_commit = ops.clone();
        let ops_patch = ops.clone();
        let app = Router::new()
            .route(
                "/v1/projects/p/databases/(default)/documents/users/u1/activities/act-1",
                get(|| async {
                    Json(json!({
                        "name": "projects/p/databases/(default)/documents/users/u1/activities/act-1",
                        "fields": { "stream_chunk_count": { "integerValue": "2" } }
                    }))
                })
                .merge(patch(move |Json(body): Json<Value>| {
                    let parsed = body["fields"]["fit_parsed"]["booleanValue"]
                        .as_bool()
                        .unwrap_or(false);
                    ops_patch.lock().unwrap().push(format!("patch_parent:{parsed}"));
                    async { Json(json!({ "name": "parent", "fields": {} })) }
                })),
            )
            .route(
                "/v1/projects/p/databases/(default)/documents:commit",
                post(move |Json(body): Json<Value>| {
                    let writes = body["writes"].as_array().cloned().unwrap_or_default();
                    let mut log = ops_commit.lock().unwrap();
                    for w in writes {
                        if w.get("update").is_some() {
                            log.push("commit_chunk".to_owned());
                        } else if let Some(del) = w.get("delete").and_then(Value::as_str) {
                            log.push(format!("delete:{del}"));
                        }
                    }
                    async { Json(json!({ "writeResults": [] })) }
                }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = Arc::new(
            FirestoreClient::new_with_base_url(
                "p",
                format!("http://{addr}/v1/projects/p/databases/(default)/documents"),
                Arc::new(StaticTokenProvider("owner".to_owned())),
            )
            .unwrap(),
        );
        let repo = FirestoreTelemetryRepo::new(client);
        let uid = UserId::new("u1").unwrap();
        let aid = ActivityId::new("act-1").unwrap();
        let chunk = StreamChunk {
            id: "chunk_0000".to_owned(),
            activity_id: aid.clone(),
            chunk_index: 0,
            start_offset_sec: 0,
            end_offset_sec: 1,
            sample_count: 1,
            resolution: "1hz".to_owned(),
            series: StreamSeries {
                t_s: vec![0],
                hr_bpm: vec![Some(130)],
                power_w: vec![None],
                cadence: vec![None],
                speed_mps: vec![None],
                altitude_m: vec![None],
                lat_deg: vec![None],
                lng_deg: vec![None],
                temp_c: vec![None],
            },
        };
        repo.replace_activity_streams(&uid, &aid, &[chunk], Utc::now())
            .await
            .unwrap();
        let log = ops.lock().unwrap().clone();
        assert_eq!(log.len(), 3);
        assert_eq!(log[0], "commit_chunk");
        assert_eq!(log[1], "patch_parent:true");
        assert!(log[2].starts_with("delete:") && log[2].ends_with("chunk_0001"));
        handle.abort();
    }
}

#[cfg(test)]
#[path = "firestore_repo_test.rs"]
mod extra_tests;
