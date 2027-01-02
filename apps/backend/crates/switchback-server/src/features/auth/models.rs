//! Wire DTOs (`snake_case`) for the `auth` vertical slice matching `api_contracts.md` §4.

use std::collections::BTreeMap;
use std::fmt;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use switchback_domain::{
    AuthMode, BiologicalSex, CoachPersona, GarminRegion, LlmProviderPreference, MetricToggleKey,
    MetricToggles, ProviderId, RecoverySensitivity, SecretMetadata, SportCategory, SportToggles,
    ThemePreference, Units, User, UserSettings, UserToggles,
};
use utoipa::ToSchema;
use validator::Validate;

/// Deserializes an omitted field as `None`, explicit `null` as `Some(None)`, and value as `Some(Some(v))`.
#[allow(clippy::option_option)] // ALLOW: Required to distinguish PATCH omission vs explicit null clear.
fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Public auth bootstrap configuration returned by `GET /api/v1/auth/config`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AuthConfigResponse {
    /// Active authentication mode (`"dev_bypass"` or `"firebase"`).
    pub auth_mode: String,
    /// Whether `POST /api/v1/auth/dev-login` is mounted.
    pub dev_login_enabled: bool,
    /// Firebase project ID when in Firebase mode, otherwise `null`.
    pub firebase_project_id: Option<String>,
}

/// Optional request body accepted by `POST /api/v1/auth/dev-login`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct DevLoginRequest {}

/// Response returned by `POST /api/v1/auth/dev-login`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct DevLoginResponse {
    /// Local development bearer token (`"dev-local-token"`).
    pub access_token: String,
    /// Token scheme (`"Bearer"`).
    pub token_type: String,
    /// Nominal lifetime in seconds (`86400`).
    pub expires_in: u64,
    /// Seeded development user profile.
    pub user: AuthMeResponse,
}

/// Authenticated user profile response returned by `/me`, `/profile`, and `/dev-login`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AuthMeResponse {
    /// Authenticated user ID.
    pub uid: String,
    /// Verified email address (lowercased).
    pub email: String,
    /// Display name.
    pub display_name: String,
    /// Optional avatar URL.
    pub photo_url: Option<String>,
    /// Valid IANA timezone string.
    pub timezone: String,
    /// Unit system (`"metric"` or `"imperial"`).
    pub units: String,
    /// Optional date of birth (`YYYY-MM-DD`).
    pub date_of_birth: Option<NaiveDate>,
    /// Optional height in centimeters (`100..=250`).
    pub height_cm: Option<i32>,
    /// Optional biological sex.
    pub sex: Option<String>,
    /// Primary disciplines.
    pub primary_sports: Vec<String>,
    /// Active authentication mode (`"firebase"` or `"dev_bypass"`).
    pub auth_mode: String,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

impl From<&User> for AuthMeResponse {
    fn from(user: &User) -> Self {
        Self {
            uid: user.uid.as_str().to_owned(),
            email: user.email.clone(),
            display_name: user.profile.display_name.clone(),
            photo_url: user.profile.photo_url.clone(),
            timezone: user.profile.timezone.clone(),
            units: enum_to_wire(&user.profile.units),
            date_of_birth: user.profile.date_of_birth,
            height_cm: user.profile.height_cm,
            sex: user.profile.sex.as_ref().map(enum_to_wire),
            primary_sports: user
                .profile
                .primary_sports
                .iter()
                .map(|s| s.as_str().to_owned())
                .collect(),
            auth_mode: enum_to_wire(&user.auth_mode),
            created_at: user.created_at,
            updated_at: user.updated_at,
        }
    }
}

/// Request payload for `PATCH /api/v1/auth/profile`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct UpdateProfileRequest {
    /// Updated display name (`1..=80` chars).
    pub display_name: Option<String>,
    /// Valid IANA timezone identifier.
    pub timezone: Option<String>,
    /// Display units (`"metric"` or `"imperial"`).
    #[schema(value_type = Option<String>)]
    pub units: Option<Units>,
    /// Date of birth (`YYYY-MM-DD`), or explicit `null` to clear.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub date_of_birth: Option<Option<NaiveDate>>,
    /// Height in centimeters (`100..=250`), or explicit `null` to clear.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub height_cm: Option<Option<i32>>,
    /// Biological sex enum, or explicit `null` to clear.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[schema(value_type = Option<Option<String>>)]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub sex: Option<Option<BiologicalSex>>,
    /// Primary sport categories.
    #[schema(value_type = Option<Vec<String>>)]
    pub primary_sports: Option<Vec<SportCategory>>,
}

/// Sync schedule fields flattened into [`UserSettingsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SyncScheduleSettingsDto {
    /// Morning sync local time (`HH:MM`).
    pub morning_sync_time: String,
    /// Evening sync local time (`HH:MM`).
    pub evening_sync_time: String,
    /// Whether automatic cron sync runs for this user.
    pub auto_sync_enabled: bool,
    /// Garmin Personal API region (`"global"` or `"china"`).
    pub garmin_region: String,
}

/// User application settings response for `GET`/`PATCH /api/v1/auth/settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserSettingsResponse {
    /// Sync schedule settings flattened at the top level for wire compatibility.
    #[serde(flatten)]
    pub sync: SyncScheduleSettingsDto,
    /// Preferred LLM provider (`"auto"`, `"gemini"`, or `"openrouter"`).
    pub llm_provider_preference: String,
    /// Optional explicit LLM model override.
    pub llm_model: Option<String>,
    /// UI theme (`"light"`, `"dark"`, or `"system"`).
    pub theme_preference: String,
    /// Coach tone (`"pragmatic_alpine"`, `"data_driven"`, or `"encouraging"`).
    pub coach_persona: String,
    /// Recovery sensitivity (`"conservative"`, `"balanced"`, or `"aggressive"`).
    pub recovery_sensitivity: String,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

impl From<&UserSettings> for UserSettingsResponse {
    fn from(s: &UserSettings) -> Self {
        Self {
            sync: SyncScheduleSettingsDto {
                morning_sync_time: s.morning_sync_time.clone(),
                evening_sync_time: s.evening_sync_time.clone(),
                auto_sync_enabled: s.auto_sync_enabled,
                garmin_region: s.garmin_region.as_str().to_owned(),
            },
            llm_provider_preference: enum_to_wire(&s.llm_provider_preference),
            llm_model: s.llm_model.clone(),
            theme_preference: enum_to_wire(&s.theme_preference),
            coach_persona: enum_to_wire(&s.coach_persona),
            recovery_sensitivity: enum_to_wire(&s.recovery_sensitivity),
            updated_at: s.updated_at,
        }
    }
}

/// Partial update request payload for `PATCH /api/v1/auth/settings`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct UpdateSettingsRequest {
    /// Morning sync time (`HH:MM`).
    pub morning_sync_time: Option<String>,
    /// Evening sync time (`HH:MM`).
    pub evening_sync_time: Option<String>,
    /// Automatic scheduled sync flag.
    pub auto_sync_enabled: Option<bool>,
    /// Garmin Personal API region (`"global"` or `"china"`).
    #[schema(value_type = Option<String>)]
    pub garmin_region: Option<GarminRegion>,
    /// Preferred LLM provider.
    #[schema(value_type = Option<String>)]
    pub llm_provider_preference: Option<LlmProviderPreference>,
    /// Optional explicit LLM model override, or explicit `null` to clear.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub llm_model: Option<Option<String>>,
    /// Theme preference.
    #[schema(value_type = Option<String>)]
    pub theme_preference: Option<ThemePreference>,
    /// Coach persona.
    #[schema(value_type = Option<String>)]
    pub coach_persona: Option<CoachPersona>,
    /// Recovery sensitivity.
    #[schema(value_type = Option<String>)]
    pub recovery_sensitivity: Option<RecoverySensitivity>,
}

/// Response payload for `GET`/`PUT /api/v1/auth/toggles`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserTogglesResponse {
    /// Boolean map keyed by canonical sport name.
    pub sports: BTreeMap<String, bool>,
    /// Boolean map keyed by canonical metric name.
    pub metrics: BTreeMap<String, bool>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

impl From<&UserToggles> for UserTogglesResponse {
    fn from(t: &UserToggles) -> Self {
        let sports = SportCategory::ALL
            .into_iter()
            .map(|k| (k.as_str().to_owned(), t.sports.is_enabled(k)))
            .collect();
        let metrics = MetricToggleKey::ALL
            .into_iter()
            .map(|k| (k.as_str().to_owned(), t.metrics.is_enabled(k)))
            .collect();
        Self {
            sports,
            metrics,
            updated_at: t.updated_at,
        }
    }
}

/// Full replacement request payload for `PUT /api/v1/auth/toggles`.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct UpdateTogglesRequest {
    /// Full sport toggle boolean map.
    #[schema(value_type = BTreeMap<String, bool>)]
    pub sports: BTreeMap<SportCategory, bool>,
    /// Full metric toggle boolean map.
    #[schema(value_type = BTreeMap<String, bool>)]
    pub metrics: BTreeMap<MetricToggleKey, bool>,
}

impl UpdateTogglesRequest {
    /// Converts validated wire maps into domain [`SportToggles`] and [`MetricToggles`].
    #[must_use]
    pub fn into_domain(self) -> (SportToggles, MetricToggles) {
        (
            SportToggles::from_map(&self.sports),
            MetricToggles::from_map(&self.metrics),
        )
    }
}

/// Read-only masked BYOK provider slot metadata returned by `/api/v1/auth/api-keys`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ApiKeyStatusResponse {
    /// Provider slot identifier.
    pub provider: String,
    /// Whether an encrypted key is stored.
    pub configured: bool,
    /// Last 4 characters of the trimmed key (display hint only).
    pub masked_suffix: Option<String>,
    /// Optional user-assigned label.
    pub label: Option<String>,
    /// Optional Garmin region (`"global"` or `"china"`).
    pub region: Option<String>,
    /// Last update timestamp (UTC).
    pub updated_at: Option<DateTime<Utc>>,
}

impl ApiKeyStatusResponse {
    /// Builds an unconfigured response slot for `provider`.
    #[must_use]
    pub fn unconfigured(provider: ProviderId) -> Self {
        Self {
            provider: provider.as_str().to_owned(),
            configured: false,
            masked_suffix: None,
            label: None,
            region: None,
            updated_at: None,
        }
    }
}

impl From<&SecretMetadata> for ApiKeyStatusResponse {
    fn from(meta: &SecretMetadata) -> Self {
        Self {
            provider: meta.provider.as_str().to_owned(),
            configured: meta.configured,
            masked_suffix: meta.masked_suffix.clone(),
            label: meta.label.clone(),
            region: meta.region.map(|r| r.as_str().to_owned()),
            updated_at: meta.updated_at,
        }
    }
}

/// Response wrapper returning all 4 BYOK slots in deterministic order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ApiKeysListResponse {
    /// Exactly 4 provider slots: `garmin_personal_api`, `typesafe_jev`, `gemini`, `openrouter`.
    pub keys: Vec<ApiKeyStatusResponse>,
}

/// Write-only request body for `PUT /api/v1/auth/api-keys/{provider}`.
///
/// Implements a custom [`fmt::Debug`] that redacts `api_key` so plaintext secrets never reach logs.
#[derive(Clone, Deserialize, Validate, ToSchema)]
pub struct UpsertApiKeyRequest {
    /// Plaintext secret value (trimmed length `12..=4096`, no ASCII control characters).
    pub api_key: String,
    /// Optional display label (`1..=60` chars).
    pub label: Option<String>,
    /// Optional Garmin region (`"global"` or `"china"`, used for `garmin_personal_api` only).
    #[schema(value_type = Option<String>)]
    pub region: Option<GarminRegion>,
}

impl fmt::Debug for UpsertApiKeyRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpsertApiKeyRequest")
            .field("api_key", &"[REDACTED]")
            .field("label", &self.label)
            .field("region", &self.region)
            .finish()
    }
}

/// Response returned by `POST /api/v1/auth/api-keys/{provider}/verify`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct VerifyApiKeyResponse {
    /// Provider slot identifier.
    pub provider: String,
    /// Whether verification succeeded.
    pub valid: bool,
    /// Timestamp when verification completed (UTC).
    pub checked_at: DateTime<Utc>,
    /// Execution mode (`"mock"` or `"live"`).
    pub mode: String,
    /// Human-readable verification summary.
    pub message: String,
}

fn enum_to_wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Helper used by `handler.rs` to map domain [`AuthMode`] cleanly for `/auth/config`.
#[must_use]
pub const fn auth_mode_wire(mode: AuthMode) -> &'static str {
    match mode {
        AuthMode::Firebase => "firebase",
        AuthMode::DevBypass => "dev_bypass",
    }
}

#[cfg(test)]
#[path = "models_test.rs"]
mod tests;
