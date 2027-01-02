//! Persistence trait contract for the `auth` vertical slice.

use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use switchback_domain::{BackfillState, GarminRegion, ProviderId, SecretMetadata, User, UserId};

use crate::crypto::EncryptedEnvelope;
use crate::features::auth::error::AuthError;

/// Redacted request passed to [`LiveKeyProbe::verify`] when validating a live BYOK key.
pub struct LiveKeyProbeRequest<'a> {
    /// Provider slot being verified.
    pub provider: ProviderId,
    /// Decrypted plaintext key (zeroized on drop by caller; never log).
    pub api_key: &'a str,
    /// Optional Garmin Connect region (`global` or `china`).
    pub region: Option<GarminRegion>,
}

impl fmt::Debug for LiveKeyProbeRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveKeyProbeRequest")
            .field("provider", &self.provider)
            .field("api_key", &"[REDACTED]")
            .field("region", &self.region)
            .finish()
    }
}

/// Optional live connectivity probe injected into [`crate::features::auth::AuthService`].
#[async_trait]
pub trait LiveKeyProbe: Send + Sync {
    /// Verifies decrypted provider credentials against the upstream API.
    ///
    /// Returns a safe, human-readable verification summary string on success.
    ///
    /// # Errors
    /// Returns [`AuthError::BadGateway`] on upstream auth/network rejection or
    /// [`AuthError::VerificationUnavailable`] if probing is unsupported for the slot.
    async fn verify(&self, req: LiveKeyProbeRequest<'_>) -> Result<String, AuthError>;
}

/// Stored BYOK secret document persisted under `/users/{uid}/secrets/{provider}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSecret {
    /// Provider slot identifier.
    pub provider: ProviderId,
    /// Envelope-encrypted secret payload.
    pub envelope: EncryptedEnvelope,
    /// Last 4 characters of trimmed plaintext key (display hint only).
    pub masked_suffix: String,
    /// Optional user-assigned label.
    pub label: Option<String>,
    /// Optional Garmin region (`global` or `china`).
    pub region: Option<GarminRegion>,
    /// Optional user-recorded key expiry timestamp.
    pub key_expires_at: Option<DateTime<Utc>>,
    /// Timestamp of last successful verification.
    pub last_verified_at: Option<DateTime<Utc>>,
    /// Document creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Document update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Repository abstraction isolating all `auth` persistence behind `uid`-scoped methods.
#[async_trait]
pub trait AuthRepo: Send + Sync {
    /// Loads the user aggregate at `/users/{uid}`, returning `None` if not yet provisioned.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    async fn get_user(&self, uid: &UserId) -> Result<Option<User>, AuthError>;

    /// Inserts or updates `/users/{uid}`.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    async fn upsert_user(&self, uid: &UserId, user: &User) -> Result<(), AuthError>;

    /// Loads an encrypted BYOK secret document at `/users/{uid}/secrets/{provider}`.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    async fn get_secret(
        &self,
        uid: &UserId,
        provider: ProviderId,
    ) -> Result<Option<StoredSecret>, AuthError>;

    /// Writes `/users/{uid}/secrets/{provider}` and mirrors non-secret metadata onto `users/{uid}`.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    async fn upsert_secret(
        &self,
        uid: &UserId,
        provider: ProviderId,
        secret: &StoredSecret,
        metadata: &SecretMetadata,
    ) -> Result<(), AuthError>;

    /// Deletes `/users/{uid}/secrets/{provider}` idempotently and clears mirrored metadata.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    async fn delete_secret(&self, uid: &UserId, provider: ProviderId) -> Result<(), AuthError>;

    /// Records `last_verified_at` on `/users/{uid}/secrets/{provider}` without touching ciphertext.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    async fn update_secret_verified_at(
        &self,
        uid: &UserId,
        provider: ProviderId,
        verified_at: DateTime<Utc>,
    ) -> Result<(), AuthError> {
        let _ = (uid, provider, verified_at);
        Ok(())
    }

    /// Persists `/users/{uid}.backfill` and `updated_at` using a narrow field mask.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    async fn update_backfill_state(
        &self,
        uid: &UserId,
        backfill: Option<&BackfillState>,
        updated_at: DateTime<Utc>,
    ) -> Result<(), AuthError>;

    /// Lists allowlisted users with scheduled cron sync enabled.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    async fn list_cron_enabled_users(&self) -> Result<Vec<User>, AuthError> {
        Ok(Vec::new())
    }
}
