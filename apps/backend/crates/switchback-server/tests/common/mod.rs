#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]
//! Shared test fixtures, mock verifiers, HTTP helpers, SSE parser, and synthetic FIT/ZIP builders.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName};
use axum::http::{Method, Request, StatusCode};
use chrono::{TimeZone, Utc};
use serde_json::Value;
use switchback_server::AppState;
use switchback_server::config::{AppConfig, env_keys};
use switchback_server::error::AppError;
use switchback_server::integration::build_app_state;
use switchback_server::middleware::{
    CronOidcVerifier, DEV_LOCAL_TOKEN, TokenVerifier, VerifiedClaims,
};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt as _;

/// Deterministic 32-byte AES-256-GCM master KEK encoded as standard base64 (`[0x42; 32]`).
pub const TEST_KEK_BASE64: &str = "QkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkI=";

/// Static bearer token accepted by [`StaticCronVerifier`].
pub const VALID_CRON_OIDC_TOKEN: &str = "valid-cron-oidc";

/// Mock [`TokenVerifier`] that always denies access with `403 Forbidden`.
pub struct ForbiddenUserVerifier;

#[async_trait]
impl TokenVerifier for ForbiddenUserVerifier {
    async fn verify_user_token(
        &self,
        _auth_header: Option<&str>,
    ) -> Result<VerifiedClaims, AppError> {
        Err(AppError::Forbidden(
            "Authenticated account is not in the allowlist.".to_owned(),
        ))
    }
}

/// Mock [`CronOidcVerifier`] accepting only `Bearer valid-cron-oidc`.
pub struct StaticCronVerifier;

#[async_trait]
impl CronOidcVerifier for StaticCronVerifier {
    async fn verify_cron_token(&self, auth_header: Option<&str>) -> Result<String, AppError> {
        let expected = format!("Bearer {VALID_CRON_OIDC_TOKEN}");
        if auth_header.map(str::trim) == Some(expected.as_str()) {
            Ok("scheduler@switchback.iam.gserviceaccount.com".to_owned())
        } else {
            Err(AppError::Unauthorized(
                "Invalid or missing Google OIDC token.".to_owned(),
            ))
        }
    }
}

/// Builds a local-dev [`AppConfig`] matching the zero-network mock integration profile.
#[must_use]
pub fn build_local_dev_config() -> Arc<AppConfig> {
    let mut vars = BTreeMap::new();
    vars.insert(env_keys::APP_ENV.to_owned(), "local".to_owned());
    vars.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
    vars.insert(env_keys::STORAGE_MODE.to_owned(), "memory".to_owned());
    vars.insert(env_keys::PROVIDER_MODE.to_owned(), "mock".to_owned());
    vars.insert(env_keys::AI_MODE.to_owned(), "mock".to_owned());
    vars.insert(
        env_keys::MASTER_KEK_BASE64.to_owned(),
        TEST_KEK_BASE64.to_owned(),
    );
    vars.insert(
        env_keys::CORS_ALLOWED_ORIGINS.to_owned(),
        "http://localhost:5173".to_owned(),
    );
    Arc::new(AppConfig::from_map(&vars).expect("valid local dev config"))
}

/// Builds a seeded in-memory [`AppState`] with mock providers, mock AI, and dev auth bypass.
pub async fn build_local_dev_state() -> Arc<AppState> {
    let config = build_local_dev_config();
    build_app_state(config, CancellationToken::new())
        .await
        .expect("build local dev app state")
}

/// Builds an [`AppState`] with [`ForbiddenUserVerifier`] and [`StaticCronVerifier`].
pub async fn build_custom_verifier_state() -> Arc<AppState> {
    let base = build_local_dev_state().await;
    let mut state = (*base).clone();
    state.token_verifier = Arc::new(ForbiddenUserVerifier);
    state.cron_oidc_verifier = Arc::new(StaticCronVerifier);
    Arc::new(state)
}

/// Builds an [`AppState`] keeping `DevBypassVerifier` for user routes and using [`StaticCronVerifier`].
pub async fn build_state_with_cron_verifier() -> Arc<AppState> {
    let base = build_local_dev_state().await;
    let mut state = (*base).clone();
    state.cron_oidc_verifier = Arc::new(StaticCronVerifier);
    Arc::new(state)
}

/// Mock [`TokenVerifier`] authenticating an arbitrary unseeded athlete UID.
pub struct StaticUserVerifier {
    /// UID returned for valid requests.
    pub uid: String,
}

#[async_trait]
impl TokenVerifier for StaticUserVerifier {
    async fn verify_user_token(
        &self,
        auth_header: Option<&str>,
    ) -> Result<VerifiedClaims, AppError> {
        let expected = format!("Bearer {DEV_LOCAL_TOKEN}");
        if auth_header.map(str::trim) == Some(expected.as_str()) {
            Ok(VerifiedClaims {
                uid: switchback_domain::UserId::new(&self.uid).expect("valid test uid"),
                email: format!("{}@switchback.local", self.uid),
                email_verified: true,
                display_name: Some("Fresh Athlete".to_owned()),
                photo_url: None,
                auth_mode: switchback_domain::AuthMode::DevBypass,
            })
        } else {
            Err(AppError::Unauthorized("Invalid token.".to_owned()))
        }
    }
}

/// Builds an [`AppState`] whose user routes authenticate an unseeded UID (0 wellness days).
pub async fn build_state_for_fresh_user(uid: &str) -> Arc<AppState> {
    let base = build_local_dev_state().await;
    let mut state = (*base).clone();
    state.token_verifier = Arc::new(StaticUserVerifier {
        uid: uid.to_owned(),
    });
    Arc::new(state)
}

/// Sends a raw HTTP [`Request`] through `app` via `oneshot` and collects status, headers, and body.
pub async fn request_bytes(app: &Router, req: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let resp = app
        .clone()
        .oneshot(req)
        .await
        .expect("router oneshot succeeds");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), 16 * 1024 * 1024)
        .await
        .expect("read response body");
    (status, headers, bytes.to_vec())
}

/// Sends a request with an empty body and optional bearer token.
pub async fn send_empty(
    app: &Router,
    method: Method,
    uri: &str,
    bearer_token: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = bearer_token {
        builder = builder.header(AUTHORIZATION, format!("Bearer {tok}"));
    }
    let req = builder.body(Body::empty()).expect("build empty request");
    request_bytes(app, req).await
}

/// Parameters for [`send_json_with_headers`].
pub struct JsonRequest<'a> {
    /// HTTP method.
    pub method: Method,
    /// Target URI path (and optional query string).
    pub uri: &'a str,
    /// Optional bearer token (`Authorization: Bearer <token>`).
    pub bearer_token: Option<&'a str>,
    /// Additional request headers.
    pub extra_headers: &'a [(&'a str, &'a str)],
    /// JSON request body.
    pub body: &'a Value,
}

/// Sends a JSON request with optional bearer token and optional custom headers.
pub async fn send_json_with_headers(
    app: &Router,
    req: &JsonRequest<'_>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder()
        .method(req.method.clone())
        .uri(req.uri)
        .header(CONTENT_TYPE, "application/json");
    if let Some(tok) = req.bearer_token {
        builder = builder.header(AUTHORIZATION, format!("Bearer {tok}"));
    }
    for &(name, val) in req.extra_headers {
        let header_name = HeaderName::from_bytes(name.as_bytes()).expect("valid header name");
        builder = builder.header(header_name, val);
    }
    let payload = serde_json::to_vec(req.body).expect("serialize request json");
    let http_req = builder
        .body(Body::from(payload))
        .expect("build json request");
    request_bytes(app, http_req).await
}

/// Sends a JSON request using the default local dev token and decodes JSON output.
pub async fn send_dev_json(
    app: &Router,
    method: Method,
    uri: &str,
    body: &Value,
) -> (StatusCode, HeaderMap, Value) {
    let (status, headers, bytes) = send_json_with_headers(
        app,
        &JsonRequest {
            method,
            uri,
            bearer_token: Some(DEV_LOCAL_TOKEN),
            extra_headers: &[],
            body,
        },
    )
    .await;
    let json = decode_json(&bytes);
    (status, headers, json)
}

/// Sends a `GET` request using the default local dev token and decodes JSON output.
pub async fn get_dev_json(app: &Router, uri: &str) -> (StatusCode, HeaderMap, Value) {
    let (status, headers, bytes) = send_empty(app, Method::GET, uri, Some(DEV_LOCAL_TOKEN)).await;
    let json = decode_json(&bytes);
    (status, headers, json)
}

/// Decodes response bytes into a [`serde_json::Value`].
#[must_use]
pub fn decode_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("response body should be valid json")
}

/// Asserts an RFC 7807 `application/problem+json` response and returns the parsed JSON.
pub fn assert_problem_json(
    status: StatusCode,
    headers: &HeaderMap,
    bytes: &[u8],
    expected_status: StatusCode,
) -> Value {
    assert_eq!(
        status,
        expected_status,
        "body: {}",
        String::from_utf8_lossy(bytes)
    );
    let ct = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        ct.contains("application/problem+json"),
        "expected problem+json content-type, got '{ct}'"
    );
    let json = decode_json(bytes);
    assert_eq!(
        json["status"].as_u64(),
        Some(u64::from(expected_status.as_u16()))
    );
    assert!(
        json["correlation_id"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
    assert!(json["errors"].is_array());
    json
}

/// Parsed Server-Sent Event frame from `/api/v1/coach/conversations/{id}/messages`.
#[derive(Debug, Clone)]
pub struct SseFrame {
    /// SSE `event:` type name.
    pub event: String,
    /// Parsed JSON `data:` payload.
    pub data: Value,
}

/// Parses an SSE byte stream string into ordered [`SseFrame`] records.
#[must_use]
pub fn parse_sse_frames(raw: &str) -> Vec<SseFrame> {
    let normalized = raw.replace("\r\n", "\n");
    let mut frames = Vec::new();
    for block in normalized.split("\n\n") {
        let mut event_name: Option<String> = None;
        let mut data_lines: Vec<&str> = Vec::new();
        for line in block.lines() {
            if line.is_empty() || line.starts_with(':') {
                continue;
            }
            if let Some(ev) = line.strip_prefix("event:") {
                event_name = Some(ev.trim().to_owned());
            } else if let Some(d) = line.strip_prefix("data:") {
                data_lines.push(d.trim_start());
            }
        }
        if !data_lines.is_empty() {
            let joined = data_lines.join("\n");
            let data: Value =
                serde_json::from_str(&joined).expect("SSE data line must be valid JSON");
            frames.push(SseFrame {
                event: event_name.unwrap_or_else(|| "message".to_owned()),
                data,
            });
        }
    }
    frames
}

fn fit_crc16(bytes: &[u8]) -> u16 {
    const TABLE: [u16; 16] = [
        0x0000, 0xCC01, 0xD801, 0x1400, 0xF001, 0x3C00, 0x2800, 0xE401, 0xA001, 0x6C00, 0x7800,
        0xB401, 0x5000, 0x9C01, 0x8801, 0x4400,
    ];
    let mut crc: u16 = 0;
    for &byte in bytes {
        let tmp = TABLE[usize::from(crc & 0x0F)];
        crc = (crc >> 4) & 0x0FFF;
        crc ^= tmp ^ TABLE[usize::from(byte & 0x0F)];
        let tmp = TABLE[usize::from(crc & 0x0F)];
        crc = (crc >> 4) & 0x0FFF;
        crc ^= tmp ^ TABLE[usize::from((byte >> 4) & 0x0F)];
    }
    crc
}

/// Builds a minimal valid binary `.fit` file with valid ANT FIT SDK CRC-16 headers.
#[must_use]
pub fn build_synthetic_fit(record_count: u32) -> Vec<u8> {
    let mut data = Vec::new();
    let fit_epoch = Utc.with_ymd_and_hms(1989, 12, 31, 0, 0, 0).unwrap();
    let start_ts = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
    let fit_start = u32::try_from((start_ts - fit_epoch).num_seconds()).unwrap();

    // Definition + Data local 0: Session (mesg_num 18)
    data.extend_from_slice(&[0x40, 0x00, 0x00]);
    data.extend_from_slice(&18_u16.to_le_bytes());
    data.push(6);
    data.extend_from_slice(&[5, 1, 0x00]);
    data.extend_from_slice(&[2, 4, 0x86]);
    data.extend_from_slice(&[7, 4, 0x86]);
    data.extend_from_slice(&[9, 4, 0x86]);
    data.extend_from_slice(&[16, 1, 0x02]);
    data.extend_from_slice(&[20, 2, 0x84]);

    data.push(0x00);
    data.push(1);
    data.extend_from_slice(&fit_start.to_le_bytes());
    data.extend_from_slice(&(record_count * 1000).to_le_bytes());
    data.extend_from_slice(&1_000_000_u32.to_le_bytes());
    data.push(152);
    data.extend_from_slice(&285_u16.to_le_bytes());

    // Definition + Data local 1: Lap (mesg_num 19)
    data.extend_from_slice(&[0x41, 0x00, 0x00]);
    data.extend_from_slice(&19_u16.to_le_bytes());
    data.push(3);
    data.extend_from_slice(&[2, 4, 0x86]);
    data.extend_from_slice(&[7, 4, 0x86]);
    data.extend_from_slice(&[15, 1, 0x02]);

    data.push(0x01);
    data.extend_from_slice(&fit_start.to_le_bytes());
    data.extend_from_slice(&(record_count * 1000).to_le_bytes());
    data.push(152);

    // Definition + Data local 2: Record (mesg_num 20)
    data.extend_from_slice(&[0x42, 0x00, 0x00]);
    data.extend_from_slice(&20_u16.to_le_bytes());
    data.push(4);
    data.extend_from_slice(&[253, 4, 0x86]);
    data.extend_from_slice(&[3, 1, 0x02]);
    data.extend_from_slice(&[7, 2, 0x84]);
    data.extend_from_slice(&[4, 1, 0x02]);

    for offset in 0..record_count {
        data.push(0x02);
        data.extend_from_slice(&(fit_start + offset).to_le_bytes());
        data.push(148);
        data.extend_from_slice(&260_u16.to_le_bytes());
        data.push(88);
    }

    let data_len = u32::try_from(data.len()).unwrap();
    let mut header = vec![14, 0x20, 0x00, 0x08];
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(b".FIT");
    let h_crc = fit_crc16(&header);
    header.extend_from_slice(&h_crc.to_le_bytes());

    let mut fit = header;
    fit.extend_from_slice(&data);
    let d_crc = fit_crc16(&data);
    fit.extend_from_slice(&d_crc.to_le_bytes());
    fit
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = if (crc & 1) == 1 { 0xEDB8_8320 } else { 0 };
            crc = (crc >> 1) ^ mask;
        }
    }
    !crc
}

struct BitWriter {
    bytes: Vec<u8>,
    acc: u32,
    bits: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            acc: 0,
            bits: 0,
        }
    }

    fn write_lsb(&mut self, val: u32, count: u8) {
        self.acc |= val << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.bytes.push((self.acc & 0xFF) as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    fn write_msb(&mut self, code: u16, count: u8) {
        for shift in (0..count).rev() {
            let bit = u32::from((code >> shift) & 1);
            self.write_lsb(bit, 1);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.bytes.push((self.acc & 0xFF) as u8);
        }
        self.bytes
    }
}

/// Builds a valid RFC 1951 fixed-Huffman deflate stream expanding to `1 + repeat_258 * 258` zeroes.
fn deflate_zeroes(repeat_258: usize) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    w.write_lsb(1, 1); // BFINAL = 1
    w.write_lsb(1, 2); // BTYPE = 01 (fixed Huffman)
    w.write_msb(0b0011_0000, 8); // literal 0x00
    for _ in 0..repeat_258 {
        w.write_msb(0b1100_0101, 8); // length 258 (symbol 285)
        w.write_msb(0, 5); // distance 1 (symbol 0)
    }
    w.write_msb(0, 7); // end-of-block (symbol 256)
    (w.finish(), 1 + repeat_258 * 258)
}

/// Builds a minimal single-entry ZIP archive (`Stored` method) with arbitrary entry path.
#[must_use]
pub fn build_stored_zip(entry_name: &str, content: &[u8]) -> Vec<u8> {
    let crc = crc32_ieee(content);
    let size = u32::try_from(content.len()).expect("zip content size fits u32");
    assemble_single_entry_zip(entry_name.as_bytes(), 0, crc, size, content)
}

/// Builds a high-compression deflated ZIP bomb (`1 + repeat_258 * 258` zeroes).
#[must_use]
pub fn build_deflated_zip_bomb(entry_name: &str, repeat_258: usize) -> Vec<u8> {
    let (compressed, raw_len) = deflate_zeroes(repeat_258);
    let raw = vec![0_u8; raw_len];
    let crc = crc32_ieee(&raw);
    let uncomp_size = u32::try_from(raw_len).expect("uncompressed size fits u32");
    assemble_single_entry_zip(entry_name.as_bytes(), 8, crc, uncomp_size, &compressed)
}

fn assemble_single_entry_zip(
    name: &[u8],
    method: u16,
    crc: u32,
    uncompressed_size: u32,
    payload: &[u8],
) -> Vec<u8> {
    let compressed_size = u32::try_from(payload.len()).expect("zip payload size fits u32");
    let name_len = u16::try_from(name.len()).expect("entry name fits u16");
    let mut out = Vec::new();
    // Local file header
    out.extend_from_slice(&0x0403_4B50_u32.to_le_bytes());
    out.extend_from_slice(&20_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&method.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&compressed_size.to_le_bytes());
    out.extend_from_slice(&uncompressed_size.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(payload);

    let cd_offset = u32::try_from(out.len()).expect("cd offset fits u32");
    // Central directory header
    out.extend_from_slice(&0x0201_4B50_u32.to_le_bytes());
    out.extend_from_slice(&20_u16.to_le_bytes());
    out.extend_from_slice(&20_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&method.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&compressed_size.to_le_bytes());
    out.extend_from_slice(&uncompressed_size.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(name);

    let cd_size = u32::try_from(out.len()).expect("cd end fits u32") - cd_offset;
    // End of central directory
    out.extend_from_slice(&0x0605_4B50_u32.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out
}

/// Builds a `multipart/form-data` body containing `file` and optional `name` override field.
#[must_use]
pub fn build_multipart_upload(
    boundary: &str,
    filename: &str,
    file_bytes: &[u8],
    name_override: Option<&str>,
) -> Vec<u8> {
    let mut body = Vec::new();
    if let Some(name) = name_override {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n{name}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}
