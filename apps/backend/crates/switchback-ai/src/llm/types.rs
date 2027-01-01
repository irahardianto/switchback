//! Provider-agnostic LLM request, response, tool, and streaming event types.

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::error::AiError;
use crate::usage::TokenUsage;

/// Default bounded channel capacity for streaming LLM events (provides backpressure).
pub const LLM_STREAM_CHANNEL_CAPACITY: usize = 64;

/// Streaming event channel returned by [`crate::llm::LlmProvider::stream_chat`].
pub type LlmEventStream = mpsc::Receiver<Result<LlmStreamEvent, AiError>>;

/// Author role in a multi-turn LLM conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmRole {
    /// System instructions.
    System,
    /// Human athlete message.
    User,
    /// Assistant response (text and/or tool calls).
    Assistant,
    /// Tool execution output returned to the model.
    Tool,
}

/// Single conversation message passed to an [`crate::llm::LlmProvider`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmMessage {
    /// Message author role.
    pub role: LlmRole,
    /// Plain text or serialized tool output content.
    pub content: String,
    /// Optional tool calls requested by an assistant turn.
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    /// Optional tool call identifier when `role` is [`LlmRole::Tool`].
    #[serde(default)]
    pub tool_call_id: Option<String>,
    /// Optional tool name when `role` is [`LlmRole::Tool`].
    #[serde(default)]
    pub name: Option<String>,
}

impl LlmMessage {
    /// Builds a system message.
    #[must_use]
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: LlmRole::System,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            name: None,
        }
    }

    /// Builds a user message.
    #[must_use]
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: LlmRole::User,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            name: None,
        }
    }

    /// Builds an assistant text message.
    #[must_use]
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: LlmRole::Assistant,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            name: None,
        }
    }

    /// Builds an assistant message containing tool calls.
    #[must_use]
    pub fn assistant_tool_calls(content: impl Into<String>, tool_calls: Vec<ToolCall>) -> Self {
        Self {
            role: LlmRole::Assistant,
            content: content.into(),
            tool_calls,
            tool_call_id: None,
            name: None,
        }
    }

    /// Builds a tool output message matching a prior [`ToolCall`].
    #[must_use]
    pub fn tool_result(
        tool_call_id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            role: LlmRole::Tool,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: Some(tool_call_id.into()),
            name: Some(name.into()),
        }
    }
}

/// JSON Schema definition of a callable coach tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    /// Unique tool name (`snake_case`).
    pub name: String,
    /// Human-readable description instructing the model when to call the tool.
    pub description: String,
    /// JSON Schema object describing the tool parameters.
    pub parameters: serde_json::Value,
}

/// Structured tool invocation emitted by an LLM.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// Provider-assigned or synthesized call identifier.
    pub id: String,
    /// Invoked tool name.
    pub name: String,
    /// Parsed JSON arguments object.
    pub arguments: serde_json::Value,
}

/// Incremental event emitted while streaming an LLM chat turn.
#[derive(Debug, Clone, PartialEq)]
pub enum LlmStreamEvent {
    /// Incremental assistant text chunk.
    Delta {
        /// Text fragment to append in order.
        text: String,
    },
    /// Completed tool call requested by the model.
    ToolCall(ToolCall),
    /// Token accounting update reported by the provider.
    Usage(TokenUsage),
    /// Stream completed cleanly with a provider finish reason.
    Done {
        /// Provider finish reason (e.g., `"stop"`, `"tool_calls"`).
        finish_reason: String,
    },
}

/// Request payload for text or tool-calling LLM generation and streaming.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmRequest {
    /// Optional model identifier override; falls back to the provider default.
    pub model: Option<String>,
    /// Optional system prompt applied before conversation turns.
    pub system_prompt: Option<String>,
    /// Ordered conversation turns.
    pub messages: Vec<LlmMessage>,
    /// Scoped tools the model may invoke.
    #[serde(default)]
    pub tools: Vec<ToolDefinition>,
    /// Optional sampling temperature (`0.0..=2.0`).
    pub temperature: Option<f32>,
    /// Optional maximum output token limit.
    pub max_output_tokens: Option<u32>,
}

/// Request payload for structured JSON-mode LLM generation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmJsonRequest {
    /// Optional model identifier override; falls back to the provider default.
    pub model: Option<String>,
    /// Optional system prompt applied before conversation turns.
    pub system_prompt: Option<String>,
    /// Ordered conversation turns.
    pub messages: Vec<LlmMessage>,
    /// Optional JSON Schema enforcing response shape (used natively by Gemini).
    pub json_schema: Option<serde_json::Value>,
    /// Optional logical name for the target schema.
    pub schema_name: Option<String>,
    /// Optional sampling temperature (`0.0..=2.0`).
    pub temperature: Option<f32>,
    /// Optional maximum output token limit.
    pub max_output_tokens: Option<u32>,
}

/// Completed non-streaming LLM response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmResponse {
    /// Generated text (or JSON payload in JSON mode).
    pub content: String,
    /// Optional tool calls requested by the model.
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    /// Provider finish reason (e.g., `"stop"`, `"tool_calls"`).
    pub finish_reason: String,
    /// Billed token counts and estimated micro-USD cost.
    pub usage: TokenUsage,
}

/// Validates common LLM request invariants before outbound network I/O.
///
/// # Errors
/// Returns [`AiError::BadRequest`] when `messages` is empty or `temperature` is non-finite
/// or outside `0.0..=2.0`.
pub fn validate_llm_request(request: &LlmRequest) -> Result<(), AiError> {
    if request.messages.is_empty() {
        return Err(AiError::BadRequest(
            "llm request requires at least one message".to_owned(),
        ));
    }
    validate_temperature(request.temperature)?;
    Ok(())
}

/// Validates structured JSON-mode request invariants before outbound network I/O.
///
/// # Errors
/// Returns [`AiError::BadRequest`] when `messages` is empty or `temperature` is invalid.
pub fn validate_llm_json_request(request: &LlmJsonRequest) -> Result<(), AiError> {
    if request.messages.is_empty() {
        return Err(AiError::BadRequest(
            "llm json request requires at least one message".to_owned(),
        ));
    }
    validate_temperature(request.temperature)?;
    Ok(())
}

fn validate_temperature(temperature: Option<f32>) -> Result<(), AiError> {
    if let Some(temp) = temperature
        && (!temp.is_finite() || !(0.0..=2.0).contains(&temp))
    {
        return Err(AiError::BadRequest(
            "temperature must be a finite value between 0.0 and 2.0".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_llm_request_rejects_empty_and_bad_temperature() {
        let empty = LlmRequest {
            model: None,
            system_prompt: None,
            messages: Vec::new(),
            tools: Vec::new(),
            temperature: None,
            max_output_tokens: None,
        };
        assert!(validate_llm_request(&empty).is_err());

        let nan_temp = LlmRequest {
            messages: vec![LlmMessage::user("hi")],
            temperature: Some(f32::NAN),
            ..empty.clone()
        };
        assert!(validate_llm_request(&nan_temp).is_err());

        let high_temp = LlmRequest {
            messages: vec![LlmMessage::user("hi")],
            temperature: Some(2.5),
            ..empty
        };
        assert!(validate_llm_request(&high_temp).is_err());

        let valid = LlmJsonRequest {
            model: None,
            system_prompt: Some("Return JSON".to_owned()),
            messages: vec![LlmMessage::user("hello")],
            json_schema: None,
            schema_name: None,
            temperature: Some(0.2),
            max_output_tokens: Some(512),
        };
        assert!(validate_llm_json_request(&valid).is_ok());
    }

    #[test]
    fn test_message_constructors_set_expected_roles() {
        assert_eq!(LlmMessage::system("s").role, LlmRole::System);
        assert_eq!(LlmMessage::user("u").role, LlmRole::User);
        assert_eq!(LlmMessage::assistant("a").role, LlmRole::Assistant);
        let tr = LlmMessage::tool_result("tc-1", "get_readiness_summary", "{}");
        assert_eq!(tr.role, LlmRole::Tool);
        assert_eq!(tr.tool_call_id.as_deref(), Some("tc-1"));
        assert_eq!(tr.name.as_deref(), Some("get_readiness_summary"));
    }
}
