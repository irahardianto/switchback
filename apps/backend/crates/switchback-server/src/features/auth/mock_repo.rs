//! Thread-safe in-memory implementation of [`AuthRepo`] for local dev and tests.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use switchback_domain::{BackfillState, ProviderId, SecretMetadata, User, UserId};

use crate::features::auth::error::AuthError;
use crate::features::auth::repo::{AuthRepo, StoredSecret};

#[derive(Default)]
struct MockAuthState {
    users: BTreeMap<UserId, User>,
    secrets: BTreeMap<(UserId, ProviderId), StoredSecret>,
}

/// In-memory [`AuthRepo`] adapter used when `STORAGE_MODE=memory` and in unit tests.
#[derive(Clone, Default)]
pub struct MockAuthRepo {
    state: Arc<RwLock<MockAuthState>>,
}

impl MockAuthRepo {
    /// Creates an empty [`MockAuthRepo`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl AuthRepo for MockAuthRepo {
    async fn get_user(&self, uid: &UserId) -> Result<Option<User>, AuthError> {
        let guard = self
            .state
            .read()
            .map_err(|_| AuthError::Internal(anyhow::anyhow!("mock auth lock poisoned")))?;
        Ok(guard.users.get(uid).cloned())
    }

    async fn upsert_user(&self, uid: &UserId, user: &User) -> Result<(), AuthError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| AuthError::Internal(anyhow::anyhow!("mock auth lock poisoned")))?;
        guard.users.insert(uid.clone(), user.clone());
        Ok(())
    }

    async fn get_secret(
        &self,
        uid: &UserId,
        provider: ProviderId,
    ) -> Result<Option<StoredSecret>, AuthError> {
        let guard = self
            .state
            .read()
            .map_err(|_| AuthError::Internal(anyhow::anyhow!("mock auth lock poisoned")))?;
        Ok(guard.secrets.get(&(uid.clone(), provider)).cloned())
    }

    async fn upsert_secret(
        &self,
        uid: &UserId,
        provider: ProviderId,
        secret: &StoredSecret,
        metadata: &SecretMetadata,
    ) -> Result<(), AuthError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| AuthError::Internal(anyhow::anyhow!("mock auth lock poisoned")))?;
        guard
            .secrets
            .insert((uid.clone(), provider), secret.clone());
        if let Some(user) = guard.users.get_mut(uid) {
            user.providers.insert(provider, metadata.clone());
            if let Some(ts) = metadata.updated_at {
                user.updated_at = ts;
            }
        }
        Ok(())
    }

    async fn delete_secret(&self, uid: &UserId, provider: ProviderId) -> Result<(), AuthError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| AuthError::Internal(anyhow::anyhow!("mock auth lock poisoned")))?;
        guard.secrets.remove(&(uid.clone(), provider));
        if let Some(user) = guard.users.get_mut(uid) {
            user.providers
                .insert(provider, SecretMetadata::unconfigured(provider));
        }
        Ok(())
    }

    async fn update_secret_verified_at(
        &self,
        uid: &UserId,
        provider: ProviderId,
        verified_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), AuthError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| AuthError::Internal(anyhow::anyhow!("mock auth lock poisoned")))?;
        if let Some(secret) = guard.secrets.get_mut(&(uid.clone(), provider)) {
            secret.last_verified_at = Some(verified_at);
            secret.updated_at = verified_at;
        }
        Ok(())
    }

    async fn update_backfill_state(
        &self,
        uid: &UserId,
        backfill: Option<&BackfillState>,
        updated_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), AuthError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| AuthError::Internal(anyhow::anyhow!("mock auth lock poisoned")))?;
        if let Some(user) = guard.users.get_mut(uid) {
            user.backfill = backfill.cloned();
            user.updated_at = updated_at;
        }
        Ok(())
    }

    async fn list_cron_enabled_users(&self) -> Result<Vec<User>, AuthError> {
        let guard = self
            .state
            .read()
            .map_err(|_| AuthError::Internal(anyhow::anyhow!("mock auth lock poisoned")))?;
        Ok(guard
            .users
            .values()
            .filter(|u| {
                u.allowlist_status == switchback_domain::AllowlistStatus::Allowed
                    && u.settings.auto_sync_enabled
            })
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::EncryptedEnvelope;
    use chrono::{TimeZone, Utc};
    use switchback_domain::{AuthMode, ProviderStatus};

    #[tokio::test]
    async fn test_mock_auth_repo_isolates_tenants_and_mirrors_metadata() {
        let repo = MockAuthRepo::new();
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 4, 0, 0).unwrap();
        let u1 = UserId::new("user-1").unwrap();
        let u2 = UserId::new("user-2").unwrap();

        repo.upsert_user(
            &u1,
            &User::new_with_defaults(
                u1.clone(),
                "one@example.com",
                "One".to_owned(),
                AuthMode::Firebase,
                now,
            ),
        )
        .await
        .unwrap();

        let secret = StoredSecret {
            provider: ProviderId::Gemini,
            envelope: EncryptedEnvelope {
                wrapped_dek_b64: "d".to_owned(),
                dek_nonce_b64: "n".to_owned(),
                ciphertext_b64: "c".to_owned(),
                data_nonce_b64: "m".to_owned(),
                aad_version: 1,
                kek_id: "kek-v1".to_owned(),
            },
            masked_suffix: "9f2A".to_owned(),
            label: Some("Primary".to_owned()),
            region: None,
            key_expires_at: None,
            last_verified_at: None,
            created_at: now,
            updated_at: now,
        };
        let meta = SecretMetadata {
            provider: ProviderId::Gemini,
            configured: true,
            masked_suffix: Some("9f2A".to_owned()),
            label: Some("Primary".to_owned()),
            region: None,
            model_override: None,
            status: ProviderStatus::Active,
            last_error_code: None,
            updated_at: Some(now),
        };
        repo.upsert_secret(&u1, ProviderId::Gemini, &secret, &meta)
            .await
            .unwrap();

        assert!(
            repo.get_secret(&u1, ProviderId::Gemini)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            repo.get_secret(&u2, ProviderId::Gemini)
                .await
                .unwrap()
                .is_none()
        );
        let user = repo.get_user(&u1).await.unwrap().unwrap();
        assert!(user.providers.get(&ProviderId::Gemini).unwrap().configured);

        repo.delete_secret(&u1, ProviderId::Gemini).await.unwrap();
        let after = repo.get_user(&u1).await.unwrap().unwrap();
        assert!(!after.providers.get(&ProviderId::Gemini).unwrap().configured);
        // Deleting missing slot is idempotent.
        repo.delete_secret(&u1, ProviderId::Gemini).await.unwrap();
    }

    #[tokio::test]
    async fn test_mock_auth_repo_update_backfill_state() {
        let repo = MockAuthRepo::new();
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();
        let later = Utc.with_ymd_and_hms(2027, 1, 2, 10, 0, 0).unwrap();
        let uid = UserId::new("user-bf").unwrap();
        repo.upsert_user(
            &uid,
            &User::new_with_defaults(
                uid.clone(),
                "bf@example.com",
                "Runner".to_owned(),
                AuthMode::Firebase,
                now,
            ),
        )
        .await
        .unwrap();

        let state = switchback_domain::BackfillState {
            horizon_days: 365,
            status: switchback_domain::BackfillStatus::InProgress,
            backfill_target_date: chrono::NaiveDate::from_ymd_opt(2026, 1, 3).unwrap(),
            backfill_cursor_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 21),
            background_assist: true,
            chunks_completed: 1,
            chunks_total: 6,
            activities_imported: 40,
            wellness_days_imported: 60,
            earliest_synced_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 22),
            updated_at: now,
        };
        repo.update_backfill_state(&uid, Some(&state), later)
            .await
            .unwrap();
        let updated = repo.get_user(&uid).await.unwrap().unwrap();
        assert_eq!(updated.backfill.as_ref(), Some(&state));
        assert_eq!(updated.updated_at, later);
        assert_eq!(updated.email, "bf@example.com");

        repo.update_backfill_state(&uid, None, later).await.unwrap();
        let cleared = repo.get_user(&uid).await.unwrap().unwrap();
        assert!(cleared.backfill.is_none());
    }
}
