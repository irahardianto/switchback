//! Cloud Firestore v1 REST implementation of [`SyncRepo`] using fenced transactions.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::json;
use switchback_domain::{SyncCounts, SyncJob, SyncJobId, SyncStatus, SyncTrigger, UserId};

use crate::features::sync::error::SyncError;
use crate::features::sync::models::SyncTriageSummaryDto;
use crate::features::sync::repo::{SyncJobCursor, SyncLock, SyncRepo};
use crate::firestore::{
    CommitOp, DocumentPrecondition, FirestoreClient, FirestoreDocument, FirestoreError, FsValue,
    TxWrite,
};

const MAX_TX_RETRIES: usize = 3;

/// Firestore-backed sync repository storing `sync_locks/current` and `sync_jobs/{jobId}`.
#[derive(Clone)]
pub struct FirestoreSyncRepo {
    client: Arc<FirestoreClient>,
}

impl FirestoreSyncRepo {
    /// Constructs a new [`FirestoreSyncRepo`].
    #[must_use]
    pub fn new(client: Arc<FirestoreClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl SyncRepo for FirestoreSyncRepo {
    async fn acquire_lease_and_start_job(
        &self,
        uid: &UserId,
        job: &SyncJob,
        lease_ttl_secs: i64,
    ) -> Result<bool, SyncError> {
        let lock_path = format!("users/{uid}/sync_locks/current");
        let job_path = format!("users/{uid}/sync_jobs/{}", job.id);

        for attempt in 0..MAX_TX_RETRIES {
            let tx = self.client.begin_transaction().await?;
            let fetched = match self
                .client
                .batch_get_documents(std::slice::from_ref(&lock_path), Some(&tx))
                .await
            {
                Ok(docs) => docs,
                Err(err) => {
                    let _ = self.client.rollback_transaction(&tx).await;
                    return Err(err.into());
                }
            };

            let existing_meta = fetched.into_iter().next().flatten();
            if let Some(meta) = &existing_meta
                && let Some(lock) = decode_lock(&meta.document)
                && lock.lease_expires_at > job.started_at
            {
                let _ = self.client.rollback_transaction(&tx).await;
                return Ok(false);
            }

            let lock_precondition = match existing_meta.and_then(|m| m.update_time) {
                Some(ts) => DocumentPrecondition::UpdateTime(ts),
                None => DocumentPrecondition::Exists(false),
            };
            let lock = SyncLock {
                job_id: job.id.clone(),
                trigger: job.trigger,
                acquired_at: job.started_at,
                lease_expires_at: job.started_at + Duration::seconds(lease_ttl_secs.max(1)),
                updated_at: job.started_at,
            };
            let writes = vec![
                TxWrite {
                    doc_path: lock_path.clone(),
                    op: CommitOp::Upsert {
                        fields: encode_lock(&lock),
                        update_mask: None,
                    },
                    precondition: Some(lock_precondition),
                    update_transforms: Vec::new(),
                },
                TxWrite {
                    doc_path: job_path.clone(),
                    op: CommitOp::Upsert {
                        fields: encode_job(job, None)?,
                        update_mask: None,
                    },
                    precondition: Some(DocumentPrecondition::Exists(false)),
                    update_transforms: Vec::new(),
                },
            ];

            match self.client.commit_tx_writes(&writes, Some(&tx)).await {
                Ok(()) => return Ok(true),
                Err(FirestoreError::Http {
                    status: Some(409), ..
                }) if attempt + 1 < MAX_TX_RETRIES => {
                    let _ = self.client.rollback_transaction(&tx).await;
                    tokio::time::sleep(std::time::Duration::from_millis(50 * (attempt as u64 + 1)))
                        .await;
                }
                Err(err) => {
                    let _ = self.client.rollback_transaction(&tx).await;
                    return Err(err.into());
                }
            }
        }
        Ok(false)
    }

    async fn release_lease_and_finalize_job(
        &self,
        uid: &UserId,
        job: &SyncJob,
        triage: Option<&SyncTriageSummaryDto>,
    ) -> Result<(), SyncError> {
        let lock_path = format!("users/{uid}/sync_locks/current");
        let job_path = format!("users/{uid}/sync_jobs/{}", job.id);

        for attempt in 0..MAX_TX_RETRIES {
            let tx = self.client.begin_transaction().await?;
            let fetched = match self
                .client
                .batch_get_documents(std::slice::from_ref(&lock_path), Some(&tx))
                .await
            {
                Ok(docs) => docs,
                Err(err) => {
                    let _ = self.client.rollback_transaction(&tx).await;
                    return Err(err.into());
                }
            };

            let mut writes = vec![TxWrite {
                doc_path: job_path.clone(),
                op: CommitOp::Upsert {
                    fields: encode_job(job, triage)?,
                    update_mask: None,
                },
                precondition: None,
                update_transforms: Vec::new(),
            }];

            if let Some(meta) = fetched.into_iter().next().flatten()
                && let Some(lock) = decode_lock(&meta.document)
                && lock.job_id == job.id
            {
                writes.push(TxWrite {
                    doc_path: lock_path.clone(),
                    op: CommitOp::Delete,
                    precondition: meta.update_time.map(DocumentPrecondition::UpdateTime),
                    update_transforms: Vec::new(),
                });
            }

            match self.client.commit_tx_writes(&writes, Some(&tx)).await {
                Ok(()) => return Ok(()),
                Err(FirestoreError::Http {
                    status: Some(409), ..
                }) if attempt + 1 < MAX_TX_RETRIES => {
                    let _ = self.client.rollback_transaction(&tx).await;
                    tokio::time::sleep(std::time::Duration::from_millis(50 * (attempt as u64 + 1)))
                        .await;
                }
                Err(err) => {
                    let _ = self.client.rollback_transaction(&tx).await;
                    return Err(err.into());
                }
            }
        }
        Err(SyncError::Internal(anyhow::anyhow!(
            "exceeded transaction retry limit releasing sync lease"
        )))
    }

    async fn get_lock(&self, uid: &UserId) -> Result<Option<SyncLock>, SyncError> {
        let path = format!("users/{uid}/sync_locks/current");
        let doc = self.client.get_document(&path).await?;
        Ok(doc.as_ref().and_then(decode_lock))
    }

    async fn get_job(
        &self,
        uid: &UserId,
        job_id: &SyncJobId,
    ) -> Result<Option<(SyncJob, Option<SyncTriageSummaryDto>)>, SyncError> {
        let path = format!("users/{uid}/sync_jobs/{job_id}");
        let doc = self.client.get_document(&path).await?;
        Ok(doc.as_ref().and_then(decode_job_with_triage))
    }

    async fn list_jobs(
        &self,
        uid: &UserId,
        limit: usize,
        cursor: Option<&SyncJobCursor>,
    ) -> Result<(Vec<SyncJob>, Option<SyncJobCursor>, bool, Option<u64>), SyncError> {
        let parent = format!("users/{uid}");
        let query = json!({
            "from": [{ "collectionId": "sync_jobs" }],
            "orderBy": [
                { "field": { "fieldPath": "started_at" }, "direction": "DESCENDING" },
                { "field": { "fieldPath": "id" }, "direction": "DESCENDING" }
            ],
            "limit": 200
        });
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut items: Vec<SyncJob> = docs
            .iter()
            .filter_map(decode_job_with_triage)
            .map(|(job, _)| job)
            .collect();
        items.sort_by(|a, b| {
            b.started_at
                .cmp(&a.started_at)
                .then_with(|| b.id.as_str().cmp(a.id.as_str()))
        });
        if let Some(cur) = cursor {
            items.retain(|j| {
                j.started_at < cur.started_at
                    || (j.started_at == cur.started_at && j.id.as_str() < cur.id.as_str())
            });
        }
        let has_more = items.len() > limit;
        let page: Vec<SyncJob> = items.into_iter().take(limit).collect();
        let next_cursor = if has_more {
            page.last().map(|last| SyncJobCursor {
                started_at: last.started_at,
                id: last.id.as_str().to_owned(),
            })
        } else {
            None
        };
        Ok((page, next_cursor, has_more, None))
    }

    async fn get_last_successful_job(&self, uid: &UserId) -> Result<Option<SyncJob>, SyncError> {
        let (jobs, _, _, _) = self.list_jobs(uid, 50, None).await?;
        Ok(jobs
            .into_iter()
            .find(|j| matches!(j.status, SyncStatus::Completed | SyncStatus::Partial)))
    }
}

fn encode_lock(lock: &SyncLock) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String("current".to_owned()));
    f.insert(
        "job_id".to_owned(),
        FsValue::String(lock.job_id.as_str().to_owned()),
    );
    f.insert(
        "trigger".to_owned(),
        FsValue::String(wire_str(&lock.trigger)),
    );
    f.insert(
        "acquired_at".to_owned(),
        FsValue::Timestamp(lock.acquired_at),
    );
    f.insert(
        "lease_expires_at".to_owned(),
        FsValue::Timestamp(lock.lease_expires_at),
    );
    f.insert("updated_at".to_owned(), FsValue::Timestamp(lock.updated_at));
    f
}

fn decode_lock(doc: &FirestoreDocument) -> Option<SyncLock> {
    let f = &doc.fields;
    Some(SyncLock {
        job_id: SyncJobId::new(field_str(f, "job_id")?).ok()?,
        trigger: field_str(f, "trigger")
            .and_then(from_wire::<SyncTrigger>)
            .unwrap_or(SyncTrigger::Manual),
        acquired_at: field_ts(f, "acquired_at")?,
        lease_expires_at: field_ts(f, "lease_expires_at")?,
        updated_at: field_ts(f, "updated_at").unwrap_or_else(Utc::now),
    })
}

fn encode_job(
    job: &SyncJob,
    triage: Option<&SyncTriageSummaryDto>,
) -> Result<BTreeMap<String, FsValue>, SyncError> {
    let mut counts = BTreeMap::new();
    counts.insert(
        "wellness_days_upserted".to_owned(),
        FsValue::Integer(job.counts.wellness_days_upserted),
    );
    counts.insert(
        "activities_upserted".to_owned(),
        FsValue::Integer(job.counts.activities_upserted),
    );
    counts.insert(
        "streams_parsed".to_owned(),
        FsValue::Integer(job.counts.streams_parsed),
    );
    counts.insert(
        "benchmarks_updated".to_owned(),
        FsValue::Integer(job.counts.benchmarks_updated),
    );
    counts.insert(
        "proposals_created".to_owned(),
        FsValue::Integer(job.counts.proposals_created),
    );

    let triage_val = match triage {
        Some(t) => {
            let mut m = BTreeMap::new();
            m.insert(
                "decision_layer".to_owned(),
                FsValue::String(t.decision_layer.clone()),
            );
            m.insert(
                "recommended_action".to_owned(),
                FsValue::String(t.recommended_action.clone()),
            );
            m.insert(
                "overtraining_risk".to_owned(),
                FsValue::finite_double(t.overtraining_risk)?,
            );
            FsValue::Map(m)
        }
        None => FsValue::Null,
    };

    let now = job.completed_at.unwrap_or(job.started_at);
    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String(job.id.as_str().to_owned()));
    f.insert(
        "trigger".to_owned(),
        FsValue::String(wire_str(&job.trigger)),
    );
    f.insert("provider".to_owned(), FsValue::String(job.provider.clone()));
    f.insert("status".to_owned(), FsValue::String(wire_str(&job.status)));
    f.insert("started_at".to_owned(), FsValue::Timestamp(job.started_at));
    f.insert("finished_at".to_owned(), opt_ts(job.completed_at));
    f.insert(
        "duration_ms".to_owned(),
        job.duration_ms.map_or(FsValue::Null, FsValue::Integer),
    );
    f.insert(
        "range_start_date".to_owned(),
        FsValue::String(job.start_date.to_string()),
    );
    f.insert(
        "range_end_date".to_owned(),
        FsValue::String(job.end_date.to_string()),
    );
    f.insert("counts".to_owned(), FsValue::Map(counts));
    f.insert("triage".to_owned(), triage_val);
    f.insert(
        "warnings".to_owned(),
        FsValue::Array(job.warnings.iter().cloned().map(FsValue::String).collect()),
    );
    f.insert(
        "error_summary".to_owned(),
        job.error_message
            .as_ref()
            .map_or(FsValue::Null, |e| FsValue::String(e.clone())),
    );
    f.insert(
        "correlation_id".to_owned(),
        FsValue::String(job.correlation_id.clone()),
    );
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(job.started_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(now));
    Ok(f)
}

fn decode_job_with_triage(
    doc: &FirestoreDocument,
) -> Option<(SyncJob, Option<SyncTriageSummaryDto>)> {
    let f = &doc.fields;
    let id = SyncJobId::new(field_str(f, "id")?).ok()?;
    let start_date =
        NaiveDate::parse_from_str(field_str(f, "range_start_date")?, "%Y-%m-%d").ok()?;
    let end_date = NaiveDate::parse_from_str(field_str(f, "range_end_date")?, "%Y-%m-%d").ok()?;
    let counts_map = f.get("counts").and_then(FsValue::as_map);
    let counts = SyncCounts {
        wellness_days_upserted: counts_map
            .and_then(|m| field_i64(m, "wellness_days_upserted"))
            .unwrap_or(0),
        activities_upserted: counts_map
            .and_then(|m| field_i64(m, "activities_upserted"))
            .unwrap_or(0),
        streams_parsed: counts_map
            .and_then(|m| field_i64(m, "streams_parsed"))
            .unwrap_or(0),
        benchmarks_updated: counts_map
            .and_then(|m| field_i64(m, "benchmarks_updated"))
            .unwrap_or(0),
        proposals_created: counts_map
            .and_then(|m| field_i64(m, "proposals_created"))
            .unwrap_or(0),
    };
    let triage = f.get("triage").and_then(FsValue::as_map).and_then(|m| {
        Some(SyncTriageSummaryDto {
            decision_layer: field_str(m, "decision_layer")?.to_owned(),
            recommended_action: field_str(m, "recommended_action")?.to_owned(),
            overtraining_risk: m.get("overtraining_risk").and_then(FsValue::as_f64)?,
        })
    });
    let job = SyncJob {
        id,
        trigger: field_str(f, "trigger")
            .and_then(from_wire::<SyncTrigger>)
            .unwrap_or(SyncTrigger::Manual),
        provider: field_str(f, "provider").unwrap_or("mock").to_owned(),
        status: field_str(f, "status")
            .and_then(from_wire::<SyncStatus>)
            .unwrap_or(SyncStatus::Failed),
        started_at: field_ts(f, "started_at")?,
        completed_at: field_ts(f, "finished_at"),
        duration_ms: field_i64(f, "duration_ms"),
        start_date,
        end_date,
        counts,
        warnings: f
            .get("warnings")
            .and_then(FsValue::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(FsValue::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        error_message: field_str(f, "error_summary").map(str::to_owned),
        correlation_id: field_str(f, "correlation_id")
            .unwrap_or_default()
            .to_owned(),
    };
    Some((job, triage))
}

fn opt_ts(val: Option<DateTime<Utc>>) -> FsValue {
    val.map_or(FsValue::Null, FsValue::Timestamp)
}

fn field_str<'a>(m: &'a BTreeMap<String, FsValue>, key: &str) -> Option<&'a str> {
    m.get(key).and_then(FsValue::as_str)
}

fn field_i64(m: &BTreeMap<String, FsValue>, key: &str) -> Option<i64> {
    m.get(key).and_then(FsValue::as_i64)
}

fn field_ts(m: &BTreeMap<String, FsValue>, key: &str) -> Option<DateTime<Utc>> {
    m.get(key).and_then(FsValue::as_timestamp)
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

    #[test]
    fn test_sync_job_and_lock_codec_roundtrip() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let lock = SyncLock {
            job_id: SyncJobId::new("job-99").unwrap(),
            trigger: SyncTrigger::CronMorning,
            acquired_at: now,
            lease_expires_at: now + Duration::seconds(180),
            updated_at: now,
        };
        let decoded_lock = decode_lock(&FirestoreDocument {
            name: "x".to_owned(),
            fields: encode_lock(&lock),
        })
        .unwrap();
        assert_eq!(decoded_lock, lock);

        let job = SyncJob {
            id: SyncJobId::new("job-99").unwrap(),
            trigger: SyncTrigger::CronMorning,
            provider: "garmin_personal_api".to_owned(),
            status: SyncStatus::Completed,
            started_at: now,
            completed_at: Some(now + Duration::seconds(3)),
            duration_ms: Some(3000),
            start_date: d,
            end_date: d,
            counts: SyncCounts {
                wellness_days_upserted: 1,
                activities_upserted: 2,
                streams_parsed: 2,
                benchmarks_updated: 5,
                proposals_created: 1,
            },
            warnings: vec!["minor".to_owned()],
            error_message: None,
            correlation_id: "cid".to_owned(),
        };
        let triage = SyncTriageSummaryDto {
            decision_layer: "jev".to_owned(),
            recommended_action: "downgrade_today".to_owned(),
            overtraining_risk: 0.78,
        };
        let (decoded_job, decoded_triage) = decode_job_with_triage(&FirestoreDocument {
            name: "y".to_owned(),
            fields: encode_job(&job, Some(&triage)).unwrap(),
        })
        .unwrap();
        assert_eq!(decoded_job, job);
        assert_eq!(decoded_triage, Some(triage));
    }

    type LockOwnerState = Arc<std::sync::Mutex<Option<(String, DateTime<Utc>)>>>;

    async fn spawn_fake_lock_server() -> (String, tokio::task::JoinHandle<()>) {
        use axum::routing::post;
        use axum::{Json, Router};
        use serde_json::Value;
        use tokio::net::TcpListener;

        let lock_owner: LockOwnerState = Arc::new(std::sync::Mutex::new(None));
        let owner_bg = lock_owner.clone();
        let owner_commit = lock_owner;
        let app = Router::new()
            .route(
                "/v1/projects/p/databases/(default)/documents:beginTransaction",
                post(|| async { Json(json!({ "transaction": "tx-1" })) }),
            )
            .route(
                "/v1/projects/p/databases/(default)/documents:rollback",
                post(|| async { Json(json!({})) }),
            )
            .route(
                "/v1/projects/p/databases/(default)/documents:batchGet",
                post(move || {
                    let existing = owner_bg.lock().unwrap().clone();
                    async move {
                        if let Some((jid, exp)) = existing {
                            Json(json!([{
                                "found": {
                                    "name": "projects/p/databases/(default)/documents/users/u1/sync_locks/current",
                                    "updateTime": "2026-12-31T08:00:00Z",
                                    "fields": {
                                        "id": { "stringValue": "current" },
                                        "job_id": { "stringValue": jid },
                                        "trigger": { "stringValue": "manual" },
                                        "acquired_at": { "timestampValue": "2026-12-31T08:00:00Z" },
                                        "lease_expires_at": { "timestampValue": exp.to_rfc3339() }
                                    }
                                }
                            }]))
                        } else {
                            Json(json!([{
                                "missing": "projects/p/databases/(default)/documents/users/u1/sync_locks/current"
                            }]))
                        }
                    }
                }),
            )
            .route(
                "/v1/projects/p/databases/(default)/documents:commit",
                post(move |Json(body): Json<Value>| {
                    apply_fake_lock_writes(&owner_commit, &body);
                    async { Json(json!({ "writeResults": [] })) }
                }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (
            format!("http://{addr}/v1/projects/p/databases/(default)/documents"),
            handle,
        )
    }

    fn apply_fake_lock_writes(owner: &LockOwnerState, body: &serde_json::Value) {
        let mut guard = owner.lock().unwrap();
        if let Some(writes) = body["writes"].as_array() {
            for w in writes {
                if let Some(del) = w.get("delete").and_then(serde_json::Value::as_str)
                    && del.ends_with("sync_locks/current")
                {
                    *guard = None;
                } else if let Some(name) = w
                    .get("update")
                    .and_then(|u| u.get("name"))
                    .and_then(serde_json::Value::as_str)
                    && name.ends_with("sync_locks/current")
                {
                    let jid = w["update"]["fields"]["job_id"]["stringValue"]
                        .as_str()
                        .unwrap()
                        .to_owned();
                    let exp_raw = w["update"]["fields"]["lease_expires_at"]["timestampValue"]
                        .as_str()
                        .unwrap();
                    let exp = DateTime::parse_from_rfc3339(exp_raw)
                        .unwrap()
                        .with_timezone(&Utc);
                    *guard = Some((jid, exp));
                }
            }
        }
    }

    #[tokio::test]
    async fn test_firestore_sync_repo_transactional_lease_acquire_and_fenced_release() {
        use crate::firestore::StaticTokenProvider;

        let (base_url, handle) = spawn_fake_lock_server().await;
        let client = Arc::new(
            FirestoreClient::new_with_base_url(
                "p",
                base_url,
                Arc::new(StaticTokenProvider("owner".to_owned())),
            )
            .unwrap(),
        );
        let repo = FirestoreSyncRepo::new(client);
        let uid = UserId::new("u1").unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let d = now.date_naive();
        let job1 = SyncJob {
            id: SyncJobId::new("job-1").unwrap(),
            trigger: SyncTrigger::Manual,
            provider: "mock".to_owned(),
            status: SyncStatus::Running,
            started_at: now,
            completed_at: None,
            duration_ms: None,
            start_date: d,
            end_date: d,
            counts: SyncCounts::default(),
            warnings: Vec::new(),
            error_message: None,
            correlation_id: "c1".to_owned(),
        };
        let mut job2 = job1.clone();
        job2.id = SyncJobId::new("job-2").unwrap();

        assert!(
            repo.acquire_lease_and_start_job(&uid, &job1, 180)
                .await
                .unwrap()
        );
        assert!(
            !repo
                .acquire_lease_and_start_job(&uid, &job2, 180)
                .await
                .unwrap()
        );
        // Wrong fencing token does NOT clear lock.
        repo.release_lease_and_finalize_job(&uid, &job2, None)
            .await
            .unwrap();
        assert!(
            !repo
                .acquire_lease_and_start_job(&uid, &job2, 180)
                .await
                .unwrap()
        );
        // Owner fencing token releases lock cleanly.
        repo.release_lease_and_finalize_job(&uid, &job1, None)
            .await
            .unwrap();
        assert!(
            repo.acquire_lease_and_start_job(&uid, &job2, 180)
                .await
                .unwrap()
        );
        handle.abort();
    }
}
