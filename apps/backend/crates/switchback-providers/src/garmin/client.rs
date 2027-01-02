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
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode};
use serde::de::DeserializeOwned;
use switchback_domain::{
    Activity, Clock, DailyWellness, GarminRegion, HrZone, ProviderId, Vo2MaxSummary,
};
use tracing::Instrument;
use url::{Host, Url};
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
    GarminWellnessActivityDto, parse_garmin_date,
};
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

/// Validates a Garmin base URL against SSRF policy and returns a normalized URL string without a
/// trailing slash.
///
/// # Errors
/// Returns [`ProviderError::SsrfRejected`] for unsafe schemes, credentials, queries, fragments,
/// metadata hostnames, private/link-local/CGNAT IPs, or non-allowlisted loopback addresses.
pub fn validate_base_url(raw: &str, allow_loopback_http: bool) -> Result<String, ProviderError> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|_| ProviderError::SsrfRejected {
        reason: "base URL could not be parsed".to_owned(),
    })?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ProviderError::SsrfRejected {
            reason: "embedded userinfo credentials are disallowed in base URL".to_owned(),
        });
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(ProviderError::SsrfRejected {
            reason: "query string and fragment are disallowed in base URL".to_owned(),
        });
    }
    let host = parsed.host().ok_or_else(|| ProviderError::SsrfRejected {
        reason: "base URL must include a host".to_owned(),
    })?;

    let is_loopback = host_is_loopback(&host);
    match parsed.scheme() {
        "https" => {
            if is_loopback && !allow_loopback_http {
                return Err(ProviderError::SsrfRejected {
                    reason: "loopback hosts are disallowed unless explicitly enabled".to_owned(),
                });
            }
        }
        "http" => {
            if !(allow_loopback_http && is_loopback) {
                return Err(ProviderError::SsrfRejected {
                    reason: "plaintext HTTP is only permitted for explicit loopback test endpoints"
                        .to_owned(),
                });
            }
        }
        other => {
            return Err(ProviderError::SsrfRejected {
                reason: format!("disallowed URL scheme '{other}'"),
            });
        }
    }

    validate_host_safety(&host, allow_loopback_http)?;
    Ok(parsed.as_str().trim_end_matches('/').to_owned())
}

fn host_is_loopback(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => domain
            .trim_end_matches('.')
            .eq_ignore_ascii_case("localhost"),
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => {
            ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
    }
}

fn validate_host_safety(host: &Host<&str>, allow_loopback: bool) -> Result<(), ProviderError> {
    match host {
        Host::Ipv4(ip) => validate_ipv4(*ip, allow_loopback),
        Host::Ipv6(ip) => validate_ipv6(*ip, allow_loopback),
        Host::Domain(domain) => {
            let lower = domain.trim_end_matches('.').to_ascii_lowercase();
            if lower.is_empty() {
                return Err(ProviderError::SsrfRejected {
                    reason: "empty hostname".to_owned(),
                });
            }
            if lower == "metadata.google.internal"
                || lower == "metadata"
                || lower
                    .rsplit('.')
                    .next()
                    .is_some_and(|tld| tld == "internal" || tld == "local")
            {
                return Err(ProviderError::SsrfRejected {
                    reason: "internal or cloud metadata hostname is disallowed".to_owned(),
                });
            }
            if lower == "localhost" && !allow_loopback {
                return Err(ProviderError::SsrfRejected {
                    reason: "localhost is disallowed unless explicitly enabled".to_owned(),
                });
            }
            if lower.parse::<IpAddr>().is_ok() {
                return Err(ProviderError::SsrfRejected {
                    reason: "ambiguous numeric hostname rejected".to_owned(),
                });
            }
            Ok(())
        }
    }
}

fn validate_ipv4(ip: Ipv4Addr, allow_loopback: bool) -> Result<(), ProviderError> {
    if ip.is_loopback() {
        return if allow_loopback {
            Ok(())
        } else {
            Err(ProviderError::SsrfRejected {
                reason: "loopback IPv4 address is disallowed".to_owned(),
            })
        };
    }
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0xC0) == 64;
    if ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || is_cgnat
    {
        return Err(ProviderError::SsrfRejected {
            reason: "non-public IPv4 address rejected by SSRF guard".to_owned(),
        });
    }
    Ok(())
}

fn validate_ipv6(ip: Ipv6Addr, allow_loopback: bool) -> Result<(), ProviderError> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return validate_ipv4(mapped, allow_loopback);
    }
    if ip.is_loopback() {
        return if allow_loopback {
            Ok(())
        } else {
            Err(ProviderError::SsrfRejected {
                reason: "loopback IPv6 address is disallowed".to_owned(),
            })
        };
    }
    let is_ula = (ip.segments()[0] & 0xFE00) == 0xFC00;
    let is_link_local = (ip.segments()[0] & 0xFFC0) == 0xFE80;
    if ip.is_unspecified() || ip.is_multicast() || is_ula || is_link_local {
        return Err(ProviderError::SsrfRejected {
            reason: "non-public IPv6 address rejected by SSRF guard".to_owned(),
        });
    }
    Ok(())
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
    if start_date > end_date {
        return Err(ProviderError::InvalidDateRange {
            start_date,
            end_date,
            reason: "start_date must not be after end_date".to_owned(),
        });
    }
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
    clock: Arc<dyn Clock>,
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

    // -------------------------------------------------------------------------
    // Core HTTP request helpers (single 401 refresh retry, 429 Retry-After,
    // empty 200/204 handling, bounded streaming body read, redacted tracing)
    // -------------------------------------------------------------------------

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
        let mut token = self.auth.get_token().await?;
        for attempt in 0_u8..2 {
            let result = self
                .send_once(endpoint, url, accept, &token, limit_bytes)
                .await;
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
        endpoint: &'static str,
        url: &Url,
        accept: &str,
        jwt: &Zeroizing<String>,
        limit_bytes: usize,
    ) -> Result<(StatusCode, Vec<u8>), ProviderError> {
        let span = tracing::info_span!(
            "garmin_api_request",
            operation = endpoint,
            status = tracing::field::Empty,
            latency_ms = tracing::field::Empty,
        );
        let req_span = span.clone();
        async move {
            let started = Instant::now();
            let auth_raw = Zeroizing::new(format!("Bearer {}", jwt.as_str()));
            let mut auth_header =
                HeaderValue::from_str(&auth_raw).map_err(|_| ProviderError::InvalidConfig {
                    reason: "exchanged JWT is not valid HTTP header text".to_owned(),
                })?;
            auth_header.set_sensitive(true);

            let response = self
                .http
                .get(url.clone())
                .header(AUTHORIZATION, auth_header)
                .header(ACCEPT, accept)
                .send()
                .await
                .map_err(|err| ProviderError::Transport {
                    message: sanitize_transport_error(&err),
                })?;

            let status = response.status();
            let latency_ms = elapsed_ms(started);
            req_span.record("status", status.as_u16());
            req_span.record("latency_ms", latency_ms);

            if status.is_redirection() {
                tracing::warn!(operation = endpoint, status = status.as_u16(), latency_ms, "rejected Garmin redirect");
                return Err(ProviderError::SsrfRejected {
                    reason: format!("endpoint '{endpoint}' returned disallowed redirect {status}"),
                });
            }
            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                return Err(ProviderError::Unauthorized {
                    message: format!("Garmin endpoint '{endpoint}' returned HTTP {status}"),
                });
            }
            if status == StatusCode::NOT_FOUND {
                return Err(ProviderError::NotFound {
                    resource: endpoint.to_owned(),
                });
            }
            if status == StatusCode::TOO_MANY_REQUESTS {
                let retry_after_secs = parse_retry_after(response.headers(), self.clock.now_utc());
                tracing::warn!(operation = endpoint, status = 429, latency_ms, retry_after_secs = ?retry_after_secs, "Garmin rate limit hit");
                return Err(ProviderError::RateLimited { retry_after_secs });
            }
            if !status.is_success() {
                let snippet = read_error_snippet(response).await;
                tracing::warn!(operation = endpoint, status = status.as_u16(), latency_ms, "Garmin upstream error");
                tracing::debug!(operation = endpoint, status = status.as_u16(), snippet = %snippet, "Garmin upstream error body");
                return Err(ProviderError::UpstreamStatus {
                    status: status.as_u16(),
                    endpoint: endpoint.to_owned(),
                    body_snippet: String::new(),
                });
            }
            if status == StatusCode::NO_CONTENT {
                return Ok((status, Vec::new()));
            }
            let bytes = read_bounded_bytes(response, limit_bytes, endpoint).await?;
            tracing::debug!(operation = endpoint, status = status.as_u16(), latency_ms, bytes = bytes.len(), "Garmin request succeeded");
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
        let chunks = chunk_date_range(start_date, end_date, MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS)?;
        let mut all = Vec::new();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let res: Result<Vec<GarminSleepDayDto>, ProviderError> = self
                .get_json_list(
                    "sleep_summaries",
                    PATH_SLEEP_SUMMARIES,
                    &[
                        ("startDate", start.to_string()),
                        ("endDate", end.to_string()),
                    ],
                )
                .await;
            if let Some(items) = tracker.record("sleep_summaries", res)? {
                all.extend(items);
            }
        }
        tracker.finish_or_err(all)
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
        let chunks = chunk_date_range(start_date, end_date, MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS)?;
        let mut all = Vec::new();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let res: Result<Vec<GarminBodyBatteryDayDto>, ProviderError> = self
                .get_json_list(
                    "body_battery",
                    PATH_BODY_BATTERY,
                    &[
                        ("startDate", start.to_string()),
                        ("endDate", end.to_string()),
                    ],
                )
                .await;
            if let Some(items) = tracker.record("body_battery", res)? {
                all.extend(items);
            }
        }
        tracker.finish_or_err(all)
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
        let chunks = chunk_date_range(start_date, end_date, MAX_STRESS_STEPS_CHUNK_DAYS)?;
        let mut all = Vec::new();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let path = format!("{PATH_STRESS_DAILY}/{start}/{end}");
            let res: Result<Vec<GarminStressDayDto>, ProviderError> =
                self.get_json_list("daily_stress", &path, &[]).await;
            if let Some(items) = tracker.record("daily_stress", res)? {
                all.extend(items);
            }
        }
        tracker.finish_or_err(all)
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
        let chunks = chunk_date_range(start_date, end_date, MAX_STRESS_STEPS_CHUNK_DAYS)?;
        let mut all = Vec::new();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let path = format!("{PATH_STEPS_DAILY}/{start}/{end}");
            let res: Result<Vec<GarminStepsDayDto>, ProviderError> =
                self.get_json_list("daily_steps", &path, &[]).await;
            if let Some(items) = tracker.record("daily_steps", res)? {
                all.extend(items);
            }
        }
        tracker.finish_or_err(all)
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
        let chunks = chunk_date_range(start_date, end_date, MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS)?;
        let mut all = Vec::new();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let path = format!("{PATH_HYDRATION_DAILY}/{start}/{end}");
            let res: Result<Vec<GarminHydrationDayDto>, ProviderError> =
                self.get_json_list("daily_hydration", &path, &[]).await;
            if let Some(items) = tracker.record("daily_hydration", res)? {
                all.extend(items);
            }
        }
        tracker.finish_or_err(all)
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
        let chunks = chunk_date_range(start_date, end_date, MAX_STRESS_STEPS_CHUNK_DAYS)?;
        let mut combined = GarminDailySummariesV2Dto::default();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let res: Result<Vec<GarminDailySummaryV2ItemDto>, ProviderError> = self
                .get_json_list(
                    "daily_summaries_v2",
                    PATH_DAILY_SUMMARIES_V2,
                    &[
                        ("startDate", start.to_string()),
                        ("endDate", end.to_string()),
                    ],
                )
                .await;
            if let Some(items) = tracker.record("daily_summaries_v2", res)? {
                combined.data.extend(items);
            }
        }
        tracker.finish_or_err(combined)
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
                match &mut combined {
                    Some(acc) => {
                        acc.daily_weight_summaries
                            .extend(page.daily_weight_summaries);
                        acc.date_weight_list.extend(page.date_weight_list);
                        if page.total_average.is_some() {
                            acc.total_average = page.total_average;
                        }
                    }
                    None => combined = Some(page),
                }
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
        let chunks = chunk_date_range(start_date, end_date, MAX_STRESS_STEPS_CHUNK_DAYS)?;
        let query: Vec<(&str, String)> = sports
            .iter()
            .map(|sport| ("sport", (*sport).to_owned()))
            .collect();
        let mut all = Vec::new();
        let mut tracker = SubEndpointTracker::default();
        for (start, end) in chunks {
            let path = format!("{PATH_VO2_MAX}/{start}/{end}");
            let res: Result<Vec<GarminVo2MaxDayDto>, ProviderError> =
                self.get_json_list("vo2_max", &path, &query).await;
            if let Some(items) = tracker.record("vo2_max", res)? {
                all.extend(items);
            }
        }
        tracker.finish_or_err(all)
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

    // -------------------------------------------------------------------------
    // Wellness merge helper
    // -------------------------------------------------------------------------

    async fn fetch_and_merge_wellness(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<DailyWellness>, ProviderError> {
        let now = self.clock.now_utc();
        let mut days: BTreeMap<NaiveDate, DailyWellness> = BTreeMap::new();
        let mut tracker = SubEndpointTracker::default();

        if let Some(sleep) = tracker.record(
            "sleep_summaries",
            self.fetch_sleep_summaries(start_date, end_date).await,
        )? {
            for item in sleep {
                let eff = item.effective();
                if let Some(date) = parse_garmin_date(eff.calendar_date.as_deref()) {
                    let row = entry_for_date(&mut days, date, now);
                    row.sleep = Some(item.to_summary());
                    if row.rhr_bpm.is_none() {
                        row.rhr_bpm = eff.resting_heart_rate;
                    }
                }
            }
        }

        if let Some(Some(hrv_range)) = tracker.record(
            "hrv_summaries",
            self.fetch_hrv_summaries(start_date, end_date).await,
        )? {
            for item in hrv_range.hrv_summaries {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    entry_for_date(&mut days, date, now).hrv = Some(item.to_summary());
                }
            }
        }

        if let Some(body_battery) = tracker.record(
            "body_battery",
            self.fetch_body_battery(start_date, end_date).await,
        )? {
            for item in body_battery {
                if let Some(date) = parse_garmin_date(item.date.as_deref()) {
                    entry_for_date(&mut days, date, now).body_battery = Some(item.to_summary());
                }
            }
        }

        if let Some(stress) = tracker.record(
            "daily_stress",
            self.fetch_daily_stress(start_date, end_date).await,
        )? {
            for item in stress {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    entry_for_date(&mut days, date, now).stress = Some(item.to_summary());
                }
            }
        }

        if let Some(steps) = tracker.record(
            "daily_steps",
            self.fetch_daily_steps(start_date, end_date).await,
        )? {
            for item in steps {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    entry_for_date(&mut days, date, now).steps = item.total_steps;
                }
            }
        }

        if let Some(hydration) = tracker.record(
            "daily_hydration",
            self.fetch_daily_hydration(start_date, end_date).await,
        )? {
            for item in hydration {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    entry_for_date(&mut days, date, now).hydration_ml = item.value_in_ml;
                }
            }
        }

        self.merge_summaries_and_biometrics(start_date, end_date, now, &mut days, &mut tracker)
            .await?;
        tracker.finish_or_err(days.into_values().collect())
    }

    async fn merge_summaries_and_biometrics(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        now: DateTime<Utc>,
        days: &mut BTreeMap<NaiveDate, DailyWellness>,
        tracker: &mut SubEndpointTracker,
    ) -> Result<(), ProviderError> {
        if let Some(summaries) = tracker.record(
            "daily_summaries_v2",
            self.fetch_daily_summaries_v2(start_date, end_date).await,
        )? {
            for item in summaries.data {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    merge_daily_summary_v2_item(entry_for_date(days, date, now), &item);
                }
            }
        }

        if let Some(Some(weights)) = tracker.record(
            "weight_range",
            self.fetch_weight_range(start_date, end_date).await,
        )? {
            for (date, kg) in weights.daily_weights_kg() {
                entry_for_date(days, date, now).weight_kg = Some(kg);
            }
        }

        if let Some(vo2) = tracker.record(
            "vo2_max",
            self.fetch_vo2_max(start_date, end_date, &["RUNNING", "CYCLING"])
                .await,
        )? {
            for item in vo2 {
                if let Some(date) = item.date() {
                    let (running, cycling) = item.values();
                    if running.is_some() || cycling.is_some() {
                        entry_for_date(days, date, now).vo2_max =
                            Some(Vo2MaxSummary { running, cycling });
                    }
                }
            }
        }

        self.backfill_recent_rhr(start_date, end_date, now, days)
            .await;
        if let Some(Some(spo2)) = tracker.record("spo2_day", self.fetch_spo2(end_date).await)? {
            entry_for_date(days, end_date, now).spo2 = Some(spo2.to_summary());
        }
        if let Some(Some(age)) =
            tracker.record("fitness_age", self.fetch_fitness_age(end_date).await)?
            && let Some(val) = age.fitness_age
        {
            entry_for_date(days, end_date, now).fitness_age = opt_fitness_age_int(val);
        }
        Ok(())
    }

    async fn backfill_recent_rhr(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        now: DateTime<Utc>,
        days: &mut BTreeMap<NaiveDate, DailyWellness>,
    ) {
        let rhr_start = start_date.max(end_date - chrono::Duration::days(6));
        let mut cursor = end_date;
        while cursor >= rhr_start {
            let needs_rhr = days.get(&cursor).is_none_or(|day| day.rhr_bpm.is_none());
            if needs_rhr {
                match self.fetch_daily_heart_rate(cursor).await {
                    Ok(Some(hr)) if hr.resting_heart_rate.is_some() => {
                        entry_for_date(days, cursor, now).rhr_bpm = hr.resting_heart_rate;
                    }
                    Ok(_) => {}
                    Err(err) => {
                        tracing::debug!(
                            date = %cursor,
                            error = %err,
                            "skipping daily heart rate backfill for day"
                        );
                    }
                }
            }
            match cursor.pred_opt() {
                Some(prev) => cursor = prev,
                None => break,
            }
        }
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
        let hr_zones = select_primary_hr_zones(&hr_zones_raw);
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
            hr_zones,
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
struct SubEndpointTracker {
    succeeded: usize,
    last_non_fatal: Option<ProviderError>,
}

impl SubEndpointTracker {
    fn record<T>(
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

    fn finish_or_err<T>(self, value: T) -> Result<T, ProviderError> {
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

fn merge_daily_summary_v2_item(row: &mut DailyWellness, item: &GarminDailySummaryV2ItemDto) {
    if item.resting_heart_rate.is_some() {
        row.rhr_bpm = item.resting_heart_rate;
    }
    if row.steps.is_none() {
        row.steps = item.total_steps;
    }
    if item.active_kilocalories.is_some() {
        row.active_kcal = item.active_kilocalories;
    }
    if row.stress.is_none()
        && (item.average_stress_level.is_some() || item.max_stress_level.is_some())
    {
        row.stress = Some(switchback_domain::StressSummary {
            avg_level: item.average_stress_level,
            max_level: item.max_stress_level,
            rest_sec: None,
            low_sec: None,
            medium_sec: None,
            high_sec: None,
        });
    }
    if row.body_battery.is_none()
        && (item.body_battery_highest_value.is_some()
            || item.body_battery_lowest_value.is_some()
            || item.body_battery_most_recent_value.is_some())
    {
        row.body_battery = Some(switchback_domain::BodyBatterySummary {
            charged: item.body_battery_charged_value,
            drained: item.body_battery_drained_value,
            morning_high: item.body_battery_highest_value,
            evening_low: item.body_battery_lowest_value,
            current: item.body_battery_most_recent_value,
        });
    }
    if row.spo2.is_none() && (item.average_spo2.is_some() || item.lowest_spo2.is_some()) {
        row.spo2 = Some(switchback_domain::Spo2Summary {
            avg_pct: item.average_spo2,
            lowest_pct: item.lowest_spo2,
            latest_pct: item.average_spo2,
        });
    }
}

fn entry_for_date(
    days: &mut BTreeMap<NaiveDate, DailyWellness>,
    date: NaiveDate,
    now: DateTime<Utc>,
) -> &mut DailyWellness {
    days.entry(date).or_insert_with(|| DailyWellness {
        date,
        sleep: None,
        hrv: None,
        rhr_bpm: None,
        body_battery: None,
        stress: None,
        spo2: None,
        weight_kg: None,
        steps: None,
        hydration_ml: None,
        active_kcal: None,
        vo2_max: None,
        fitness_age: None,
        total_daily_tss: 0.0,
        readiness: None,
        sources: vec!["garmin_personal_api".to_owned()],
        created_at: now,
        updated_at: now,
    })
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

fn opt_fitness_age_int(val: f64) -> Option<i64> {
    if !val.is_finite() || val < 0.0 || val > 150.0 {
        return None;
    }
    // ALLOW: value is finite and explicitly bounded within 0.0..=150.0.
    #[allow(clippy::cast_possible_truncation)]
    Some(val.round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use switchback_domain::FixedClock;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn make_jwt(exp: i64, tag: &str) -> String {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","typ":"JWT"}"#);
        let payload = URL_SAFE_NO_PAD.encode(format!(r#"{{"sub":"{tag}","exp":{exp}}}"#));
        format!("{header}.{payload}.sig")
    }

    #[derive(Clone)]
    struct MockResponse {
        status: u16,
        content_type: &'static str,
        headers: Vec<(&'static str, String)>,
        body: Vec<u8>,
    }

    impl MockResponse {
        fn text(status: u16, body: impl Into<Vec<u8>>) -> Self {
            Self {
                status,
                content_type: "text/plain",
                headers: Vec::new(),
                body: body.into(),
            }
        }

        fn json(status: u16, body: impl Into<Vec<u8>>) -> Self {
            Self {
                status,
                content_type: "application/json",
                headers: Vec::new(),
                body: body.into(),
            }
        }
    }

    type Handler = Arc<dyn Fn(&str, &str, &str) -> MockResponse + Send + Sync>;

    async fn spawn_mock_server(handler: Handler) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut buf = vec![0_u8; 16 * 1024];
                    let Ok(n) = socket.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let mut lines = req.lines();
                    let first = lines.next().unwrap_or_default();
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or_default();
                    let target = parts.next().unwrap_or_default();
                    let auth = lines
                        .find(|l| l.to_ascii_lowercase().starts_with("authorization:"))
                        .unwrap_or_default()
                        .to_owned();
                    let resp = handler(method, target, &auth);
                    let mut raw = format!(
                        "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                        resp.status,
                        resp.content_type,
                        resp.body.len()
                    );
                    for (k, v) in resp.headers {
                        use std::fmt::Write as _;
                        let _ = write!(raw, "{k}: {v}\r\n");
                    }
                    raw.push_str("\r\n");
                    let _ = socket.write_all(raw.as_bytes()).await;
                    let _ = socket.write_all(&resp.body).await;
                });
            }
        });
        (format!("http://{addr}"), handle)
    }

    #[derive(Debug)]
    struct MutableClock {
        epoch_secs: AtomicU64,
    }

    impl MutableClock {
        fn new(ts: i64) -> Self {
            Self {
                epoch_secs: AtomicU64::new(u64::try_from(ts).unwrap()),
            }
        }

        fn advance_secs(&self, delta: u64) {
            self.epoch_secs.fetch_add(delta, Ordering::SeqCst);
        }
    }

    impl Clock for MutableClock {
        fn now_utc(&self) -> DateTime<Utc> {
            let secs = i64::try_from(self.epoch_secs.load(Ordering::SeqCst)).unwrap();
            DateTime::from_timestamp(secs, 0).unwrap()
        }
    }

    #[test]
    fn test_validate_base_url_blocks_ssrf_targets_and_allows_explicit_loopback() {
        assert_eq!(
            validate_base_url("https://personal.connectapi.garmin.com/", false).unwrap(),
            "https://personal.connectapi.garmin.com"
        );
        assert!(validate_base_url("http://personal.connectapi.garmin.com", false).is_err());
        assert!(validate_base_url("http://127.0.0.1:8080", false).is_err());
        assert!(validate_base_url("http://127.0.0.1:8080", true).is_ok());
        assert!(validate_base_url("http://localhost:8080", true).is_ok());
        assert!(validate_base_url("http://[::1]:8080", true).is_ok());
        assert!(validate_base_url("https://169.254.169.254", true).is_err());
        assert!(validate_base_url("https://10.0.0.1", true).is_err());
        assert!(validate_base_url("https://100.64.0.1", true).is_err());
        assert!(validate_base_url("https://[::ffff:169.254.169.254]", true).is_err());
        assert!(validate_base_url("https://metadata.google.internal", true).is_err());
        assert!(
            validate_base_url("https://user:pass@personal.connectapi.garmin.com", false).is_err()
        );
        assert!(validate_base_url("ftp://personal.connectapi.garmin.com", false).is_err());
    }

    #[test]
    fn test_chunk_date_range_respects_28_and_31_day_inclusive_limits() {
        let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap(); // 74 days

        let c28 = chunk_date_range(start, end, MAX_STRESS_STEPS_CHUNK_DAYS).unwrap();
        assert_eq!(c28.len(), 3);
        assert_eq!(
            c28[0],
            (start, NaiveDate::from_ymd_opt(2026, 1, 28).unwrap())
        );
        for (a, b) in &c28 {
            assert!((*b - *a).num_days() < 28);
        }

        let c31 = chunk_date_range(start, end, MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS).unwrap();
        assert_eq!(c31.len(), 3);
        assert_eq!(
            c31[0],
            (start, NaiveDate::from_ymd_opt(2026, 1, 31).unwrap())
        );
        for (a, b) in &c31 {
            assert!((*b - *a).num_days() < 31);
        }
    }

    #[tokio::test]
    async fn test_garmin_client_jwt_plain_text_exchange_proactive_refresh_and_401_retry() {
        let base_ts = 1_800_000_000_i64;
        let clock = Arc::new(MutableClock::new(base_ts));
        let token_calls = Arc::new(AtomicUsize::new(0));
        let api_calls = Arc::new(AtomicUsize::new(0));
        let tc = Arc::clone(&token_calls);
        let ac = Arc::clone(&api_calls);

        let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, auth| {
            if method == "POST"
                && target == "/personalapitoken-service/personal-api/personal-api-key/token"
            {
                assert!(auth.contains("ApiKey my-personal-token"));
                let n = tc.fetch_add(1, Ordering::SeqCst) + 1;
                let exp = base_ts + i64::try_from(n).unwrap() * 86_400;
                return MockResponse::text(200, make_jwt(exp, &format!("t{n}")));
            }
            let call = ac.fetch_add(1, Ordering::SeqCst) + 1;
            if call == 2 {
                // Simulate sudden server revocation forcing a single retry with fresh JWT
                return MockResponse::json(401, r#"{"error":"expired"}"#);
            }
            MockResponse::json(200, r#"{"displayName":"Alex"}"#)
        }))
        .await;

        let client = GarminPersonalApiClient::new(
            "my-personal-token",
            GarminRegion::Global,
            &GarminClientConfig {
                base_url: Some(base_url),
                allow_loopback_http: true,
                ..GarminClientConfig::default()
            },
            Arc::clone(&clock) as Arc<dyn Clock>,
        )
        .unwrap();

        // Call 1: exchanges JWT #1 and succeeds
        assert!(client.verify_connection().await.is_ok());
        assert_eq!(token_calls.load(Ordering::SeqCst), 1);

        // Call 2: hits 401 -> single force refresh -> JWT #2 -> succeeds
        assert!(client.verify_connection().await.is_ok());
        assert_eq!(token_calls.load(Ordering::SeqCst), 2);

        // Advance clock inside <3600s of JWT #2 expiry -> proactive refresh -> JWT #3
        clock.advance_secs(2 * 86_400 - 3000);
        assert!(client.verify_connection().await.is_ok());
        assert_eq!(token_calls.load(Ordering::SeqCst), 3);

        handle.abort();
    }

    #[tokio::test]
    async fn test_garmin_client_sync_chunks_28_31_empty_204_and_grams_to_kg() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
        let seen_paths = Arc::new(Mutex::new(Vec::<String>::new()));
        let sp = Arc::clone(&seen_paths);

        let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, _auth| {
            sp.lock().unwrap().push(format!("{method} {target}"));
            if method == "POST"
                && target == "/personalapitoken-service/personal-api/personal-api-key/token"
            {
                return MockResponse::text(200, make_jwt(1_800_086_400, "sync"));
            }
            if target.starts_with(PATH_SLEEP_SUMMARIES) {
                return MockResponse::json(
                    200,
                    r#"[{"calendarDate":"2026-11-01","sleepTimeSeconds":25200,"sleepScores":{"overall":{"value":82}}}]"#,
                );
            }
            if target.starts_with(PATH_HRV_DAILY) {
                return MockResponse::text(204, b"");
            }
            if target.starts_with(PATH_BODY_BATTERY) {
                return MockResponse::text(200, b"");
            }
            if target.starts_with(PATH_STRESS_DAILY) {
                return MockResponse::json(
                    200,
                    r#"[{"calendarDate":"2026-11-01","overallStressLevel":28}]"#,
                );
            }
            if target.starts_with(PATH_DAILY_SUMMARIES_V2) {
                return MockResponse::json(
                    200,
                    r#"{"data":[{"calendarDate":"2026-11-01","restingHeartRate":50,"totalSteps":9200}]}"#,
                );
            }
            if target.starts_with(PATH_WEIGHT_RANGE) {
                return MockResponse::json(
                    200,
                    r#"{"dateWeightList":[{"calendarDate":"2026-11-01","weight":72400.0}]}"#,
                );
            }
            if target.starts_with(PATH_VO2_MAX) {
                return MockResponse::json(
                    200,
                    r#"[{"calendarDate":"2026-11-01","running":{"vo2MaxPreciseValue":53.6}}]"#,
                );
            }
            MockResponse::text(204, b"")
        }))
        .await;

        let client = GarminPersonalApiClient::new(
            "sync-token",
            GarminRegion::Global,
            &GarminClientConfig {
                base_url: Some(base_url),
                allow_loopback_http: true,
                ..GarminClientConfig::default()
            },
            clock,
        )
        .unwrap();

        let start = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(); // 45 days
        let days = client.sync_wellness(start, end).await.unwrap();
        assert_eq!(days.len(), 1);
        let day = &days[0];
        assert!((day.weight_kg.unwrap() - 72.4).abs() < 1e-9);
        assert_eq!(day.rhr_bpm, Some(50));
        assert_eq!(day.sleep.as_ref().unwrap().duration_sec, Some(25_200));
        assert_eq!(day.vo2_max.unwrap().running, Some(53.6));

        let recorded = seen_paths.lock().unwrap();
        let stress_calls = recorded
            .iter()
            .filter(|p| p.contains(PATH_STRESS_DAILY))
            .count();
        let sleep_calls = recorded
            .iter()
            .filter(|p| p.contains(PATH_SLEEP_SUMMARIES))
            .count();
        assert_eq!(stress_calls, 2); // 45 days / 28 = 2 chunks
        assert_eq!(sleep_calls, 2); // 45 days / 31 = 2 chunks

        handle.abort();
    }

    #[tokio::test]
    async fn test_garmin_client_handles_fit_zip_body_limit_redirect_and_429() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));

        let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, _auth| {
            if method == "POST"
                && target == "/personalapitoken-service/personal-api/personal-api-key/token"
            {
                return MockResponse::text(200, make_jwt(1_800_086_400, "edge"));
            }
            if target.ends_with("/files/activity/101") {
                return MockResponse {
                    status: 200,
                    content_type: "application/zip",
                    headers: Vec::new(),
                    body: b"PK\x03\x04zip-bytes".to_vec(),
                };
            }
            if target.ends_with("/files/activity/102") {
                return MockResponse {
                    status: 200,
                    content_type: "application/zip",
                    headers: Vec::new(),
                    body: vec![0_u8; 4096],
                };
            }
            if target.ends_with("/files/activity/103") {
                return MockResponse {
                    status: 429,
                    content_type: "text/plain",
                    headers: vec![("Retry-After", "42".to_owned())],
                    body: b"slow down".to_vec(),
                };
            }
            if target.ends_with("/files/activity/104") {
                return MockResponse {
                    status: 302,
                    content_type: "text/plain",
                    headers: vec![("Location", "http://169.254.169.254/latest".to_owned())],
                    body: Vec::new(),
                };
            }
            MockResponse::text(404, b"missing")
        }))
        .await;

        let client = GarminPersonalApiClient::new(
            "edge-token",
            GarminRegion::Global,
            &GarminClientConfig {
                base_url: Some(base_url),
                allow_loopback_http: true,
                max_fit_zip_bytes: 1024,
                ..GarminClientConfig::default()
            },
            clock,
        )
        .unwrap();

        let zip = client.download_activity_fit_zip("101").await.unwrap();
        assert_eq!(zip, b"PK\x03\x04zip-bytes");

        assert!(matches!(
            client.download_activity_fit_zip("102").await,
            Err(ProviderError::PayloadTooLarge {
                limit_bytes: 1024,
                ..
            })
        ));
        assert_eq!(
            client.download_activity_fit_zip("103").await,
            Err(ProviderError::RateLimited {
                retry_after_secs: Some(42)
            })
        );
        assert!(matches!(
            client.download_activity_fit_zip("104").await,
            Err(ProviderError::SsrfRejected { .. })
        ));
        assert!(matches!(
            client.download_activity_fit_zip("0").await,
            Err(ProviderError::InvalidConfig { .. })
        ));

        handle.abort();
    }

    #[tokio::test]
    async fn test_garmin_client_covers_remaining_verified_endpoints() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sc = Arc::clone(&seen);

        let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, _auth| {
            sc.lock().unwrap().push(target.to_owned());
            if method == "POST" {
                return MockResponse::text(200, make_jwt(1_800_086_400, "all"));
            }
            if target.starts_with(PATH_ACTIVITY_SEARCH) {
                return MockResponse::json(
                    200,
                    r#"{"activities":[{"activityId":555,"activityName":"Track","activityType":{"typeKey":"running"},"duration":1800}]}"#,
                );
            }
            if target == "/activity-service/activity/555" {
                return MockResponse::json(
                    200,
                    r#"{"activityId":555,"activityName":"Track","activityTypeDTO":{"typeKey":"running"},"summaryDTO":{"duration":1800,"aerobicTrainingEffect":3.2}}"#,
                );
            }
            if target == "/activity-service/activity/555/workouts" {
                return MockResponse::json(200, r#"[{"workoutId":9,"workoutName":"5x1k"}]"#);
            }
            if target == PATH_HR_ZONES_V2 {
                return MockResponse::json(
                    200,
                    r#"[{"sport":"DEFAULT","maxHeartRateUsed":190,"zone1Floor":95,"zone2Floor":120,"zone3Floor":140,"zone4Floor":160,"zone5Floor":175}]"#,
                );
            }
            if target.starts_with(PATH_WEIGHT_GOAL) {
                return MockResponse::json(200, r#"[{"goalWeight":71000.0}]"#);
            }
            if target == PATH_ACTIVITY_TYPES {
                return MockResponse::json(200, r#"[{"typeId":1,"typeKey":"running"}]"#);
            }
            MockResponse::text(204, b"")
        }))
        .await;

        let client = GarminPersonalApiClient::new(
            "all-token",
            GarminRegion::China,
            &GarminClientConfig {
                base_url: Some(base_url),
                allow_loopback_http: true,
                ..GarminClientConfig::default()
            },
            clock,
        )
        .unwrap();

        let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let _ = client.fetch_daily_sleep(day).await.unwrap();
        let _ = client.fetch_hrv_day(day).await.unwrap();
        let _ = client.fetch_wellness_activities(day, day).await.unwrap();
        let types = client.fetch_activity_types().await.unwrap();
        assert_eq!(types[0].type_key, "running");

        let bio = client.fetch_biometrics(day).await.unwrap();
        assert_eq!(bio.hr_zones.len(), 5);
        assert!((bio.weight_goal_kg.unwrap() - 71.0).abs() < 1e-9);

        let activities = client
            .search_activities(&ActivitySearchQuery::default())
            .await
            .unwrap();
        assert_eq!(activities.len(), 1);
        assert_eq!(activities[0].provider_activity_id, "555");

        let detail = client.fetch_activity_detail("555").await.unwrap();
        assert_eq!(detail.aerobic_te, Some(3.2));
        assert_eq!(detail.workouts.len(), 1);

        let paths = seen.lock().unwrap();
        assert!(paths.iter().any(|p| p.starts_with(PATH_SLEEP_DAY)));
        assert!(paths.iter().any(|p| p.starts_with(PATH_HRV_DAY)));
        assert!(
            paths
                .iter()
                .any(|p| p.starts_with(PATH_WELLNESS_ACTIVITIES))
        );
        assert!(paths.iter().any(|p| p.starts_with(PATH_ACTIVITY_TYPES)));
        assert!(paths.iter().any(|p| p.starts_with(PATH_WEIGHT_GOAL)));

        handle.abort();
    }

    #[tokio::test]
    async fn test_garmin_factory_debug_redaction_and_date_validation() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
        let factory = GarminProviderFactory::new(
            Arc::clone(&clock),
            GarminClientConfig {
                allow_loopback_http: true,
                ..GarminClientConfig::default()
            },
        );
        let provider = factory
            .create_provider(
                ProviderCredentials::new("super-secret-factory-token", GarminRegion::Global)
                    .with_base_url_override("http://127.0.0.1:19999"),
            )
            .unwrap();
        assert_eq!(provider.provider_id(), ProviderId::GarminPersonalApi);

        let client = GarminPersonalApiClient::new(
            "super-secret-client-token",
            GarminRegion::Global,
            &GarminClientConfig {
                base_url: Some("http://127.0.0.1:19999".to_owned()),
                allow_loopback_http: true,
                ..GarminClientConfig::default()
            },
            clock,
        )
        .unwrap();
        let debug_str = format!("{client:?}");
        assert!(!debug_str.contains("super-secret-client-token"));
        assert!(debug_str.contains("[REDACTED]"));

        let d1 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert!(matches!(
            client.sync_wellness(d1, d2).await,
            Err(ProviderError::InvalidDateRange { .. })
        ));
        let too_wide = d1 - chrono::Duration::days(400);
        assert!(matches!(
            client.sync_wellness(too_wide, d1).await,
            Err(ProviderError::InvalidDateRange { .. })
        ));
    }

    fn chunk42_mock_response(method: &str, target: &str) -> MockResponse {
        if method == "POST" {
            return MockResponse::text(200, make_jwt(1_800_086_400, "chunk42"));
        }
        if target.starts_with(PATH_HRV_DAILY) {
            return if target.contains("2026-11-21") {
                MockResponse::json(
                    200,
                    r#"{"hrvSummaries":[{"calendarDate":"2026-11-21","lastNightAvg":55.0,"status":"BALANCED"}]}"#,
                )
            } else {
                MockResponse::json(
                    200,
                    r#"{"hrvSummaries":[{"calendarDate":"2027-01-01","lastNightAvg":60.0,"status":"BALANCED"}]}"#,
                )
            };
        }
        if target.starts_with(PATH_DAILY_SUMMARIES_V2) {
            return if target.contains("2026-11-21") {
                MockResponse::json(
                    200,
                    r#"{"data":[{"calendarDate":"2026-11-21","restingHeartRateInBeatsPerMinute":49,"totalSteps":8000}]}"#,
                )
            } else {
                MockResponse::json(
                    200,
                    r#"{"data":[{"calendarDate":"2027-01-01","restingHeartRate":51,"totalSteps":9000}]}"#,
                )
            };
        }
        if target.starts_with(PATH_WEIGHT_RANGE) {
            return if target.contains("2026-11-21") {
                MockResponse::json(
                    200,
                    r#"{"dateWeightList":[{"calendarDate":"2026-11-21","weight":73000.0}]}"#,
                )
            } else {
                MockResponse::json(
                    200,
                    r#"{"dateWeightList":[{"calendarDate":"2027-01-01","weight":72000.0}]}"#,
                )
            };
        }
        if target.starts_with(PATH_VO2_MAX) {
            return if target.contains("2026-11-21") {
                MockResponse::json(
                    200,
                    r#"[{"calendarDate":"2026-11-21","running":{"vo2MaxPreciseValue":52.1}}]"#,
                )
            } else {
                MockResponse::json(
                    200,
                    r#"[{"calendarDate":"2027-01-01","running":{"vo2MaxPreciseValue":53.4}}]"#,
                )
            };
        }
        if target.starts_with(PATH_DAILY_HR) {
            if target.contains("2026-12-30") {
                return MockResponse::text(404, b"missing");
            }
            if target.contains("2026-12-31") {
                return MockResponse::json(
                    200,
                    r#"{"calendarDate":"2026-12-31","restingHeartRate":52}"#,
                );
            }
            return MockResponse::json(200, r#"{"restingHeartRate":53}"#);
        }
        MockResponse::text(204, b"")
    }

    #[tokio::test]
    async fn test_garmin_client_chunks_42_day_ranges_and_backfills_recent_7_day_rhr() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
        let seen_paths = Arc::new(Mutex::new(Vec::<String>::new()));
        let sp = Arc::clone(&seen_paths);

        let (base_url, handle) = spawn_mock_server(Arc::new(move |method, target, _auth| {
            sp.lock().unwrap().push(target.to_owned());
            chunk42_mock_response(method, target)
        }))
        .await;

        let client = GarminPersonalApiClient::new(
            "chunk-token",
            GarminRegion::Global,
            &GarminClientConfig {
                base_url: Some(base_url),
                allow_loopback_http: true,
                ..GarminClientConfig::default()
            },
            clock,
        )
        .unwrap();

        let start = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap();
        let end = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(); // 42 inclusive days

        let hrv = client
            .fetch_hrv_summaries(start, end)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(hrv.hrv_summaries.len(), 2);
        let v2 = client.fetch_daily_summaries_v2(start, end).await.unwrap();
        assert_eq!(v2.data.len(), 2);
        assert_eq!(v2.data[0].resting_heart_rate, Some(49));
        let weights = client
            .fetch_weight_range(start, end)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(weights.daily_weights_kg().len(), 2);
        let vo2 = client
            .fetch_vo2_max(start, end, &["RUNNING", "CYCLING"])
            .await
            .unwrap();
        assert_eq!(vo2.len(), 2);

        seen_paths.lock().unwrap().clear();
        let synced = client.sync_wellness(start, end).await.unwrap();
        let recorded = seen_paths.lock().unwrap().clone();

        for prefix in [
            PATH_HRV_DAILY,
            PATH_DAILY_SUMMARIES_V2,
            PATH_WEIGHT_RANGE,
            PATH_VO2_MAX,
        ] {
            let count = recorded.iter().filter(|p| p.starts_with(prefix)).count();
            assert_eq!(count, 2, "expected 2 chunks for {prefix}, got {count}");
        }
        // 2027-01-01 already had rhr_bpm=51 from dailySummaries v2 -> skip dailyHeartRate for it.
        let hr_calls: Vec<&String> = recorded
            .iter()
            .filter(|p| p.starts_with(PATH_DAILY_HR))
            .collect();
        assert_eq!(hr_calls.len(), 6);
        assert!(hr_calls.iter().all(|p| !p.contains("2027-01-01")));

        let dec31 = synced
            .iter()
            .find(|d| d.date == NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
            .unwrap();
        assert_eq!(dec31.rhr_bpm, Some(52));
        // 2026-12-30 returned 404 non-fatally, so it should not abort the sync.
        assert!(
            synced
                .iter()
                .all(|d| d.date != NaiveDate::from_ymd_opt(2026, 12, 30).unwrap())
        );

        handle.abort();
    }

    fn resilient_sync_mock_response(method: &str, target: &str) -> MockResponse {
        if method == "POST" {
            return MockResponse::text(200, make_jwt(1_800_086_400, "resilient"));
        }
        if target.starts_with(PATH_SLEEP_SUMMARIES) {
            return MockResponse::json(
                200,
                r#"[{"calendarDate":"2026-12-20","sleepTimeSeconds":27000.0,"sleepScores":{"overall":{"value":85.0}}}]"#,
            );
        }
        if target.starts_with(PATH_HRV_DAILY) {
            return if target.contains("2026-11-22") {
                MockResponse::json(200, "null")
            } else {
                MockResponse::json(
                    200,
                    r#"{"hrvSummaries":[{"calendarDate":"2026-12-20","lastNightAvg":58.5,"status":"BALANCED"}]}"#,
                )
            };
        }
        if target.starts_with(PATH_HYDRATION_DAILY) {
            return if target.contains("2026-11-22") {
                // Simulate corrupted non-JSON upstream error page on older chunk.
                MockResponse::text(200, b"<html>bad gateway</html>")
            } else {
                MockResponse::json(
                    200,
                    r#"[{"calendarDate":"2026-12-20","valueInML":1850.0,"goalInML":2400.0}]"#,
                )
            };
        }
        if target.starts_with(PATH_STRESS_DAILY) {
            return MockResponse::json(
                200,
                r#"[{"calendarDate":"2026-12-20","values":{"overallStressLevel":31.0,"restStressDuration":32000.0}}]"#,
            );
        }
        if target.starts_with(PATH_VO2_MAX) {
            return MockResponse::text(404, b"not found");
        }
        if target.starts_with(PATH_SPO2_DAY) {
            return MockResponse::text(500, b"upstream error");
        }
        MockResponse::json(200, "{}")
    }

    #[tokio::test]
    async fn test_garmin_client_survives_null_bodies_floats_and_partial_sub_endpoint_failures() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
        let (base_url, handle) = spawn_mock_server(Arc::new(|method, target, _auth| {
            resilient_sync_mock_response(method, target)
        }))
        .await;

        let client = GarminPersonalApiClient::new(
            "resilient-token",
            GarminRegion::Global,
            &GarminClientConfig {
                base_url: Some(base_url),
                allow_loopback_http: true,
                ..GarminClientConfig::default()
            },
            clock,
        )
        .unwrap();

        let start = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let end = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let days = client.sync_wellness(start, end).await.unwrap();
        let dec20 = days
            .iter()
            .find(|d| d.date == NaiveDate::from_ymd_opt(2026, 12, 20).unwrap())
            .unwrap();
        assert_eq!(dec20.sleep.as_ref().unwrap().duration_sec, Some(27_000));
        assert_eq!(dec20.sleep.as_ref().unwrap().score, Some(85));
        assert_eq!(dec20.hrv.as_ref().unwrap().last_night_avg_ms, Some(58.5));
        assert_eq!(dec20.hydration_ml, Some(1850));
        assert_eq!(dec20.stress.as_ref().unwrap().avg_level, Some(31));

        handle.abort();
    }

    #[tokio::test]
    async fn test_garmin_client_fails_closed_on_unauthorized_or_total_upstream_outage() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(now));
        let (base_url, handle) = spawn_mock_server(Arc::new(|method, _target, _auth| {
            if method == "POST" {
                return MockResponse::text(200, make_jwt(1_800_086_400, "outage"));
            }
            MockResponse::text(500, b"garmin down")
        }))
        .await;

        let client = GarminPersonalApiClient::new(
            "outage-token",
            GarminRegion::Global,
            &GarminClientConfig {
                base_url: Some(base_url),
                allow_loopback_http: true,
                ..GarminClientConfig::default()
            },
            clock,
        )
        .unwrap();

        let day = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        assert!(matches!(
            client.sync_wellness(day, day).await,
            Err(ProviderError::UpstreamStatus { status: 500, .. })
        ));
        handle.abort();
    }
}
