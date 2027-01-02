//! Google Gemini Developer API adapter (`v1beta`) implementing [`LlmProvider`].
//!
//! Authentication strictly uses the `x-goog-api-key` HTTP header — never URL query
//! parameters — so API keys cannot leak into reverse-proxy or access logs.

use std::fmt;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::StatusCode;
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::AiError;
use crate::http::{
    SseParser, build_http_client, join_url_path, map_reqwest_error, parse_retry_after_secs,
    read_bounded_bytes, sanitize_error_snippet, validate_api_key, validate_base_url,
    validate_path_model_id,
};
use crate::llm::provider::LlmProvider;
use crate::llm::types::{
    LLM_STREAM_CHANNEL_CAPACITY, LlmEventStream, LlmJsonRequest, LlmMessage, LlmRequest,
    LlmResponse, LlmRole, LlmStreamEvent, ToolCall, ToolDefinition, validate_llm_json_request,
    validate_llm_request,
};
use crate::usage::TokenUsage;

/// Default HTTPS base URL for the Google Gemini Developer API.
pub const DEFAULT_GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com";

/// Default Gemini model identifier for deep coaching and planning turns (`Gemini 4 Helium`).
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-helium";

/// Default Gemini model identifier for fast JSON-mode System One fallback triage.
pub const DEFAULT_GEMINI_TRIAGE_MODEL: &str = "gemini-3.5-flash-lite";

/// Header carrying the Gemini API key (keeps keys out of request URLs).
const GEMINI_API_KEY_HEADER: &str = "x-goog-api-key";

/// Maximum permitted non-streaming Gemini JSON response body size (8 MiB).
const MAX_GEMINI_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// Configuration for [`GeminiClient`].
#[derive(Clone)]
pub struct GeminiClientConfig {
    /// Base origin (defaults to [`DEFAULT_GEMINI_BASE_URL`]).
    pub base_url: Url,
    /// Secret API key zeroized automatically on drop.
    pub api_key: Zeroizing<String>,
    /// Default model ID (e.g., `"gemini-helium"`).
    pub default_model: String,
    /// Non-streaming request timeout (defaults to `30s`).
    pub timeout: Duration,
    /// Streaming first-byte timeout (defaults to `20s`).
    pub stream_first_byte_timeout: Duration,
    /// Explicitly permit `http://` loopback targets for local tests.
    pub allow_loopback_http: bool,
}

impl GeminiClientConfig {
    /// Builds a production HTTPS configuration targeting [`DEFAULT_GEMINI_BASE_URL`].
    ///
    /// # Errors
    /// Returns [`AiError::BadRequest`] if the default base URL fails parsing.
    pub fn new(api_key: impl Into<String>) -> Result<Self, AiError> {
        let base_url = Url::parse(DEFAULT_GEMINI_BASE_URL)
            .map_err(|err| AiError::BadRequest(format!("invalid default gemini url: {err}")))?;
        Ok(Self {
            base_url,
            api_key: Zeroizing::new(api_key.into()),
            default_model: DEFAULT_GEMINI_MODEL.to_owned(),
            timeout: Duration::from_secs(30),
            stream_first_byte_timeout: Duration::from_secs(20),
            allow_loopback_http: false,
        })
    }
}

impl fmt::Debug for GeminiClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GeminiClientConfig")
            .field("base_url", &self.base_url.as_str())
            .field("api_key", &"<redacted>")
            .field("default_model", &self.default_model)
            .field("timeout", &self.timeout)
            .field("stream_first_byte_timeout", &self.stream_first_byte_timeout)
            .field("allow_loopback_http", &self.allow_loopback_http)
            .finish()
    }
}

/// HTTP client implementing [`LlmProvider`] for Google Gemini `v1beta`.
pub struct GeminiClient {
    http: reqwest::Client,
    base_url: Url,
    api_key: Zeroizing<String>,
    default_model: String,
    stream_first_byte_timeout: Duration,
}

impl fmt::Debug for GeminiClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GeminiClient")
            .field("base_url", &self.base_url.as_str())
            .field("api_key", &"<redacted>")
            .field("default_model", &self.default_model)
            .finish_non_exhaustive()
    }
}

impl GeminiClient {
    /// Constructs a validated [`GeminiClient`].
    ///
    /// # Errors
    /// Returns [`AiError::SsrfRejected`] if `base_url` violates HTTPS/SSRF policy,
    /// [`AiError::BadRequest`] if the API key or model identifier is invalid, or
    /// [`AiError::Transport`] if the TLS HTTP client cannot be initialized.
    pub fn new(config: GeminiClientConfig) -> Result<Self, AiError> {
        validate_base_url(&config.base_url, config.allow_loopback_http)?;
        let api_key = Zeroizing::new(validate_api_key(&config.api_key, "gemini")?);
        let default_model = config.default_model.trim().to_owned();
        validate_path_model_id(&default_model)?;
        let http = build_http_client(config.timeout)?;
        Ok(Self {
            http,
            base_url: config.base_url,
            api_key,
            default_model,
            stream_first_byte_timeout: config.stream_first_byte_timeout,
        })
    }

    fn resolve_model<'a>(&'a self, override_model: Option<&'a str>) -> Result<&'a str, AiError> {
        let model = override_model
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or(self.default_model.as_str());
        validate_path_model_id(model)?;
        Ok(model)
    }

    fn auth_headers(&self) -> Result<HeaderMap, AiError> {
        let mut headers = HeaderMap::new();
        let header_name = HeaderName::from_static(GEMINI_API_KEY_HEADER);
        let mut value = HeaderValue::from_str(&self.api_key).map_err(|_| {
            AiError::BadRequest("gemini api key is not valid header text".to_owned())
        })?;
        value.set_sensitive(true);
        headers.insert(header_name, value);
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        Ok(headers)
    }

    async fn send_generate(
        &self,
        model: &str,
        payload: &GeminiRequest,
        operation: &'static str,
    ) -> Result<LlmResponse, AiError> {
        let url = join_url_path(
            &self.base_url,
            &format!("v1beta/models/{model}:generateContent"),
        )?;
        let headers = self.auth_headers()?;
        let started = Instant::now();
        debug!(provider = "gemini", model, operation, "ai request started");

        let response = self
            .http
            .post(url)
            .headers(headers)
            .json(payload)
            .send()
            .await
            .map_err(map_reqwest_error)?;

        let status = response.status();
        if !status.is_success() {
            let err = map_gemini_http_error(status, response).await;
            warn!(
                provider = "gemini",
                model,
                operation,
                status = status.as_u16(),
                duration_ms = started.elapsed().as_millis(),
                error = %err,
                "ai request failed"
            );
            return Err(err);
        }

        let body = read_bounded_bytes(response, MAX_GEMINI_RESPONSE_BYTES).await?;
        let parsed: GeminiResponse = serde_json::from_slice(&body)
            .map_err(|err| AiError::InvalidResponse(format!("gemini json decode failed: {err}")))?;
        let result = convert_gemini_response(parsed, model);
        info!(
            provider = "gemini",
            model,
            operation,
            duration_ms = started.elapsed().as_millis(),
            input_tokens = result.usage.input_tokens,
            output_tokens = result.usage.output_tokens,
            "ai request succeeded"
        );
        Ok(result)
    }
}

#[async_trait]
impl LlmProvider for GeminiClient {
    fn provider_name(&self) -> &'static str {
        "gemini"
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    async fn generate(&self, request: &LlmRequest) -> Result<LlmResponse, AiError> {
        validate_llm_request(request)?;
        let model = self.resolve_model(request.model.as_deref())?;
        let payload = build_gemini_request(request);
        self.send_generate(model, &payload, "gemini_generate").await
    }

    async fn generate_json(&self, request: &LlmJsonRequest) -> Result<LlmResponse, AiError> {
        validate_llm_json_request(request)?;
        let model = self.resolve_model(request.model.as_deref())?;
        let payload = build_gemini_json_request(request);
        self.send_generate(model, &payload, "gemini_generate_json")
            .await
    }

    async fn stream_chat(&self, request: LlmRequest) -> Result<LlmEventStream, AiError> {
        validate_llm_request(&request)?;
        let model = self.resolve_model(request.model.as_deref())?.to_owned();
        let url = join_url_path(
            &self.base_url,
            &format!("v1beta/models/{model}:streamGenerateContent?alt=sse"),
        )?;
        let headers = self.auth_headers()?;
        let payload = build_gemini_request(&request);
        let started = Instant::now();
        debug!(provider = "gemini", model = %model, operation = "gemini_stream", "ai stream started");

        let response = tokio::time::timeout(
            self.stream_first_byte_timeout,
            self.http.post(url).headers(headers).json(&payload).send(),
        )
        .await
        .map_err(|_| AiError::Timeout("gemini stream first-byte timeout elapsed".to_owned()))?
        .map_err(map_reqwest_error)?;

        let status = response.status();
        if !status.is_success() {
            let err = map_gemini_http_error(status, response).await;
            warn!(
                provider = "gemini",
                model = %model,
                operation = "gemini_stream",
                status = status.as_u16(),
                duration_ms = started.elapsed().as_millis(),
                error = %err,
                "ai stream failed"
            );
            return Err(err);
        }

        let (tx, rx) = mpsc::channel(LLM_STREAM_CHANNEL_CAPACITY);
        let chunk_timeout = self.stream_first_byte_timeout;
        tokio::spawn(async move {
            drive_gemini_sse(response, model, chunk_timeout, started, tx).await;
        });
        Ok(rx)
    }
}

async fn drive_gemini_sse(
    mut response: reqwest::Response,
    model: String,
    chunk_timeout: Duration,
    started: Instant,
    tx: mpsc::Sender<Result<LlmStreamEvent, AiError>>,
) {
    let mut parser = SseParser::new();
    let mut last_usage: Option<TokenUsage> = None;
    let mut finish_reason = "stop".to_owned();

    loop {
        let next = tokio::select! {
            () = tx.closed() => return,
            res = tokio::time::timeout(chunk_timeout, response.chunk()) => res,
        };
        let chunk = match next {
            Ok(Ok(Some(bytes))) => bytes,
            Ok(Ok(None)) => break,
            Ok(Err(err)) => {
                let _ = tx.send(Err(map_reqwest_error(err))).await;
                return;
            }
            Err(_) => {
                let _ = tx
                    .send(Err(AiError::Timeout(
                        "gemini stream chunk timeout".to_owned(),
                    )))
                    .await;
                return;
            }
        };
        let text = match std::str::from_utf8(&chunk) {
            Ok(valid) => valid,
            Err(err) => {
                let _ = tx
                    .send(Err(AiError::InvalidResponse(format!(
                        "gemini sse invalid utf-8: {err}"
                    ))))
                    .await;
                return;
            }
        };
        let events = match parser.push_str(text) {
            Ok(list) => list,
            Err(err) => {
                let _ = tx.send(Err(err)).await;
                return;
            }
        };
        if !emit_gemini_events(&events, &model, &mut last_usage, &mut finish_reason, &tx).await {
            return;
        }
    }

    let trailing = parser.finish();
    if !emit_gemini_events(&trailing, &model, &mut last_usage, &mut finish_reason, &tx).await {
        return;
    }
    if let Some(usage) = last_usage.clone() {
        info!(
            provider = "gemini",
            model = %model,
            operation = "gemini_stream",
            duration_ms = started.elapsed().as_millis(),
            input_tokens = usage.input_tokens,
            output_tokens = usage.output_tokens,
            finish_reason = %finish_reason,
            "ai stream succeeded"
        );
        if tx.send(Ok(LlmStreamEvent::Usage(usage))).await.is_err() {
            return;
        }
    }
    let _ = tx.send(Ok(LlmStreamEvent::Done { finish_reason })).await;
}

async fn emit_gemini_events(
    raw_events: &[String],
    model: &str,
    last_usage: &mut Option<TokenUsage>,
    finish_reason: &mut String,
    tx: &mpsc::Sender<Result<LlmStreamEvent, AiError>>,
) -> bool {
    for raw in raw_events {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "[DONE]" {
            continue;
        }
        let parsed: GeminiResponse = match serde_json::from_str(trimmed) {
            Ok(item) => item,
            Err(err) => {
                let _ = tx
                    .send(Err(AiError::InvalidResponse(format!(
                        "gemini sse chunk decode failed: {err}"
                    ))))
                    .await;
                return false;
            }
        };
        if let Some(meta) = parsed.usage_metadata {
            *last_usage = Some(TokenUsage::new(
                "gemini",
                model,
                meta.prompt_token_count,
                meta.candidates_token_count,
            ));
        }
        if let Some(candidate) = parsed.candidates.into_iter().next() {
            if let Some(reason) = candidate.finish_reason {
                *finish_reason = reason.to_ascii_lowercase();
            }
            for part in candidate.content.map(|c| c.parts).unwrap_or_default() {
                let Some(event) = part_to_stream_event(part) else {
                    continue;
                };
                if tx.send(Ok(event)).await.is_err() {
                    return false;
                }
            }
        }
    }
    true
}

fn part_to_stream_event(part: GeminiPart) -> Option<LlmStreamEvent> {
    if let Some(text) = part.text
        && !text.is_empty()
    {
        return Some(LlmStreamEvent::Delta { text });
    }
    if let Some(call) = part.function_call {
        return Some(LlmStreamEvent::ToolCall(ToolCall {
            id: call.id.unwrap_or_else(|| format!("tc-{}", Uuid::new_v4())),
            name: call.name,
            arguments: call.args.unwrap_or_else(|| json!({})),
        }));
    }
    None
}

async fn map_gemini_http_error(status: StatusCode, response: reqwest::Response) -> AiError {
    let retry_after_secs = parse_retry_after_secs(response.headers());
    let snippet = read_bounded_bytes(response, 16 * 1024)
        .await
        .map(|bytes| sanitize_error_snippet(&bytes))
        .unwrap_or_default();
    tracing::debug!(
        provider = "gemini",
        status = status.as_u16(),
        snippet = %snippet,
        "upstream AI error response body"
    );
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => AiError::Unauthorized(format!(
            "Upstream rejected the API key (HTTP {}).",
            status.as_u16()
        )),
        StatusCode::TOO_MANY_REQUESTS => AiError::RateLimited { retry_after_secs },
        StatusCode::SERVICE_UNAVAILABLE => AiError::Overloaded(format!(
            "Upstream service overloaded (HTTP {}).",
            status.as_u16()
        )),
        s if s.as_u16() == 529 => {
            AiError::Overloaded("Upstream service overloaded (HTTP 529).".to_owned())
        }
        StatusCode::BAD_REQUEST
        | StatusCode::PAYLOAD_TOO_LARGE
        | StatusCode::UNSUPPORTED_MEDIA_TYPE
        | StatusCode::UNPROCESSABLE_ENTITY => AiError::BadRequest(format!(
            "Upstream rejected the request (HTTP {}).",
            status.as_u16()
        )),
        _ => AiError::InvalidResponse(format!(
            "Upstream returned an unexpected error (HTTP {}).",
            status.as_u16()
        )),
    }
}

fn build_gemini_request(request: &LlmRequest) -> GeminiRequest {
    let mut system_chunks = Vec::new();
    if let Some(sys) = request.system_prompt.as_deref()
        && !sys.trim().is_empty()
    {
        system_chunks.push(sys.to_owned());
    }
    let contents = convert_messages(&request.messages, &mut system_chunks);
    let system_instruction = if system_chunks.is_empty() {
        None
    } else {
        Some(GeminiContent {
            role: None,
            parts: vec![GeminiPart::text(system_chunks.join("\n\n"))],
        })
    };
    let tools = if request.tools.is_empty() {
        None
    } else {
        Some(vec![GeminiTool {
            function_declarations: request.tools.iter().map(convert_tool_def).collect(),
        }])
    };
    GeminiRequest {
        system_instruction,
        contents,
        tools,
        generation_config: Some(GeminiGenerationConfig {
            // Deprecated on Gemini 3.5+ and Gemini 4 (helium/hydrogen/neon/carbon); omitted to avoid HTTP 400 rejections.
            temperature: None,
            max_output_tokens: request.max_output_tokens,
            response_mime_type: None,
            response_schema: None,
        }),
    }
}

fn build_gemini_json_request(request: &LlmJsonRequest) -> GeminiRequest {
    let mut system_chunks = Vec::new();
    if let Some(sys) = request.system_prompt.as_deref()
        && !sys.trim().is_empty()
    {
        system_chunks.push(sys.to_owned());
    }
    let contents = convert_messages(&request.messages, &mut system_chunks);
    let system_instruction = if system_chunks.is_empty() {
        None
    } else {
        Some(GeminiContent {
            role: None,
            parts: vec![GeminiPart::text(system_chunks.join("\n\n"))],
        })
    };
    GeminiRequest {
        system_instruction,
        contents,
        tools: None,
        generation_config: Some(GeminiGenerationConfig {
            // Deprecated on Gemini 3.5+ and Gemini 4 (helium/hydrogen/neon/carbon); omitted to avoid HTTP 400 rejections.
            temperature: None,
            max_output_tokens: request.max_output_tokens,
            response_mime_type: Some("application/json".to_owned()),
            response_schema: request.json_schema.clone(),
        }),
    }
}

fn convert_messages(
    messages: &[LlmMessage],
    system_chunks: &mut Vec<String>,
) -> Vec<GeminiContent> {
    let mut contents = Vec::with_capacity(messages.len());
    for msg in messages {
        match msg.role {
            LlmRole::System => {
                if !msg.content.trim().is_empty() {
                    system_chunks.push(msg.content.clone());
                }
            }
            LlmRole::User => contents.push(GeminiContent {
                role: Some("user".to_owned()),
                parts: vec![GeminiPart::text(msg.content.clone())],
            }),
            LlmRole::Assistant => {
                let mut parts = Vec::new();
                if !msg.content.is_empty() {
                    parts.push(GeminiPart::text(msg.content.clone()));
                }
                for call in &msg.tool_calls {
                    parts.push(GeminiPart::function_call(call));
                }
                if !parts.is_empty() {
                    contents.push(GeminiContent {
                        role: Some("model".to_owned()),
                        parts,
                    });
                }
            }
            LlmRole::Tool => {
                let name = msg
                    .name
                    .clone()
                    .unwrap_or_else(|| "tool_response".to_owned());
                let parsed = serde_json::from_str::<serde_json::Value>(&msg.content)
                    .unwrap_or_else(|_| json!({ "output": msg.content }));
                contents.push(GeminiContent {
                    role: Some("user".to_owned()),
                    parts: vec![GeminiPart::function_response(name, parsed)],
                });
            }
        }
    }
    contents
}

fn convert_tool_def(tool: &ToolDefinition) -> GeminiFunctionDeclaration {
    GeminiFunctionDeclaration {
        name: tool.name.clone(),
        description: tool.description.clone(),
        parameters: tool.parameters.clone(),
    }
}

fn convert_gemini_response(resp: GeminiResponse, model: &str) -> LlmResponse {
    let mut content = String::new();
    let mut tool_calls = Vec::new();
    let mut finish_reason = "stop".to_owned();

    if let Some(candidate) = resp.candidates.into_iter().next() {
        if let Some(reason) = candidate.finish_reason {
            finish_reason = reason.to_ascii_lowercase();
        }
        for part in candidate.content.map(|c| c.parts).unwrap_or_default() {
            if let Some(text) = part.text {
                content.push_str(&text);
            }
            if let Some(call) = part.function_call {
                tool_calls.push(ToolCall {
                    id: call.id.unwrap_or_else(|| format!("tc-{}", Uuid::new_v4())),
                    name: call.name,
                    arguments: call.args.unwrap_or_else(|| json!({})),
                });
            }
        }
    }
    let usage = resp.usage_metadata.map_or_else(
        || TokenUsage::zero("gemini", model),
        |meta| {
            TokenUsage::new(
                "gemini",
                model,
                meta.prompt_token_count,
                meta.candidates_token_count,
            )
        },
    );
    LlmResponse {
        content,
        tool_calls,
        finish_reason,
        usage,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    system_instruction: Option<GeminiContent>,
    contents: Vec<GeminiContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<GeminiTool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation_config: Option<GeminiGenerationConfig>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiContent {
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<String>,
    #[serde(default)]
    parts: Vec<GeminiPart>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiPart {
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    function_call: Option<GeminiFunctionCall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    function_response: Option<GeminiFunctionResponse>,
}

impl GeminiPart {
    fn text(text: String) -> Self {
        Self {
            text: Some(text),
            ..Self::default()
        }
    }

    fn function_call(call: &ToolCall) -> Self {
        Self {
            function_call: Some(GeminiFunctionCall {
                id: Some(call.id.clone()),
                name: call.name.clone(),
                args: Some(call.arguments.clone()),
            }),
            ..Self::default()
        }
    }

    fn function_response(name: String, response: serde_json::Value) -> Self {
        Self {
            function_response: Some(GeminiFunctionResponse { name, response }),
            ..Self::default()
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct GeminiFunctionCall {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    args: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
struct GeminiFunctionResponse {
    name: String,
    response: serde_json::Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiTool {
    function_declarations: Vec<GeminiFunctionDeclaration>,
}

#[derive(Debug, Serialize)]
struct GeminiFunctionDeclaration {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiGenerationConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_output_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_schema: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiResponse {
    #[serde(default)]
    candidates: Vec<GeminiCandidate>,
    #[serde(default)]
    usage_metadata: Option<GeminiUsageMetadata>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiCandidate {
    #[serde(default)]
    content: Option<GeminiContent>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiUsageMetadata {
    #[serde(default)]
    prompt_token_count: u64,
    #[serde(default)]
    candidates_token_count: u64,
}
