//! Business orchestration service for the `auth` vertical slice.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use switchback_domain::{
    BackfillState, Clock, ProviderId, ProviderStatus, SecretMetadata, User, UserId,
};

use crate::config::{AiMode, ProviderMode};
use crate::crypto::EnvelopeCrypto;
use crate::features::auth::error::AuthError;
use crate::features::auth::logic;
use crate::features::auth::models::{
    ApiKeyStatusResponse, ApiKeysListResponse, AuthConfigResponse, AuthMeResponse,
    DevLoginResponse, UpdateProfileRequest, UpdateSettingsRequest, UpdateTogglesRequest,
    UpsertApiKeyRequest, UserSettingsResponse, UserTogglesResponse, VerifyApiKeyResponse,
};
use crate::features::auth::repo::{AuthRepo, LiveKeyProbe, LiveKeyProbeRequest, StoredSecret};
use crate::middleware::{DEV_LOCAL_TOKEN, VerifiedClaims};

/// Constructor dependencies for [`AuthService`].
pub struct AuthServiceDeps {
    /// Auth repository implementation.
    pub repo: Arc<dyn AuthRepo>,
    /// Envelope encryption helper for BYOK secrets.
    pub crypto: Arc<dyn EnvelopeCrypto>,
    /// Clock abstraction for timestamps.
    pub clock: Arc<dyn Clock>,
    /// Whether local dev bypass auth mode is active.
    pub dev_bypass_enabled: bool,
    /// Optional Firebase project ID returned by `/auth/config`.
    pub firebase_project_id: Option<String>,
    /// Active provider integration mode.
    pub provider_mode: ProviderMode,
    /// Active AI integration mode.
    pub ai_mode: AiMode,
}

struct EnsureUserInput<'a> {
    uid: &'a UserId,
    email: &'a str,
    display_name: Option<&'a str>,
    photo_url: Option<&'a str>,
    auth_mode: switchback_domain::AuthMode,
}

/// Constructor-injected service handling profile, settings, toggles, and BYOK secrets.
pub struct AuthService {
    repo: Arc<dyn AuthRepo>,
    crypto: Arc<dyn EnvelopeCrypto>,
    clock: Arc<dyn Clock>,
    dev_bypass_enabled: bool,
    firebase_project_id: Option<String>,
    provider_mode: ProviderMode,
    ai_mode: AiMode,
    live_probe: Option<Arc<dyn LiveKeyProbe>>,
}

impl AuthService {
    /// Constructs a new [`AuthService`] from injected dependencies.
    #[must_use]
    pub fn new(deps: AuthServiceDeps) -> Self {
        Self {
            repo: deps.repo,
            crypto: deps.crypto,
            clock: deps.clock,
            dev_bypass_enabled: deps.dev_bypass_enabled,
            firebase_project_id: deps.firebase_project_id,
            provider_mode: deps.provider_mode,
            ai_mode: deps.ai_mode,
            live_probe: None,
        }
    }

    /// Attaches a live upstream connectivity probe used by `verify_api_key` in live modes.
    #[must_use]
    pub fn with_live_probe(mut self, probe: Arc<dyn LiveKeyProbe>) -> Self {
        self.live_probe = Some(probe);
        self
    }

    /// Returns public bootstrap auth configuration for `GET /api/v1/auth/config`.
    #[must_use]
    pub fn auth_config(&self) -> AuthConfigResponse {
        AuthConfigResponse {
            auth_mode: if self.dev_bypass_enabled {
                "dev_bypass".to_owned()
            } else {
                "firebase".to_owned()
            },
            dev_login_enabled: self.dev_bypass_enabled,
            firebase_project_id: if self.dev_bypass_enabled {
                None
            } else {
                self.firebase_project_id.clone()
            },
        }
    }

    /// Issues the local dev bypass token and seeded user profile (`POST /api/v1/auth/dev-login`).
    ///
    /// # Errors
    /// Returns [`AuthError::NotFound`] if dev bypass is disabled or the repo fails.
    pub async fn dev_login(
        &self,
        dev_uid: &UserId,
        email: &str,
        name: &str,
    ) -> Result<DevLoginResponse, AuthError> {
        if !self.dev_bypass_enabled {
            return Err(AuthError::NotFound("Endpoint not available.".to_owned()));
        }
        let user = self
            .ensure_user(&EnsureUserInput {
                uid: dev_uid,
                email,
                display_name: Some(name),
                photo_url: None,
                auth_mode: switchback_domain::AuthMode::DevBypass,
            })
            .await?;
        Ok(DevLoginResponse {
            access_token: DEV_LOCAL_TOKEN.to_owned(),
            token_type: "Bearer".to_owned(),
            expires_in: 86_400,
            user: AuthMeResponse::from(&user),
        })
    }

    async fn ensure_claims_user(&self, claims: &VerifiedClaims) -> Result<User, AuthError> {
        self.ensure_user(&EnsureUserInput {
            uid: &claims.uid,
            email: &claims.email,
            display_name: claims.display_name.as_deref(),
            photo_url: claims.photo_url.as_deref(),
            auth_mode: claims.auth_mode,
        })
        .await
    }

    /// Returns the authenticated user's profile, auto-provisioning defaults on first sign-in.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn get_me(&self, claims: &VerifiedClaims) -> Result<AuthMeResponse, AuthError> {
        let user = self.ensure_claims_user(claims).await?;
        Ok(AuthMeResponse::from(&user))
    }

    /// Applies validated partial updates to `users/{uid}` profile fields.
    ///
    /// # Errors
    /// Returns [`AuthError::Validation`] on invalid fields or [`AuthError::Storage`] on DB error.
    pub async fn update_profile(
        &self,
        claims: &VerifiedClaims,
        req: UpdateProfileRequest,
    ) -> Result<AuthMeResponse, AuthError> {
        let mut user = self.ensure_claims_user(claims).await?;

        if let Some(name) = req.display_name {
            user.profile.display_name = logic::validate_display_name(&name)?;
        }
        if let Some(tz_raw) = req.timezone {
            let tz = logic::validate_timezone(&tz_raw)?;
            tz.name().clone_into(&mut user.profile.timezone);
        }
        if let Some(units) = req.units {
            user.profile.units = units;
        }
        if let Some(dob) = req.date_of_birth {
            user.profile.date_of_birth = dob;
        }
        if let Some(height) = req.height_cm {
            user.profile.height_cm = match height {
                Some(h) => Some(logic::validate_height_cm(h)?),
                None => None,
            };
        }
        if let Some(sex) = req.sex {
            user.profile.sex = sex;
        }
        if let Some(sports) = req.primary_sports {
            user.profile.primary_sports = sports;
        }

        user.updated_at = self.clock.now_utc();
        self.repo.upsert_user(&claims.uid, &user).await?;
        Ok(AuthMeResponse::from(&user))
    }

    /// Fetches user application settings.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn get_settings(
        &self,
        claims: &VerifiedClaims,
    ) -> Result<UserSettingsResponse, AuthError> {
        let user = self.ensure_claims_user(claims).await?;
        Ok(UserSettingsResponse::from(&user.settings))
    }

    /// Applies validated partial updates to user settings.
    ///
    /// # Errors
    /// Returns [`AuthError::Validation`] on invalid schedule/model values or storage failure.
    pub async fn update_settings(
        &self,
        claims: &VerifiedClaims,
        req: UpdateSettingsRequest,
    ) -> Result<UserSettingsResponse, AuthError> {
        let mut user = self.ensure_claims_user(claims).await?;

        if let Some(morning) = req.morning_sync_time {
            user.settings.morning_sync_time =
                logic::validate_sync_time("morning_sync_time", &morning)?;
        }
        if let Some(evening) = req.evening_sync_time {
            user.settings.evening_sync_time =
                logic::validate_sync_time("evening_sync_time", &evening)?;
        }
        if let Some(enabled) = req.auto_sync_enabled {
            user.settings.auto_sync_enabled = enabled;
        }
        if let Some(region) = req.garmin_region {
            user.settings.garmin_region = region;
        }
        if let Some(pref) = req.llm_provider_preference {
            user.settings.llm_provider_preference = pref;
        }
        if let Some(model_opt) = req.llm_model {
            user.settings.llm_model = match model_opt {
                Some(model) => Some(logic::validate_llm_model(&model)?),
                None => None,
            };
        }
        if let Some(theme) = req.theme_preference {
            user.settings.theme_preference = theme;
        }
        if let Some(persona) = req.coach_persona {
            user.settings.coach_persona = persona;
        }
        if let Some(sens) = req.recovery_sensitivity {
            user.settings.recovery_sensitivity = sens;
        }

        let now = self.clock.now_utc();
        user.settings.updated_at = now;
        user.updated_at = now;
        self.repo.upsert_user(&claims.uid, &user).await?;
        Ok(UserSettingsResponse::from(&user.settings))
    }

    /// Fetches sport and metric visibility toggles.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn get_toggles(
        &self,
        claims: &VerifiedClaims,
    ) -> Result<UserTogglesResponse, AuthError> {
        let user = self.ensure_claims_user(claims).await?;
        Ok(UserTogglesResponse::from(&user.toggles))
    }

    /// Replaces sport and metric visibility toggles in full.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn replace_toggles(
        &self,
        claims: &VerifiedClaims,
        req: UpdateTogglesRequest,
    ) -> Result<UserTogglesResponse, AuthError> {
        let mut user = self.ensure_claims_user(claims).await?;
        let now = self.clock.now_utc();
        let (sports, metrics) = req.into_domain();
        user.toggles.sports = sports;
        user.toggles.metrics = metrics;
        user.toggles.updated_at = now;
        user.updated_at = now;
        self.repo.upsert_user(&claims.uid, &user).await?;
        Ok(UserTogglesResponse::from(&user.toggles))
    }

    /// Returns all 4 BYOK slots in deterministic order with zero secret material.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn list_api_keys(
        &self,
        claims: &VerifiedClaims,
    ) -> Result<ApiKeysListResponse, AuthError> {
        let user = self.ensure_claims_user(claims).await?;
        Ok(ApiKeysListResponse {
            keys: logic::build_api_key_slots(&user.providers),
        })
    }

    /// Validates, envelope-encrypts, and persists a BYOK secret without ever logging plaintext.
    ///
    /// # Errors
    /// Returns [`AuthError::Validation`], [`AuthError::Crypto`], or [`AuthError::Storage`].
    pub async fn upsert_api_key(
        &self,
        claims: &VerifiedClaims,
        raw_provider: &str,
        req: UpsertApiKeyRequest,
    ) -> Result<ApiKeyStatusResponse, AuthError> {
        let provider = logic::parse_provider_id(raw_provider)?;
        let cleaned_key = logic::validate_api_key(&req.api_key)?;
        let label = match req.label {
            Some(l) => Some(logic::validate_label(&l)?),
            None => None,
        };
        let region = if provider == ProviderId::GarminPersonalApi {
            req.region
        } else {
            None
        };
        let masked_suffix =
            logic::mask_api_key(&cleaned_key).ok_or_else(|| AuthError::Validation {
                field: "api_key".to_owned(),
                code: "length".to_owned(),
                message: "api_key is too short to mask safely".to_owned(),
            })?;

        let _ = self.ensure_claims_user(claims).await?;

        let payload_json = zeroize::Zeroizing::new(
            serde_json::json!({ "api_key": cleaned_key.as_str() }).to_string(),
        );
        let envelope = self.crypto.encrypt(
            claims.uid.as_str(),
            provider.as_str(),
            payload_json.as_bytes(),
        )?;
        let now = self.clock.now_utc();
        let existing_created_at = self
            .repo
            .get_secret(&claims.uid, provider)
            .await?
            .map_or(now, |s| s.created_at);

        let secret = StoredSecret {
            provider,
            envelope,
            masked_suffix: masked_suffix.clone(),
            label: label.clone(),
            region,
            key_expires_at: None,
            last_verified_at: None,
            created_at: existing_created_at,
            updated_at: now,
        };
        let metadata = SecretMetadata {
            provider,
            configured: true,
            masked_suffix: Some(masked_suffix),
            label,
            region,
            model_override: None,
            status: ProviderStatus::Active,
            last_error_code: None,
            updated_at: Some(now),
        };
        self.repo
            .upsert_secret(&claims.uid, provider, &secret, &metadata)
            .await?;
        Ok(ApiKeyStatusResponse::from(&metadata))
    }

    /// Deletes a BYOK secret slot idempotently.
    ///
    /// # Errors
    /// Returns [`AuthError::Validation`] for unknown provider or [`AuthError::Storage`] on DB error.
    pub async fn delete_api_key(&self, uid: &UserId, raw_provider: &str) -> Result<(), AuthError> {
        let provider = logic::parse_provider_id(raw_provider)?;
        self.repo.delete_secret(uid, provider).await
    }

    /// Verifies a configured BYOK secret slot.
    ///
    /// Returns deterministic success in mock mode; in live mode invokes the injected
    /// [`LiveKeyProbe`] (if configured) and persists `last_verified_at`, returning `502` on
    /// upstream rejection or `503` if no live probe is attached.
    ///
    /// # Errors
    /// Returns [`AuthError::Validation`], [`AuthError::NotFound`], [`AuthError::BadGateway`],
    /// [`AuthError::VerificationUnavailable`], [`AuthError::Crypto`], or [`AuthError::Storage`].
    pub async fn verify_api_key(
        &self,
        uid: &UserId,
        raw_provider: &str,
    ) -> Result<VerifyApiKeyResponse, AuthError> {
        let provider = logic::parse_provider_id(raw_provider)?;
        let is_mock = match provider {
            ProviderId::GarminPersonalApi => self.provider_mode == ProviderMode::Mock,
            ProviderId::TypesafeJev | ProviderId::Gemini | ProviderId::Openrouter => {
                self.ai_mode == AiMode::Mock
            }
        };

        let Some((api_key, region)) = self.decrypt_secret_plaintext(uid, provider).await? else {
            return Err(AuthError::NotFound(format!(
                "No API key configured for '{}'.",
                provider.as_str()
            )));
        };

        let now = self.clock.now_utc();
        if is_mock {
            return Ok(VerifyApiKeyResponse {
                provider: provider.as_str().to_owned(),
                valid: true,
                checked_at: now,
                mode: "mock".to_owned(),
                message: "Connection verified (mock mode).".to_owned(),
            });
        }

        let Some(probe) = &self.live_probe else {
            return Err(AuthError::VerificationUnavailable(
                "Live provider verification is not yet wired in this build.".to_owned(),
            ));
        };

        let message = probe
            .verify(LiveKeyProbeRequest {
                provider,
                api_key: api_key.as_str(),
                region,
            })
            .await?;
        self.repo
            .update_secret_verified_at(uid, provider, now)
            .await?;

        Ok(VerifyApiKeyResponse {
            provider: provider.as_str().to_owned(),
            valid: true,
            checked_at: now,
            mode: "live".to_owned(),
            message,
        })
    }

    /// Decrypts a stored BYOK secret into a zeroizing buffer without ever logging key material.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`], [`AuthError::Crypto`], or [`AuthError::Internal`] if the
    /// stored secret envelope or payload is corrupt.
    pub async fn decrypt_secret_plaintext(
        &self,
        uid: &UserId,
        provider: ProviderId,
    ) -> Result<
        Option<(
            zeroize::Zeroizing<String>,
            Option<switchback_domain::GarminRegion>,
        )>,
        AuthError,
    > {
        let Some(secret) = self.repo.get_secret(uid, provider).await? else {
            return Ok(None);
        };
        let decrypted = self
            .crypto
            .decrypt(uid.as_str(), provider.as_str(), &secret.envelope)?;
        let api_key = extract_secret_api_key(decrypted.as_slice())?;
        Ok(Some((api_key, secret.region)))
    }

    /// Fetches a user record by UID without auto-provisioning.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn get_user_by_uid(&self, uid: &UserId) -> Result<Option<User>, AuthError> {
        self.repo.get_user(uid).await
    }

    /// Persists updates to an existing user record (e.g., cron sync watermarks).
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn upsert_user_record(&self, user: &User) -> Result<(), AuthError> {
        self.repo.upsert_user(&user.uid, user).await
    }

    /// Persists `/users/{uid}.backfill` and `updated_at` via a narrow field mask.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn update_backfill_state(
        &self,
        uid: &UserId,
        backfill: Option<&BackfillState>,
        updated_at: DateTime<Utc>,
    ) -> Result<(), AuthError> {
        self.repo
            .update_backfill_state(uid, backfill, updated_at)
            .await
    }

    /// Lists allowlisted users with scheduled cron sync enabled.
    ///
    /// # Errors
    /// Returns [`AuthError::Storage`] on persistence failure.
    pub async fn list_cron_enabled_users(&self) -> Result<Vec<User>, AuthError> {
        self.repo.list_cron_enabled_users().await
    }

    async fn ensure_user(&self, input: &EnsureUserInput<'_>) -> Result<User, AuthError> {
        let EnsureUserInput {
            uid,
            email,
            display_name,
            photo_url,
            auth_mode,
        } = *input;
        if let Some(existing) = self.repo.get_user(uid).await? {
            return Ok(existing);
        }
        let now = self.clock.now_utc();
        let mut user = User::new_with_defaults(
            uid.clone(),
            email,
            display_name.unwrap_or("Switchback Athlete").to_owned(),
            auth_mode,
            now,
        );
        user.profile.photo_url = photo_url.map(str::to_owned);
        self.repo.upsert_user(uid, &user).await?;
        Ok(user)
    }
}

#[derive(serde::Deserialize)]
struct SecretJsonPayload {
    api_key: String,
}

fn extract_secret_api_key(plaintext: &[u8]) -> Result<zeroize::Zeroizing<String>, AuthError> {
    let mut parsed: SecretJsonPayload = serde_json::from_slice(plaintext).map_err(|_| {
        AuthError::Internal(anyhow::anyhow!(
            "stored secret payload could not be decoded"
        ))
    })?;
    let key = zeroize::Zeroizing::new(std::mem::take(&mut parsed.api_key));
    if key.trim().is_empty() {
        return Err(AuthError::Internal(anyhow::anyhow!(
            "stored secret payload contained an empty api_key"
        )));
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{AesGcmEnvelopeCrypto, InMemoryKeySource, KEY_LEN};
    use crate::features::auth::mock_repo::MockAuthRepo;
    use chrono::{TimeZone, Utc};
    use switchback_domain::{AuthMode, FixedClock, GarminRegion};
    use zeroize::Zeroizing;

    fn make_service(provider_mode: ProviderMode, ai_mode: AiMode) -> AuthService {
        let repo = Arc::new(MockAuthRepo::new());
        let ks = InMemoryKeySource::single("kek-v1", Zeroizing::new([11u8; KEY_LEN]));
        let crypto = Arc::new(AesGcmEnvelopeCrypto::new(Arc::new(ks)));
        let clock = Arc::new(FixedClock::new(
            Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap(),
        ));
        AuthService::new(AuthServiceDeps {
            repo,
            crypto,
            clock,
            dev_bypass_enabled: true,
            firebase_project_id: None,
            provider_mode,
            ai_mode,
        })
    }

    fn claims() -> VerifiedClaims {
        VerifiedClaims {
            uid: UserId::new("dev-athlete-001").unwrap(),
            email: "athlete@switchback.local".to_owned(),
            email_verified: true,
            display_name: Some("Alex Mercer".to_owned()),
            photo_url: None,
            auth_mode: AuthMode::DevBypass,
        }
    }

    #[tokio::test]
    async fn test_upsert_list_and_verify_api_key_never_exposes_plaintext() {
        let svc = make_service(ProviderMode::Mock, AiMode::Mock);
        let c = claims();
        let plaintext = "garmin-personal-super-secret-9f2A";
        let upserted = svc
            .upsert_api_key(
                &c,
                "garmin_personal_api",
                UpsertApiKeyRequest {
                    api_key: plaintext.to_owned(),
                    label: Some("Fenix 8".to_owned()),
                    region: Some(GarminRegion::China),
                },
            )
            .await
            .unwrap();

        assert!(upserted.configured);
        assert_eq!(upserted.masked_suffix.as_deref(), Some("9f2A"));
        assert_eq!(upserted.region.as_deref(), Some("china"));
        let serialized = serde_json::to_string(&upserted).unwrap();
        assert!(!serialized.contains(plaintext));

        let listed = svc.list_api_keys(&c).await.unwrap();
        assert_eq!(listed.keys.len(), 4);
        assert!(!serde_json::to_string(&listed).unwrap().contains(plaintext));

        let verified = svc
            .verify_api_key(&c.uid, "garmin_personal_api")
            .await
            .unwrap();
        assert!(verified.valid);
        assert_eq!(verified.mode, "mock");
    }

    #[tokio::test]
    async fn test_verify_missing_key_returns_404_and_live_stub_returns_unavailable() {
        let svc = make_service(ProviderMode::Garmin, AiMode::Live);
        let c = claims();
        assert!(matches!(
            svc.verify_api_key(&c.uid, "gemini").await,
            Err(AuthError::NotFound(_))
        ));

        svc.upsert_api_key(
            &c,
            "gemini",
            UpsertApiKeyRequest {
                api_key: "AIzaSy-secret-value-123456".to_owned(),
                label: None,
                region: None,
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            svc.verify_api_key(&c.uid, "gemini").await,
            Err(AuthError::VerificationUnavailable(_))
        ));
    }

    #[tokio::test]
    async fn test_update_profile_clears_nullable_fields_only_when_explicitly_null() {
        let svc = make_service(ProviderMode::Mock, AiMode::Mock);
        let c = claims();
        let req: UpdateProfileRequest = serde_json::from_str(r#"{"height_cm":180}"#).unwrap();
        let updated = svc.update_profile(&c, req).await.unwrap();
        assert_eq!(updated.height_cm, Some(180));

        let omit: UpdateProfileRequest =
            serde_json::from_str(r#"{"display_name":"Alex M"}"#).unwrap();
        let after_omit = svc.update_profile(&c, omit).await.unwrap();
        assert_eq!(after_omit.height_cm, Some(180));

        let clear: UpdateProfileRequest = serde_json::from_str(r#"{"height_cm":null}"#).unwrap();
        let after_clear = svc.update_profile(&c, clear).await.unwrap();
        assert_eq!(after_clear.height_cm, None);
    }

    struct StubProbe {
        fail: bool,
    }

    #[async_trait::async_trait]
    impl LiveKeyProbe for StubProbe {
        async fn verify(&self, req: LiveKeyProbeRequest<'_>) -> Result<String, AuthError> {
            let dbg = format!("{req:?}");
            assert!(!dbg.contains(req.api_key));
            assert!(dbg.contains("[REDACTED]"));
            if self.fail {
                return Err(AuthError::BadGateway("upstream rejected key".to_owned()));
            }
            Ok(format!("Verified {} live.", req.provider.as_str()))
        }
    }

    #[tokio::test]
    async fn test_live_probe_verifies_key_and_propagates_bad_gateway() {
        let ok_svc = make_service(ProviderMode::Garmin, AiMode::Live)
            .with_live_probe(Arc::new(StubProbe { fail: false }));
        let c = claims();
        let raw_key = "garmin-live-secret-token-4455";
        ok_svc
            .upsert_api_key(
                &c,
                "garmin_personal_api",
                UpsertApiKeyRequest {
                    api_key: raw_key.to_owned(),
                    label: None,
                    region: Some(GarminRegion::Global),
                },
            )
            .await
            .unwrap();

        let verified = ok_svc
            .verify_api_key(&c.uid, "garmin_personal_api")
            .await
            .unwrap();
        assert!(verified.valid);
        assert_eq!(verified.mode, "live");
        assert!(verified.message.contains("Verified"));

        let (pt, region) = ok_svc
            .decrypt_secret_plaintext(&c.uid, ProviderId::GarminPersonalApi)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pt.as_str(), raw_key);
        assert_eq!(region, Some(GarminRegion::Global));

        let fail_svc = make_service(ProviderMode::Garmin, AiMode::Live)
            .with_live_probe(Arc::new(StubProbe { fail: true }));
        fail_svc
            .upsert_api_key(
                &c,
                "garmin_personal_api",
                UpsertApiKeyRequest {
                    api_key: raw_key.to_owned(),
                    label: None,
                    region: None,
                },
            )
            .await
            .unwrap();
        assert!(matches!(
            fail_svc.verify_api_key(&c.uid, "garmin_personal_api").await,
            Err(AuthError::BadGateway(_))
        ));
    }

    #[tokio::test]
    async fn test_user_directory_helpers_and_cron_enabled_filter() {
        let svc = make_service(ProviderMode::Mock, AiMode::Mock);
        let c = claims();
        assert!(svc.get_user_by_uid(&c.uid).await.unwrap().is_none());
        svc.get_me(&c).await.unwrap();

        let mut user = svc.get_user_by_uid(&c.uid).await.unwrap().unwrap();
        user.last_cron_slot = Some("2026-12-31T08".to_owned());
        svc.upsert_user_record(&user).await.unwrap();

        let reloaded = svc.get_user_by_uid(&c.uid).await.unwrap().unwrap();
        assert_eq!(reloaded.last_cron_slot.as_deref(), Some("2026-12-31T08"));
        assert_eq!(svc.list_cron_enabled_users().await.unwrap().len(), 1);

        let now = Utc.with_ymd_and_hms(2027, 1, 2, 8, 0, 0).unwrap();
        let bf = BackfillState {
            horizon_days: 1095,
            status: switchback_domain::BackfillStatus::InProgress,
            backfill_target_date: chrono::NaiveDate::from_ymd_opt(2024, 1, 3).unwrap(),
            backfill_cursor_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 21),
            background_assist: true,
            chunks_completed: 2,
            chunks_total: 18,
            activities_imported: 100,
            wellness_days_imported: 120,
            earliest_synced_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 22),
            updated_at: now,
        };
        svc.update_backfill_state(&c.uid, Some(&bf), now)
            .await
            .unwrap();
        assert_eq!(
            svc.get_user_by_uid(&c.uid)
                .await
                .unwrap()
                .unwrap()
                .backfill
                .as_ref(),
            Some(&bf)
        );
        svc.update_backfill_state(&c.uid, None, now).await.unwrap();
        assert!(
            svc.get_user_by_uid(&c.uid)
                .await
                .unwrap()
                .unwrap()
                .backfill
                .is_none()
        );
    }
}
