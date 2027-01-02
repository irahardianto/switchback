//! Lightweight Cloud Firestore v1 REST client over `reqwest` (`rustls`).
//!
//! Avoids gRPC / `tonic` / `prost` / `gcloud-sdk` bloat while staying 100% compatible
//! with `FIRESTORE_EMULATOR_HOST` and production GCE metadata authentication.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use chrono::{DateTime, SecondsFormat, Utc};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use switchback_domain::validate_doc_id;
use tokio::sync::RwLock;

/// Soft warning threshold for serialized Firestore document payloads (256 KiB).
pub const DOC_SOFT_WARN_BYTES: usize = 256 * 1024;
/// Hard app-level document payload guard (512 KiB, well under Firestore's 1 MiB limit).
pub const DOC_HARD_MAX_BYTES: usize = 512 * 1024;
/// Default outbound HTTP timeout for Firestore REST requests.
pub const FIRESTORE_TIMEOUT: Duration = Duration::from_secs(10);

/// Errors produced by Firestore REST operations and value encoding/decoding.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FirestoreError {
    /// A path segment violated the strict Firestore document ID allowlist.
    #[error("invalid Firestore path: {0}")]
    InvalidPath(String),
    /// A value failed encoding (e.g., non-finite float) or exceeded size limits.
    #[error("Firestore codec error: {0}")]
    Codec(String),
    /// Authentication token fetch failed.
    #[error("Firestore auth token error: {0}")]
    Auth(String),
    /// HTTP transport or unexpected status error.
    #[error("Firestore REST error (status {status:?}): {message}")]
    Http {
        /// Optional HTTP status code if a response was received.
        status: Option<u16>,
        /// Sanitized error summary.
        message: String,
    },
}

/// Provides `OAuth2` bearer tokens for Firestore v1 REST requests.
#[async_trait]
pub trait AccessTokenProvider: Send + Sync {
    /// Returns a bearer token suitable for the `Authorization: Bearer <token>` header.
    ///
    /// # Errors
    /// Returns [`FirestoreError::Auth`] if a token cannot be obtained.
    async fn bearer_token(&self) -> Result<String, FirestoreError>;
}

/// Emulator token provider returning `"owner"` per Firestore emulator conventions.
#[derive(Debug, Default)]
pub struct EmulatorTokenProvider;

#[async_trait]
impl AccessTokenProvider for EmulatorTokenProvider {
    async fn bearer_token(&self) -> Result<String, FirestoreError> {
        Ok("owner".to_owned())
    }
}

/// Static token provider useful for unit tests against loopback HTTP servers.
#[derive(Debug)]
pub struct StaticTokenProvider(pub String);

#[async_trait]
impl AccessTokenProvider for StaticTokenProvider {
    async fn bearer_token(&self) -> Result<String, FirestoreError> {
        Ok(self.0.clone())
    }
}

struct CachedToken {
    value: String,
    expires_at: Instant,
}

/// GCE metadata server token provider with in-memory caching and 5-minute refresh buffer.
pub struct MetadataTokenProvider {
    client: Client,
    endpoint: String,
    cache: RwLock<Option<CachedToken>>,
}

impl MetadataTokenProvider {
    /// Default Cloud Run / GCE metadata token endpoint.
    pub const DEFAULT_ENDPOINT: &str = "http://metadata.google.internal/computeMetadata/v1/instance/service-accounts/default/token";

    /// Constructs a metadata token provider using the given HTTP client and endpoint.
    #[must_use]
    pub fn new(client: Client, endpoint: impl Into<String>) -> Self {
        Self {
            client,
            endpoint: endpoint.into(),
            cache: RwLock::new(None),
        }
    }
}

#[derive(Deserialize)]
struct MetadataTokenResponse {
    access_token: String,
    expires_in: u64,
}

#[async_trait]
impl AccessTokenProvider for MetadataTokenProvider {
    async fn bearer_token(&self) -> Result<String, FirestoreError> {
        {
            let guard = self.cache.read().await;
            if let Some(cached) = guard.as_ref()
                && Instant::now() < cached.expires_at
            {
                return Ok(cached.value.clone());
            }
        }

        let response = self
            .client
            .get(&self.endpoint)
            .header("Metadata-Flavor", "Google")
            .send()
            .await
            .map_err(|err| FirestoreError::Auth(format!("metadata request failed: {err}")))?;

        if !response.status().is_success() {
            return Err(FirestoreError::Auth(format!(
                "metadata server returned HTTP {}",
                response.status().as_u16()
            )));
        }

        let body: MetadataTokenResponse = response.json().await.map_err(|err| {
            FirestoreError::Auth(format!("invalid metadata token payload: {err}"))
        })?;

        let ttl_secs = body.expires_in.saturating_sub(300).max(30);
        let mut guard = self.cache.write().await;
        *guard = Some(CachedToken {
            value: body.access_token.clone(),
            expires_at: Instant::now() + Duration::from_secs(ttl_secs),
        });
        Ok(body.access_token)
    }
}

/// Typed representation of a Firestore v1 REST `Value` object.
#[derive(Debug, Clone, PartialEq)]
pub enum FsValue {
    /// UTF-8 string (`stringValue`).
    String(String),
    /// Signed 64-bit integer encoded on the wire as a JSON string (`integerValue`).
    Integer(i64),
    /// Finite IEEE-754 float64 (`doubleValue`).
    Double(f64),
    /// Boolean (`booleanValue`).
    Boolean(bool),
    /// Explicit null (`nullValue`).
    Null,
    /// UTC timestamp encoded as RFC 3339 with microseconds (`timestampValue`).
    Timestamp(DateTime<Utc>),
    /// Ordered array (`arrayValue`).
    Array(Vec<FsValue>),
    /// Nested field map (`mapValue`).
    Map(BTreeMap<String, FsValue>),
    /// Raw bytes encoded as standard base64 (`bytesValue`).
    Bytes(Vec<u8>),
}

impl FsValue {
    /// Converts a finite `f64` into [`FsValue::Double`].
    ///
    /// # Errors
    /// Returns [`FirestoreError::Codec`] if `v` is `NaN` or infinite.
    pub fn finite_double(v: f64) -> Result<Self, FirestoreError> {
        if !v.is_finite() {
            return Err(FirestoreError::Codec(
                "non-finite float rejected".to_owned(),
            ));
        }
        Ok(Self::Double(v))
    }

    /// Encodes this value into the Firestore v1 REST JSON representation.
    ///
    /// # Errors
    /// Returns [`FirestoreError::Codec`] if a nested float is non-finite.
    pub fn to_json(&self) -> Result<Value, FirestoreError> {
        match self {
            Self::String(s) => Ok(json!({ "stringValue": s })),
            Self::Integer(i) => Ok(json!({ "integerValue": i.to_string() })),
            Self::Double(d) => {
                if !d.is_finite() {
                    return Err(FirestoreError::Codec(
                        "non-finite float rejected".to_owned(),
                    ));
                }
                Ok(json!({ "doubleValue": d }))
            }
            Self::Boolean(b) => Ok(json!({ "booleanValue": b })),
            Self::Null => Ok(json!({ "nullValue": Value::Null })),
            Self::Timestamp(ts) => Ok(json!({
                "timestampValue": ts.to_rfc3339_opts(SecondsFormat::Micros, true)
            })),
            Self::Array(items) => {
                let mut encoded = Vec::with_capacity(items.len());
                for item in items {
                    encoded.push(item.to_json()?);
                }
                Ok(json!({ "arrayValue": { "values": encoded } }))
            }
            Self::Map(fields) => {
                let mut map = Map::with_capacity(fields.len());
                for (k, v) in fields {
                    map.insert(k.clone(), v.to_json()?);
                }
                Ok(json!({ "mapValue": { "fields": Value::Object(map) } }))
            }
            Self::Bytes(raw) => Ok(json!({ "bytesValue": BASE64_STANDARD.encode(raw) })),
        }
    }

    /// Decodes a Firestore v1 REST JSON `Value` object.
    ///
    /// # Errors
    /// Returns [`FirestoreError::Codec`] on malformed value tags or types.
    pub fn from_json(value: &Value) -> Result<Self, FirestoreError> {
        let obj = value.as_object().ok_or_else(|| {
            FirestoreError::Codec("Firestore value must be a JSON object".to_owned())
        })?;
        decode_scalar_value(obj)
            .or_else(|| decode_compound_value(obj))
            .unwrap_or_else(|| {
                Err(FirestoreError::Codec(
                    "unrecognized Firestore value tag".to_owned(),
                ))
            })
    }

    /// Borrows string value if this is [`FsValue::String`].
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Returns integer value if this is [`FsValue::Integer`].
    #[must_use]
    pub const fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// Returns float value accepting both [`FsValue::Double`] and [`FsValue::Integer`].
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // ALLOW: Intentional Firestore numeric coercion per db_contracts.md §3.2.
    pub const fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Double(d) => Some(*d),
            Self::Integer(i) => Some(*i as f64),
            _ => None,
        }
    }

    /// Returns boolean value if this is [`FsValue::Boolean`].
    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    /// Returns UTC timestamp if this is [`FsValue::Timestamp`].
    #[must_use]
    pub const fn as_timestamp(&self) -> Option<DateTime<Utc>> {
        match self {
            Self::Timestamp(ts) => Some(*ts),
            _ => None,
        }
    }

    /// Borrows array elements if this is [`FsValue::Array`].
    #[must_use]
    pub fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    /// Borrows map entries if this is [`FsValue::Map`].
    #[must_use]
    pub const fn as_map(&self) -> Option<&BTreeMap<String, Self>> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }
}

fn decode_scalar_value(
    obj: &serde_json::Map<String, Value>,
) -> Option<Result<FsValue, FirestoreError>> {
    if let Some(s) = obj.get("stringValue") {
        return Some(
            s.as_str()
                .map(|v| FsValue::String(v.to_owned()))
                .ok_or_else(|| FirestoreError::Codec("stringValue must be string".to_owned())),
        );
    }
    if let Some(i) = obj.get("integerValue") {
        return Some(decode_integer_value(i));
    }
    if let Some(d) = obj.get("doubleValue") {
        return Some(
            d.as_f64()
                .filter(|v| v.is_finite())
                .map(FsValue::Double)
                .ok_or_else(|| {
                    FirestoreError::Codec("doubleValue must be finite number".to_owned())
                }),
        );
    }
    if let Some(b) = obj.get("booleanValue") {
        return Some(
            b.as_bool()
                .map(FsValue::Boolean)
                .ok_or_else(|| FirestoreError::Codec("booleanValue must be bool".to_owned())),
        );
    }
    obj.contains_key("nullValue").then_some(Ok(FsValue::Null))
}

fn decode_compound_value(
    obj: &serde_json::Map<String, Value>,
) -> Option<Result<FsValue, FirestoreError>> {
    if let Some(ts) = obj.get("timestampValue") {
        return Some(decode_timestamp_value(ts));
    }
    if let Some(arr) = obj.get("arrayValue") {
        return Some(decode_array_value(arr));
    }
    if let Some(map_val) = obj.get("mapValue") {
        return Some(decode_map_value(map_val));
    }
    obj.get("bytesValue").map(decode_bytes_value)
}

fn decode_integer_value(i: &Value) -> Result<FsValue, FirestoreError> {
    let parsed = match i {
        Value::String(s) => s
            .parse::<i64>()
            .map_err(|_| FirestoreError::Codec(format!("invalid integerValue '{s}'")))?,
        Value::Number(n) => n
            .as_i64()
            .ok_or_else(|| FirestoreError::Codec("integerValue out of i64 range".to_owned()))?,
        _ => {
            return Err(FirestoreError::Codec(
                "integerValue must be string".to_owned(),
            ));
        }
    };
    Ok(FsValue::Integer(parsed))
}

fn decode_timestamp_value(ts: &Value) -> Result<FsValue, FirestoreError> {
    let raw = ts
        .as_str()
        .ok_or_else(|| FirestoreError::Codec("timestampValue must be string".to_owned()))?;
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| FsValue::Timestamp(dt.with_timezone(&Utc)))
        .map_err(|_| FirestoreError::Codec(format!("invalid timestampValue '{raw}'")))
}

fn decode_array_value(arr: &Value) -> Result<FsValue, FirestoreError> {
    let values = arr
        .as_object()
        .and_then(|m| m.get("values"))
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    values
        .iter()
        .map(FsValue::from_json)
        .collect::<Result<Vec<_>, _>>()
        .map(FsValue::Array)
}

fn decode_map_value(map_val: &Value) -> Result<FsValue, FirestoreError> {
    let mut out = BTreeMap::new();
    if let Some(fields_obj) = map_val
        .as_object()
        .and_then(|m| m.get("fields"))
        .and_then(Value::as_object)
    {
        for (k, v) in fields_obj {
            out.insert(k.clone(), FsValue::from_json(v)?);
        }
    }
    Ok(FsValue::Map(out))
}

fn decode_bytes_value(bytes_val: &Value) -> Result<FsValue, FirestoreError> {
    let raw = bytes_val
        .as_str()
        .ok_or_else(|| FirestoreError::Codec("bytesValue must be string".to_owned()))?;
    BASE64_STANDARD
        .decode(raw.as_bytes())
        .map(FsValue::Bytes)
        .map_err(|_| FirestoreError::Codec("invalid base64 in bytesValue".to_owned()))
}

/// Decoded Firestore document representation.
#[derive(Debug, Clone, PartialEq)]
pub struct FirestoreDocument {
    /// Server-returned resource name (for reference only; never trusted for write paths).
    pub name: String,
    /// Decoded top-level fields map.
    pub fields: BTreeMap<String, FsValue>,
}

/// Atomic commit write instruction used by [`FirestoreClient::commit_writes`].
#[derive(Debug, Clone, PartialEq)]
pub struct CommitWrite {
    /// Validated relative document path (e.g., `"users/u1/secrets/gemini"`).
    pub doc_path: String,
    /// Operation type.
    pub op: CommitOp,
}

/// Supported commit write operations.
#[derive(Debug, Clone, PartialEq)]
pub enum CommitOp {
    /// Update or insert fields (with optional `updateMask.fieldPaths`).
    Upsert {
        /// Fields to write.
        fields: BTreeMap<String, FsValue>,
        /// Optional field paths mask.
        update_mask: Option<Vec<String>>,
    },
    /// Delete the target document.
    Delete,
}

/// Decoded Firestore document paired with its server-assigned `updateTime` token.
#[derive(Debug, Clone, PartialEq)]
pub struct FirestoreDocMeta {
    /// Decoded document payload.
    pub document: FirestoreDocument,
    /// Server `updateTime` RFC 3339 token for optimistic preconditions.
    pub update_time: Option<String>,
}

/// Optimistic concurrency precondition attached to a transactional write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentPrecondition {
    /// Require the document to exist (`true`) or not exist (`false`).
    Exists(bool),
    /// Require the document's `updateTime` to match verbatim.
    UpdateTime(String),
}

/// Atomic server-side field transform supported in Firestore v1 REST `updateTransforms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldTransform {
    /// Atomically increment an integer field by the given signed delta.
    Increment(i64),
    /// Set a timestamp field to the server commit time (`REQUEST_TIME`).
    ServerTimestamp,
}

/// Transactional commit write supporting optimistic preconditions and atomic transforms.
#[derive(Debug, Clone, PartialEq)]
pub struct TxWrite {
    /// Validated relative document path.
    pub doc_path: String,
    /// Write operation (`Upsert` or `Delete`).
    pub op: CommitOp,
    /// Optional optimistic precondition (`currentDocument`).
    pub precondition: Option<DocumentPrecondition>,
    /// Optional atomic `updateTransforms` entries `(field_path, transform)`.
    pub update_transforms: Vec<(String, FieldTransform)>,
}

/// Validates a relative Firestore document path (even number of safe segments, `>= 2`).
///
/// # Errors
/// Returns [`FirestoreError::InvalidPath`] if any segment fails validation.
pub fn validate_document_path(path: &str) -> Result<Vec<&str>, FirestoreError> {
    let segments = validate_path_segments(path)?;
    if segments.len() < 2 || !segments.len().is_multiple_of(2) {
        return Err(FirestoreError::InvalidPath(
            "document path must have an even number of segments >= 2".to_owned(),
        ));
    }
    Ok(segments)
}

/// Validates a relative Firestore collection path (odd number of safe segments, `>= 1`).
///
/// # Errors
/// Returns [`FirestoreError::InvalidPath`] if any segment fails validation.
pub fn validate_collection_path(path: &str) -> Result<Vec<&str>, FirestoreError> {
    let segments = validate_path_segments(path)?;
    if segments.is_empty() || segments.len().is_multiple_of(2) {
        return Err(FirestoreError::InvalidPath(
            "collection path must have an odd number of segments >= 1".to_owned(),
        ));
    }
    Ok(segments)
}

fn validate_path_segments(path: &str) -> Result<Vec<&str>, FirestoreError> {
    if path.is_empty() || path.starts_with('/') || path.ends_with('/') {
        return Err(FirestoreError::InvalidPath(
            "path must be relative with no leading or trailing '/'".to_owned(),
        ));
    }
    let segments: Vec<&str> = path.split('/').collect();
    for segment in &segments {
        validate_doc_id(segment).map_err(|err| FirestoreError::InvalidPath(err.to_string()))?;
    }
    Ok(segments)
}

/// Encodes a Firestore fields map into JSON and enforces document payload size limits.
///
/// # Errors
/// Returns [`FirestoreError::Codec`] if serialization fails or exceeds [`DOC_HARD_MAX_BYTES`].
pub fn encode_fields(fields: &BTreeMap<String, FsValue>) -> Result<Value, FirestoreError> {
    let mut map = Map::with_capacity(fields.len());
    for (key, value) in fields {
        map.insert(key.clone(), value.to_json()?);
    }
    let payload = json!({ "fields": Value::Object(map) });
    let encoded_len = serde_json::to_vec(&payload)
        .map_err(|err| FirestoreError::Codec(format!("failed to serialize document: {err}")))?
        .len();
    if encoded_len > DOC_HARD_MAX_BYTES {
        return Err(FirestoreError::Codec(format!(
            "document payload {encoded_len} bytes exceeds hard limit {DOC_HARD_MAX_BYTES}"
        )));
    }
    if encoded_len > DOC_SOFT_WARN_BYTES {
        tracing::warn!(
            payload_bytes = encoded_len,
            "Firestore document exceeds 256 KiB soft limit"
        );
    }
    Ok(payload)
}

/// Decodes a raw Firestore document JSON payload.
///
/// # Errors
/// Returns [`FirestoreError::Codec`] if the JSON shape or any value tag is invalid.
pub fn decode_document(raw: &Value) -> Result<FirestoreDocument, FirestoreError> {
    let obj = raw.as_object().ok_or_else(|| {
        FirestoreError::Codec("Firestore document must be JSON object".to_owned())
    })?;
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut fields = BTreeMap::new();
    if let Some(raw_fields) = obj.get("fields").and_then(Value::as_object) {
        for (k, v) in raw_fields {
            fields.insert(k.clone(), FsValue::from_json(v)?);
        }
    }
    Ok(FirestoreDocument { name, fields })
}

/// Decodes a raw Firestore document JSON payload along with its server `updateTime`.
///
/// # Errors
/// Returns [`FirestoreError::Codec`] if the JSON shape or any value tag is invalid.
pub fn decode_document_with_meta(raw: &Value) -> Result<FirestoreDocMeta, FirestoreError> {
    let document = decode_document(raw)?;
    let update_time = raw
        .as_object()
        .and_then(|obj| obj.get("updateTime"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(FirestoreDocMeta {
        document,
        update_time,
    })
}

#[derive(Deserialize)]
struct ListDocumentsResponse {
    documents: Option<Vec<Value>>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

/// Result page from [`FirestoreClient::list_documents`].
#[derive(Debug, Clone, PartialEq)]
pub struct ListDocumentsPage {
    /// Decoded documents returned for this page.
    pub documents: Vec<FirestoreDocument>,
    /// Opaque page token for fetching subsequent documents.
    pub next_page_token: Option<String>,
}

/// Lightweight Cloud Firestore v1 REST client.
#[derive(Clone)]
pub struct FirestoreClient {
    http: Client,
    docs_base_url: String,
    project_id: String,
    token_provider: Arc<dyn AccessTokenProvider>,
}

impl FirestoreClient {
    /// Builds a client pointing at production Firestore or `FIRESTORE_EMULATOR_HOST`.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] if HTTP client construction fails or `project_id` is invalid.
    pub fn from_config(
        project_id: &str,
        emulator_host: Option<&str>,
    ) -> Result<Self, FirestoreError> {
        validate_doc_id(project_id).map_err(|err| FirestoreError::InvalidPath(err.to_string()))?;
        let http = Client::builder()
            .timeout(FIRESTORE_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| FirestoreError::Http {
                status: None,
                message: format!("failed to build HTTP client: {err}"),
            })?;

        let (base_url, token_provider): (String, Arc<dyn AccessTokenProvider>) = if let Some(host) =
            emulator_host
        {
            (
                format!(
                    "http://{}/v1/projects/{project_id}/databases/(default)/documents",
                    host.trim_end_matches('/')
                ),
                Arc::new(EmulatorTokenProvider),
            )
        } else {
            (
                format!(
                    "https://firestore.googleapis.com/v1/projects/{project_id}/databases/(default)/documents"
                ),
                Arc::new(MetadataTokenProvider::new(
                    http.clone(),
                    MetadataTokenProvider::DEFAULT_ENDPOINT,
                )),
            )
        };

        Ok(Self {
            http,
            docs_base_url: base_url,
            project_id: project_id.to_owned(),
            token_provider,
        })
    }

    /// Constructs a client targeting an explicit base URL (for loopback unit tests).
    ///
    /// # Errors
    /// Returns [`FirestoreError`] if HTTP client creation fails or `project_id` is invalid.
    pub fn new_with_base_url(
        project_id: &str,
        docs_base_url: impl Into<String>,
        token_provider: Arc<dyn AccessTokenProvider>,
    ) -> Result<Self, FirestoreError> {
        validate_doc_id(project_id).map_err(|err| FirestoreError::InvalidPath(err.to_string()))?;
        let http = Client::builder()
            .timeout(FIRESTORE_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| FirestoreError::Http {
                status: None,
                message: format!("failed to build HTTP client: {err}"),
            })?;
        Ok(Self {
            http,
            docs_base_url: docs_base_url.into().trim_end_matches('/').to_owned(),
            project_id: project_id.to_owned(),
            token_provider,
        })
    }

    /// Reads a single document; returns `Ok(None)` on HTTP `404`.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] on invalid path, auth failure, transport error, or bad JSON.
    pub async fn get_document(
        &self,
        doc_path: &str,
    ) -> Result<Option<FirestoreDocument>, FirestoreError> {
        let Some(body) = self.fetch_document_json(doc_path).await? else {
            return Ok(None);
        };
        decode_document(&body).map(Some)
    }

    async fn fetch_document_json(&self, doc_path: &str) -> Result<Option<Value>, FirestoreError> {
        validate_document_path(doc_path)?;
        let url = format!("{}/{doc_path}", self.docs_base_url);
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        check_json_response(resp).await.map(Some)
    }

    /// Upserts a document via `PATCH`, optionally applying `updateMask.fieldPaths`.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] on invalid path, encoding error, or HTTP error.
    pub async fn upsert_document(
        &self,
        doc_path: &str,
        fields: &BTreeMap<String, FsValue>,
        update_mask: Option<&[&str]>,
    ) -> Result<FirestoreDocument, FirestoreError> {
        validate_document_path(doc_path)?;
        let payload = encode_fields(fields)?;
        let mut url = format!("{}/{doc_path}", self.docs_base_url);
        if let Some(paths) = update_mask
            && !paths.is_empty()
        {
            let query: Vec<String> = paths
                .iter()
                .map(|p| format!("updateMask.fieldPaths={p}"))
                .collect();
            url.push('?');
            url.push_str(&query.join("&"));
        }

        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .patch(url)
            .bearer_auth(token)
            .json(&payload)
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        let body = check_json_response(resp).await?;
        decode_document(&body)
    }

    /// Deletes a document idempotently (`404` succeeds).
    ///
    /// # Errors
    /// Returns [`FirestoreError`] on invalid path, auth error, or unexpected HTTP status.
    pub async fn delete_document(&self, doc_path: &str) -> Result<(), FirestoreError> {
        validate_document_path(doc_path)?;
        let url = format!("{}/{doc_path}", self.docs_base_url);
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .delete(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }
        if !resp.status().is_success() {
            return Err(FirestoreError::Http {
                status: Some(resp.status().as_u16()),
                message: "delete_document failed".to_owned(),
            });
        }
        Ok(())
    }

    /// Lists documents in a collection with optional `page_size` and `page_token`.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] on invalid collection path or HTTP/decode failure.
    pub async fn list_documents(
        &self,
        collection_path: &str,
        page_size: u32,
        page_token: Option<&str>,
    ) -> Result<ListDocumentsPage, FirestoreError> {
        validate_collection_path(collection_path)?;
        let clamped_size = page_size.clamp(1, 100);
        let base_url = format!("{}/{collection_path}", self.docs_base_url);
        let mut parsed_url = url::Url::parse(&base_url)
            .map_err(|err| FirestoreError::InvalidPath(format!("invalid collection URL: {err}")))?;
        {
            let mut pairs = parsed_url.query_pairs_mut();
            pairs.append_pair("pageSize", &clamped_size.to_string());
            if let Some(tok) = page_token {
                pairs.append_pair("pageToken", tok);
            }
        }
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .get(parsed_url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        let body = check_json_response(resp).await?;
        let parsed: ListDocumentsResponse = serde_json::from_value(body).map_err(|err| {
            FirestoreError::Codec(format!("invalid list_documents response: {err}"))
        })?;
        let mut documents = Vec::new();
        for doc in parsed.documents.unwrap_or_default() {
            documents.push(decode_document(&doc)?);
        }
        Ok(ListDocumentsPage {
            documents,
            next_page_token: parsed.next_page_token,
        })
    }

    /// Executes a Firestore `:runQuery` call scoped to an optional parent document path.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] on invalid parent path or HTTP/decode failure.
    pub async fn run_query(
        &self,
        parent_doc_path: Option<&str>,
        structured_query: &Value,
    ) -> Result<Vec<FirestoreDocument>, FirestoreError> {
        let url = match parent_doc_path {
            Some(parent) => {
                validate_document_path(parent)?;
                format!("{}/{parent}:runQuery", self.docs_base_url)
            }
            None => format!("{}:runQuery", self.docs_base_url),
        };
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(token)
            .json(&json!({ "structuredQuery": structured_query }))
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        let body = check_json_response(resp).await?;
        let items = body.as_array().ok_or_else(|| {
            FirestoreError::Codec("runQuery response must be JSON array".to_owned())
        })?;
        let mut docs = Vec::new();
        for entry in items {
            if let Some(raw_doc) = entry.get("document") {
                docs.push(decode_document(raw_doc)?);
            }
        }
        Ok(docs)
    }

    /// Atomically commits a batch of upserts/deletes via `:commit`.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] if any path is invalid, encoding fails, or the commit errors.
    pub async fn commit_writes(&self, writes: &[CommitWrite]) -> Result<(), FirestoreError> {
        let mut encoded_writes = Vec::with_capacity(writes.len());
        for write in writes {
            validate_document_path(&write.doc_path)?;
            let resource_name = format!(
                "projects/{}/databases/(default)/documents/{}",
                self.project_id, write.doc_path
            );
            match &write.op {
                CommitOp::Upsert {
                    fields,
                    update_mask,
                } => {
                    let mut doc = encode_fields(fields)?;
                    if let Some(obj) = doc.as_object_mut() {
                        obj.insert("name".to_owned(), Value::String(resource_name));
                    }
                    let mut item = json!({ "update": doc });
                    if let Some(mask) = update_mask
                        && !mask.is_empty()
                    {
                        item["updateMask"] = json!({ "fieldPaths": mask });
                    }
                    encoded_writes.push(item);
                }
                CommitOp::Delete => {
                    encoded_writes.push(json!({ "delete": resource_name }));
                }
            }
        }

        let url = format!("{}:commit", self.docs_base_url);
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(token)
            .json(&json!({ "writes": encoded_writes }))
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        let _ = check_json_response(resp).await?;
        Ok(())
    }

    /// Reads a single document with its server `updateTime` token (`Ok(None)` on HTTP `404`).
    ///
    /// # Errors
    /// Returns [`FirestoreError`] on invalid path, auth failure, transport error, or bad JSON.
    pub async fn get_document_with_meta(
        &self,
        doc_path: &str,
    ) -> Result<Option<FirestoreDocMeta>, FirestoreError> {
        let Some(body) = self.fetch_document_json(doc_path).await? else {
            return Ok(None);
        };
        decode_document_with_meta(&body).map(Some)
    }

    /// Begins a Firestore `readWrite` transaction and returns its base64 transaction token.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] if auth, transport, or response decoding fails.
    pub async fn begin_transaction(&self) -> Result<String, FirestoreError> {
        let url = format!("{}:beginTransaction", self.docs_base_url);
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(token)
            .json(&json!({ "options": { "readWrite": {} } }))
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        let body = check_json_response(resp).await?;
        body.get("transaction")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                FirestoreError::Codec("beginTransaction missing transaction token".to_owned())
            })
    }

    /// Reads multiple documents via `:batchGet`, preserving the exact order of `doc_paths`.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] if any path is invalid or the request/decode fails.
    pub async fn batch_get_documents(
        &self,
        doc_paths: &[String],
        transaction: Option<&str>,
    ) -> Result<Vec<Option<FirestoreDocMeta>>, FirestoreError> {
        if doc_paths.is_empty() {
            return Ok(Vec::new());
        }
        let mut resource_names = Vec::with_capacity(doc_paths.len());
        let mut index_by_name = BTreeMap::new();
        for (idx, path) in doc_paths.iter().enumerate() {
            validate_document_path(path)?;
            let name = self.resource_name(path);
            index_by_name.insert(name.clone(), idx);
            resource_names.push(name);
        }

        let mut payload = json!({ "documents": resource_names });
        if let Some(tx) = transaction {
            payload["transaction"] = Value::String(tx.to_owned());
        }

        let url = format!("{}:batchGet", self.docs_base_url);
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(token)
            .json(&payload)
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        let body = check_json_response(resp).await?;
        let entries = body.as_array().ok_or_else(|| {
            FirestoreError::Codec("batchGet response must be JSON array".to_owned())
        })?;

        let mut results = vec![None; doc_paths.len()];
        for entry in entries {
            if let Some(found) = entry.get("found") {
                let meta = decode_document_with_meta(found)?;
                if let Some(&idx) = index_by_name.get(&meta.document.name) {
                    results[idx] = Some(meta);
                }
            }
        }
        Ok(results)
    }

    /// Commits transactional writes with optional `currentDocument` preconditions and `updateTransforms`.
    ///
    /// # Errors
    /// Returns [`FirestoreError::Http`] (preserving `status = Some(409)` on contention/precondition
    /// failures) or codec/path/auth errors.
    pub async fn commit_tx_writes(
        &self,
        writes: &[TxWrite],
        transaction: Option<&str>,
    ) -> Result<(), FirestoreError> {
        let mut encoded_writes = Vec::with_capacity(writes.len());
        for write in writes {
            encoded_writes.push(self.encode_tx_write(write)?);
        }
        let mut payload = json!({ "writes": encoded_writes });
        if let Some(tx) = transaction {
            payload["transaction"] = Value::String(tx.to_owned());
        }

        let url = format!("{}:commit", self.docs_base_url);
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(token)
            .json(&payload)
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        let _ = check_json_response(resp).await?;
        Ok(())
    }

    /// Rolls back an open Firestore transaction (best-effort cleanup on abort paths).
    ///
    /// # Errors
    /// Returns [`FirestoreError`] if auth or HTTP rollback fails.
    pub async fn rollback_transaction(&self, transaction: &str) -> Result<(), FirestoreError> {
        let url = format!("{}:rollback", self.docs_base_url);
        let token = self.token_provider.bearer_token().await?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(token)
            .json(&json!({ "transaction": transaction }))
            .send()
            .await
            .map_err(|err| map_reqwest_err(&err))?;
        let _ = check_json_response(resp).await?;
        Ok(())
    }

    /// Atomically increments integer counters and stamps `updated_at` with `REQUEST_TIME`.
    ///
    /// Matches `db_contracts.md` §6.6 for `usage_monthly/{YYYY-MM}` without read-modify-write races.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] on invalid path, codec failure, or HTTP error.
    pub async fn increment_document_fields(
        &self,
        doc_path: &str,
        init_fields: &BTreeMap<String, FsValue>,
        init_mask: &[&str],
        increments: &[(String, i64)],
    ) -> Result<(), FirestoreError> {
        let mut transforms: Vec<(String, FieldTransform)> = increments
            .iter()
            .map(|(field, delta)| (field.clone(), FieldTransform::Increment(*delta)))
            .collect();
        transforms.push(("updated_at".to_owned(), FieldTransform::ServerTimestamp));
        let write = TxWrite {
            doc_path: doc_path.to_owned(),
            op: CommitOp::Upsert {
                fields: init_fields.clone(),
                update_mask: Some(init_mask.iter().map(|s| (*s).to_owned()).collect()),
            },
            precondition: None,
            update_transforms: transforms,
        };
        self.commit_tx_writes(&[write], None).await
    }

    /// Builds the full Firestore v1 resource name for a relative document path.
    #[must_use]
    pub fn resource_name(&self, doc_path: &str) -> String {
        format!(
            "projects/{}/databases/(default)/documents/{doc_path}",
            self.project_id
        )
    }

    fn encode_tx_write(&self, write: &TxWrite) -> Result<Value, FirestoreError> {
        validate_document_path(&write.doc_path)?;
        let resource_name = self.resource_name(&write.doc_path);
        let mut item = match &write.op {
            CommitOp::Upsert {
                fields,
                update_mask,
            } => {
                let mut doc = encode_fields(fields)?;
                if let Some(obj) = doc.as_object_mut() {
                    obj.insert("name".to_owned(), Value::String(resource_name));
                }
                let mut obj = json!({ "update": doc });
                if let Some(mask) = update_mask
                    && !mask.is_empty()
                {
                    obj["updateMask"] = json!({ "fieldPaths": mask });
                }
                obj
            }
            CommitOp::Delete => json!({ "delete": resource_name }),
        };

        if let Some(pre) = &write.precondition {
            item["currentDocument"] = match pre {
                DocumentPrecondition::Exists(flag) => json!({ "exists": flag }),
                DocumentPrecondition::UpdateTime(ts) => json!({ "updateTime": ts }),
            };
        }

        if !write.update_transforms.is_empty() {
            let transforms: Vec<Value> = write
                .update_transforms
                .iter()
                .map(|(field_path, transform)| match transform {
                    FieldTransform::Increment(delta) => json!({
                        "fieldPath": field_path,
                        "increment": { "integerValue": delta.to_string() }
                    }),
                    FieldTransform::ServerTimestamp => json!({
                        "fieldPath": field_path,
                        "setToServerValue": "REQUEST_TIME"
                    }),
                })
                .collect();
            item["updateTransforms"] = Value::Array(transforms);
        }

        Ok(item)
    }

    /// Performs a lightweight reachability check against the configured Firestore endpoint.
    ///
    /// # Errors
    /// Returns [`FirestoreError`] if auth or HTTP transport fails.
    pub async fn health_check(&self) -> Result<(), FirestoreError> {
        let _ = self.get_document("system/config").await?;
        Ok(())
    }
}

fn map_reqwest_err(err: &reqwest::Error) -> FirestoreError {
    FirestoreError::Http {
        status: err.status().map(|s| s.as_u16()),
        message: "Firestore transport request failed".to_owned(),
    }
}

async fn check_json_response(resp: reqwest::Response) -> Result<Value, FirestoreError> {
    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        let detail = resp
            .json::<Value>()
            .await
            .ok()
            .and_then(|val| extract_firestore_error_summary(&val));
        let message = match detail {
            Some(summary) => format!("unexpected HTTP {code}: {summary}"),
            None => format!("unexpected HTTP {code}"),
        };
        return Err(FirestoreError::Http {
            status: Some(code),
            message,
        });
    }
    resp.json::<Value>()
        .await
        .map_err(|err| FirestoreError::Codec(format!("failed to decode JSON response: {err}")))
}

fn extract_firestore_error_summary(val: &Value) -> Option<String> {
    let err_obj = val
        .get("error")
        .or_else(|| val.as_array().and_then(|arr| arr.first()?.get("error")))?;
    let api_status = err_obj.get("status").and_then(Value::as_str).unwrap_or("");
    let api_msg = err_obj.get("message").and_then(Value::as_str).unwrap_or("");
    if api_status.is_empty() && api_msg.is_empty() {
        return None;
    }
    let truncated: String = api_msg.chars().take(240).collect();
    if api_status.is_empty() {
        Some(truncated)
    } else if truncated.is_empty() {
        Some(api_status.to_owned())
    } else {
        Some(format!("{api_status}: {truncated}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Path;
    use axum::response::IntoResponse as _;
    use axum::routing::get;
    use axum::{Json, Router};
    use chrono::TimeZone;
    use tokio::net::TcpListener;

    #[test]
    fn test_fs_value_codec_roundtrips_all_types_and_handles_empty_array() {
        let ts = Utc.with_ymd_and_hms(2026, 12, 31, 4, 5, 6).unwrap();
        let mut inner = BTreeMap::new();
        inner.insert("flag".to_owned(), FsValue::Boolean(true));
        let values = vec![
            FsValue::String("hello".to_owned()),
            FsValue::Integer(42),
            FsValue::finite_double(3.5).unwrap(),
            FsValue::Boolean(false),
            FsValue::Null,
            FsValue::Timestamp(ts),
            FsValue::Array(vec![FsValue::Integer(1)]),
            FsValue::Map(inner),
            FsValue::Bytes(vec![1, 2, 3]),
        ];
        for item in values {
            let encoded = item.to_json().unwrap();
            let decoded = FsValue::from_json(&encoded).unwrap();
            assert_eq!(decoded, item);
        }

        // Firestore encodes integers as strings and omits `values` on empty arrays.
        assert_eq!(
            FsValue::from_json(&json!({ "integerValue": "1740" })).unwrap(),
            FsValue::Integer(1740)
        );
        assert_eq!(
            FsValue::from_json(&json!({ "arrayValue": {} })).unwrap(),
            FsValue::Array(Vec::new())
        );
        assert_eq!(FsValue::Integer(5).as_f64(), Some(5.0));
        assert!(FsValue::finite_double(f64::NAN).is_err());
        assert!(FsValue::finite_double(f64::INFINITY).is_err());
    }

    #[test]
    fn test_path_validation_rejects_traversal_and_wrong_arity() {
        assert!(validate_document_path("users/dev-athlete-001").is_ok());
        assert!(validate_document_path("users/dev-athlete-001/secrets/gemini").is_ok());
        assert!(validate_document_path("users").is_err());
        assert!(validate_document_path("/users/u1").is_err());
        assert!(validate_document_path("users/../system").is_err());
        assert!(validate_document_path("users/__name__").is_err());
        assert!(validate_collection_path("users").is_ok());
        assert!(validate_collection_path("users/u1/secrets").is_ok());
        assert!(validate_collection_path("users/u1").is_err());
    }

    #[tokio::test]
    async fn test_firestore_client_loopback_get_and_404() {
        let app = Router::new().route(
            "/v1/projects/test-proj/databases/(default)/documents/users/{uid}",
            get(|Path(uid): Path<String>| async move {
                if uid == "missing" {
                    return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                }
                Json(json!({
                    "name": format!("projects/test-proj/databases/(default)/documents/users/{uid}"),
                    "fields": {
                        "id": { "stringValue": uid },
                        "schema_version": { "integerValue": "1" }
                    }
                }))
                .into_response()
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let base = format!("http://{addr}/v1/projects/test-proj/databases/(default)/documents");
        let client = FirestoreClient::new_with_base_url(
            "test-proj",
            base,
            Arc::new(StaticTokenProvider("owner".to_owned())),
        )
        .unwrap();

        let doc = client
            .get_document("users/athlete-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            doc.fields.get("id").and_then(FsValue::as_str),
            Some("athlete-1")
        );
        assert_eq!(
            doc.fields.get("schema_version").and_then(FsValue::as_i64),
            Some(1)
        );
        assert!(
            client
                .get_document("users/missing")
                .await
                .unwrap()
                .is_none()
        );
        assert!(client.get_document("users/../secret").await.is_err());
        handle.abort();
    }
}

#[cfg(test)]
#[path = "firestore_test.rs"]
mod extra_tests;
