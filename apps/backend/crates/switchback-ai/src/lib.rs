//! Switchback AI intelligence layer.
//!
//! Provides:
//! - Layer 2 System One structured triage via `TypeSafe` Jev (`POST /v1/systemone`)
//!   plus a JSON-mode [`LlmFallbackSystemOne`] fallback when no Jev key is configured.
//! - Layer 3 System Two coaching adapters via Google Gemini (`x-goog-api-key` header)
//!   and `OpenRouter` (OpenAI-compatible SSE streaming + tool calling).
//! - Deterministic [`MockSystemOneClient`] and [`MockLlmProvider`] for credential-free
//!   development, integration tests, and E2E suites.
//! - Pure utilities for integer micro-USD token cost accounting, prompt-injection
//!   fencing, scoped coach tool schemas, and safe RFC 3986 `YouTube` search links.

pub mod error;
mod http;
pub mod jev;
pub mod llm;
pub mod mock;
pub mod usage;
pub mod youtube;

pub use error::AiError;
pub use jev::{
    Answer, ChatIntent, ChatIntentInput, ChatIntentResult, DEFAULT_JEV_BASE_URL, DEFAULT_JEV_MODEL,
    JevClient, JevClientConfig, JevModelInfo, JevModelsResponse, JevUsage, LifeEventSummary,
    LlmFallbackSystemOne, MAX_JEV_BODY_BYTES, MAX_JEV_CHOICE_OPTIONS, MAX_JEV_JSON_DEPTH,
    MAX_JEV_SCORE_LEVELS, NOUL_NO_THRESHOLD, NOUL_YES_THRESHOLD, NoulCriteria, PlanSafetyInput,
    PlanSafetyResult, PlannedSessionSummary, ProposedSessionCheck, Question, SyncTriageInput,
    SyncTriageResult, SystemOneClient, SystemOneRequest, SystemOneResponse, classify_chat_intent,
    evaluate_sync_triage, json_finite_f64, json_opt_finite_f64, validate_system_one_request,
    validate_system_one_response, verify_generated_plan_safety,
};
pub use llm::{
    CoachPromptContext, DEFAULT_GEMINI_BASE_URL, DEFAULT_GEMINI_MODEL, DEFAULT_GEMINI_TRIAGE_MODEL,
    DEFAULT_OPENROUTER_BASE_URL, DEFAULT_OPENROUTER_CHAT_MODEL, DEFAULT_OPENROUTER_MODEL,
    DEFAULT_OPENROUTER_PLANNING_MODEL, DEFAULT_OPENROUTER_TRIAGE_MODEL, FormCue, GeminiClient,
    GeminiClientConfig, LLM_STREAM_CHANNEL_CAPACITY, LlmEventStream, LlmJsonRequest, LlmMessage,
    LlmProvider, LlmRequest, LlmResponse, LlmRole, LlmStreamEvent, MAX_UNTRUSTED_FIELD_CHARS,
    OpenRouterClient, OpenRouterClientConfig, ToolCall, ToolDefinition, build_coach_system_prompt,
    build_form_cue, coach_tool_definitions, is_known_coach_tool, sanitize_untrusted_text,
    tool_names, validate_llm_json_request, validate_llm_request, wrap_untrusted_data,
};
pub use mock::{MOCK_JEV_MODEL, MOCK_LLM_MODEL, MockLlmProvider, MockSystemOneClient};
pub use usage::{
    MICRO_USD_PER_USD, ModelPricing, TokenUsage, check_budget, estimate_cost_micro_usd,
    micro_usd_to_usd, pricing_for_model,
};
pub use youtube::{
    MAX_YOUTUBE_QUERY_LEN, YOUTUBE_SEARCH_PREFIX, build_youtube_search_url,
    is_safe_youtube_search_url, percent_encode_rfc3986,
};
