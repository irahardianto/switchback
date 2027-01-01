//! Provider abstraction traits and provider-agnostic transfer types.
//!
//! Uses `#[async_trait]` so `switchback-server` can hold `Arc<dyn HealthDataProvider>`
//! and switch cleanly between live Garmin Connect Personal API and mock adapters.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use switchback_domain::{Activity, DailyWellness, GarminRegion, HrZone, ProviderId};
use zeroize::Zeroizing;

use crate::error::ProviderError;

/// Per-user credentials and server-controlled endpoint configuration for building a provider.
///
/// The secret `api_key` is zeroized on drop and redacted from `Debug` output.
pub struct ProviderCredentials {
    /// Decrypted provider token (e.g., Garmin `personalApiToken`).
    api_key: Zeroizing<String>,
    /// Regional Garmin Connect endpoint selector.
    region: GarminRegion,
    /// Optional server-configured base URL override (never sourced from end-user requests).
    base_url_override: Option<String>,
}

impl ProviderCredentials {
    /// Constructs credentials wrapping `api_key` inside [`Zeroizing`].
    #[must_use]
    pub fn new(api_key: impl Into<String>, region: GarminRegion) -> Self {
        Self {
            api_key: Zeroizing::new(api_key.into()),
            region,
            base_url_override: None,
        }
    }

    /// Applies a server-controlled base URL override (for example, local loopback contract tests).
    #[must_use]
    pub fn with_base_url_override(mut self, base_url: impl Into<String>) -> Self {
        self.base_url_override = Some(base_url.into());
        self
    }

    /// Borrows the decrypted API key.
    #[must_use]
    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// Returns the selected [`GarminRegion`].
    #[must_use]
    pub const fn region(&self) -> GarminRegion {
        self.region
    }

    /// Returns the optional server-configured base URL override.
    #[must_use]
    pub fn base_url_override(&self) -> Option<&str> {
        self.base_url_override.as_deref()
    }
}

impl fmt::Debug for ProviderCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderCredentials")
            .field("api_key", &"[REDACTED]")
            .field("region", &self.region)
            .field("base_url_override", &self.base_url_override)
            .finish()
    }
}

/// Filter and pagination parameters for searching upstream activities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivitySearchQuery {
    /// Optional inclusive start calendar date filter.
    pub start_date: Option<NaiveDate>,
    /// Optional inclusive end calendar date filter.
    pub end_date: Option<NaiveDate>,
    /// Zero-based pagination offset.
    pub start: u32,
    /// Page size (`1..=50` recommended for Garmin Personal API).
    pub limit: u32,
    /// Optional upstream activity type filter (e.g., `"running"`).
    pub activity_type: Option<String>,
    /// Optional upstream activity sub-type filter (e.g., `"trail_running"`).
    pub activity_sub_type: Option<String>,
}

impl Default for ActivitySearchQuery {
    fn default() -> Self {
        Self {
            start_date: None,
            end_date: None,
            start: 0,
            limit: 20,
            activity_type: None,
            activity_sub_type: None,
        }
    }
}

/// User profile settings returned by the provider (used for connectivity verification and defaults).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProviderProfileSettings {
    /// User display name if supplied.
    pub display_name: Option<String>,
    /// Preferred measurement system string if supplied.
    pub measurement_system: Option<String>,
    /// Preferred timezone identifier if supplied.
    pub timezone: Option<String>,
    /// First day of week preference if supplied.
    pub first_day_of_week: Option<String>,
}

/// Provider-reported biometrics, HR zones, weight, VO2 max, and fitness age snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderBiometrics {
    /// Effective date for the biometrics snapshot.
    pub as_of_date: NaiveDate,
    /// Latest body weight in kilograms (converted from grams when required).
    pub weight_kg: Option<f64>,
    /// Active weight goal in kilograms, if configured.
    pub weight_goal_kg: Option<f64>,
    /// Running VO2 max estimate.
    pub vo2_max_running: Option<f64>,
    /// Cycling VO2 max estimate.
    pub vo2_max_cycling: Option<f64>,
    /// Estimated fitness age in years.
    pub fitness_age: Option<f64>,
    /// Heart rate training zones reported by the provider.
    pub hr_zones: Vec<HrZone>,
}

/// Reference entry describing a provider-supported activity type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityTypeInfo {
    /// Numeric provider type identifier, if present.
    pub type_id: Option<i64>,
    /// Provider type key (e.g., `"trail_running"`).
    pub type_key: String,
    /// Optional parent type identifier.
    pub parent_type_id: Option<i64>,
}

/// Summary of a structured workout attached to a completed activity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityWorkoutSummary {
    /// Numeric workout identifier, if present.
    pub workout_id: Option<i64>,
    /// Workout title.
    pub name: Option<String>,
    /// Optional workout description or notes.
    pub description: Option<String>,
    /// Optional sport type key.
    pub sport_type: Option<String>,
}

/// Full activity detail returned by [`HealthDataProvider::fetch_activity_detail`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityDetail {
    /// Canonical normalized activity record.
    pub activity: Activity,
    /// Optional activity description/notes from the provider.
    pub description: Option<String>,
    /// Aerobic training effect (`0.0..=5.0`), if reported.
    pub aerobic_te: Option<f64>,
    /// Anaerobic training effect (`0.0..=5.0`), if reported.
    pub anaerobic_te: Option<f64>,
    /// Structured workouts linked to the activity.
    pub workouts: Vec<ActivityWorkoutSummary>,
}

/// Object-safe async abstraction over external wearable / health data providers.
#[async_trait]
pub trait HealthDataProvider: Send + Sync {
    /// Returns the canonical [`ProviderId`] implemented by this adapter.
    fn provider_id(&self) -> ProviderId;

    /// Verifies that credentials and upstream connectivity are valid.
    ///
    /// # Errors
    /// Returns [`ProviderError`] on authentication, network, or upstream failures.
    async fn verify_connection(&self) -> Result<(), ProviderError>;

    /// Fetches normalized daily wellness records for the inclusive range `start_date..=end_date`.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the date range is invalid or upstream requests fail.
    async fn sync_wellness(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<DailyWellness>, ProviderError>;

    /// Fetches HR zones, latest weight/goal, VO2 max, and fitness age as of `as_of_date`.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if upstream biometric endpoints fail.
    async fn fetch_biometrics(
        &self,
        as_of_date: NaiveDate,
    ) -> Result<ProviderBiometrics, ProviderError>;

    /// Searches normalized activities matching `query`.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the query is invalid or upstream search fails.
    async fn search_activities(
        &self,
        query: &ActivitySearchQuery,
    ) -> Result<Vec<Activity>, ProviderError>;

    /// Fetches detailed metrics and linked workouts for a single activity.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the identifier is invalid, missing, or upstream fails.
    async fn fetch_activity_detail(
        &self,
        activity_id: &str,
    ) -> Result<ActivityDetail, ProviderError>;

    /// Downloads the raw FIT ZIP archive bytes for a single activity.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the identifier is invalid, missing, too large, or upstream fails.
    async fn download_activity_fit_zip(&self, activity_id: &str) -> Result<Vec<u8>, ProviderError>;
}

/// Factory that constructs a per-user [`HealthDataProvider`] from decrypted BYOK credentials.
pub trait ProviderFactory: Send + Sync {
    /// Builds a provider instance configured for `credentials`.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if credentials or base URL configuration are invalid.
    fn create_provider(
        &self,
        credentials: ProviderCredentials,
    ) -> Result<Arc<dyn HealthDataProvider>, ProviderError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_provider_credentials_debug_redacts_api_key() {
        let creds =
            ProviderCredentials::new("super-secret-garmin-token-12345", GarminRegion::China)
                .with_base_url_override("http://127.0.0.1:9999");

        let rendered = format!("{creds:?}");
        assert!(!rendered.contains("super-secret-garmin-token-12345"));
        assert!(rendered.contains("[REDACTED]"));
        assert_eq!(creds.region(), GarminRegion::China);
        assert_eq!(creds.base_url_override(), Some("http://127.0.0.1:9999"));
        assert_eq!(creds.api_key(), "super-secret-garmin-token-12345");
    }
}
