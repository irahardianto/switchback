//! Object-safe trait isolating Layer 3 LLM generation and streaming behind an adapter boundary.

use async_trait::async_trait;

use crate::error::AiError;
use crate::llm::types::{LlmEventStream, LlmJsonRequest, LlmRequest, LlmResponse};

/// Runtime-swappable System Two LLM provider (Gemini, `OpenRouter`, or deterministic mock).
#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Returns the provider identifier (`"gemini"`, `"openrouter"`, or `"mock"`).
    fn provider_name(&self) -> &'static str;

    /// Returns the default vendor model identifier configured for this adapter.
    fn default_model(&self) -> &str;

    /// Executes a non-streaming chat completion with optional tool definitions.
    ///
    /// # Errors
    /// Returns [`AiError`] on validation, authentication, rate-limit, timeout, or upstream errors.
    async fn generate(&self, request: &LlmRequest) -> Result<LlmResponse, AiError>;

    /// Executes a structured JSON-mode completion (used by briefings and Jev fallback).
    ///
    /// # Errors
    /// Returns [`AiError`] on validation, authentication, rate-limit, timeout, or upstream errors.
    async fn generate_json(&self, request: &LlmJsonRequest) -> Result<LlmResponse, AiError>;

    /// Opens a streaming chat completion emitting incremental events on a bounded channel.
    ///
    /// Dropping the returned [`LlmEventStream`] signals the background reader to abort cleanly.
    ///
    /// # Errors
    /// Returns [`AiError`] if request validation or the initial HTTP connection fails.
    async fn stream_chat(&self, request: LlmRequest) -> Result<LlmEventStream, AiError>;
}
