//! Thread-safe in-memory implementation of [`SyncRepo`] enforcing fenced lease semantics.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::Duration;
use switchback_domain::{SyncJob, SyncJobId, SyncStatus, UserId};

use crate::features::sync::error::SyncError;
use crate::features::sync::models::SyncTriageSummaryDto;
use crate::features::sync::repo::{SyncJobCursor, SyncLock, SyncRepo};

#[derive(Default)]
struct MockSyncState {
    locks: BTreeMap<UserId, SyncLock>,
    jobs: BTreeMap<(UserId, String), (SyncJob, Option<SyncTriageSummaryDto>)>,
}

/// In-memory [`SyncRepo`] adapter used when `STORAGE_MODE=memory` and in unit tests.
#[derive(Clone, Default)]
pub struct MockSyncRepo {
    state: Arc<RwLock<MockSyncState>>,
}

impl MockSyncRepo {
    /// Creates an empty [`MockSyncRepo`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SyncRepo for MockSyncRepo {
    async fn acquire_lease_and_start_job(
        &self,
        uid: &UserId,
        job: &SyncJob,
        lease_ttl_secs: i64,
    ) -> Result<bool, SyncError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| SyncError::Internal(anyhow::anyhow!("mock sync lock poisoned")))?;
        if let Some(existing) = guard.locks.get(uid)
            && existing.lease_expires_at > job.started_at
        {
            return Ok(false);
        }
        let lock = SyncLock {
            job_id: job.id.clone(),
            trigger: job.trigger,
            acquired_at: job.started_at,
            lease_expires_at: job.started_at + Duration::seconds(lease_ttl_secs.max(1)),
            updated_at: job.started_at,
        };
        guard.locks.insert(uid.clone(), lock);
        guard.jobs.insert(
            (uid.clone(), job.id.as_str().to_owned()),
            (job.clone(), None),
        );
        Ok(true)
    }

    async fn release_lease_and_finalize_job(
        &self,
        uid: &UserId,
        job: &SyncJob,
        triage: Option<&SyncTriageSummaryDto>,
    ) -> Result<(), SyncError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| SyncError::Internal(anyhow::anyhow!("mock sync lock poisoned")))?;
        if let Some(existing) = guard.locks.get(uid)
            && existing.job_id == job.id
        {
            guard.locks.remove(uid);
        }
        guard.jobs.insert(
            (uid.clone(), job.id.as_str().to_owned()),
            (job.clone(), triage.cloned()),
        );
        Ok(())
    }

    async fn get_lock(&self, uid: &UserId) -> Result<Option<SyncLock>, SyncError> {
        let guard = self
            .state
            .read()
            .map_err(|_| SyncError::Internal(anyhow::anyhow!("mock sync lock poisoned")))?;
        Ok(guard.locks.get(uid).cloned())
    }

    async fn get_job(
        &self,
        uid: &UserId,
        job_id: &SyncJobId,
    ) -> Result<Option<(SyncJob, Option<SyncTriageSummaryDto>)>, SyncError> {
        let guard = self
            .state
            .read()
            .map_err(|_| SyncError::Internal(anyhow::anyhow!("mock sync lock poisoned")))?;
        Ok(guard
            .jobs
            .get(&(uid.clone(), job_id.as_str().to_owned()))
            .cloned())
    }

    async fn list_jobs(
        &self,
        uid: &UserId,
        limit: usize,
        cursor: Option<&SyncJobCursor>,
    ) -> Result<(Vec<SyncJob>, Option<SyncJobCursor>, bool, Option<u64>), SyncError> {
        let guard = self
            .state
            .read()
            .map_err(|_| SyncError::Internal(anyhow::anyhow!("mock sync lock poisoned")))?;
        let mut items: Vec<SyncJob> = guard
            .jobs
            .iter()
            .filter(|((owner, _), _)| owner == uid)
            .map(|(_, (j, _))| j.clone())
            .collect();
        items.sort_by(|a, b| {
            b.started_at
                .cmp(&a.started_at)
                .then_with(|| b.id.as_str().cmp(a.id.as_str()))
        });
        let total = u64::try_from(items.len()).ok();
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
        Ok((page, next_cursor, has_more, total))
    }

    async fn get_last_successful_job(&self, uid: &UserId) -> Result<Option<SyncJob>, SyncError> {
        let guard = self
            .state
            .read()
            .map_err(|_| SyncError::Internal(anyhow::anyhow!("mock sync lock poisoned")))?;
        let mut ok_jobs: Vec<&SyncJob> = guard
            .jobs
            .iter()
            .filter(|((owner, _), (j, _))| {
                owner == uid && matches!(j.status, SyncStatus::Completed | SyncStatus::Partial)
            })
            .map(|(_, (j, _))| j)
            .collect();
        ok_jobs.sort_by(|a, b| {
            b.completed_at
                .unwrap_or(b.started_at)
                .cmp(&a.completed_at.unwrap_or(a.started_at))
        });
        Ok(ok_jobs.first().copied().cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone, Utc};
    use switchback_domain::{SyncCounts, SyncTrigger};

    fn make_job(id: &str, secs: u32) -> SyncJob {
        let ts = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, secs).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        SyncJob {
            id: SyncJobId::new(id).unwrap(),
            trigger: SyncTrigger::Manual,
            provider: "mock".to_owned(),
            status: SyncStatus::Running,
            started_at: ts,
            completed_at: None,
            duration_ms: None,
            start_date: d,
            end_date: d,
            counts: SyncCounts::default(),
            warnings: Vec::new(),
            error_message: None,
            correlation_id: "cid-1".to_owned(),
        }
    }

    #[tokio::test]
    async fn test_mock_sync_lease_fencing_and_expiry() {
        let repo = MockSyncRepo::new();
        let u1 = UserId::new("u1").unwrap();
        let j1 = make_job("job-1", 0);
        let j2 = make_job("job-2", 10);

        assert!(
            repo.acquire_lease_and_start_job(&u1, &j1, 180)
                .await
                .unwrap()
        );
        // Active lease blocks concurrent sync.
        assert!(
            !repo
                .acquire_lease_and_start_job(&u1, &j2, 180)
                .await
                .unwrap()
        );

        // Stale fencing token cannot release j1's lock.
        let mut stale = j2.clone();
        stale.status = SyncStatus::Failed;
        repo.release_lease_and_finalize_job(&u1, &stale, None)
            .await
            .unwrap();
        assert_eq!(repo.get_lock(&u1).await.unwrap().unwrap().job_id, j1.id);

        // Owner token releases lock cleanly.
        let mut done = j1.clone();
        done.status = SyncStatus::Completed;
        repo.release_lease_and_finalize_job(&u1, &done, None)
            .await
            .unwrap();
        assert!(repo.get_lock(&u1).await.unwrap().is_none());
        assert!(
            repo.acquire_lease_and_start_job(&u1, &j2, 180)
                .await
                .unwrap()
        );
    }
}
