//! Garmin Connect Personal API token exchange and in-memory JWT cache.
//!
//! Exchanges a static `personalApiToken` via:
//! `POST {base_url}/personalapitoken-service/personal-api/personal-api-key/token`
//! with header `Authorization: ApiKey <token>`.
//!
//! The endpoint returns a **raw `text/plain` JWT string** (not JSON). The middle
//! base64url segment is decoded locally solely to read `exp`; no signature
//! verification is performed because the token was fetched directly over TLS from
//! Garmin. Tokens are cached in memory only and refreshed proactively when fewer
//! than [`JWT_REFRESH_WINDOW_SECS`] seconds remain.

use std::fmt;
use std::sync::Arc;
use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Duration, Utc};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderValue};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use switchback_domain::Clock;
use tokio::sync::RwLock;
use tracing::Instrument;
use zeroize::Zeroizing;

use crate::error::ProviderError;

/// Verified Garmin Personal API token-exchange endpoint path.
pub const TOKEN_EXCHANGE_PATH: &str =
    "/personalapitoken-service/personal-api/personal-api-key/token";

/// Proactive JWT refresh threshold matching Garmin's official Python client (1 hour).
pub const JWT_REFRESH_WINDOW_SECS: i64 = 3600;

/// Maximum permitted body size for a raw `text/plain` JWT exchange response (64 KiB).
pub const MAX_TOKEN_BODY_BYTES: usize = 64 * 1024;

#[derive(Debug, Deserialize)]
struct JwtPayloadExp {
    #[serde(default)]
    exp: Option<i64>,
}

struct CachedJwt {
    token: Zeroizing<String>,
    expires_at: DateTime<Utc>,
}

impl CachedJwt {
    fn is_fresh(&self, now: DateTime<Utc>) -> bool {
        self.expires_at - now >= Duration::seconds(JWT_REFRESH_WINDOW_SECS)
    }
}

/// Thread-safe in-memory JWT cache backed by Garmin's token-exchange endpoint.
pub struct GarminJwtCache {
    http: Client,
    token_url: String,
    api_key: Zeroizing<String>,
    clock: Arc<dyn Clock>,
    cached: RwLock<Option<CachedJwt>>,
}

impl fmt::Debug for GarminJwtCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GarminJwtCache")
            .field("token_url", &self.token_url)
            .field("api_key", &"[REDACTED]")
            .field("cached", &"[REDACTED]")
            .finish_non_exhaustive()
    }
}

impl GarminJwtCache {
    /// Creates a new JWT cache for a validated normalized `base_url` (no trailing slash).
    ///
    /// # Errors
    /// Returns [`ProviderError::InvalidConfig`] if `api_key` is empty or contains control bytes.
    pub fn new(
        http: Client,
        base_url: &str,
        api_key: impl Into<String>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, ProviderError> {
        let trimmed = api_key.into().trim().to_owned();
        if trimmed.is_empty() {
            return Err(ProviderError::InvalidConfig {
                reason: "Garmin personal API token must not be empty".to_owned(),
            });
        }
        if trimmed.bytes().any(|b| b.is_ascii_control()) {
            return Err(ProviderError::InvalidConfig {
                reason: "Garmin personal API token contains invalid control characters".to_owned(),
            });
        }
        let token_url = format!("{}{TOKEN_EXCHANGE_PATH}", base_url.trim_end_matches('/'));
        Ok(Self {
            http,
            token_url,
            api_key: Zeroizing::new(trimmed),
            clock,
            cached: RwLock::new(None),
        })
    }

    /// Returns a fresh cached JWT, exchanging a new one when absent or within `< 3600s` of expiry.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if token exchange fails or the returned JWT cannot be decoded.
    pub async fn get_token(&self) -> Result<Zeroizing<String>, ProviderError> {
        let now = self.clock.now_utc();
        {
            let guard = self.cached.read().await;
            if let Some(entry) = guard.as_ref()
                && entry.is_fresh(now)
            {
                return Ok(entry.token.clone());
            }
        }

        let mut guard = self.cached.write().await;
        let now = self.clock.now_utc();
        if let Some(entry) = guard.as_ref()
            && entry.is_fresh(now)
        {
            return Ok(entry.token.clone());
        }

        let fresh = self.exchange_token().await?;
        let token = fresh.token.clone();
        *guard = Some(fresh);
        Ok(token)
    }

    /// Forces a token refresh after an upstream HTTP `401`, coalescing concurrent refreshes.
    ///
    /// If another caller already replaced `failed_token` with a fresh token, that token is
    /// returned without issuing a redundant exchange request.
    ///
    /// # Errors
    /// Returns [`ProviderError`] if token exchange fails or the returned JWT cannot be decoded.
    pub async fn refresh_after_unauthorized(
        &self,
        failed_token: &str,
    ) -> Result<Zeroizing<String>, ProviderError> {
        let mut guard = self.cached.write().await;
        let now = self.clock.now_utc();
        if let Some(entry) = guard.as_ref()
            && entry.token.as_str() != failed_token
            && entry.is_fresh(now)
        {
            return Ok(entry.token.clone());
        }

        let fresh = self.exchange_token().await?;
        let token = fresh.token.clone();
        *guard = Some(fresh);
        Ok(token)
    }

    async fn exchange_token(&self) -> Result<CachedJwt, ProviderError> {
        const ENDPOINT: &str = "token_exchange";
        let span = tracing::info_span!(
            "garmin_token_exchange",
            operation = ENDPOINT,
            status = tracing::field::Empty,
            latency_ms = tracing::field::Empty,
        );
        let exchange_span = span.clone();
        async move {
            let started = Instant::now();
            let auth_raw = Zeroizing::new(format!("ApiKey {}", self.api_key.as_str()));
            let mut auth_header =
                HeaderValue::from_str(&auth_raw).map_err(|_| ProviderError::InvalidConfig {
                    reason: "Garmin personal API token is not valid HTTP header text".to_owned(),
                })?;
            auth_header.set_sensitive(true);

            let response = self
                .http
                .post(&self.token_url)
                .header(AUTHORIZATION, auth_header)
                .header(ACCEPT, "*/*")
                .send()
                .await
                .map_err(|err| ProviderError::Transport {
                    message: sanitize_transport_error(&err),
                })?;

            let status = response.status();
            let latency_ms = elapsed_ms(started);
            exchange_span.record("status", status.as_u16());
            exchange_span.record("latency_ms", latency_ms);

            if status.is_redirection() {
                return Err(ProviderError::SsrfRejected {
                    reason: format!("token exchange returned disallowed redirect status {status}"),
                });
            }
            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                return Err(ProviderError::Unauthorized {
                    message: format!("Garmin token exchange rejected with HTTP {status}"),
                });
            }
            if status == StatusCode::TOO_MANY_REQUESTS {
                let retry_after_secs = parse_retry_after(response.headers(), self.clock.now_utc());
                return Err(ProviderError::RateLimited { retry_after_secs });
            }
            if !status.is_success() {
                let snippet = read_error_snippet(response).await;
                tracing::debug!(
                    operation = ENDPOINT,
                    status = status.as_u16(),
                    snippet = %snippet,
                    "Garmin token exchange upstream error body"
                );
                return Err(ProviderError::UpstreamStatus {
                    status: status.as_u16(),
                    endpoint: ENDPOINT.to_owned(),
                    body_snippet: String::new(),
                });
            }

            let bytes = read_bounded_bytes(response, MAX_TOKEN_BODY_BYTES, ENDPOINT).await?;
            parse_token_response(&bytes, status, latency_ms, ENDPOINT)
        }
        .instrument(span)
        .await
    }
}

fn parse_token_response(
    bytes: &[u8],
    status: StatusCode,
    latency_ms: u64,
    endpoint: &str,
) -> Result<CachedJwt, ProviderError> {
    let raw_text = std::str::from_utf8(bytes).map_err(|_| ProviderError::Decode {
        endpoint: endpoint.to_owned(),
        message: "token exchange response was not valid UTF-8".to_owned(),
    })?;
    let jwt = Zeroizing::new(raw_text.trim().to_owned());
    if jwt.is_empty() {
        return Err(ProviderError::Decode {
            endpoint: endpoint.to_owned(),
            message: "token exchange returned an empty body".to_owned(),
        });
    }
    if jwt.starts_with('{') || jwt.starts_with('[') {
        return Err(ProviderError::Decode {
            endpoint: endpoint.to_owned(),
            message: "expected raw text/plain JWT string, got JSON payload".to_owned(),
        });
    }

    let expires_at = decode_jwt_exp(&jwt)?;
    tracing::debug!(
        operation = endpoint,
        status = status.as_u16(),
        latency_ms,
        "garmin JWT exchanged successfully"
    );
    Ok(CachedJwt {
        token: jwt,
        expires_at,
    })
}

/// Decodes the `exp` claim from the base64url payload segment of a JWT without verifying signature.
///
/// # Errors
/// Returns [`ProviderError::Decode`] if the JWT structure, base64url encoding, JSON, or `exp`
/// claim is missing or invalid.
pub fn decode_jwt_exp(jwt: &str) -> Result<DateTime<Utc>, ProviderError> {
    const ENDPOINT: &str = "jwt_exp_decode";
    let mut segments = jwt.split('.');
    let header = segments.next().unwrap_or_default();
    let payload = segments.next().unwrap_or_default();
    let signature = segments.next().unwrap_or_default();
    if header.is_empty() || payload.is_empty() || signature.is_empty() || segments.next().is_some()
    {
        return Err(ProviderError::Decode {
            endpoint: ENDPOINT.to_owned(),
            message: "JWT must contain exactly three dot-separated segments".to_owned(),
        });
    }

    let decoded = URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|_| ProviderError::Decode {
            endpoint: ENDPOINT.to_owned(),
            message: "JWT payload segment is not valid base64url".to_owned(),
        })?;
    let claims: JwtPayloadExp =
        serde_json::from_slice(&decoded).map_err(|_| ProviderError::Decode {
            endpoint: ENDPOINT.to_owned(),
            message: "JWT payload segment is not valid JSON".to_owned(),
        })?;
    let exp = claims.exp.ok_or_else(|| ProviderError::Decode {
        endpoint: ENDPOINT.to_owned(),
        message: "JWT payload is missing required numeric 'exp' claim".to_owned(),
    })?;
    DateTime::from_timestamp(exp, 0).ok_or_else(|| ProviderError::Decode {
        endpoint: ENDPOINT.to_owned(),
        message: "JWT 'exp' claim is out of valid timestamp range".to_owned(),
    })
}

pub(crate) async fn read_bounded_bytes(
    mut response: reqwest::Response,
    limit_bytes: usize,
    endpoint: &str,
) -> Result<Vec<u8>, ProviderError> {
    if let Some(content_len) = response.content_length()
        && usize::try_from(content_len).is_ok_and(|len| len > limit_bytes)
    {
        return Err(ProviderError::PayloadTooLarge {
            endpoint: endpoint.to_owned(),
            limit_bytes,
        });
    }

    let mut buffer = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| ProviderError::Transport {
            message: sanitize_transport_error(&err),
        })?
    {
        let new_len = buffer.len().saturating_add(chunk.len());
        if new_len > limit_bytes {
            return Err(ProviderError::PayloadTooLarge {
                endpoint: endpoint.to_owned(),
                limit_bytes,
            });
        }
        buffer.extend_from_slice(&chunk);
    }
    Ok(buffer)
}

pub(crate) async fn read_error_snippet(mut response: reqwest::Response) -> String {
    const MAX_ERROR_BODY_BYTES: usize = 4096;
    let mut buffer = Vec::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        let remaining = MAX_ERROR_BODY_BYTES.saturating_sub(buffer.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        buffer.extend_from_slice(&chunk[..take]);
        if buffer.len() >= MAX_ERROR_BODY_BYTES {
            break;
        }
    }
    sanitize_body_snippet(&buffer)
}

pub(crate) fn parse_retry_after(
    headers: &reqwest::header::HeaderMap,
    now_utc: DateTime<Utc>,
) -> Option<u64> {
    let raw = headers.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?;
    let trimmed = raw.trim();
    if let Ok(seconds) = trimmed.parse::<u64>() {
        return Some(seconds);
    }
    let dt = DateTime::parse_from_rfc2822(trimmed)
        .ok()?
        .with_timezone(&Utc);
    let delta = (dt - now_utc).num_seconds().max(0);
    u64::try_from(delta).ok()
}

pub(crate) fn sanitize_transport_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "request timed out".to_owned()
    } else if err.is_connect() {
        "connection failed".to_owned()
    } else if err.is_redirect() {
        "redirect rejected".to_owned()
    } else if err.is_body() {
        "response body read failed".to_owned()
    } else {
        "upstream HTTP request failed".to_owned()
    }
}

pub(crate) fn sanitize_body_snippet(bytes: &[u8]) -> String {
    const MAX_SNIPPET_BYTES: usize = 200;
    let slice = &bytes[..bytes.len().min(MAX_SNIPPET_BYTES)];
    let text = String::from_utf8_lossy(slice);
    let single_line = text
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>();
    scrub_secret_patterns(single_line.trim())
}

/// Scrubs known credential prefixes (`Bearer `, `AIza`, `sk-`, `x-goog-api-key`) before debug logging.
pub(crate) fn scrub_secret_patterns(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;
    while idx < input.len() {
        let rest = &input[idx..];
        if let Some(after_len) = match_prefix_ci(rest, "bearer ") {
            out.push_str(&rest[..after_len]);
            out.push_str("[REDACTED]");
            idx += after_len + token_span_len(&rest[after_len..]);
        } else if let Some(after_len) = match_prefix_ci(rest, "x-goog-api-key") {
            out.push_str(&rest[..after_len]);
            let tail = &rest[after_len..];
            let sep_len = tail
                .bytes()
                .take_while(|b| matches!(*b, b':' | b'=' | b' ' | b'\t' | b'"' | b'\''))
                .count();
            out.push_str(&tail[..sep_len]);
            if sep_len > 0 {
                out.push_str("[REDACTED]");
                idx += after_len + sep_len + token_span_len(&tail[sep_len..]);
            } else {
                idx += after_len;
            }
        } else if rest.starts_with("AIza") || rest.starts_with("sk-") {
            out.push_str("[REDACTED]");
            idx += token_span_len(rest);
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn match_prefix_ci(s: &str, prefix_lower: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let p_bytes = prefix_lower.as_bytes();
    if bytes.len() >= p_bytes.len() && bytes[..p_bytes.len()].eq_ignore_ascii_case(p_bytes) {
        Some(p_bytes.len())
    } else {
        None
    }
}

fn token_span_len(s: &str) -> usize {
    s.bytes()
        .take_while(|b| !matches!(*b, b' ' | b'\t' | b',' | b';' | b'"' | b'\'' | b'}' | b')'))
        .count()
}

pub(crate) fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use switchback_domain::FixedClock;

    fn make_jwt(exp: i64) -> String {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","typ":"JWT"}"#);
        let payload = URL_SAFE_NO_PAD.encode(format!(r#"{{"sub":"athlete","exp":{exp}}}"#));
        format!("{header}.{payload}.sig-bytes")
    }

    #[test]
    fn test_decode_jwt_exp_extracts_valid_expiry() {
        let expected_ts = 1_800_000_000_i64;
        let jwt = make_jwt(expected_ts);
        let exp = decode_jwt_exp(&jwt).unwrap();
        assert_eq!(exp.timestamp(), expected_ts);
    }

    #[test]
    fn test_decode_jwt_exp_rejects_malformed_and_missing_exp() {
        assert!(decode_jwt_exp("not-a-jwt").is_err());
        assert!(decode_jwt_exp("a.b").is_err());
        assert!(decode_jwt_exp("a.b.c.d").is_err());
        let no_exp = format!(
            "{}.{}.sig",
            URL_SAFE_NO_PAD.encode("{}"),
            URL_SAFE_NO_PAD.encode(r#"{"sub":"x"}"#)
        );
        assert!(decode_jwt_exp(&no_exp).is_err());
    }

    #[test]
    fn test_garmin_jwt_cache_debug_redacts_secrets() {
        let clock = Arc::new(FixedClock::new(
            DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
        ));
        let cache = GarminJwtCache::new(
            Client::new(),
            "https://personal.connectapi.garmin.com",
            "secret-personal-api-key",
            clock,
        )
        .unwrap();
        let dbg = format!("{cache:?}");
        assert!(!dbg.contains("secret-personal-api-key"));
        assert!(dbg.contains("[REDACTED]"));
    }

    #[test]
    fn test_parse_retry_after_handles_integer_and_http_date() {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::RETRY_AFTER, HeaderValue::from_static("45"));
        assert_eq!(parse_retry_after(&headers, now), Some(45));

        let future = (now + Duration::seconds(120)).to_rfc2822();
        headers.insert(
            reqwest::header::RETRY_AFTER,
            HeaderValue::from_str(&future).unwrap(),
        );
        assert_eq!(parse_retry_after(&headers, now), Some(120));

        headers.insert(
            reqwest::header::RETRY_AFTER,
            HeaderValue::from_static("not-a-delay"),
        );
        assert_eq!(parse_retry_after(&headers, now), None);
    }

    #[test]
    fn test_sanitize_body_snippet_truncates_and_strips_controls() {
        let mut bytes = b"line1\n\tline2\r".to_vec();
        bytes.extend(std::iter::repeat_n(b'x', 400));
        let snippet = sanitize_body_snippet(&bytes);
        assert!(snippet.len() <= 200);
        assert!(!snippet.contains('\n'));
        assert!(!snippet.contains('\r'));
    }

    #[test]
    fn test_sanitize_body_snippet_scrubs_secret_prefixes() {
        let raw =
            br#"{"error":"Bearer jwt123 AIzaTestKey99 sk-test-99","x-goog-api-key":"keyXYZ"}"#;
        let scrubbed = sanitize_body_snippet(raw);
        assert!(!scrubbed.contains("jwt123"));
        assert!(!scrubbed.contains("AIzaTestKey99"));
        assert!(!scrubbed.contains("sk-test-99"));
        assert!(!scrubbed.contains("keyXYZ"));
        assert!(scrubbed.contains("[REDACTED]"));
    }

    #[test]
    fn test_parse_token_response_accepts_raw_jwt_and_rejects_json_or_empty() {
        let jwt = make_jwt(1_800_000_000);
        let parsed = parse_token_response(
            format!("  {jwt}\n").as_bytes(),
            StatusCode::OK,
            12,
            "token_exchange",
        )
        .unwrap();
        assert_eq!(parsed.token.as_str(), jwt);

        assert!(matches!(
            parse_token_response(b"   ", StatusCode::OK, 5, "token_exchange"),
            Err(ProviderError::Decode { .. })
        ));
        assert!(matches!(
            parse_token_response(
                br#"{"access_token":"abc"}"#,
                StatusCode::OK,
                5,
                "token_exchange"
            ),
            Err(ProviderError::Decode { .. })
        ));
    }
}
