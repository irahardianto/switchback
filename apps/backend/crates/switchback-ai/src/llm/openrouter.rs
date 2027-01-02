//! `OpenRouter` OpenAI-compatible adapter implementing [`LlmProvider`].

use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::StatusCode;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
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
    validate_body_model_id,
};
use crate::llm::provider::LlmProvider;
use crate::llm::types::{
    LLM_STREAM_CHANNEL_CAPACITY, LlmEventStream, LlmJsonRequest, LlmMessage, LlmRequest,
    LlmResponse, LlmRole, LlmStreamEvent, ToolCall, ToolDefinition, validate_llm_json_request,
    validate_llm_request,
};
use crate::usage::TokenUsage;

/// Default HTTPS base URL for `OpenRouter` (matches `switchback-server` `config.rs`).
pub const DEFAULT_OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api";

/// Default `OpenRouter` model for deep planning and schedule-adjustment turns (`Gemini 4 Helium`).
pub const DEFAULT_OPENROUTER_PLANNING_MODEL: &str = "google/gemini-helium";

/// Default `OpenRouter` model for fast interactive chat turns (`DeepSeek V4.1 Flash`).
pub const DEFAULT_OPENROUTER_CHAT_MODEL: &str = "deepseek/deepseek-v4.1-flash-1214";

/// Default `OpenRouter` model for JSON-mode System One fallback triage (`DeepSeek V4.1 Flash`).
pub const DEFAULT_OPENROUTER_TRIAGE_MODEL: &str = "deepseek/deepseek-v4.1-flash-1214";

/// Default model routed via `OpenRouter` when no override is configured.
pub const DEFAULT_OPENROUTER_MODEL: &str = DEFAULT_OPENROUTER_CHAT_MODEL;

/// Maximum permitted non-streaming `OpenRouter` JSON response size (8 MiB).
const MAX_OPENROUTER_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// Configuration for [`OpenRouterClient`].
#[derive(Clone)]
pub struct OpenRouterClientConfig {
    /// Base URL (`https://openrouter.ai/api` resolves to `/v1/chat/completions`;
    /// other bases such as `.../v1` or loopback mock servers resolve to `/chat/completions`).
    pub base_url: Url,
    /// Secret Bearer API key zeroized automatically on drop.
    pub api_key: Zeroizing<String>,
    /// Default model identifier (e.g., `"deepseek/deepseek-v4.1-flash-1214"`).
    pub default_model: String,
    /// Optional `HTTP-Referer` attribution header.
    pub app_referer: Option<String>,
    /// Optional `X-Title` attribution header.
    pub app_title: Option<String>,
    /// Non-streaming request timeout (defaults to `30s`).
    pub timeout: Duration,
    /// Streaming first-byte timeout (defaults to `20s`).
    pub stream_first_byte_timeout: Duration,
    /// Explicitly permit `http://` loopback targets for local tests.
    pub allow_loopback_http: bool,
}

impl OpenRouterClientConfig {
    /// Builds a production HTTPS configuration targeting [`DEFAULT_OPENROUTER_BASE_URL`].
    ///
    /// # Errors
    /// Returns [`AiError::BadRequest`] if the default URL fails parsing.
    pub fn new(api_key: impl Into<String>) -> Result<Self, AiError> {
        let base_url = Url::parse(DEFAULT_OPENROUTER_BASE_URL)
            .map_err(|err| AiError::BadRequest(format!("invalid default openrouter url: {err}")))?;
        Ok(Self {
            base_url,
            api_key: Zeroizing::new(api_key.into()),
            default_model: DEFAULT_OPENROUTER_MODEL.to_owned(),
            app_referer: None,
            app_title: Some("Switchback".to_owned()),
            timeout: Duration::from_secs(30),
            stream_first_byte_timeout: Duration::from_secs(20),
            allow_loopback_http: false,
        })
    }
}

impl fmt::Debug for OpenRouterClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenRouterClientConfig")
            .field("base_url", &self.base_url.as_str())
            .field("api_key", &"<redacted>")
            .field("default_model", &self.default_model)
            .field("app_referer", &self.app_referer)
            .field("app_title", &self.app_title)
            .field("timeout", &self.timeout)
            .field("stream_first_byte_timeout", &self.stream_first_byte_timeout)
            .field("allow_loopback_http", &self.allow_loopback_http)
            .finish()
    }
}

/// HTTP client implementing [`LlmProvider`] for `OpenRouter` OpenAI-compatible chat completions.
pub struct OpenRouterClient {
    http: reqwest::Client,
    endpoint_url: Url,
    api_key: Zeroizing<String>,
    default_model: String,
    app_referer: Option<String>,
    app_title: Option<String>,
    stream_first_byte_timeout: Duration,
}

impl fmt::Debug for OpenRouterClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenRouterClient")
            .field("endpoint_url", &self.endpoint_url.as_str())
            .field("api_key", &"<redacted>")
            .field("default_model", &self.default_model)
            .finish_non_exhaustive()
    }
}

impl OpenRouterClient {
    /// Constructs a validated [`OpenRouterClient`].
    ///
    /// # Errors
    /// Returns [`AiError::SsrfRejected`] if `base_url` violates HTTPS/SSRF policy,
    /// [`AiError::BadRequest`] if the API key or model identifier is invalid, or
    /// [`AiError::Transport`] if the HTTP client cannot be initialized.
    pub fn new(config: OpenRouterClientConfig) -> Result<Self, AiError> {
        validate_base_url(&config.base_url, config.allow_loopback_http)?;
        let api_key = Zeroizing::new(validate_api_key(&config.api_key, "openrouter")?);
        let default_model = config.default_model.trim().to_owned();
        validate_body_model_id(&default_model)?;
        let suffix = if config
            .base_url
            .path()
            .trim_end_matches('/')
            .ends_with("/api")
        {
            "v1/chat/completions"
        } else {
            "chat/completions"
        };
        let endpoint_url = join_url_path(&config.base_url, suffix)?;
        let http = build_http_client(config.timeout)?;
        Ok(Self {
            http,
            endpoint_url,
            api_key,
            default_model,
            app_referer: config.app_referer,
            app_title: config.app_title,
            stream_first_byte_timeout: config.stream_first_byte_timeout,
        })
    }

    fn resolve_model<'a>(&'a self, override_model: Option<&'a str>) -> Result<&'a str, AiError> {
        let model = override_model
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or(self.default_model.as_str());
        validate_body_model_id(model)?;
        Ok(model)
    }

    fn auth_headers(&self) -> Result<HeaderMap, AiError> {
        let mut headers = HeaderMap::new();
        let bearer = Zeroizing::new(format!("Bearer {}", self.api_key.as_str()));
        let mut auth_val = HeaderValue::from_str(&bearer).map_err(|_| {
            AiError::BadRequest("openrouter api key is not valid header text".to_owned())
        })?;
        auth_val.set_sensitive(true);
        headers.insert(AUTHORIZATION, auth_val);
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        if let Some(referer) = self.app_referer.as_deref()
            && let Ok(val) = HeaderValue::from_str(referer)
        {
            headers.insert(HeaderName::from_static("http-referer"), val);
        }
        if let Some(title) = self.app_title.as_deref()
            && let Ok(val) = HeaderValue::from_str(title)
        {
            headers.insert(HeaderName::from_static("x-title"), val);
        }
        Ok(headers)
    }

    async fn send_completion(
        &self,
        model: &str,
        payload: &OpenRouterRequest,
        operation: &'static str,
    ) -> Result<LlmResponse, AiError> {
        let headers = self.auth_headers()?;
        let started = Instant::now();
        debug!(
            provider = "openrouter",
            model, operation, "ai request started"
        );

        let response = self
            .http
            .post(self.endpoint_url.clone())
            .headers(headers)
            .json(payload)
            .send()
            .await
            .map_err(map_reqwest_error)?;

        let status = response.status();
        if !status.is_success() {
            let err = map_openrouter_http_error(status, response).await;
            warn!(
                provider = "openrouter",
                model,
                operation,
                status = status.as_u16(),
                duration_ms = started.elapsed().as_millis(),
                error = %err,
                "ai request failed"
            );
            return Err(err);
        }

        let body = read_bounded_bytes(response, MAX_OPENROUTER_RESPONSE_BYTES).await?;
        let parsed: OpenRouterResponse = serde_json::from_slice(&body).map_err(|err| {
            AiError::InvalidResponse(format!("openrouter json decode failed: {err}"))
        })?;
        let result = convert_response(parsed, model)?;
        info!(
            provider = "openrouter",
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
impl LlmProvider for OpenRouterClient {
    fn provider_name(&self) -> &'static str {
        "openrouter"
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    async fn generate(&self, request: &LlmRequest) -> Result<LlmResponse, AiError> {
        validate_llm_request(request)?;
        let model = self.resolve_model(request.model.as_deref())?;
        let payload = build_chat_request(request, model, false);
        self.send_completion(model, &payload, "openrouter_generate")
            .await
    }

    async fn generate_json(&self, request: &LlmJsonRequest) -> Result<LlmResponse, AiError> {
        validate_llm_json_request(request)?;
        let model = self.resolve_model(request.model.as_deref())?;
        let payload = build_json_request(request, model);
        self.send_completion(model, &payload, "openrouter_generate_json")
            .await
    }

    async fn stream_chat(&self, request: LlmRequest) -> Result<LlmEventStream, AiError> {
        validate_llm_request(&request)?;
        let model = self.resolve_model(request.model.as_deref())?.to_owned();
        let headers = self.auth_headers()?;
        let payload = build_chat_request(&request, &model, true);
        let started = Instant::now();
        debug!(
            provider = "openrouter",
            model = %model,
            operation = "openrouter_stream",
            "ai stream started"
        );

        let response = tokio::time::timeout(
            self.stream_first_byte_timeout,
            self.http
                .post(self.endpoint_url.clone())
                .headers(headers)
                .json(&payload)
                .send(),
        )
        .await
        .map_err(|_| AiError::Timeout("openrouter stream first-byte timeout elapsed".to_owned()))?
        .map_err(map_reqwest_error)?;

        let status = response.status();
        if !status.is_success() {
            let err = map_openrouter_http_error(status, response).await;
            warn!(
                provider = "openrouter",
                model = %model,
                operation = "openrouter_stream",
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
            drive_openrouter_sse(response, model, chunk_timeout, started, tx).await;
        });
        Ok(rx)
    }
}

#[derive(Default)]
struct StreamToolAccumulator {
    id: Option<String>,
    name: String,
    arguments: String,
}

async fn drive_openrouter_sse(
    mut response: reqwest::Response,
    model: String,
    chunk_timeout: Duration,
    started: Instant,
    tx: mpsc::Sender<Result<LlmStreamEvent, AiError>>,
) {
    let mut parser = SseParser::new();
    let mut pending_tools: BTreeMap<usize, StreamToolAccumulator> = BTreeMap::new();
    let mut last_usage: Option<TokenUsage> = None;
    let mut finish_reason = "stop".to_owned();
    let mut saw_done = false;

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
                        "openrouter stream chunk timeout".to_owned(),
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
                        "openrouter sse invalid utf-8: {err}"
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
        if !process_sse_batch(
            &events,
            &model,
            &mut pending_tools,
            &mut last_usage,
            &mut finish_reason,
            &mut saw_done,
            &tx,
        )
        .await
        {
            return;
        }
        if saw_done {
            break;
        }
    }

    if !saw_done {
        let trailing = parser.finish();
        if !process_sse_batch(
            &trailing,
            &model,
            &mut pending_tools,
            &mut last_usage,
            &mut finish_reason,
            &mut saw_done,
            &tx,
        )
        .await
        {
            return;
        }
    }

    finish_openrouter_stream(
        pending_tools,
        last_usage,
        finish_reason,
        &model,
        started,
        &tx,
    )
    .await;
}

async fn process_sse_batch(
    raw_events: &[String],
    model: &str,
    pending_tools: &mut BTreeMap<usize, StreamToolAccumulator>,
    last_usage: &mut Option<TokenUsage>,
    finish_reason: &mut String,
    saw_done: &mut bool,
    tx: &mpsc::Sender<Result<LlmStreamEvent, AiError>>,
) -> bool {
    for raw in raw_events {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "[DONE]" {
            *saw_done = true;
            return true;
        }
        let parsed: OpenRouterStreamChunk = match serde_json::from_str(trimmed) {
            Ok(chunk) => chunk,
            Err(err) => {
                let _ = tx
                    .send(Err(AiError::InvalidResponse(format!(
                        "openrouter sse chunk decode failed: {err}"
                    ))))
                    .await;
                return false;
            }
        };
        if let Some(usage) = parsed.usage {
            *last_usage = Some(TokenUsage::new(
                "openrouter",
                model,
                usage.prompt_tokens,
                usage.completion_tokens,
            ));
        }
        if let Some(choice) = parsed.choices.into_iter().next() {
            if let Some(reason) = choice.finish_reason {
                *finish_reason = reason;
            }
            if let Some(text) = choice.delta.content
                && !text.is_empty()
                && tx.send(Ok(LlmStreamEvent::Delta { text })).await.is_err()
            {
                return false;
            }
            for frag in choice.delta.tool_calls {
                accumulate_tool_fragment(pending_tools, frag);
            }
        }
    }
    true
}

fn accumulate_tool_fragment(
    pending_tools: &mut BTreeMap<usize, StreamToolAccumulator>,
    frag: StreamToolCallDelta,
) {
    let entry = pending_tools.entry(frag.index.unwrap_or(0)).or_default();
    if let Some(id) = frag.id
        && !id.is_empty()
    {
        entry.id = Some(id);
    }
    if let Some(function) = frag.function {
        if let Some(name) = function.name {
            entry.name.push_str(&name);
        }
        if let Some(args) = function.arguments {
            entry.arguments.push_str(&args);
        }
    }
}

async fn finish_openrouter_stream(
    pending_tools: BTreeMap<usize, StreamToolAccumulator>,
    last_usage: Option<TokenUsage>,
    finish_reason: String,
    model: &str,
    started: Instant,
    tx: &mpsc::Sender<Result<LlmStreamEvent, AiError>>,
) {
    for (_, acc) in pending_tools {
        let args = if acc.arguments.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str::<serde_json::Value>(&acc.arguments) {
                Ok(val) => val,
                Err(err) => {
                    let _ = tx
                        .send(Err(AiError::InvalidResponse(format!(
                            "openrouter streamed tool arguments invalid json: {err}"
                        ))))
                        .await;
                    return;
                }
            }
        };
        let call = ToolCall {
            id: acc.id.unwrap_or_else(|| format!("tc-{}", Uuid::new_v4())),
            name: acc.name,
            arguments: args,
        };
        if tx.send(Ok(LlmStreamEvent::ToolCall(call))).await.is_err() {
            return;
        }
    }
    if let Some(usage) = last_usage {
        info!(
            provider = "openrouter",
            model,
            operation = "openrouter_stream",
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

async fn map_openrouter_http_error(status: StatusCode, response: reqwest::Response) -> AiError {
    let retry_after_secs = parse_retry_after_secs(response.headers());
    let snippet = read_bounded_bytes(response, 16 * 1024)
        .await
        .map(|bytes| sanitize_error_snippet(&bytes))
        .unwrap_or_default();
    tracing::debug!(
        provider = "openrouter",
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

fn build_chat_request(request: &LlmRequest, model: &str, stream: bool) -> OpenRouterRequest {
    let messages = convert_messages(request.system_prompt.as_deref(), &request.messages, None);
    let tools = if request.tools.is_empty() {
        None
    } else {
        Some(request.tools.iter().map(convert_tool_def).collect())
    };
    OpenRouterRequest {
        model: model.to_owned(),
        messages,
        tools,
        temperature: request.temperature,
        max_tokens: request.max_output_tokens,
        response_format: None,
        stream,
        stream_options: stream.then_some(OpenRouterStreamOptions {
            include_usage: true,
        }),
    }
}

fn build_json_request(request: &LlmJsonRequest, model: &str) -> OpenRouterRequest {
    let schema_note = request.json_schema.as_ref().map(|schema| {
        format!("Respond strictly with a single valid JSON object matching this schema:\n{schema}")
    });
    let messages = convert_messages(
        request.system_prompt.as_deref(),
        &request.messages,
        schema_note.as_deref(),
    );
    OpenRouterRequest {
        model: model.to_owned(),
        messages,
        tools: None,
        temperature: request.temperature,
        max_tokens: request.max_output_tokens,
        response_format: Some(OpenRouterResponseFormat {
            format_type: "json_object".to_owned(),
        }),
        stream: false,
        stream_options: None,
    }
}

fn convert_messages(
    system_prompt: Option<&str>,
    messages: &[LlmMessage],
    schema_note: Option<&str>,
) -> Vec<OpenRouterMessage> {
    let mut out = Vec::with_capacity(messages.len() + 1);
    let mut system_parts = Vec::new();
    if let Some(sys) = system_prompt
        && !sys.trim().is_empty()
    {
        system_parts.push(sys.to_owned());
    }
    if let Some(note) = schema_note {
        system_parts.push(note.to_owned());
    }
    if !system_parts.is_empty() {
        out.push(OpenRouterMessage {
            role: "system".to_owned(),
            content: Some(system_parts.join("\n\n")),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        });
    }
    for msg in messages {
        out.push(convert_single_message(msg));
    }
    out
}

fn convert_single_message(msg: &LlmMessage) -> OpenRouterMessage {
    match msg.role {
        LlmRole::System => OpenRouterMessage {
            role: "system".to_owned(),
            content: Some(msg.content.clone()),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        },
        LlmRole::User => OpenRouterMessage {
            role: "user".to_owned(),
            content: Some(msg.content.clone()),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        },
        LlmRole::Assistant => {
            let tool_calls = if msg.tool_calls.is_empty() {
                None
            } else {
                Some(
                    msg.tool_calls
                        .iter()
                        .map(|call| OpenRouterToolCall {
                            id: call.id.clone(),
                            call_type: "function".to_owned(),
                            function: OpenRouterFunctionCall {
                                name: call.name.clone(),
                                arguments: call.arguments.to_string(),
                            },
                        })
                        .collect(),
                )
            };
            OpenRouterMessage {
                role: "assistant".to_owned(),
                content: (!msg.content.is_empty()).then(|| msg.content.clone()),
                tool_calls,
                tool_call_id: None,
                name: None,
            }
        }
        LlmRole::Tool => OpenRouterMessage {
            role: "tool".to_owned(),
            content: Some(msg.content.clone()),
            tool_calls: None,
            tool_call_id: msg.tool_call_id.clone(),
            name: msg.name.clone(),
        },
    }
}

fn convert_tool_def(tool: &ToolDefinition) -> OpenRouterTool {
    OpenRouterTool {
        tool_type: "function".to_owned(),
        function: OpenRouterFunctionDef {
            name: tool.name.clone(),
            description: tool.description.clone(),
            parameters: tool.parameters.clone(),
        },
    }
}

fn convert_response(resp: OpenRouterResponse, model: &str) -> Result<LlmResponse, AiError> {
    let choice = resp.choices.into_iter().next().ok_or_else(|| {
        AiError::InvalidResponse("openrouter response contained no choices".to_owned())
    })?;
    let mut tool_calls = Vec::new();
    for call in choice.message.tool_calls.unwrap_or_default() {
        let arguments = if call.function.arguments.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str::<serde_json::Value>(&call.function.arguments).map_err(|err| {
                AiError::InvalidResponse(format!(
                    "openrouter tool call arguments invalid json: {err}"
                ))
            })?
        };
        tool_calls.push(ToolCall {
            id: call.id,
            name: call.function.name,
            arguments,
        });
    }
    let usage = resp.usage.map_or_else(
        || TokenUsage::zero("openrouter", model),
        |u| TokenUsage::new("openrouter", model, u.prompt_tokens, u.completion_tokens),
    );
    Ok(LlmResponse {
        content: choice.message.content.unwrap_or_default(),
        tool_calls,
        finish_reason: choice.finish_reason.unwrap_or_else(|| "stop".to_owned()),
        usage,
    })
}

#[derive(Debug, Serialize)]
struct OpenRouterRequest {
    model: String,
    messages: Vec<OpenRouterMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<OpenRouterTool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<OpenRouterResponseFormat>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<OpenRouterStreamOptions>,
}

#[derive(Debug, Serialize)]
struct OpenRouterStreamOptions {
    include_usage: bool,
}

#[derive(Debug, Serialize)]
struct OpenRouterResponseFormat {
    #[serde(rename = "type")]
    format_type: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpenRouterMessage {
    role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_calls: Option<Vec<OpenRouterToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpenRouterToolCall {
    id: String,
    #[serde(rename = "type")]
    call_type: String,
    function: OpenRouterFunctionCall,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpenRouterFunctionCall {
    name: String,
    arguments: String,
}

#[derive(Debug, Serialize)]
struct OpenRouterTool {
    #[serde(rename = "type")]
    tool_type: String,
    function: OpenRouterFunctionDef,
}

#[derive(Debug, Serialize)]
struct OpenRouterFunctionDef {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct OpenRouterResponse {
    #[serde(default)]
    choices: Vec<OpenRouterChoice>,
    #[serde(default)]
    usage: Option<OpenRouterUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenRouterChoice {
    message: OpenRouterMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenRouterUsage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
}

#[derive(Debug, Deserialize)]
struct OpenRouterStreamChunk {
    #[serde(default)]
    choices: Vec<OpenRouterStreamChoice>,
    #[serde(default)]
    usage: Option<OpenRouterUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenRouterStreamChoice {
    #[serde(default)]
    delta: OpenRouterStreamDelta,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct OpenRouterStreamDelta {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<StreamToolCallDelta>,
}

#[derive(Debug, Deserialize)]
struct StreamToolCallDelta {
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    function: Option<StreamFunctionDelta>,
}

#[derive(Debug, Deserialize)]
struct StreamFunctionDelta {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}
