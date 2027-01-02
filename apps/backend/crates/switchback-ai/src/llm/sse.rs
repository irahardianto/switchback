//! Shared Server-Sent Events streaming driver for LLM adapters.

use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use tracing::info;

use crate::error::AiError;
use crate::http::{SseParser, map_reqwest_error};
use crate::llm::types::LlmStreamEvent;
use crate::usage::TokenUsage;

/// Sender handle for streaming normalized LLM events.
pub(crate) type SseEventTx = mpsc::Sender<Result<LlmStreamEvent, AiError>>;

/// Static metadata and timeout bounds for an active upstream SSE stream.
pub(crate) struct SseStreamConfig {
    pub(crate) provider: &'static str,
    pub(crate) operation: &'static str,
    pub(crate) model: String,
    pub(crate) chunk_timeout: Duration,
    pub(crate) started: Instant,
}

/// Control decision returned after processing a batch of SSE `data:` payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SseBatchOutcome {
    /// Continue reading subsequent HTTP body chunks.
    Continue,
    /// Upstream signaled end-of-stream (`[DONE]`); finalize immediately without flushing EOF buffer.
    Done,
    /// Fatal decode error or downstream receiver closed; abort without emitting `Done`.
    Abort,
}

/// Provider-specific SSE payload decoder driven by [`drive_sse_stream`].
pub(crate) trait SseStreamHandler {
    /// Processes a batch of decoded SSE `data:` event strings.
    async fn handle_batch(&mut self, events: &[String], tx: &SseEventTx) -> SseBatchOutcome;

    /// Emits trailing provider events (e.g., assembled tool calls), usage, and `Done`.
    async fn finalize(self, cfg: &SseStreamConfig, tx: &SseEventTx);
}

/// Reads an upstream SSE response incrementally with chunk timeouts, UTF-8 checking, and EOF flushing.
pub(crate) async fn drive_sse_stream<H: SseStreamHandler>(
    mut response: reqwest::Response,
    cfg: SseStreamConfig,
    mut handler: H,
    tx: SseEventTx,
) {
    let mut parser = SseParser::new();
    let mut saw_done = false;

    loop {
        let Some(events) = read_next_sse_events(&mut response, &mut parser, &cfg, &tx).await else {
            return;
        };
        let Some(events) = events else {
            break;
        };
        match handler.handle_batch(&events, &tx).await {
            SseBatchOutcome::Continue => {}
            SseBatchOutcome::Done => {
                saw_done = true;
                break;
            }
            SseBatchOutcome::Abort => return,
        }
    }

    if !saw_done {
        let trailing = parser.finish();
        if handler.handle_batch(&trailing, &tx).await == SseBatchOutcome::Abort {
            return;
        }
    }

    handler.finalize(&cfg, &tx).await;
}

/// Logs completion metadata and sends optional `Usage` followed by `Done`.
pub(crate) async fn emit_usage_and_done(
    cfg: &SseStreamConfig,
    last_usage: Option<TokenUsage>,
    finish_reason: String,
    tx: &SseEventTx,
) {
    if let Some(usage) = last_usage {
        info!(
            provider = cfg.provider,
            model = %cfg.model,
            operation = cfg.operation,
            duration_ms = cfg.started.elapsed().as_millis(),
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

/// Returns:
/// - `None` when the stream aborted or receiver dropped (error already forwarded if applicable)
/// - `Some(None)` on clean EOF
/// - `Some(Some(events))` when a chunk yielded zero or more SSE payloads
async fn read_next_sse_events(
    response: &mut reqwest::Response,
    parser: &mut SseParser,
    cfg: &SseStreamConfig,
    tx: &SseEventTx,
) -> Option<Option<Vec<String>>> {
    let next = tokio::select! {
        () = tx.closed() => return None,
        res = tokio::time::timeout(cfg.chunk_timeout, response.chunk()) => res,
    };
    let chunk = match next {
        Ok(Ok(Some(bytes))) => bytes,
        Ok(Ok(None)) => return Some(None),
        Ok(Err(err)) => {
            let _ = tx.send(Err(map_reqwest_error(err))).await;
            return None;
        }
        Err(_) => {
            let _ = tx
                .send(Err(AiError::Timeout(format!(
                    "{} stream chunk timeout",
                    cfg.provider
                ))))
                .await;
            return None;
        }
    };
    let Ok(text) = std::str::from_utf8(&chunk) else {
        let _ = tx
            .send(Err(AiError::InvalidResponse(format!(
                "{} sse invalid utf-8",
                cfg.provider
            ))))
            .await;
        return None;
    };
    match parser.push_str(text) {
        Ok(events) => Some(Some(events)),
        Err(err) => {
            let _ = tx.send(Err(err)).await;
            None
        }
    }
}
