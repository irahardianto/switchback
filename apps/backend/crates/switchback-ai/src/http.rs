//! Shared internal HTTP security, retry-header, bounded-read, and SSE parsing helpers.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::header::HeaderMap;
use reqwest::redirect::Policy;
use url::{Host, Url};

use crate::error::AiError;

/// Maximum buffered bytes permitted for a single SSE event before failing closed.
const MAX_SSE_BUFFER_BYTES: usize = 2 * 1024 * 1024;

/// Maximum characters included in sanitized upstream error snippets.
const MAX_ERROR_SNIPPET_CHARS: usize = 240;

/// Maximum allowed length for a vendor model identifier.
const MAX_MODEL_ID_LEN: usize = 128;

/// Validates an upstream AI base URL against HTTPS and SSRF invariants.
///
/// Rejects userinfo, query strings, fragments, cloud metadata hosts, and private IPs.
/// Plain `http://` is permitted only for loopback literals (`127.0.0.1`, `::1`, `localhost`)
/// when `allow_loopback_http` is explicitly enabled for local tests/emulators.
pub(crate) fn validate_base_url(url: &Url, allow_loopback_http: bool) -> Result<(), AiError> {
    validate_url_components(url)?;
    let Some(host) = url.host() else {
        return Err(AiError::SsrfRejected(
            "base URL is missing a host".to_owned(),
        ));
    };
    let is_loopback = is_loopback_host(&host);
    validate_scheme_and_loopback(url.scheme(), is_loopback, allow_loopback_http)?;
    if !is_loopback {
        validate_public_host(&host)?;
    }
    Ok(())
}

fn validate_url_components(url: &Url) -> Result<(), AiError> {
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AiError::SsrfRejected(
            "base URL must not contain userinfo credentials".to_owned(),
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AiError::SsrfRejected(
            "base URL must not contain query parameters or fragments".to_owned(),
        ));
    }
    Ok(())
}

fn validate_scheme_and_loopback(
    scheme: &str,
    is_loopback: bool,
    allow_loopback_http: bool,
) -> Result<(), AiError> {
    match scheme {
        "https" if is_loopback && !allow_loopback_http => Err(AiError::SsrfRejected(
            "loopback AI endpoints are disallowed unless explicitly enabled".to_owned(),
        )),
        "https" => Ok(()),
        "http" if allow_loopback_http && is_loopback => Ok(()),
        "http" => Err(AiError::SsrfRejected(
            "http scheme is forbidden for non-loopback or production AI endpoints".to_owned(),
        )),
        other => Err(AiError::SsrfRejected(format!(
            "unsupported URL scheme '{other}'"
        ))),
    }
}

fn is_loopback_host(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => domain
            .trim_end_matches('.')
            .eq_ignore_ascii_case("localhost"),
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    }
}

fn validate_public_host(host: &Host<&str>) -> Result<(), AiError> {
    match host {
        Host::Domain(domain) => {
            let lower = domain.trim_end_matches('.').to_ascii_lowercase();
            if lower == "metadata.google.internal"
                || lower == "metadata.goog"
                || lower.ends_with(".internal")
                || std::path::Path::new(&lower)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("local"))
            {
                return Err(AiError::SsrfRejected(format!(
                    "internal metadata host '{domain}' is forbidden"
                )));
            }
            Ok(())
        }
        Host::Ipv4(ip) => {
            if is_disallowed_ipv4(*ip) {
                return Err(AiError::SsrfRejected(format!(
                    "non-public IPv4 address '{ip}' is forbidden"
                )));
            }
            Ok(())
        }
        Host::Ipv6(ip) => {
            if is_disallowed_ipv6(*ip) {
                return Err(AiError::SsrfRejected(format!(
                    "non-public IPv6 address '{ip}' is forbidden"
                )));
            }
            Ok(())
        }
    }
}

const fn is_cgnat_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    octets[0] == 100 && (octets[1] & 0b1100_0000) == 64
}

const fn is_routable_block_disallowed(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified()
}

const fn is_disallowed_ipv4(ip: Ipv4Addr) -> bool {
    let reserved = ip.is_multicast() || ip.is_broadcast() || ip.is_documentation();
    is_routable_block_disallowed(ip) || reserved || is_cgnat_ipv4(ip)
}

fn is_disallowed_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_disallowed_ipv4(mapped);
    }
    let seg0 = ip.segments()[0];
    let is_ula_or_link_local = (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80;
    let is_special = ip.is_loopback() || ip.is_unspecified() || ip.is_multicast();
    is_special || is_ula_or_link_local
}

/// Validates an API key is non-empty after trimming and free of header-injection characters.
pub(crate) fn validate_api_key(raw: &str, provider: &str) -> Result<String, AiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AiError::BadRequest(format!(
            "{provider} api key cannot be empty"
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(AiError::BadRequest(format!(
            "{provider} api key contains disallowed control characters"
        )));
    }
    Ok(trimmed.to_owned())
}

/// Validates a model identifier interpolated into URL paths (strict no-slash allowlist).
pub(crate) fn validate_path_model_id(model: &str) -> Result<(), AiError> {
    if model.is_empty() || model.len() > MAX_MODEL_ID_LEN {
        return Err(AiError::BadRequest(format!(
            "model identifier length must be 1..={MAX_MODEL_ID_LEN}"
        )));
    }
    if model.contains("..")
        || !model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(AiError::BadRequest(
            "model identifier contains disallowed path characters".to_owned(),
        ));
    }
    Ok(())
}

/// Validates a model identifier sent inside a JSON body (permits vendor `/` and `:`).
pub(crate) fn validate_body_model_id(model: &str) -> Result<(), AiError> {
    if model.is_empty() || model.len() > MAX_MODEL_ID_LEN {
        return Err(AiError::BadRequest(format!(
            "model identifier length must be 1..={MAX_MODEL_ID_LEN}"
        )));
    }
    if !model
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
    {
        return Err(AiError::BadRequest(
            "model identifier contains disallowed characters".to_owned(),
        ));
    }
    Ok(())
}

/// Builds a hardened `reqwest::Client` that refuses redirects so secrets never leak cross-origin.
pub(crate) fn build_http_client(timeout: Duration) -> Result<reqwest::Client, AiError> {
    let connect_timeout = timeout.min(Duration::from_secs(10));
    reqwest::Client::builder()
        .redirect(Policy::none())
        .connect_timeout(connect_timeout)
        .timeout(timeout)
        .user_agent("switchback-ai/0.1")
        .build()
        .map_err(|err| AiError::Transport(format!("failed to build http client: {err}")))
}

/// Parses an HTTP `Retry-After` header into whole seconds (integer delta or IMF-fixdate).
pub(crate) fn parse_retry_after_secs(headers: &HeaderMap) -> Option<u64> {
    let raw = headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim();
    if let Ok(seconds) = raw.parse::<u64>() {
        return Some(seconds);
    }
    let retry_at = DateTime::parse_from_rfc2822(raw).ok()?.with_timezone(&Utc);
    let delta = retry_at.signed_duration_since(Utc::now()).num_seconds();
    u64::try_from(delta.max(0)).ok()
}

/// Reads an HTTP response body while enforcing an upper byte limit to prevent OOM.
pub(crate) async fn read_bounded_bytes(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, AiError> {
    if let Some(len) = response.content_length()
        && usize::try_from(len).is_ok_and(|parsed| parsed > max_bytes)
    {
        return Err(AiError::InvalidResponse(format!(
            "upstream response exceeds {max_bytes} byte limit"
        )));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(map_reqwest_error)? {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(AiError::InvalidResponse(format!(
                "upstream response exceeds {max_bytes} byte limit"
            )));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Maps a `reqwest::Error` into `AiError::Timeout` or `AiError::Transport` without leaking URLs.
pub(crate) fn map_reqwest_error(err: reqwest::Error) -> AiError {
    let is_timeout = err.is_timeout();
    let sanitized = err.without_url().to_string();
    if is_timeout {
        AiError::Timeout(sanitized)
    } else {
        AiError::Transport(sanitized)
    }
}

/// Extracts a safe, bounded single-line snippet from an upstream error body with secret redaction.
pub(crate) fn sanitize_error_snippet(bytes: &[u8]) -> String {
    let raw = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    for ch in raw.chars() {
        if out.chars().count() >= MAX_ERROR_SNIPPET_CHARS {
            break;
        }
        if ch.is_control() {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    switchback_domain::scrub_secret_patterns(out.trim())
}

/// Maps a non-success upstream AI HTTP response into a typed [`AiError`] with redacted debug logging.
pub(crate) async fn map_upstream_http_error(
    provider: &'static str,
    status: reqwest::StatusCode,
    retry_after_secs: Option<u64>,
    response: reqwest::Response,
) -> AiError {
    let snippet = read_bounded_bytes(response, 16 * 1024)
        .await
        .map(|bytes| sanitize_error_snippet(&bytes))
        .unwrap_or_default();
    tracing::debug!(
        provider,
        status = status.as_u16(),
        snippet = %snippet,
        "upstream AI error response body"
    );
    match status {
        reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
            AiError::Unauthorized(format!(
                "Upstream rejected the API key (HTTP {}).",
                status.as_u16()
            ))
        }
        reqwest::StatusCode::TOO_MANY_REQUESTS => AiError::RateLimited { retry_after_secs },
        reqwest::StatusCode::SERVICE_UNAVAILABLE => AiError::Overloaded(format!(
            "Upstream service overloaded (HTTP {}).",
            status.as_u16()
        )),
        s if s.as_u16() == 529 => {
            AiError::Overloaded("Upstream service overloaded (HTTP 529).".to_owned())
        }
        reqwest::StatusCode::BAD_REQUEST
        | reqwest::StatusCode::PAYLOAD_TOO_LARGE
        | reqwest::StatusCode::UNSUPPORTED_MEDIA_TYPE
        | reqwest::StatusCode::UNPROCESSABLE_ENTITY => AiError::BadRequest(format!(
            "Upstream rejected the request (HTTP {}).",
            status.as_u16()
        )),
        _ => AiError::InvalidResponse(format!(
            "Upstream returned an unexpected error (HTTP {}).",
            status.as_u16()
        )),
    }
}

/// Metadata identifying a non-streaming upstream LLM call for structured logs.
pub(crate) struct AiCallMeta<'a> {
    pub(crate) provider: &'static str,
    pub(crate) model: &'a str,
    pub(crate) operation: &'static str,
    pub(crate) started: std::time::Instant,
}

/// Emits a structured debug log at the start of an LLM request.
pub(crate) fn log_ai_request_start(meta: &AiCallMeta<'_>) {
    tracing::debug!(
        provider = meta.provider,
        model = meta.model,
        operation = meta.operation,
        "ai request started"
    );
}

/// Emits a structured info log upon successful completion of an LLM request.
pub(crate) fn log_ai_request_success(meta: &AiCallMeta<'_>, usage: &crate::usage::TokenUsage) {
    tracing::info!(
        provider = meta.provider,
        model = meta.model,
        operation = meta.operation,
        duration_ms = meta.started.elapsed().as_millis(),
        input_tokens = usage.input_tokens,
        output_tokens = usage.output_tokens,
        "ai request succeeded"
    );
}

/// Emits a structured warn log when an upstream LLM request fails with a non-success HTTP status.
pub(crate) fn log_ai_request_failure(
    meta: &AiCallMeta<'_>,
    status: reqwest::StatusCode,
    err: &AiError,
) {
    tracing::warn!(
        provider = meta.provider,
        model = meta.model,
        operation = meta.operation,
        status = status.as_u16(),
        duration_ms = meta.started.elapsed().as_millis(),
        error = %err,
        "ai request failed"
    );
}

/// Joins a base URL and relative path segments cleanly without losing existing path prefixes.
pub(crate) fn join_url_path(base: &Url, suffix: &str) -> Result<Url, AiError> {
    let base_trimmed = base.as_str().trim_end_matches('/');
    let suffix_trimmed = suffix.trim_start_matches('/');
    Url::parse(&format!("{base_trimmed}/{suffix_trimmed}"))
        .map_err(|err| AiError::BadRequest(format!("invalid joined endpoint URL: {err}")))
}

/// Incremental byte-buffer parser for Server-Sent Events (`text/event-stream`).
#[derive(Debug, Default)]
pub(crate) struct SseParser {
    buffer: String,
    data_lines: Vec<String>,
}

impl SseParser {
    /// Creates an empty [`SseParser`].
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Feeds a chunk of UTF-8 text and returns all completed SSE `data` payloads.
    pub(crate) fn push_str(&mut self, chunk: &str) -> Result<Vec<String>, AiError> {
        if self.buffer.len().saturating_add(chunk.len()) > MAX_SSE_BUFFER_BYTES {
            return Err(AiError::InvalidResponse(
                "sse event buffer exceeded maximum allowed size".to_owned(),
            ));
        }
        self.buffer.push_str(chunk);
        let mut events = Vec::new();
        while let Some(newline_idx) = self.buffer.find('\n') {
            let line = self.buffer[..newline_idx].trim_end_matches('\r').to_owned();
            self.buffer.drain(..=newline_idx);
            self.process_line(&line, &mut events);
        }
        Ok(events)
    }

    /// Flushes any trailing buffered line at EOF.
    pub(crate) fn finish(&mut self) -> Vec<String> {
        let mut events = Vec::new();
        if !self.buffer.is_empty() {
            let trailing = std::mem::take(&mut self.buffer);
            let line = trailing.trim_end_matches('\r');
            self.process_line(line, &mut events);
        }
        self.flush_event(&mut events);
        events
    }

    fn process_line(&mut self, line: &str, events: &mut Vec<String>) {
        if line.is_empty() {
            self.flush_event(events);
            return;
        }
        if line.starts_with(':') {
            return;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            let payload = rest.strip_prefix(' ').unwrap_or(rest);
            self.data_lines.push(payload.to_owned());
        }
    }

    fn flush_event(&mut self, events: &mut Vec<String>) {
        if !self.data_lines.is_empty() {
            events.push(self.data_lines.join("\n"));
            self.data_lines.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use reqwest::header::HeaderValue;

    use super::*;

    #[test]
    fn test_validate_base_url_enforces_https_and_ssrf_rules() {
        let valid_https = Url::parse("https://api.typesafe.ai").unwrap();
        assert!(validate_base_url(&valid_https, false).is_ok());

        let loopback_http = Url::parse("http://127.0.0.1:8080").unwrap();
        assert!(matches!(
            validate_base_url(&loopback_http, false),
            Err(AiError::SsrfRejected(_))
        ));
        assert!(validate_base_url(&loopback_http, true).is_ok());

        let rejected = [
            "http://api.typesafe.ai",
            "https://user:pass@api.typesafe.ai",
            "https://api.typesafe.ai?key=secret",
            "https://api.typesafe.ai#frag",
            "http://169.254.169.254/latest",
            "https://metadata.google.internal",
            "https://10.0.0.1",
            "https://192.168.1.5",
            "https://172.16.0.2",
            "https://100.64.0.1",
            "https://[::ffff:127.0.0.1]",
            "https://[fe80::1]",
            "https://[fc00::1]",
            "https://192.0.2.1",
            "https://198.51.100.1",
            "https://203.0.113.1",
            "ftp://api.typesafe.ai",
        ];
        for raw in rejected {
            let parsed = Url::parse(raw).unwrap();
            assert!(
                matches!(
                    validate_base_url(&parsed, true),
                    Err(AiError::SsrfRejected(_))
                ),
                "expected SSRF rejection for {raw}"
            );
        }

        let localhost_dot = Url::parse("https://localhost.").unwrap();
        assert!(matches!(
            validate_base_url(&localhost_dot, false),
            Err(AiError::SsrfRejected(_))
        ));
    }

    #[test]
    fn test_sanitize_error_snippet_scrubs_secret_prefixes() {
        let raw = b"auth failed: Bearer tok123, AIzaTestKey99, sk-test-99, x-goog-api-key: keyXYZ";
        let scrubbed = sanitize_error_snippet(raw);
        assert!(!scrubbed.contains("tok123"));
        assert!(!scrubbed.contains("AIzaTestKey99"));
        assert!(!scrubbed.contains("sk-test-99"));
        assert!(!scrubbed.contains("keyXYZ"));
        assert!(scrubbed.contains("[REDACTED]"));
    }

    #[test]
    fn test_validate_model_ids_reject_traversal_and_control_chars() {
        assert!(validate_path_model_id("gemini-3.5-flash-lite").is_ok());
        assert!(validate_path_model_id("jev-1.14.0").is_ok());
        assert!(validate_path_model_id("../admin").is_err());
        assert!(validate_path_model_id("models/gemini").is_err());
        assert!(validate_path_model_id("").is_err());

        assert!(validate_body_model_id("google/gemini-3.5-flash-lite").is_ok());
        assert!(validate_body_model_id("openai/gpt-4o-mini:free").is_ok());
        assert!(validate_body_model_id("bad model\n").is_err());
    }

    #[test]
    fn test_parse_retry_after_secs_handles_integer_and_invalid_values() {
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::RETRY_AFTER, HeaderValue::from_static("7"));
        assert_eq!(parse_retry_after_secs(&headers), Some(7));

        headers.insert(
            reqwest::header::RETRY_AFTER,
            HeaderValue::from_static("nope"),
        );
        assert_eq!(parse_retry_after_secs(&headers), None);
    }

    #[test]
    fn test_sse_parser_handles_split_chunks_crlf_comments_and_multiline_data() {
        let mut parser = SseParser::new();
        assert!(parser.push_str(": keepalive\r\n").unwrap().is_empty());
        assert!(parser.push_str("event: message\r\nda").unwrap().is_empty());
        let batch = parser
            .push_str("ta: {\"a\":1}\r\ndata: {\"b\":2}\r\n\r\ndata: [DONE]\n\n")
            .unwrap();
        assert_eq!(batch, vec!["{\"a\":1}\n{\"b\":2}", "[DONE]"]);
        assert!(parser.push_str("data: trailing").unwrap().is_empty());
        assert_eq!(parser.finish(), vec!["trailing"]);
    }

    #[test]
    fn test_join_url_path_preserves_existing_prefix() {
        let base = Url::parse("https://openrouter.ai/api/").unwrap();
        let joined = join_url_path(&base, "/v1/chat/completions").unwrap();
        assert_eq!(
            joined.as_str(),
            "https://openrouter.ai/api/v1/chat/completions"
        );
    }
}
