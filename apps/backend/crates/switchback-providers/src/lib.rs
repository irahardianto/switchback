//! Switchback health data provider adapters.
//!
//! Exposes the object-safe [`HealthDataProvider`] and [`ProviderFactory`] traits,
//! the Garmin Connect Personal API REST adapter (`garmin`), and the deterministic
//! [`MockHealthDataProvider`] (`mock`) for local development and tests.

pub mod error;
pub mod garmin;
pub mod mock;
mod mock_fit;
pub mod traits;

pub use error::ProviderError;
pub use garmin::{
    DEFAULT_REQUEST_TIMEOUT, GarminClientConfig, GarminJwtCache, GarminPersonalApiClient,
    GarminProviderFactory, JWT_REFRESH_WINDOW_SECS, MAX_FIT_ZIP_BODY_BYTES, MAX_JSON_BODY_BYTES,
    MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS, MAX_STRESS_STEPS_CHUNK_DAYS, chunk_date_range,
    validate_base_url,
};
pub use mock::{MockHealthDataProvider, MockOperation, MockProviderFactory};
pub use traits::{
    ActivityDetail, ActivitySearchQuery, ActivityTypeInfo, ActivityWorkoutSummary,
    HealthDataProvider, ProviderBiometrics, ProviderCredentials, ProviderFactory,
    ProviderProfileSettings,
};
