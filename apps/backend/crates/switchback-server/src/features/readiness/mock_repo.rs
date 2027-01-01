//! Thread-safe in-memory implementation of [`ReadinessRepo`] for local dev and tests.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::NaiveDate;
use switchback_domain::{LifeEvent, LifeEventId, UserId};

use crate::features::readiness::error::ReadinessError;
use crate::features::readiness::repo::ReadinessRepo;

#[derive(Default)]
struct MockReadinessState {
    life_events: BTreeMap<(UserId, LifeEventId), LifeEvent>,
}

/// In-memory [`ReadinessRepo`] adapter used when `STORAGE_MODE=memory` and in unit tests.
#[derive(Clone, Default)]
pub struct MockReadinessRepo {
    state: Arc<RwLock<MockReadinessState>>,
}

impl MockReadinessRepo {
    /// Creates an empty [`MockReadinessRepo`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ReadinessRepo for MockReadinessRepo {
    async fn list_life_events(
        &self,
        uid: &UserId,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
        active_only: bool,
    ) -> Result<Vec<LifeEvent>, ReadinessError> {
        let guard = self.state.read().map_err(|_| {
            ReadinessError::Internal(anyhow::anyhow!("mock readiness lock poisoned"))
        })?;
        let mut items: Vec<LifeEvent> = guard
            .life_events
            .iter()
            .filter(|((owner, _), event)| {
                if owner != uid {
                    return false;
                }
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
            })
            .map(|(_, event)| event.clone())
            .collect();
        items.sort_by(|a, b| a.end_date.cmp(&b.end_date).then_with(|| a.id.cmp(&b.id)));
        Ok(items)
    }

    async fn get_life_event(
        &self,
        uid: &UserId,
        event_id: &LifeEventId,
    ) -> Result<Option<LifeEvent>, ReadinessError> {
        let guard = self.state.read().map_err(|_| {
            ReadinessError::Internal(anyhow::anyhow!("mock readiness lock poisoned"))
        })?;
        Ok(guard
            .life_events
            .get(&(uid.clone(), event_id.clone()))
            .cloned())
    }

    async fn upsert_life_event(
        &self,
        uid: &UserId,
        event: &LifeEvent,
    ) -> Result<(), ReadinessError> {
        let mut guard = self.state.write().map_err(|_| {
            ReadinessError::Internal(anyhow::anyhow!("mock readiness lock poisoned"))
        })?;
        guard
            .life_events
            .insert((uid.clone(), event.id.clone()), event.clone());
        Ok(())
    }
}
