//! Cloud Firestore v1 REST implementation of [`AuthRepo`].

use std::collections::BTreeMap;
use std::str::FromStr as _;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use switchback_domain::{
    AllowlistStatus, AuthMode, BACKFILL_HORIZON_PRESETS, BackfillState, BackfillStatus,
    BiologicalSex, CoachPersona, GarminRegion, LlmProviderPreference, MetricToggles, Profile,
    ProviderId, ProviderStatus, RecoverySensitivity, SecretMetadata, SportCategory, SportToggles,
    ThemePreference, Units, User, UserId, UserSettings, UserToggles,
};

use crate::crypto::EncryptedEnvelope;
use crate::features::auth::error::AuthError;
use crate::features::auth::repo::{AuthRepo, StoredSecret};
use crate::firestore::{CommitOp, CommitWrite, FirestoreClient, FirestoreDocument, FsValue};

/// Firestore-backed repository storing users at `/users/{uid}` and secrets at
/// `/users/{uid}/secrets/{provider}`.
#[derive(Clone)]
pub struct FirestoreAuthRepo {
    client: Arc<FirestoreClient>,
}

impl FirestoreAuthRepo {
    /// Constructs a new [`FirestoreAuthRepo`].
    #[must_use]
    pub fn new(client: Arc<FirestoreClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl AuthRepo for FirestoreAuthRepo {
    async fn get_user(&self, uid: &UserId) -> Result<Option<User>, AuthError> {
        let path = format!("users/{uid}");
        let doc = self.client.get_document(&path).await?;
        match doc {
            Some(found) => Ok(Some(decode_user(uid, &found))),
            None => Ok(None),
        }
    }

    async fn upsert_user(&self, uid: &UserId, user: &User) -> Result<(), AuthError> {
        let path = format!("users/{uid}");
        let fields = encode_user(user);
        let mask: Vec<&str> = vec![
            "id",
            "email",
            "display_name",
            "photo_url",
            "allowlist_status",
            "auth_mode",
            "timezone",
            "units",
            "date_of_birth",
            "height_cm",
            "sex",
            "primary_sports",
            "theme",
            "sync_enabled",
            "sync_cadence",
            "coach_persona",
            "recovery_sensitivity",
            "active_llm_provider",
            "llm_model",
            "garmin_region",
            "enabled_sports",
            "enabled_metrics",
            "providers",
            "last_cron_sync_at",
            "last_cron_slot",
            "schema_version",
            "created_at",
            "updated_at",
        ];
        self.client
            .upsert_document(&path, &fields, Some(&mask))
            .await?;
        Ok(())
    }

    async fn get_secret(
        &self,
        uid: &UserId,
        provider: ProviderId,
    ) -> Result<Option<StoredSecret>, AuthError> {
        let path = format!("users/{uid}/secrets/{provider}");
        let doc = self.client.get_document(&path).await?;
        match doc {
            Some(found) => decode_secret(provider, &found).map(Some),
            None => Ok(None),
        }
    }

    async fn upsert_secret(
        &self,
        uid: &UserId,
        provider: ProviderId,
        secret: &StoredSecret,
        metadata: &SecretMetadata,
    ) -> Result<(), AuthError> {
        let secret_path = format!("users/{uid}/secrets/{provider}");
        let user_path = format!("users/{uid}");
        let mask_path = format!("providers.{provider}");

        let mut patch_fields = BTreeMap::new();
        let mut providers_map = BTreeMap::new();
        providers_map.insert(
            provider.as_str().to_owned(),
            encode_secret_metadata(metadata),
        );
        patch_fields.insert("providers".to_owned(), FsValue::Map(providers_map));
        patch_fields.insert(
            "updated_at".to_owned(),
            FsValue::Timestamp(metadata.updated_at.unwrap_or(secret.updated_at)),
        );

        let writes = vec![
            CommitWrite {
                doc_path: secret_path,
                op: CommitOp::Upsert {
                    fields: encode_secret(secret),
                    update_mask: None,
                },
            },
            CommitWrite {
                doc_path: user_path,
                op: CommitOp::Upsert {
                    fields: patch_fields,
                    update_mask: Some(vec![mask_path, "updated_at".to_owned()]),
                },
            },
        ];
        self.client.commit_writes(&writes).await?;
        Ok(())
    }

    async fn delete_secret(&self, uid: &UserId, provider: ProviderId) -> Result<(), AuthError> {
        let secret_path = format!("users/{uid}/secrets/{provider}");
        let user_path = format!("users/{uid}");
        let mask_path = format!("providers.{provider}");
        let cleared = SecretMetadata::unconfigured(provider);

        let mut patch_fields = BTreeMap::new();
        let mut providers_map = BTreeMap::new();
        providers_map.insert(
            provider.as_str().to_owned(),
            encode_secret_metadata(&cleared),
        );
        patch_fields.insert("providers".to_owned(), FsValue::Map(providers_map));

        let writes = vec![
            CommitWrite {
                doc_path: secret_path,
                op: CommitOp::Delete,
            },
            CommitWrite {
                doc_path: user_path,
                op: CommitOp::Upsert {
                    fields: patch_fields,
                    update_mask: Some(vec![mask_path]),
                },
            },
        ];
        self.client.commit_writes(&writes).await?;
        Ok(())
    }

    async fn update_secret_verified_at(
        &self,
        uid: &UserId,
        provider: ProviderId,
        verified_at: DateTime<Utc>,
    ) -> Result<(), AuthError> {
        let secret_path = format!("users/{uid}/secrets/{provider}");
        let mut fields = BTreeMap::new();
        fields.insert(
            "last_verified_at".to_owned(),
            FsValue::Timestamp(verified_at),
        );
        fields.insert("updated_at".to_owned(), FsValue::Timestamp(verified_at));
        self.client
            .upsert_document(
                &secret_path,
                &fields,
                Some(&["last_verified_at", "updated_at"]),
            )
            .await?;
        Ok(())
    }

    async fn update_backfill_state(
        &self,
        uid: &UserId,
        backfill: Option<&BackfillState>,
        updated_at: DateTime<Utc>,
    ) -> Result<(), AuthError> {
        let user_path = format!("users/{uid}");
        let mut fields = BTreeMap::new();
        fields.insert(
            "backfill".to_owned(),
            backfill.map_or(FsValue::Null, encode_backfill_state),
        );
        fields.insert("updated_at".to_owned(), FsValue::Timestamp(updated_at));
        self.client
            .upsert_document(&user_path, &fields, Some(&["backfill", "updated_at"]))
            .await?;
        Ok(())
    }

    async fn list_cron_enabled_users(&self) -> Result<Vec<User>, AuthError> {
        let query = serde_json::json!({
            "from": [{ "collectionId": "users" }],
            "where": {
                "compositeFilter": {
                    "op": "AND",
                    "filters": [
                        {
                            "fieldFilter": {
                                "field": { "fieldPath": "allowlist_status" },
                                "op": "EQUAL",
                                "value": { "stringValue": "allowed" }
                            }
                        },
                        {
                            "fieldFilter": {
                                "field": { "fieldPath": "sync_enabled" },
                                "op": "EQUAL",
                                "value": { "booleanValue": true }
                            }
                        }
                    ]
                }
            },
            "limit": 500
        });
        let docs = self.client.run_query(None, &query).await?;
        let mut users = Vec::with_capacity(docs.len());
        for doc in docs {
            let raw_uid = field_str(&doc.fields, "id")
                .or_else(|| doc.name.rsplit('/').next())
                .unwrap_or_default();
            if let Ok(uid) = UserId::new(raw_uid) {
                users.push(decode_user(&uid, &doc));
            }
        }
        Ok(users)
    }
}

fn encode_user(user: &User) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert(
        "id".to_owned(),
        FsValue::String(user.uid.as_str().to_owned()),
    );
    f.insert("email".to_owned(), FsValue::String(user.email.clone()));
    f.insert(
        "allowlist_status".to_owned(),
        FsValue::String(wire_str(&user.allowlist_status)),
    );
    f.insert(
        "auth_mode".to_owned(),
        FsValue::String(wire_str(&user.auth_mode)),
    );
    encode_profile_fields(&user.profile, &mut f);
    encode_settings_fields(&user.settings, &mut f);
    encode_toggle_fields(&user.toggles, &mut f);
    f.insert(
        "providers".to_owned(),
        encode_providers_map(&user.providers),
    );
    if let Some(ref backfill) = user.backfill {
        f.insert("backfill".to_owned(), encode_backfill_state(backfill));
    }
    f.insert(
        "last_cron_sync_at".to_owned(),
        user.last_cron_sync_at
            .map_or(FsValue::Null, FsValue::Timestamp),
    );
    f.insert(
        "last_cron_slot".to_owned(),
        opt_string(user.last_cron_slot.clone()),
    );
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(user.created_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(user.updated_at));
    f
}

fn encode_profile_fields(profile: &Profile, f: &mut BTreeMap<String, FsValue>) {
    f.insert(
        "display_name".to_owned(),
        FsValue::String(profile.display_name.clone()),
    );
    f.insert(
        "photo_url".to_owned(),
        opt_string(profile.photo_url.clone()),
    );
    f.insert(
        "timezone".to_owned(),
        FsValue::String(profile.timezone.clone()),
    );
    f.insert(
        "units".to_owned(),
        FsValue::String(wire_str(&profile.units)),
    );
    f.insert(
        "date_of_birth".to_owned(),
        opt_string(
            profile
                .date_of_birth
                .map(|d| d.format("%Y-%m-%d").to_string()),
        ),
    );
    f.insert(
        "height_cm".to_owned(),
        profile
            .height_cm
            .map_or(FsValue::Null, |h| FsValue::Integer(i64::from(h))),
    );
    f.insert(
        "sex".to_owned(),
        profile
            .sex
            .as_ref()
            .map_or(FsValue::Null, |s| FsValue::String(wire_str(s))),
    );
    f.insert(
        "primary_sports".to_owned(),
        FsValue::Array(
            profile
                .primary_sports
                .iter()
                .map(|s| FsValue::String(s.as_str().to_owned()))
                .collect(),
        ),
    );
}

fn encode_settings_fields(settings: &UserSettings, f: &mut BTreeMap<String, FsValue>) {
    f.insert(
        "theme".to_owned(),
        FsValue::String(wire_str(&settings.theme_preference)),
    );
    f.insert(
        "sync_enabled".to_owned(),
        FsValue::Boolean(settings.auto_sync_enabled),
    );
    let mut cadence = BTreeMap::new();
    cadence.insert(
        "times_local".to_owned(),
        FsValue::Array(vec![
            FsValue::String(settings.morning_sync_time.clone()),
            FsValue::String(settings.evening_sync_time.clone()),
        ]),
    );
    cadence.insert("backfill_days".to_owned(), FsValue::Integer(90));
    cadence.insert("auto_fit_parse".to_owned(), FsValue::Boolean(true));
    f.insert("sync_cadence".to_owned(), FsValue::Map(cadence));
    f.insert(
        "coach_persona".to_owned(),
        FsValue::String(wire_str(&settings.coach_persona)),
    );
    f.insert(
        "recovery_sensitivity".to_owned(),
        FsValue::String(wire_str(&settings.recovery_sensitivity)),
    );
    f.insert(
        "active_llm_provider".to_owned(),
        FsValue::String(wire_str(&settings.llm_provider_preference)),
    );
    f.insert(
        "llm_model".to_owned(),
        opt_string(settings.llm_model.clone()),
    );
    f.insert(
        "garmin_region".to_owned(),
        FsValue::String(settings.garmin_region.as_str().to_owned()),
    );
}

fn encode_toggle_fields(toggles: &UserToggles, f: &mut BTreeMap<String, FsValue>) {
    f.insert(
        "enabled_sports".to_owned(),
        FsValue::Array(
            toggles
                .sports
                .enabled_keys()
                .into_iter()
                .map(FsValue::String)
                .collect(),
        ),
    );
    f.insert(
        "enabled_metrics".to_owned(),
        FsValue::Array(
            toggles
                .metrics
                .enabled_keys()
                .into_iter()
                .map(FsValue::String)
                .collect(),
        ),
    );
}

fn encode_providers_map(providers_in: &BTreeMap<ProviderId, SecretMetadata>) -> FsValue {
    let mut providers = BTreeMap::new();
    for provider in ProviderId::ALL {
        let meta = providers_in
            .get(&provider)
            .cloned()
            .unwrap_or_else(|| SecretMetadata::unconfigured(provider));
        providers.insert(provider.as_str().to_owned(), encode_secret_metadata(&meta));
    }
    FsValue::Map(providers)
}

fn encode_secret_metadata(meta: &SecretMetadata) -> FsValue {
    let mut m = BTreeMap::new();
    m.insert("configured".to_owned(), FsValue::Boolean(meta.configured));
    m.insert(
        "masked_suffix".to_owned(),
        opt_string(meta.masked_suffix.clone()),
    );
    m.insert("label".to_owned(), opt_string(meta.label.clone()));
    m.insert(
        "region".to_owned(),
        meta.region
            .map_or(FsValue::Null, |r| FsValue::String(r.as_str().to_owned())),
    );
    m.insert(
        "model_override".to_owned(),
        opt_string(meta.model_override.clone()),
    );
    m.insert("status".to_owned(), FsValue::String(wire_str(&meta.status)));
    m.insert(
        "last_error_code".to_owned(),
        opt_string(meta.last_error_code.clone()),
    );
    m.insert(
        "updated_at".to_owned(),
        meta.updated_at.map_or(FsValue::Null, FsValue::Timestamp),
    );
    FsValue::Map(m)
}

fn encode_secret(secret: &StoredSecret) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert(
        "id".to_owned(),
        FsValue::String(secret.provider.as_str().to_owned()),
    );
    f.insert(
        "provider".to_owned(),
        FsValue::String(secret.provider.as_str().to_owned()),
    );
    f.insert(
        "wrapped_dek_b64".to_owned(),
        FsValue::String(secret.envelope.wrapped_dek_b64.clone()),
    );
    f.insert(
        "dek_nonce_b64".to_owned(),
        FsValue::String(secret.envelope.dek_nonce_b64.clone()),
    );
    f.insert(
        "ciphertext_b64".to_owned(),
        FsValue::String(secret.envelope.ciphertext_b64.clone()),
    );
    f.insert(
        "data_nonce_b64".to_owned(),
        FsValue::String(secret.envelope.data_nonce_b64.clone()),
    );
    f.insert(
        "aad_version".to_owned(),
        FsValue::Integer(secret.envelope.aad_version),
    );
    f.insert(
        "kek_id".to_owned(),
        FsValue::String(secret.envelope.kek_id.clone()),
    );
    f.insert(
        "masked_suffix".to_owned(),
        FsValue::String(secret.masked_suffix.clone()),
    );
    f.insert("label".to_owned(), opt_string(secret.label.clone()));
    f.insert(
        "region".to_owned(),
        secret
            .region
            .map_or(FsValue::Null, |r| FsValue::String(r.as_str().to_owned())),
    );
    f.insert(
        "key_expires_at".to_owned(),
        secret
            .key_expires_at
            .map_or(FsValue::Null, FsValue::Timestamp),
    );
    f.insert(
        "last_verified_at".to_owned(),
        secret
            .last_verified_at
            .map_or(FsValue::Null, FsValue::Timestamp),
    );
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert(
        "created_at".to_owned(),
        FsValue::Timestamp(secret.created_at),
    );
    f.insert(
        "updated_at".to_owned(),
        FsValue::Timestamp(secret.updated_at),
    );
    f
}

fn decode_user(uid: &UserId, doc: &FirestoreDocument) -> User {
    let f = &doc.fields;
    let now = Utc::now();
    let created_at = field_ts(f, "created_at").unwrap_or(now);
    let updated_at = field_ts(f, "updated_at").unwrap_or(created_at);

    User {
        uid: uid.clone(),
        email: field_str(f, "email").unwrap_or_default().to_owned(),
        allowlist_status: field_str(f, "allowlist_status")
            .and_then(from_wire::<AllowlistStatus>)
            .unwrap_or_default(),
        auth_mode: field_str(f, "auth_mode")
            .and_then(from_wire::<AuthMode>)
            .unwrap_or(AuthMode::Firebase),
        profile: decode_profile(f),
        settings: decode_settings(f, updated_at),
        toggles: decode_toggles(f, updated_at),
        providers: decode_providers(f),
        backfill: decode_backfill_state(f.get("backfill")),
        last_cron_sync_at: field_ts(f, "last_cron_sync_at"),
        last_cron_slot: field_str(f, "last_cron_slot").map(str::to_owned),
        created_at,
        updated_at,
    }
}

fn decode_profile(f: &BTreeMap<String, FsValue>) -> Profile {
    let primary_sports = field_string_vec(f, "primary_sports")
        .into_iter()
        .filter_map(|s| from_wire::<SportCategory>(&s))
        .collect();
    Profile {
        display_name: field_str(f, "display_name")
            .unwrap_or("Switchback Athlete")
            .to_owned(),
        photo_url: field_str(f, "photo_url").map(str::to_owned),
        timezone: field_str(f, "timezone").unwrap_or("UTC").to_owned(),
        units: field_str(f, "units")
            .and_then(from_wire::<Units>)
            .unwrap_or_default(),
        date_of_birth: field_str(f, "date_of_birth")
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()),
        height_cm: f
            .get("height_cm")
            .and_then(FsValue::as_i64)
            .and_then(|v| i32::try_from(v).ok()),
        sex: field_str(f, "sex").and_then(from_wire::<BiologicalSex>),
        primary_sports,
    }
}

fn decode_settings(f: &BTreeMap<String, FsValue>, updated_at: DateTime<Utc>) -> UserSettings {
    let times = f
        .get("sync_cadence")
        .and_then(FsValue::as_map)
        .and_then(|c| c.get("times_local"))
        .and_then(FsValue::as_array)
        .map_or(&[][..], |v| v);
    let morning_sync_time = times
        .first()
        .and_then(FsValue::as_str)
        .unwrap_or("04:00")
        .to_owned();
    let evening_sync_time = times
        .get(1)
        .and_then(FsValue::as_str)
        .unwrap_or("20:00")
        .to_owned();
    let garmin_region = match field_str(f, "garmin_region") {
        Some(raw) => GarminRegion::parse_compat(raw).unwrap_or(GarminRegion::Global),
        None => GarminRegion::Global,
    };

    UserSettings {
        morning_sync_time,
        evening_sync_time,
        auto_sync_enabled: f
            .get("sync_enabled")
            .and_then(FsValue::as_bool)
            .unwrap_or(true),
        garmin_region,
        llm_provider_preference: field_str(f, "active_llm_provider")
            .and_then(from_wire::<LlmProviderPreference>)
            .unwrap_or_default(),
        llm_model: field_str(f, "llm_model").map(str::to_owned),
        theme_preference: field_str(f, "theme")
            .and_then(from_wire::<ThemePreference>)
            .unwrap_or_default(),
        coach_persona: field_str(f, "coach_persona")
            .and_then(from_wire::<CoachPersona>)
            .unwrap_or_default(),
        recovery_sensitivity: field_str(f, "recovery_sensitivity")
            .and_then(from_wire::<RecoverySensitivity>)
            .unwrap_or_default(),
        updated_at,
    }
}

fn decode_toggles(f: &BTreeMap<String, FsValue>, updated_at: DateTime<Utc>) -> UserToggles {
    let sport_keys = field_string_vec(f, "enabled_sports");
    let metric_keys = field_string_vec(f, "enabled_metrics");
    UserToggles {
        sports: if sport_keys.is_empty() {
            SportToggles::default()
        } else {
            SportToggles::from_enabled_keys(&sport_keys)
        },
        metrics: if metric_keys.is_empty() {
            MetricToggles::default()
        } else {
            MetricToggles::from_enabled_keys(&metric_keys)
        },
        updated_at,
    }
}

fn decode_providers(f: &BTreeMap<String, FsValue>) -> BTreeMap<ProviderId, SecretMetadata> {
    let mut providers = BTreeMap::new();
    let raw_providers = f.get("providers").and_then(FsValue::as_map);
    for provider in ProviderId::ALL {
        let meta = raw_providers
            .and_then(|m| m.get(provider.as_str()))
            .and_then(FsValue::as_map)
            .map_or_else(
                || SecretMetadata::unconfigured(provider),
                |entry| decode_secret_metadata(provider, entry),
            );
        providers.insert(provider, meta);
    }
    providers
}

fn decode_secret_metadata(provider: ProviderId, m: &BTreeMap<String, FsValue>) -> SecretMetadata {
    let region = field_str(m, "region").and_then(|r| GarminRegion::parse_compat(r).ok());
    SecretMetadata {
        provider,
        configured: m
            .get("configured")
            .and_then(FsValue::as_bool)
            .unwrap_or(false),
        masked_suffix: field_str(m, "masked_suffix").map(str::to_owned),
        label: field_str(m, "label").map(str::to_owned),
        region,
        model_override: field_str(m, "model_override").map(str::to_owned),
        status: field_str(m, "status")
            .and_then(from_wire::<ProviderStatus>)
            .unwrap_or_default(),
        last_error_code: field_str(m, "last_error_code").map(str::to_owned),
        updated_at: field_ts(m, "updated_at"),
    }
}

fn decode_secret(provider: ProviderId, doc: &FirestoreDocument) -> Result<StoredSecret, AuthError> {
    let f = &doc.fields;
    let require_str = |key: &str| {
        field_str(f, key)
            .map(str::to_owned)
            .ok_or_else(|| AuthError::Internal(anyhow::anyhow!("missing secret field '{key}'")))
    };
    let doc_provider = field_str(f, "provider")
        .and_then(|p| ProviderId::from_str(p).ok())
        .unwrap_or(provider);
    let now = Utc::now();
    Ok(StoredSecret {
        provider: doc_provider,
        envelope: EncryptedEnvelope {
            wrapped_dek_b64: require_str("wrapped_dek_b64")?,
            dek_nonce_b64: require_str("dek_nonce_b64")?,
            ciphertext_b64: require_str("ciphertext_b64")?,
            data_nonce_b64: require_str("data_nonce_b64")?,
            aad_version: f.get("aad_version").and_then(FsValue::as_i64).unwrap_or(1),
            kek_id: require_str("kek_id")?,
        },
        masked_suffix: require_str("masked_suffix")?,
        label: field_str(f, "label").map(str::to_owned),
        region: field_str(f, "region").and_then(|r| GarminRegion::parse_compat(r).ok()),
        key_expires_at: field_ts(f, "key_expires_at"),
        last_verified_at: field_ts(f, "last_verified_at"),
        created_at: field_ts(f, "created_at").unwrap_or(now),
        updated_at: field_ts(f, "updated_at").unwrap_or(now),
    })
}

fn encode_backfill_state(state: &BackfillState) -> FsValue {
    let mut m = BTreeMap::new();
    m.insert(
        "horizon_days".to_owned(),
        FsValue::Integer(i64::from(state.horizon_days)),
    );
    m.insert(
        "status".to_owned(),
        FsValue::String(wire_str(&state.status)),
    );
    m.insert(
        "backfill_target_date".to_owned(),
        FsValue::String(state.backfill_target_date.format("%Y-%m-%d").to_string()),
    );
    m.insert(
        "backfill_cursor_date".to_owned(),
        opt_date(state.backfill_cursor_date),
    );
    m.insert(
        "background_assist".to_owned(),
        FsValue::Boolean(state.background_assist),
    );
    m.insert(
        "chunks_completed".to_owned(),
        FsValue::Integer(i64::from(state.chunks_completed)),
    );
    m.insert(
        "chunks_total".to_owned(),
        FsValue::Integer(i64::from(state.chunks_total)),
    );
    m.insert(
        "activities_imported".to_owned(),
        FsValue::Integer(i64::try_from(state.activities_imported).unwrap_or(i64::MAX)),
    );
    m.insert(
        "wellness_days_imported".to_owned(),
        FsValue::Integer(i64::try_from(state.wellness_days_imported).unwrap_or(i64::MAX)),
    );
    m.insert(
        "earliest_synced_date".to_owned(),
        opt_date(state.earliest_synced_date),
    );
    m.insert(
        "updated_at".to_owned(),
        FsValue::Timestamp(state.updated_at),
    );
    FsValue::Map(m)
}

fn decode_backfill_state(val: Option<&FsValue>) -> Option<BackfillState> {
    let m = val?.as_map()?;
    let horizon_days = decode_u32_field(m, "horizon_days")?;
    if !BACKFILL_HORIZON_PRESETS.contains(&horizon_days) {
        return None;
    }
    let status = field_str(m, "status").and_then(from_wire::<BackfillStatus>)?;
    let backfill_target_date = parse_fs_date(m.get("backfill_target_date")?)?;
    let backfill_cursor_date = decode_nullable_date(m.get("backfill_cursor_date")).ok()?;
    let background_assist = m.get("background_assist").and_then(FsValue::as_bool)?;
    let chunks_completed = decode_u32_field(m, "chunks_completed")?;
    let chunks_total = decode_u32_field(m, "chunks_total")?;
    let activities_imported = decode_u64_field(m, "activities_imported")?;
    let wellness_days_imported = decode_u64_field(m, "wellness_days_imported")?;
    let earliest_synced_date = decode_nullable_date(m.get("earliest_synced_date")).ok()?;
    let updated_at = field_ts(m, "updated_at")?;

    Some(BackfillState {
        horizon_days,
        status,
        backfill_target_date,
        backfill_cursor_date,
        background_assist,
        chunks_completed,
        chunks_total,
        activities_imported,
        wellness_days_imported,
        earliest_synced_date,
        updated_at,
    })
}

fn opt_date(val: Option<NaiveDate>) -> FsValue {
    val.map_or(FsValue::Null, |d| {
        FsValue::String(d.format("%Y-%m-%d").to_string())
    })
}

fn parse_fs_date(val: &FsValue) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(val.as_str()?, "%Y-%m-%d").ok()
}

fn decode_nullable_date(val: Option<&FsValue>) -> Result<Option<NaiveDate>, ()> {
    match val {
        None | Some(FsValue::Null) => Ok(None),
        Some(other) => parse_fs_date(other).map(Some).ok_or(()),
    }
}

fn decode_u32_field(map: &BTreeMap<String, FsValue>, key: &str) -> Option<u32> {
    map.get(key)
        .and_then(FsValue::as_i64)
        .and_then(|v| u32::try_from(v).ok())
}

fn decode_u64_field(map: &BTreeMap<String, FsValue>, key: &str) -> Option<u64> {
    map.get(key)
        .and_then(FsValue::as_i64)
        .and_then(|v| u64::try_from(v).ok())
}

fn opt_string(val: Option<String>) -> FsValue {
    val.map_or(FsValue::Null, FsValue::String)
}

fn field_str<'a>(map: &'a BTreeMap<String, FsValue>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(FsValue::as_str)
}

fn field_ts(map: &BTreeMap<String, FsValue>, key: &str) -> Option<DateTime<Utc>> {
    map.get(key).and_then(FsValue::as_timestamp)
}

fn field_string_vec(map: &BTreeMap<String, FsValue>, key: &str) -> Vec<String> {
    map.get(key)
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
    use crate::firestore::StaticTokenProvider;
    use axum::routing::{patch, post};
    use axum::{Json, Router};
    use serde_json::{Value, json};
    use std::sync::Mutex;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn test_firestore_auth_repo_cron_query_and_verified_at_mask() {
        let seen_paths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let paths_clone = seen_paths.clone();
        let app = Router::new()
            .route(
                "/v1/projects/p/databases/(default)/documents:runQuery",
                post(move |Json(body): Json<Value>| {
                    let rendered = body.to_string();
                    assert!(rendered.contains("allowlist_status"));
                    assert!(rendered.contains("sync_enabled"));
                    async {
                        Json(json!([{
                            "document": {
                                "name": "projects/p/databases/(default)/documents/users/u-cron",
                                "fields": {
                                    "id": { "stringValue": "u-cron" },
                                    "email": { "stringValue": "c@example.com" },
                                    "allowlist_status": { "stringValue": "allowed" },
                                    "sync_enabled": { "booleanValue": true }
                                }
                            }
                        }]))
                    }
                }),
            )
            .route(
                "/v1/projects/p/databases/(default)/documents/users/{uid}/secrets/{provider}",
                patch(move |req: axum::extract::Request| {
                    let pq = req.uri().path_and_query().map_or_else(
                        String::new,
                        |p| p.as_str().to_owned(),
                    );
                    paths_clone.lock().unwrap().push(pq);
                    async {
                        Json(json!({
                            "name": "projects/p/databases/(default)/documents/users/u-cron/secrets/gemini",
                            "fields": {}
                        }))
                    }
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
        let repo = FirestoreAuthRepo::new(client);
        let users = repo.list_cron_enabled_users().await.unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].uid.as_str(), "u-cron");

        let uid = UserId::new("u-cron").unwrap();
        repo.update_secret_verified_at(&uid, ProviderId::Gemini, Utc::now())
            .await
            .unwrap();
        let recorded = seen_paths.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0].contains("updateMask.fieldPaths=last_verified_at"));
        handle.abort();
    }
}

#[cfg(test)]
#[path = "firestore_repo_test.rs"]
mod extra_tests;
