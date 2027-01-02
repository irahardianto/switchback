//! Garmin Connect Personal API HTTP client implementing [`HealthDataProvider`].
//!
//! Covers all 23 verified read-only endpoints from `.agentwork/scout-tech.md` §2:
//! - Configurable `base_url` with strict SSRF validation (HTTPS required outside explicit
//!   loopback test mode; blocks metadata, RFC 1918, CGNAT, link-local, and IPv4-mapped IPv6).
//! - Automatic redirects disabled (`reqwest::redirect::Policy::none()`).
//! - Bounded request timeouts and streaming response body-size limits (`10 MiB` JSON,
//!   `25 MiB` FIT ZIP).
//! - Automatic 28-day chunking for stress/steps and 31-day chunking for sleep summaries,
//!   body battery, and hydration.
//! - Empty `200`/`204` bodies treated as `None` / empty collections rather than parse errors.
//! - Single force-refresh JWT retry on HTTP `401` and `Retry-After` parsing on HTTP `429`.
//! - Structured `tracing` spans recording operation, HTTP status, and latency without ever
//!   logging API keys, JWTs, or `Authorization` headers.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode};
use serde::de::DeserializeOwned;
use switchback_domain::{Activity, Clock, DailyWellness, GarminRegion, HrZone, ProviderId};
use tracing::Instrument;
use url::Url;
use zeroize::Zeroizing;

use crate::error::ProviderError;
use crate::garmin::auth::{
    GarminJwtCache, elapsed_ms, parse_retry_after, read_bounded_bytes, read_error_snippet,
    sanitize_transport_error,
};
use crate::garmin::dto::{
    GarminActivityDetailDto, GarminActivitySearchResponse, GarminActivityTypeDto,
    GarminActivityWorkoutDto, GarminBodyBatteryDayDto, GarminDailyHrDto, GarminDailySummariesV2Dto,
    GarminDailySummaryV2ItemDto, GarminFitnessAgeDto, GarminHrZoneDto, GarminHrvDayDto,
    GarminHrvRangeDto, GarminHrvSummaryItemDto, GarminHydrationDayDto, GarminListResponse,
    GarminProfileSettingsDto, GarminSleepDayDto, GarminSpo2Dto, GarminStepsDayDto,
    GarminStressDayDto, GarminVo2MaxDayDto, GarminWeightGoalDto, GarminWeightRangeDto,
    GarminWellnessActivityDto,
};
pub use crate::garmin::ssrf::validate_base_url;
use crate::traits::{
    ActivityDetail, ActivitySearchQuery, ActivityTypeInfo, ActivityWorkoutSummary,
    HealthDataProvider, ProviderBiometrics, ProviderCredentials, ProviderFactory,
    ProviderProfileSettings,
};

/// Default outbound HTTP timeout for Garmin Personal API requests (20 seconds).
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Maximum permitted JSON response body size (10 MiB).
pub const MAX_JSON_BODY_BYTES: usize = 10 * 1024 * 1024;

/// Maximum permitted FIT ZIP archive download size (25 MiB).
pub const MAX_FIT_ZIP_BODY_BYTES: usize = 25 * 1024 * 1024;

/// Maximum inclusive days per request for daily stress and steps endpoints.
pub const MAX_STRESS_STEPS_CHUNK_DAYS: i64 = 28;

/// Maximum inclusive days per request for sleep summaries, body battery, and hydration.
pub const MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS: i64 = 31;

/// Maximum inclusive span accepted in a single `sync_wellness` invocation.
pub const MAX_SYNC_SPAN_DAYS: i64 = 365;

const FIT_ACCEPT_HEADER: &str =
    "application/zip, application/x-zip-compressed, application/octet-stream";

// All 23 verified Garmin Connect Personal API route paths (read-only GET).
const PATH_PROFILE_SETTINGS: &str = "/userprofile-service/userprofile/settings";
const PATH_SLEEP_DAY: &str = "/sleep-service/sleep/dailySleep";
const PATH_SLEEP_SUMMARIES: &str = "/sleep-service/sleep/dailySleepSummariesByDate";
const PATH_HRV_DAY: &str = "/hrv-service/hrv";
const PATH_HRV_DAILY: &str = "/hrv-service/hrv/daily";
const PATH_BODY_BATTERY: &str = "/wellness-service/wellness/bodyBattery/reports/daily";
const PATH_STRESS_DAILY: &str = "/usersummary-service/stats/stress/daily";
const PATH_STEPS_DAILY: &str = "/usersummary-service/stats/steps/daily";
const PATH_HYDRATION_DAILY: &str = "/usersummary-service/stats/hydration/daily";
const PATH_DAILY_HR: &str = "/wellness-service/wellness/dailyHeartRate";
const PATH_SPO2_DAY: &str = "/wellness-service/wellness/daily/spo2acclimation";
const PATH_DAILY_SUMMARIES_V2: &str = "/usersummary-service/v2/dailysummaries";
const PATH_WEIGHT_RANGE: &str = "/weight-service/weight/range";
const PATH_WEIGHT_GOAL: &str = "/goal-service/goal/user/effective/weightgoal";
const PATH_VO2_MAX: &str = "/metrics-service/metrics/maxmet/daily";
const PATH_FITNESS_AGE: &str = "/fitnessage-service/fitnessage/v2";
const PATH_HR_ZONES_V2: &str = "/biometric-service/heartRateZones/v2";
const PATH_WELLNESS_ACTIVITIES: &str = "/wellnessactivity-service/activity/summary/range";
const PATH_ACTIVITY_TYPES: &str = "/activity-service/activity/activityTypes/simple";
const PATH_ACTIVITY_SEARCH: &str = "/activitylist-service/activities/search/activities";
const PATH_ACTIVITY_DETAIL: &str = "/activity-service/activity";
const PATH_ACTIVITY_FIT_DOWNLOAD: &str = "/download-service/files/activity";

/// Configuration for [`GarminPersonalApiClient`] and [`GarminProviderFactory`].
#[derive(Debug, Clone)]
pub struct GarminClientConfig {
    /// Explicit base URL override (if `None`, derived from [`GarminRegion::api_base_url`]).
    pub base_url: Option<String>,
    /// Explicitly allow `http://127.0.0.1`, `http://[::1]`, or `http://localhost` for local tests.
    ///
    /// Must remain `false` in staging and production environments.
    pub allow_loopback_http: bool,
    /// Per-request HTTP timeout.
    pub timeout: Duration,
    /// Maximum byte size accepted for JSON responses.
    pub max_json_bytes: usize,
    /// Maximum byte size accepted for FIT ZIP downloads.
    pub max_fit_zip_bytes: usize,
}

impl Default for GarminClientConfig {
    fn default() -> Self {
        Self {
            base_url: None,
            allow_loopback_http: false,
            timeout: DEFAULT_REQUEST_TIMEOUT,
            max_json_bytes: MAX_JSON_BODY_BYTES,
            max_fit_zip_bytes: MAX_FIT_ZIP_BODY_BYTES,
        }
    }
}

/// Splits an inclusive date range into contiguous windows of at most `max_inclusive_days` days.
///
/// # Errors
/// Returns [`ProviderError::InvalidDateRange`] if `start_date > end_date` or
/// [`ProviderError::InvalidConfig`] if `max_inclusive_days < 1`.
pub fn chunk_date_range(
    start_date: NaiveDate,
    end_date: NaiveDate,
    max_inclusive_days: i64,
) -> Result<Vec<(NaiveDate, NaiveDate)>, ProviderError> {
    ensure_valid_range(start_date, end_date)?;
    if max_inclusive_days < 1 {
        return Err(ProviderError::InvalidConfig {
            reason: "max_inclusive_days must be at least 1".to_owned(),
        });
    }
    let step = chrono::Duration::days(max_inclusive_days - 1);
    let mut chunks = Vec::new();
    let mut cursor = start_date;
    while cursor <= end_date {
        let chunk_end = (cursor + step).min(end_date);
        chunks.push((cursor, chunk_end));
        match chunk_end.succ_opt() {
            Some(next) => cursor = next,
            None => break,
        }
    }
    Ok(chunks)
}

/// Factory that creates per-user [`GarminPersonalApiClient`] instances sharing one clock.
pub struct GarminProviderFactory {
    clock: Arc<dyn Clock>,
    config: GarminClientConfig,
}

impl GarminProviderFactory {
    /// Creates a new factory with shared `clock` and server-controlled `config`.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, config: GarminClientConfig) -> Self {
        Self { clock, config }
    }
}

impl ProviderFactory for GarminProviderFactory {
    fn create_provider(
        &self,
        credentials: ProviderCredentials,
    ) -> Result<Arc<dyn HealthDataProvider>, ProviderError> {
        let mut cfg = self.config.clone();
        if let Some(override_url) = credentials.base_url_override() {
            cfg.base_url = Some(override_url.to_owned());
        }
        let client = GarminPersonalApiClient::new(
            credentials.api_key(),
            credentials.region(),
            &cfg,
            Arc::clone(&self.clock),
        )?;
        Ok(Arc::new(client) as Arc<dyn HealthDataProvider>)
    }
}

/// Production Garmin Connect Personal API REST client.
pub struct GarminPersonalApiClient {
    http: Client,
    base_url: String,
    auth: GarminJwtCache,
    pub(super) clock: Arc<dyn Clock>,
    max_json_bytes: usize,
    max_fit_zip_bytes: usize,
}

impl std::fmt::Debug for GarminPersonalApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GarminPersonalApiClient")
            .field("base_url", &self.base_url)
            .field("auth", &self.auth)
            .field("max_json_bytes", &self.max_json_bytes)
            .field("max_fit_zip_bytes", &self.max_fit_zip_bytes)
            .finish_non_exhaustive()
    }
}

struct ChunkListSpec<'a> {
    endpoint: &'static str,
    base_path: &'static str,
    max_days: i64,
    query: &'a [(&'a str, String)],
}

struct RequestTarget<'a> {
    endpoint: &'static str,
    url: &'a Url,
    accept: &'a str,
    limit_bytes: usize,
}

impl GarminPersonalApiClient {
    /// Constructs a validated client with redirects disabled and strict SSRF checks.
    ///
    /// # Errors
    /// Returns [`ProviderError::SsrfRejected`] if the base URL violates SSRF policy or
    /// [`ProviderError::InvalidConfig`] if limits/timeouts/token are invalid.
    pub fn new(
        personal_api_token: &str,
        region: GarminRegion,
        config: &GarminClientConfig,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, ProviderError> {
        if config.timeout.is_zero() {
            return Err(ProviderError::InvalidConfig {
                reason: "request timeout must be greater than zero".to_owned(),
            });
        }
        if config.max_json_bytes == 0 || config.max_fit_zip_bytes == 0 {
            return Err(ProviderError::InvalidConfig {
                reason: "response body size limits must be greater than zero".to_owned(),
            });
        }
        let raw_base = config
            .base_url
            .as_deref()
            .unwrap_or_else(|| region.api_base_url());
        let base_url = validate_base_url(raw_base, config.allow_loopback_http)?;
        let http = Client::builder()
            .timeout(config.timeout)
            .redirect(Policy::none())
            .build()
            .map_err(|err| ProviderError::InvalidConfig {
                reason: format!(
                    "failed to construct HTTP client: {}",
                    sanitize_transport_error(&err)
                ),
            })?;
        let auth = GarminJwtCache::new(
            http.clone(),
            &base_url,
            personal_api_token,
            Arc::clone(&clock),
        )?;
        Ok(Self {
            http,
            base_url,
            auth,
            clock,
            max_json_bytes: config.max_json_bytes,
            max_fit_zip_bytes: config.max_fit_zip_bytes,
        })
    }

    fn build_url(&self, path: &str, query: &[(&str, String)]) -> Result<Url, ProviderError> {
        let mut url = Url::parse(&format!("{}{path}", self.base_url)).map_err(|_| {
            ProviderError::InvalidConfig {
                reason: format!("invalid Garmin route path '{path}'"),
            }
        })?;
        if !query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in query {
                pairs.append_pair(key, value);
            }
        }
        Ok(url)
    }

    async fn send_authed_get(
        &self,
        endpoint: &'static str,
        url: &Url,
        accept: &str,
        limit_bytes: usize,
    ) -> Result<(StatusCode, Vec<u8>), ProviderError> {
        let target = RequestTarget {
            endpoint,
            url,
            accept,
            limit_bytes,
        };
        let mut token = self.auth.get_token().await?;
        for attempt in 0_u8..2 {
            let result = self.send_once(&target, &token).await;
            match result {
                Err(ProviderError::Unauthorized { .. }) if attempt == 0 => {
                    tracing::debug!(
                        operation = endpoint,
                        "retrying Garmin request once after JWT refresh on HTTP 401"
                    );
                    token = self.auth.refresh_after_unauthorized(&token).await?;
                }
                other => return other,
            }
        }
        Err(ProviderError::Unauthorized {
            message: format!("Garmin endpoint '{endpoint}' rejected refreshed token"),
        })
    }

    async fn send_once(
        &self,
        target: &RequestTarget<'_>,
        jwt: &Zeroizing<String>,
    ) -> Result<(StatusCode, Vec<u8>), ProviderError> {
        let span = tracing::info_span!(
            "garmin_api_request",
            operation = target.endpoint,
            status = tracing::field::Empty,
            latency_ms = tracing::field::Empty,
        );
        let req_span = span.clone();
        async move {
            let started = Instant::now();
            let auth_header = build_bearer_header(jwt)?;
            let response = self
                .http
                .get(target.url.clone())
                .header(AUTHORIZATION, auth_header)
                .header(ACCEPT, target.accept)
                .send()
                .await
                .map_err(|err| ProviderError::Transport {
                    message: sanitize_transport_error(&err),
                })?;

            let status = response.status();
            let latency_ms = elapsed_ms(started);
            req_span.record("status", status.as_u16());
            req_span.record("latency_ms", latency_ms);

            if !status.is_success() {
                return Err(classify_http_error(
                    target.endpoint,
                    status,
                    response,
                    self.clock.now_utc(),
                    latency_ms,
                )
                .await);
            }
            if status == StatusCode::NO_CONTENT {
                return Ok((status, Vec::new()));
            }
            let bytes = read_bounded_bytes(response, target.limit_bytes, target.endpoint).await?;
            tracing::debug!(
                operation = target.endpoint,
                status = status.as_u16(),
                latency_ms,
                bytes = bytes.len(),
                "Garmin request succeeded"
            );
            Ok((status, bytes))
        }
        .instrument(span)
        .await
    }

    async fn get_json_optional<T: DeserializeOwned>(
        &self,
        endpoint: &'static str,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<Option<T>, ProviderError> {
        let url = self.build_url(path, query)?;
        let (status, bytes) = self
            .send_authed_get(endpoint, &url, "application/json", self.max_json_bytes)
            .await?;
        if status == StatusCode::NO_CONTENT || is_blank_bytes(&bytes) {
            return Ok(None);
        }
        serde_json::from_slice::<Option<T>>(&bytes).map_err(|err| {
            let shape = describe_json_shape(&bytes);
            tracing::warn!(
                operation = endpoint,
                bytes = bytes.len(),
                shape = %shape,
                error = %err,
                "Garmin JSON decode failed"
            );
            ProviderError::Decode {
                endpoint: endpoint.to_owned(),
                message: format!("invalid JSON payload: {err}"),
            }
        })
    }

    async fn get_json_list<T: DeserializeOwned>(
        &self,
        endpoint: &'static str,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<Vec<T>, ProviderError> {
        let list: Option<GarminListResponse<T>> =
            self.get_json_optional(endpoint, path, query).await?;
        Ok(list.map_or_else(Vec::new, |envelope| envelope.items))
    }

    async fn fetch_chunked_query_list<T: DeserializeOwned>(
        &self,
        spec: ChunkListSpec<'_>,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<T>, ProviderError> {
        let chunks = chunk_date_range(start_date, end_date, spec.max_days)?;
        let mut all = Vec::new();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let mut query = vec![
                ("startDate", start.to_string()),
                ("endDate", end.to_string()),
            ];
            query.extend_from_slice(spec.query);
            let res: Result<Vec<T>, ProviderError> = self
                .get_json_list(spec.endpoint, spec.base_path, &query)
                .await;
            if let Some(items) = tracker.record(spec.endpoint, res)? {
                all.extend(items);
            }
        }
        tracker.finish_or_err(all)
    }

    async fn fetch_chunked_path_list<T: DeserializeOwned>(
        &self,
        spec: ChunkListSpec<'_>,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<T>, ProviderError> {
        let chunks = chunk_date_range(start_date, end_date, spec.max_days)?;
        let mut all = Vec::new();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let path = format!("{}/{start}/{end}", spec.base_path);
            let res: Result<Vec<T>, ProviderError> =
                self.get_json_list(spec.endpoint, &path, spec.query).await;
            if let Some(items) = tracker.record(spec.endpoint, res)? {
                all.extend(items);
            }
        }
        tracker.finish_or_err(all)
    }

    // -------------------------------------------------------------------------
    // All 23 verified Garmin Connect Personal API endpoints
    // -------------------------------------------------------------------------

    /// 1. `GET /userprofile-service/userprofile/settings`
    ///
    /// # Errors
    /// Returns [`ProviderError`] on HTTP or JSON decode failures.
    pub async fn fetch_profile_settings(
        &self,
    ) -> Result<Option<ProviderProfileSettings>, ProviderError> {
        let dto: Option<GarminProfileSettingsDto> = self
            .get_json_optional("profile_settings", PATH_PROFILE_SETTINGS, &[])
            .await?;
        Ok(dto.map(ProviderProfileSettings::from))
    }

    /// 2. `GET /sleep-service/sleep/dailySleep?date={YYYY-MM-DD}`
    ///
    /// # Errors
    /// Returns [`ProviderError`] on HTTP or JSON decode failures.
    pub async fn fetch_daily_sleep(
        &self,
        date: NaiveDate,
    ) -> Result<Option<GarminSleepDayDto>, ProviderError> {
        self.get_json_optional("daily_sleep", PATH_SLEEP_DAY, &[("date", date.to_string())])
            .await
    }

    /// 3. `GET /sleep-service/sleep/dailySleepSummariesByDate` (auto-chunked to `<= 31` days).
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the date range is invalid or upstream requests fail.
    pub async fn fetch_sleep_summaries(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<GarminSleepDayDto>, ProviderError> {
        let spec = ChunkListSpec {
            endpoint: "sleep_summaries",
            base_path: PATH_SLEEP_SUMMARIES,
            max_days: MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS,
            query: &[],
        };
        self.fetch_chunked_query_list(spec, start_date, end_date)
            .await
    }

    /// 4. `GET /hrv-service/hrv/{calendarDate}`
    ///
    /// # Errors
    /// Returns [`ProviderError`] on HTTP or JSON decode failures.
    pub async fn fetch_hrv_day(
        &self,
        date: NaiveDate,
    ) -> Result<Option<GarminHrvDayDto>, ProviderError> {
        let path = format!("{PATH_HRV_DAY}/{date}");
        self.get_json_optional("hrv_day", &path, &[]).await
    }

    /// 5. `GET /hrv-service/hrv/daily/{startDate}/{endDate}` (auto-chunked to `<= 28` days).
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_hrv_summaries(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Option<GarminHrvRangeDto>, ProviderError> {
        let chunks = chunk_date_range(start_date, end_date, MAX_STRESS_STEPS_CHUNK_DAYS)?;
        let mut summaries: Vec<GarminHrvSummaryItemDto> = Vec::new();
        let mut has_any = false;
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let path = format!("{PATH_HRV_DAILY}/{start}/{end}");
            let res: Result<Option<GarminListResponse<GarminHrvSummaryItemDto>>, ProviderError> =
                self.get_json_optional("hrv_summaries", &path, &[]).await;
            if let Some(Some(page)) = tracker.record("hrv_summaries", res)? {
                has_any = true;
                summaries.extend(page.items);
            }
        }
        let value = has_any.then(|| GarminHrvRangeDto {
            hrv_summaries: summaries,
            extra: BTreeMap::new(),
        });
        tracker.finish_or_err(value)
    }

    /// 6. `GET /wellness-service/wellness/bodyBattery/reports/daily` (auto-chunked to `<= 31` days).
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_body_battery(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<GarminBodyBatteryDayDto>, ProviderError> {
        let spec = ChunkListSpec {
            endpoint: "body_battery",
            base_path: PATH_BODY_BATTERY,
            max_days: MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS,
            query: &[],
        };
        self.fetch_chunked_query_list(spec, start_date, end_date)
            .await
    }

    /// 7. `GET /usersummary-service/stats/stress/daily/{startDate}/{endDate}` (chunked to `<= 28` days).
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_daily_stress(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<GarminStressDayDto>, ProviderError> {
        let spec = ChunkListSpec {
            endpoint: "daily_stress",
            base_path: PATH_STRESS_DAILY,
            max_days: MAX_STRESS_STEPS_CHUNK_DAYS,
            query: &[],
        };
        self.fetch_chunked_path_list(spec, start_date, end_date)
            .await
    }

    /// 8. `GET /usersummary-service/stats/steps/daily/{startDate}/{endDate}` (chunked to `<= 28` days).
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_daily_steps(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<GarminStepsDayDto>, ProviderError> {
        let spec = ChunkListSpec {
            endpoint: "daily_steps",
            base_path: PATH_STEPS_DAILY,
            max_days: MAX_STRESS_STEPS_CHUNK_DAYS,
            query: &[],
        };
        self.fetch_chunked_path_list(spec, start_date, end_date)
            .await
    }

    /// 9. `GET /usersummary-service/stats/hydration/daily/{startDate}/{endDate}` (chunked to `<= 31` days).
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_daily_hydration(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<GarminHydrationDayDto>, ProviderError> {
        let spec = ChunkListSpec {
            endpoint: "daily_hydration",
            base_path: PATH_HYDRATION_DAILY,
            max_days: MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS,
            query: &[],
        };
        self.fetch_chunked_path_list(spec, start_date, end_date)
            .await
    }

    /// 10. `GET /wellness-service/wellness/dailyHeartRate?date={YYYY-MM-DD}`
    ///
    /// # Errors
    /// Returns [`ProviderError`] on HTTP or JSON decode failures.
    pub async fn fetch_daily_heart_rate(
        &self,
        date: NaiveDate,
    ) -> Result<Option<GarminDailyHrDto>, ProviderError> {
        self.get_json_optional(
            "daily_heart_rate",
            PATH_DAILY_HR,
            &[("date", date.to_string())],
        )
        .await
    }

    /// 11. `GET /wellness-service/wellness/daily/spo2acclimation/{calendarDate}`
    ///
    /// # Errors
    /// Returns [`ProviderError`] on HTTP or JSON decode failures.
    pub async fn fetch_spo2(
        &self,
        date: NaiveDate,
    ) -> Result<Option<GarminSpo2Dto>, ProviderError> {
        let path = format!("{PATH_SPO2_DAY}/{date}");
        self.get_json_optional("spo2_day", &path, &[]).await
    }

    /// 12. `GET /usersummary-service/v2/dailysummaries?startDate={...}&endDate={...}` (auto-chunked to `<= 28` days).
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_daily_summaries_v2(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<GarminDailySummariesV2Dto, ProviderError> {
        let spec = ChunkListSpec {
            endpoint: "daily_summaries_v2",
            base_path: PATH_DAILY_SUMMARIES_V2,
            max_days: MAX_STRESS_STEPS_CHUNK_DAYS,
            query: &[],
        };
        let items: Vec<GarminDailySummaryV2ItemDto> = self
            .fetch_chunked_query_list(spec, start_date, end_date)
            .await?;
        Ok(GarminDailySummariesV2Dto {
            data: items,
            extra: BTreeMap::new(),
        })
    }

    /// 13. `GET /weight-service/weight/range/{startDate}/{endDate}?includeAll=true` (auto-chunked to `<= 28` days).
    ///
    /// Weights are reported in **grams** by Garmin; use [`GarminWeightRangeDto::daily_weights_kg`]
    /// or [`crate::garmin::dto::grams_to_kg`] to convert to kilograms.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_weight_range(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Option<GarminWeightRangeDto>, ProviderError> {
        let chunks = chunk_date_range(start_date, end_date, MAX_STRESS_STEPS_CHUNK_DAYS)?;
        let mut combined: Option<GarminWeightRangeDto> = None;
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let path = format!("{PATH_WEIGHT_RANGE}/{start}/{end}");
            let res = self
                .get_json_optional::<GarminWeightRangeDto>(
                    "weight_range",
                    &path,
                    &[("includeAll", "true".to_owned())],
                )
                .await;
            if let Some(Some(page)) = tracker.record("weight_range", res)? {
                merge_weight_page(&mut combined, page);
            }
        }
        tracker.finish_or_err(combined)
    }

    /// 14. `GET /goal-service/goal/user/effective/weightgoal/{startDate}/{endDate}`
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_weight_goals(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<GarminWeightGoalDto>, ProviderError> {
        ensure_valid_range(start_date, end_date)?;
        let path = format!("{PATH_WEIGHT_GOAL}/{start_date}/{end_date}");
        let raw: Option<serde_json::Value> =
            self.get_json_optional("weight_goals", &path, &[]).await?;
        Ok(decode_weight_goals(raw))
    }

    /// 15. `GET /metrics-service/metrics/maxmet/daily/{startDate}/{endDate}` (auto-chunked to `<= 28` days).
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_vo2_max(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        sports: &[&str],
    ) -> Result<Vec<GarminVo2MaxDayDto>, ProviderError> {
        let query: Vec<(&str, String)> = sports
            .iter()
            .map(|sport| ("sport", (*sport).to_owned()))
            .collect();
        let spec = ChunkListSpec {
            endpoint: "vo2_max",
            base_path: PATH_VO2_MAX,
            max_days: MAX_STRESS_STEPS_CHUNK_DAYS,
            query: &query,
        };
        self.fetch_chunked_path_list(spec, start_date, end_date)
            .await
    }

    /// 16. `GET /fitnessage-service/fitnessage/v2/{calendarDate}`
    ///
    /// # Errors
    /// Returns [`ProviderError`] on HTTP or JSON decode failures.
    pub async fn fetch_fitness_age(
        &self,
        date: NaiveDate,
    ) -> Result<Option<GarminFitnessAgeDto>, ProviderError> {
        let path = format!("{PATH_FITNESS_AGE}/{date}");
        self.get_json_optional("fitness_age", &path, &[]).await
    }

    /// 17. `GET /biometric-service/heartRateZones/v2`
    ///
    /// # Errors
    /// Returns [`ProviderError`] on HTTP or JSON decode failures.
    pub async fn fetch_hr_zones_v2(&self) -> Result<Vec<GarminHrZoneDto>, ProviderError> {
        self.get_json_list("hr_zones_v2", PATH_HR_ZONES_V2, &[])
            .await
    }

    /// 18. `GET /wellnessactivity-service/activity/summary/range/{startDate}/{endDate}`
    ///
    /// # Errors
    /// Returns [`ProviderError`] if the range is invalid or upstream requests fail.
    pub async fn fetch_wellness_activities(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<GarminWellnessActivityDto>, ProviderError> {
        ensure_valid_range(start_date, end_date)?;
        let path = format!("{PATH_WELLNESS_ACTIVITIES}/{start_date}/{end_date}");
        self.get_json_list("wellness_activities", &path, &[]).await
    }

    /// 19. `GET /activity-service/activity/activityTypes/simple`
    ///
    /// # Errors
    /// Returns [`ProviderError`] on HTTP or JSON decode failures.
    pub async fn fetch_activity_types(&self) -> Result<Vec<ActivityTypeInfo>, ProviderError> {
        let items: Vec<GarminActivityTypeDto> = self
            .get_json_list("activity_types", PATH_ACTIVITY_TYPES, &[])
            .await?;
        Ok(items
            .into_iter()
            .filter_map(Option::<ActivityTypeInfo>::from)
            .collect())
    }

    /// 22. `GET /activity-service/activity/{activityId}/workouts`
    ///
    /// # Errors
    /// Returns [`ProviderError`] if `activity_id` is invalid or upstream requests fail.
    pub async fn fetch_activity_workouts(
        &self,
        activity_id: &str,
    ) -> Result<Vec<ActivityWorkoutSummary>, ProviderError> {
        let numeric_id = parse_positive_activity_id(activity_id)?;
        let path = format!("{PATH_ACTIVITY_DETAIL}/{numeric_id}/workouts");
        let items: Vec<GarminActivityWorkoutDto> =
            self.get_json_list("activity_workouts", &path, &[]).await?;
        Ok(items
            .into_iter()
            .map(ActivityWorkoutSummary::from)
            .collect())
    }
}

#[async_trait]
impl HealthDataProvider for GarminPersonalApiClient {
    fn provider_id(&self) -> ProviderId {
        ProviderId::GarminPersonalApi
    }

    async fn verify_connection(&self) -> Result<(), ProviderError> {
        let _ = self.fetch_profile_settings().await?;
        Ok(())
    }

    async fn sync_wellness(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<DailyWellness>, ProviderError> {
        ensure_valid_range(start_date, end_date)?;
        let span_days = (end_date - start_date).num_days() + 1;
        if span_days > MAX_SYNC_SPAN_DAYS {
            return Err(ProviderError::InvalidDateRange {
                start_date,
                end_date,
                reason: format!("sync span exceeds maximum of {MAX_SYNC_SPAN_DAYS} days"),
            });
        }
        self.fetch_and_merge_wellness(start_date, end_date).await
    }

    async fn fetch_biometrics(
        &self,
        as_of_date: NaiveDate,
    ) -> Result<ProviderBiometrics, ProviderError> {
        let lookback_start = as_of_date - chrono::Duration::days(30);
        let mut tracker = SubEndpointTracker::default();
        let hr_zones_raw = tracker
            .record("hr_zones_v2", self.fetch_hr_zones_v2().await)?
            .unwrap_or_default();
        let weights = tracker
            .record(
                "weight_range",
                self.fetch_weight_range(lookback_start, as_of_date).await,
            )?
            .flatten();
        let goals = tracker
            .record(
                "weight_goals",
                self.fetch_weight_goals(lookback_start, as_of_date).await,
            )?
            .unwrap_or_default();
        let vo2 = tracker
            .record(
                "vo2_max",
                self.fetch_vo2_max(lookback_start, as_of_date, &["RUNNING", "CYCLING"])
                    .await,
            )?
            .unwrap_or_default();
        let (vo2_max_running, vo2_max_cycling) = extract_latest_vo2(&vo2);
        let fitness_age = tracker
            .record("fitness_age", self.fetch_fitness_age(as_of_date).await)?
            .flatten()
            .and_then(|dto| dto.fitness_age);

        tracker.finish_or_err(ProviderBiometrics {
            as_of_date,
            weight_kg: weights
                .as_ref()
                .and_then(GarminWeightRangeDto::latest_weight_kg),
            weight_goal_kg: goals.last().and_then(GarminWeightGoalDto::goal_weight_kg),
            vo2_max_running,
            vo2_max_cycling,
            fitness_age,
            hr_zones: select_primary_hr_zones(&hr_zones_raw),
        })
    }

    /// 20. `GET /activitylist-service/activities/search/activities`
    async fn search_activities(
        &self,
        query: &ActivitySearchQuery,
    ) -> Result<Vec<Activity>, ProviderError> {
        if let (Some(start), Some(end)) = (query.start_date, query.end_date) {
            ensure_valid_range(start, end)?;
        }
        let params = build_activity_search_params(query);
        let response: Option<GarminActivitySearchResponse> = self
            .get_json_optional("activity_search", PATH_ACTIVITY_SEARCH, &params)
            .await?;
        let now = self.clock.now_utc();
        Ok(response
            .map(GarminActivitySearchResponse::into_items)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|dto| dto.into_domain(now))
            .collect())
    }

    /// 21. `GET /activity-service/activity/{activityId}` (+ workouts from endpoint 22).
    async fn fetch_activity_detail(
        &self,
        activity_id: &str,
    ) -> Result<ActivityDetail, ProviderError> {
        let numeric_id = parse_positive_activity_id(activity_id)?;
        let path = format!("{PATH_ACTIVITY_DETAIL}/{numeric_id}");
        let detail: GarminActivityDetailDto = self
            .get_json_optional("activity_detail", &path, &[])
            .await?
            .ok_or_else(|| ProviderError::NotFound {
                resource: format!("activity '{numeric_id}'"),
            })?;
        let workouts = self.fetch_activity_workouts(activity_id).await?;
        detail
            .into_detail(workouts, self.clock.now_utc())
            .ok_or_else(|| ProviderError::Decode {
                endpoint: "activity_detail".to_owned(),
                message: "activity detail payload missing valid positive activityId".to_owned(),
            })
    }

    /// 23. `GET /download-service/files/activity/{activityId}`
    async fn download_activity_fit_zip(&self, activity_id: &str) -> Result<Vec<u8>, ProviderError> {
        let numeric_id = parse_positive_activity_id(activity_id)?;
        let path = format!("{PATH_ACTIVITY_FIT_DOWNLOAD}/{numeric_id}");
        let url = self.build_url(&path, &[])?;
        let (status, bytes) = self
            .send_authed_get(
                "activity_fit_zip",
                &url,
                FIT_ACCEPT_HEADER,
                self.max_fit_zip_bytes,
            )
            .await?;
        if status == StatusCode::NO_CONTENT || bytes.is_empty() {
            return Err(ProviderError::NotFound {
                resource: format!("FIT ZIP for activity '{numeric_id}'"),
            });
        }
        Ok(bytes)
    }
}

fn build_bearer_header(jwt: &Zeroizing<String>) -> Result<HeaderValue, ProviderError> {
    let auth_raw = Zeroizing::new(format!("Bearer {}", jwt.as_str()));
    let mut auth_header =
        HeaderValue::from_str(&auth_raw).map_err(|_| ProviderError::InvalidConfig {
            reason: "exchanged JWT is not valid HTTP header text".to_owned(),
        })?;
    auth_header.set_sensitive(true);
    Ok(auth_header)
}

async fn classify_http_error(
    endpoint: &'static str,
    status: StatusCode,
    response: reqwest::Response,
    now: DateTime<Utc>,
    latency_ms: u64,
) -> ProviderError {
    if status.is_redirection() {
        return reject_redirect(endpoint, status, latency_ms);
    }
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ProviderError::Unauthorized {
            message: format!("Garmin endpoint '{endpoint}' returned HTTP {status}"),
        },
        StatusCode::NOT_FOUND => ProviderError::NotFound {
            resource: endpoint.to_owned(),
        },
        StatusCode::TOO_MANY_REQUESTS => handle_rate_limit(endpoint, &response, now, latency_ms),
        _ => handle_upstream_error(endpoint, status, response, latency_ms).await,
    }
}

fn reject_redirect(endpoint: &'static str, status: StatusCode, latency_ms: u64) -> ProviderError {
    tracing::warn!(
        operation = endpoint,
        status = status.as_u16(),
        latency_ms,
        "rejected Garmin redirect"
    );
    ProviderError::SsrfRejected {
        reason: format!("endpoint '{endpoint}' returned disallowed redirect {status}"),
    }
}

fn handle_rate_limit(
    endpoint: &'static str,
    response: &reqwest::Response,
    now: DateTime<Utc>,
    latency_ms: u64,
) -> ProviderError {
    let retry_after_secs = parse_retry_after(response.headers(), now);
    tracing::warn!(
        operation = endpoint,
        status = 429,
        latency_ms,
        retry_after_secs = ?retry_after_secs,
        "Garmin rate limit hit"
    );
    ProviderError::RateLimited { retry_after_secs }
}

async fn handle_upstream_error(
    endpoint: &'static str,
    status: StatusCode,
    response: reqwest::Response,
    latency_ms: u64,
) -> ProviderError {
    let snippet = read_error_snippet(response).await;
    tracing::warn!(
        operation = endpoint,
        status = status.as_u16(),
        latency_ms,
        "Garmin upstream error"
    );
    tracing::debug!(
        operation = endpoint,
        status = status.as_u16(),
        snippet = %snippet,
        "Garmin upstream error body"
    );
    ProviderError::UpstreamStatus {
        status: status.as_u16(),
        endpoint: endpoint.to_owned(),
        body_snippet: String::new(),
    }
}

fn merge_weight_page(combined: &mut Option<GarminWeightRangeDto>, page: GarminWeightRangeDto) {
    match combined {
        Some(acc) => {
            acc.daily_weight_summaries
                .extend(page.daily_weight_summaries);
            acc.date_weight_list.extend(page.date_weight_list);
            if page.total_average.is_some() {
                acc.total_average = page.total_average;
            }
        }
        None => *combined = Some(page),
    }
}

fn build_activity_search_params(query: &ActivitySearchQuery) -> Vec<(&'static str, String)> {
    let mut params = vec![
        ("start", query.start.to_string()),
        ("limit", query.limit.clamp(1, 50).to_string()),
    ];
    if let Some(start) = query.start_date {
        params.push(("startDate", start.to_string()));
    }
    if let Some(end) = query.end_date {
        params.push(("endDate", end.to_string()));
    }
    if let Some(ref activity_type) = query.activity_type {
        params.push(("activityType", activity_type.clone()));
    }
    if let Some(ref sub_type) = query.activity_sub_type {
        params.push(("activitySubType", sub_type.clone()));
    }
    params
}

fn ensure_valid_range(start_date: NaiveDate, end_date: NaiveDate) -> Result<(), ProviderError> {
    if start_date > end_date {
        return Err(ProviderError::InvalidDateRange {
            start_date,
            end_date,
            reason: "start_date must not be after end_date".to_owned(),
        });
    }
    Ok(())
}

fn parse_positive_activity_id(raw: &str) -> Result<i64, ProviderError> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("garmin_personal_api__")
        .unwrap_or(trimmed);
    let parsed = stripped
        .parse::<i64>()
        .map_err(|_| ProviderError::InvalidConfig {
            reason: "Garmin activity_id must be a positive integer".to_owned(),
        })?;
    if parsed <= 0 {
        return Err(ProviderError::InvalidConfig {
            reason: "Garmin activity_id must be strictly greater than zero".to_owned(),
        });
    }
    Ok(parsed)
}

fn is_blank_bytes(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_whitespace)
}

/// Classifies whether an error from an individual Garmin sub-endpoint or chunk must
/// abort the entire sync immediately (fail closed) vs. be logged and skipped.
const fn is_fatal_sub_endpoint_error(err: &ProviderError) -> bool {
    matches!(
        err,
        ProviderError::Unauthorized { .. }
            | ProviderError::RateLimited { .. }
            | ProviderError::SsrfRejected { .. }
            | ProviderError::InvalidConfig { .. }
            | ProviderError::InvalidDateRange { .. }
            | ProviderError::Transport { .. }
    )
}

/// Tracks partial outcomes across multiple Garmin sub-endpoints or date chunks so
/// a single quirky auxiliary endpoint never aborts the whole sync while a total
/// outage (zero successes) still fails loudly.
#[derive(Default)]
pub(super) struct SubEndpointTracker {
    succeeded: usize,
    last_non_fatal: Option<ProviderError>,
}

impl SubEndpointTracker {
    pub(super) fn record<T>(
        &mut self,
        endpoint: &'static str,
        result: Result<T, ProviderError>,
    ) -> Result<Option<T>, ProviderError> {
        match result {
            Ok(value) => {
                self.succeeded += 1;
                Ok(Some(value))
            }
            Err(err) if is_fatal_sub_endpoint_error(&err) => Err(err),
            Err(err) => {
                tracing::warn!(
                    operation = endpoint,
                    error = %err,
                    "skipping non-fatal Garmin sub-endpoint failure"
                );
                self.last_non_fatal = Some(err);
                Ok(None)
            }
        }
    }

    pub(super) fn finish_or_err<T>(self, value: T) -> Result<T, ProviderError> {
        if self.succeeded == 0
            && let Some(err) = self.last_non_fatal
        {
            return Err(err);
        }
        Ok(value)
    }
}

/// Produces a PII-free structural summary of a raw response payload for decode diagnostics.
fn describe_json_shape(bytes: &[u8]) -> String {
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(serde_json::Value::Null) => "null".to_owned(),
        Ok(serde_json::Value::Bool(_)) => "bool".to_owned(),
        Ok(serde_json::Value::Number(_)) => "number".to_owned(),
        Ok(serde_json::Value::String(_)) => "string".to_owned(),
        Ok(serde_json::Value::Array(arr)) => {
            let first_kind = arr.first().map_or("empty", |v| match v {
                serde_json::Value::Null => "null",
                serde_json::Value::Bool(_) => "bool",
                serde_json::Value::Number(_) => "number",
                serde_json::Value::String(_) => "string",
                serde_json::Value::Array(_) => "array",
                serde_json::Value::Object(_) => "object",
            });
            format!("array(len={},first={first_kind})", arr.len())
        }
        Ok(serde_json::Value::Object(map)) => {
            let keys: Vec<&str> = map.keys().take(12).map(String::as_str).collect();
            format!("object(len={},keys=[{}])", map.len(), keys.join(","))
        }
        Err(_) => "non-json".to_owned(),
    }
}

fn decode_weight_goals(raw: Option<serde_json::Value>) -> Vec<GarminWeightGoalDto> {
    let Some(value) = raw else {
        return Vec::new();
    };
    match value {
        serde_json::Value::Array(_) => serde_json::from_value(value).unwrap_or_default(),
        serde_json::Value::Object(ref map) => {
            if let Some(goals) = map.get("weightGoals").cloned() {
                serde_json::from_value(goals).unwrap_or_default()
            } else {
                serde_json::from_value::<GarminWeightGoalDto>(value)
                    .ok()
                    .into_iter()
                    .collect()
            }
        }
        _ => Vec::new(),
    }
}

fn select_primary_hr_zones(dtos: &[GarminHrZoneDto]) -> Vec<HrZone> {
    let chosen = dtos
        .iter()
        .find(|z| {
            z.sport
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case("DEFAULT"))
        })
        .or_else(|| dtos.first());
    chosen.map(GarminHrZoneDto::to_hr_zones).unwrap_or_default()
}

fn extract_latest_vo2(items: &[GarminVo2MaxDayDto]) -> (Option<f64>, Option<f64>) {
    let mut running = None;
    let mut cycling = None;
    for item in items {
        let (r, c) = item.values();
        if r.is_some() {
            running = r;
        }
        if c.is_some() {
            cycling = c;
        }
    }
    (running, cycling)
}

#[cfg(test)]
#[path = "client_test.rs"]
mod tests;
