//! User, profile, settings, toggles, and non-secret BYOK metadata domain types.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::enums::{
    AllowlistStatus, AuthMode, BiologicalSex, CoachPersona, GarminRegion, LlmProviderPreference,
    ProviderId, ProviderStatus, RecoverySensitivity, SportCategory, ThemePreference, Units,
};
use crate::ids::UserId;

/// Canonical horizon presets (inclusive days) for optional historical backfill.
pub const BACKFILL_HORIZON_PRESETS: [u32; 5] = [42, 90, 365, 1095, 1825];

/// Lifecycle status of an athlete's optional progressive multi-year backfill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum BackfillStatus {
    /// No multi-year backfill requested beyond the default 42-day initial sync.
    Idle,
    /// Backfill backlog exists and frontend chaining / cron assist may advance it.
    InProgress,
    /// User paused backfill; cursor and progress counters remain intact.
    Paused,
    /// Historical data down to `backfill_target_date` has been synced.
    Completed,
    /// User cancelled backfill; cursor is cleared and cron assist is disabled.
    Cancelled,
}

impl BackfillStatus {
    /// Returns the lowercase `snake_case` wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::InProgress => "in_progress",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Optional progressive multi-year backfill progress persisted on `/users/{uid}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = BackfillStateDto))]
pub struct BackfillState {
    /// Selected lookback preset (`42`, `90`, `365`, `1095`, or `1825`).
    pub horizon_days: u32,
    /// Current backfill lifecycle status.
    pub status: BackfillStatus,
    /// Oldest inclusive local calendar date targeted by this backfill.
    pub backfill_target_date: NaiveDate,
    /// Inclusive end date of the next historical chunk to ingest (`None` when complete/cancelled/idle).
    pub backfill_cursor_date: Option<NaiveDate>,
    /// Whether scheduled cron ticks may chip away 1 safe 30-day chunk when `InProgress`.
    pub background_assist: bool,
    /// Count of historical chunks completed since the current backfill sequence started.
    pub chunks_completed: u32,
    /// Estimated total historical chunks required for the selected horizon.
    pub chunks_total: u32,
    /// Cumulative activities upserted by historical backfill chunks.
    pub activities_imported: u64,
    /// Cumulative wellness days upserted by historical backfill chunks.
    pub wellness_days_imported: u64,
    /// Earliest local calendar date covered by completed historical or baseline sync.
    pub earliest_synced_date: Option<NaiveDate>,
    /// UTC timestamp of the last state transition or chunk advancement.
    pub updated_at: DateTime<Utc>,
}

/// Athlete profile fields editable from `PATCH /api/v1/auth/profile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Human-readable display name.
    pub display_name: String,
    /// Optional avatar URL.
    pub photo_url: Option<String>,
    /// Valid IANA timezone string (e.g., `"America/Denver"`).
    pub timezone: String,
    /// Display unit preference.
    pub units: Units,
    /// Optional date of birth.
    pub date_of_birth: Option<NaiveDate>,
    /// Optional height in centimeters (`100..=250`).
    pub height_cm: Option<i32>,
    /// Optional biological sex.
    pub sex: Option<BiologicalSex>,
    /// Primary disciplines selected by the athlete.
    pub primary_sports: Vec<SportCategory>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            display_name: "Switchback Athlete".to_owned(),
            photo_url: None,
            timezone: "UTC".to_owned(),
            units: Units::Metric,
            date_of_birth: None,
            height_cm: None,
            sex: None,
            primary_sports: vec![
                SportCategory::Running,
                SportCategory::Cycling,
                SportCategory::Swimming,
            ],
        }
    }
}

/// Sync scheduling metadata stored on the user document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncCadence {
    /// Local `HH:MM` sync times (default `["04:00", "20:00"]`).
    pub times_local: Vec<String>,
    /// Historical backfill window in days (`1..=365`).
    pub backfill_days: i32,
    /// Whether FIT archives are automatically parsed during sync.
    pub auto_fit_parse: bool,
}

impl Default for SyncCadence {
    fn default() -> Self {
        Self {
            times_local: vec!["04:00".to_owned(), "20:00".to_owned()],
            backfill_days: 90,
            auto_fit_parse: true,
        }
    }
}

/// User application settings returned by `/api/v1/auth/settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserSettings {
    /// Morning sync time (`HH:MM` in user TZ).
    pub morning_sync_time: String,
    /// Evening sync time (`HH:MM` in user TZ).
    pub evening_sync_time: String,
    /// Whether scheduled cron syncs run for this user.
    pub auto_sync_enabled: bool,
    /// Garmin Personal API regional endpoint selector.
    pub garmin_region: GarminRegion,
    /// Preferred Layer 3 LLM provider.
    pub llm_provider_preference: LlmProviderPreference,
    /// Optional explicit model ID override.
    pub llm_model: Option<String>,
    /// UI theme preference.
    pub theme_preference: ThemePreference,
    /// Coaching tone preset.
    pub coach_persona: CoachPersona,
    /// Recovery adaptation sensitivity.
    pub recovery_sensitivity: RecoverySensitivity,
    /// Timestamp when settings were last updated.
    pub updated_at: DateTime<Utc>,
}

impl UserSettings {
    /// Constructs default user settings stamped at `now`.
    #[must_use]
    pub fn default_at(now: DateTime<Utc>) -> Self {
        Self {
            morning_sync_time: "04:00".to_owned(),
            evening_sync_time: "20:00".to_owned(),
            auto_sync_enabled: true,
            garmin_region: GarminRegion::Global,
            llm_provider_preference: LlmProviderPreference::Auto,
            llm_model: None,
            theme_preference: ThemePreference::Light,
            coach_persona: CoachPersona::PragmaticAlpine,
            recovery_sensitivity: RecoverySensitivity::Balanced,
            updated_at: now,
        }
    }
}

/// Wellness and telemetry metric toggle keys exposed on `/api/v1/auth/toggles`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricToggleKey {
    /// Sleep duration and stages.
    Sleep,
    /// Heart rate variability.
    Hrv,
    /// Resting heart rate (accepts legacy DB alias `"rhr"`).
    #[serde(alias = "rhr")]
    RestingHr,
    /// Body Battery energy reserve.
    BodyBattery,
    /// Daily stress level.
    Stress,
    /// Blood oxygen saturation (`SpO2`).
    Spo2,
    /// Estimated VO2 max.
    Vo2Max,
    /// Heart rate training zones.
    HrZones,
    /// Body weight tracking.
    Weight,
    /// Strength session load/volume.
    StrengthLoad,
    /// Daily step count.
    Steps,
    /// Daily hydration intake.
    Hydration,
}

impl MetricToggleKey {
    /// All canonical metric toggle keys in deterministic API order.
    pub const ALL: [Self; 12] = [
        Self::Sleep,
        Self::Hrv,
        Self::RestingHr,
        Self::BodyBattery,
        Self::Stress,
        Self::Spo2,
        Self::Vo2Max,
        Self::HrZones,
        Self::Weight,
        Self::StrengthLoad,
        Self::Steps,
        Self::Hydration,
    ];

    /// Returns the lowercase `snake_case` wire key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sleep => "sleep",
            Self::Hrv => "hrv",
            Self::RestingHr => "resting_hr",
            Self::BodyBattery => "body_battery",
            Self::Stress => "stress",
            Self::Spo2 => "spo2",
            Self::Vo2Max => "vo2_max",
            Self::HrZones => "hr_zones",
            Self::Weight => "weight",
            Self::StrengthLoad => "strength_load",
            Self::Steps => "steps",
            Self::Hydration => "hydration",
        }
    }

    /// Returns the default enabled state for a new user.
    #[must_use]
    pub const fn default_enabled(self) -> bool {
        !matches!(self, Self::Steps | Self::Hydration)
    }
}

/// Boolean visibility toggles for each canonical sport category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SportToggles(BTreeMap<SportCategory, bool>);

impl Default for SportToggles {
    fn default() -> Self {
        let mut map = BTreeMap::new();
        for sport in SportCategory::ALL {
            map.insert(sport, true);
        }
        Self(map)
    }
}

impl SportToggles {
    /// Constructs a [`SportToggles`] map filling missing sports with `false`.
    #[must_use]
    pub fn from_map(input: &BTreeMap<SportCategory, bool>) -> Self {
        let mut map = BTreeMap::new();
        for sport in SportCategory::ALL {
            map.insert(sport, input.get(&sport).copied().unwrap_or(false));
        }
        Self(map)
    }

    /// Returns the underlying map keyed by [`SportCategory`].
    #[must_use]
    pub const fn as_map(&self) -> &BTreeMap<SportCategory, bool> {
        &self.0
    }

    /// Returns whether `sport` is enabled.
    #[must_use]
    pub fn is_enabled(&self, sport: SportCategory) -> bool {
        self.0.get(&sport).copied().unwrap_or(false)
    }

    /// Converts the enabled toggles into a deterministic list of sport keys.
    #[must_use]
    pub fn enabled_keys(&self) -> Vec<String> {
        SportCategory::ALL
            .into_iter()
            .filter(|sport| self.is_enabled(*sport))
            .map(|sport| sport.as_str().to_owned())
            .collect()
    }

    /// Reconstructs toggles from a list of enabled sport keys.
    #[must_use]
    pub fn from_enabled_keys(keys: &[String]) -> Self {
        let mut map = BTreeMap::new();
        for sport in SportCategory::ALL {
            let enabled = keys.iter().any(|item| item == sport.as_str());
            map.insert(sport, enabled);
        }
        Self(map)
    }
}

/// Boolean visibility toggles for tracked wellness and performance metrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MetricToggles(BTreeMap<MetricToggleKey, bool>);

impl Default for MetricToggles {
    fn default() -> Self {
        let mut map = BTreeMap::new();
        for metric in MetricToggleKey::ALL {
            map.insert(metric, metric.default_enabled());
        }
        Self(map)
    }
}

impl MetricToggles {
    /// Constructs a [`MetricToggles`] map filling missing metrics with `false`.
    #[must_use]
    pub fn from_map(input: &BTreeMap<MetricToggleKey, bool>) -> Self {
        let mut map = BTreeMap::new();
        for metric in MetricToggleKey::ALL {
            map.insert(metric, input.get(&metric).copied().unwrap_or(false));
        }
        Self(map)
    }

    /// Returns the underlying map keyed by [`MetricToggleKey`].
    #[must_use]
    pub const fn as_map(&self) -> &BTreeMap<MetricToggleKey, bool> {
        &self.0
    }

    /// Returns whether `metric` is enabled.
    #[must_use]
    pub fn is_enabled(&self, metric: MetricToggleKey) -> bool {
        self.0.get(&metric).copied().unwrap_or(false)
    }

    /// Converts enabled toggles into a deterministic list of metric keys.
    #[must_use]
    pub fn enabled_keys(&self) -> Vec<String> {
        MetricToggleKey::ALL
            .into_iter()
            .filter(|metric| self.is_enabled(*metric))
            .map(|metric| metric.as_str().to_owned())
            .collect()
    }

    /// Reconstructs toggles from stored metric keys (accepting `"rhr"` alias for `"resting_hr"`).
    #[must_use]
    pub fn from_enabled_keys(keys: &[String]) -> Self {
        let mut map = BTreeMap::new();
        for metric in MetricToggleKey::ALL {
            let enabled = keys.iter().any(|item| {
                item == metric.as_str() || (metric == MetricToggleKey::RestingHr && item == "rhr")
            });
            map.insert(metric, enabled);
        }
        Self(map)
    }
}

/// Complete sport and metric toggle configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserToggles {
    /// Sport category visibility flags.
    pub sports: SportToggles,
    /// Metric visibility flags.
    pub metrics: MetricToggles,
    /// Timestamp when toggles were last updated.
    pub updated_at: DateTime<Utc>,
}

impl UserToggles {
    /// Constructs default toggles stamped at `now`.
    #[must_use]
    pub fn default_at(now: DateTime<Utc>) -> Self {
        Self {
            sports: SportToggles::default(),
            metrics: MetricToggles::default(),
            updated_at: now,
        }
    }
}

/// Non-secret BYOK provider status mirror stored on `users/{uid}.providers`.
///
/// Never stores plaintext keys, ciphertexts, wrapped DEKs, nonces, or key hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretMetadata {
    /// Provider slot identifier.
    pub provider: ProviderId,
    /// Whether a secret is currently stored for this slot.
    pub configured: bool,
    /// Last 4 characters of the trimmed key (display hint only).
    pub masked_suffix: Option<String>,
    /// Optional user-assigned label.
    pub label: Option<String>,
    /// Optional Garmin region (`global` or `china`).
    pub region: Option<GarminRegion>,
    /// Optional model override for LLM providers.
    pub model_override: Option<String>,
    /// Operational slot status.
    pub status: ProviderStatus,
    /// Last sanitized error code, if any.
    pub last_error_code: Option<String>,
    /// Last update timestamp (when configured or modified).
    pub updated_at: Option<DateTime<Utc>>,
}

impl SecretMetadata {
    /// Builds an unconfigured metadata slot for `provider`.
    #[must_use]
    pub const fn unconfigured(provider: ProviderId) -> Self {
        Self {
            provider,
            configured: false,
            masked_suffix: None,
            label: None,
            region: None,
            model_override: None,
            status: ProviderStatus::Unconfigured,
            last_error_code: None,
            updated_at: None,
        }
    }
}

/// Canonical Switchback user aggregate stored at `/users/{uid}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    /// Authenticated tenant identifier.
    pub uid: UserId,
    /// Lowercased, trimmed verified email address.
    pub email: String,
    /// Server-mirrored allowlist status.
    pub allowlist_status: AllowlistStatus,
    /// Active auth mode that issued the current user session.
    pub auth_mode: AuthMode,
    /// Editable athlete profile.
    pub profile: Profile,
    /// User application settings.
    pub settings: UserSettings,
    /// Sport and metric visibility toggles.
    pub toggles: UserToggles,
    /// Non-secret BYOK metadata keyed by provider.
    pub providers: BTreeMap<ProviderId, SecretMetadata>,
    /// Optional progressive multi-year backfill state (backward-compatible absent field).
    #[serde(default)]
    pub backfill: Option<BackfillState>,
    /// Last completed/attempted cron sync timestamp.
    pub last_cron_sync_at: Option<DateTime<Utc>>,
    /// Last local hour slot synced by cron (`YYYY-MM-DDTHH`).
    pub last_cron_slot: Option<String>,
    /// Account creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl User {
    /// Creates a new user record with canonical defaults.
    #[must_use]
    pub fn new_with_defaults(
        uid: UserId,
        email: &str,
        display_name: String,
        auth_mode: AuthMode,
        now: DateTime<Utc>,
    ) -> Self {
        let mut providers = BTreeMap::new();
        for provider in ProviderId::ALL {
            providers.insert(provider, SecretMetadata::unconfigured(provider));
        }
        Self {
            uid,
            email: email.trim().to_ascii_lowercase(),
            allowlist_status: AllowlistStatus::Allowed,
            auth_mode,
            profile: Profile {
                display_name,
                ..Profile::default()
            },
            settings: UserSettings::default_at(now),
            toggles: UserToggles::default_at(now),
            providers,
            backfill: None,
            last_cron_sync_at: None,
            last_cron_slot: None,
            created_at: now,
            updated_at: now,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_metric_toggles_accepts_rhr_alias_from_storage() {
        let keys = vec!["sleep".to_owned(), "rhr".to_owned(), "hrv".to_owned()];
        let toggles = MetricToggles::from_enabled_keys(&keys);
        assert!(toggles.is_enabled(MetricToggleKey::Sleep));
        assert!(toggles.is_enabled(MetricToggleKey::RestingHr));
        assert!(toggles.is_enabled(MetricToggleKey::Hrv));
        assert!(!toggles.is_enabled(MetricToggleKey::Steps));
    }

    #[test]
    fn test_metric_toggles_defaults_disable_steps_and_hydration() {
        let toggles = MetricToggles::default();
        assert!(toggles.is_enabled(MetricToggleKey::Sleep));
        assert!(!toggles.is_enabled(MetricToggleKey::Steps));
        assert!(!toggles.is_enabled(MetricToggleKey::Hydration));
    }

    #[test]
    fn test_user_defaults_populate_all_four_provider_slots() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 4, 0, 0).unwrap();
        let user = User::new_with_defaults(
            UserId::new("dev-athlete-001").unwrap(),
            "Athlete@Switchback.Local",
            "Alex Mercer".to_owned(),
            AuthMode::DevBypass,
            now,
        );

        assert_eq!(user.email, "athlete@switchback.local");
        assert_eq!(user.providers.len(), 4);
        assert!(user.providers.values().all(|slot| !slot.configured));
        assert!(user.backfill.is_none());
    }

    #[test]
    fn test_backfill_horizon_presets_match_contract() {
        assert_eq!(BACKFILL_HORIZON_PRESETS, [42, 90, 365, 1095, 1825]);
    }

    #[test]
    fn test_backfill_status_serializes_snake_case() {
        let cases = [
            (BackfillStatus::Idle, "\"idle\""),
            (BackfillStatus::InProgress, "\"in_progress\""),
            (BackfillStatus::Paused, "\"paused\""),
            (BackfillStatus::Completed, "\"completed\""),
            (BackfillStatus::Cancelled, "\"cancelled\""),
        ];
        for (status, expected_json) in cases {
            let encoded = serde_json::to_string(&status).unwrap();
            assert_eq!(encoded, expected_json);
            let decoded: BackfillStatus = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, status);
        }
    }

    #[test]
    fn test_user_backfill_serde_round_trip_and_absent_defaults_none() {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();
        let target = NaiveDate::from_ymd_opt(2024, 1, 3).unwrap();
        let cursor = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap();
        let earliest = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();

        let mut user = User::new_with_defaults(
            UserId::new("athlete-backfill-001").unwrap(),
            "athlete@switchback.local",
            "Alex Mercer".to_owned(),
            AuthMode::Firebase,
            now,
        );
        user.backfill = Some(BackfillState {
            horizon_days: 1095,
            status: BackfillStatus::InProgress,
            backfill_target_date: target,
            backfill_cursor_date: Some(cursor),
            background_assist: true,
            chunks_completed: 2,
            chunks_total: 18,
            activities_imported: 140,
            wellness_days_imported: 120,
            earliest_synced_date: Some(earliest),
            updated_at: now,
        });

        let encoded = serde_json::to_string(&user).unwrap();
        let decoded: User = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, user);

        let mut legacy_value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
        legacy_value.as_object_mut().unwrap().remove("backfill");
        let legacy_user: User = serde_json::from_value(legacy_value).unwrap();
        assert!(legacy_user.backfill.is_none());
    }
}
