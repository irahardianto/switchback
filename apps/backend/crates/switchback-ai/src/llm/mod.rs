//! System Two LLM providers, tool definitions, prompt fencing, and streaming event types.

pub mod gemini;
pub mod openrouter;
pub mod prompt;
pub mod provider;
mod sse;
pub mod tools;
pub mod types;

pub use gemini::{
    DEFAULT_GEMINI_BASE_URL, DEFAULT_GEMINI_MODEL, DEFAULT_GEMINI_TRIAGE_MODEL, GeminiClient,
    GeminiClientConfig,
};
pub use openrouter::{
    DEFAULT_OPENROUTER_BASE_URL, DEFAULT_OPENROUTER_CHAT_MODEL, DEFAULT_OPENROUTER_MODEL,
    DEFAULT_OPENROUTER_PLANNING_MODEL, DEFAULT_OPENROUTER_TRIAGE_MODEL, OpenRouterClient,
    OpenRouterClientConfig,
};
pub use prompt::{
    CoachPromptContext, MAX_UNTRUSTED_FIELD_CHARS, build_coach_system_prompt,
    sanitize_untrusted_text, wrap_untrusted_data,
};
pub use provider::LlmProvider;
pub use tools::{FormCue, build_form_cue, coach_tool_definitions, is_known_coach_tool, tool_names};
pub use types::{
    LLM_STREAM_CHANNEL_CAPACITY, LlmEventStream, LlmJsonRequest, LlmMessage, LlmRequest,
    LlmResponse, LlmRole, LlmStreamEvent, ToolCall, ToolDefinition, validate_llm_json_request,
    validate_llm_request,
};
