//! `TypeSafe` Jev System One client, schemas, triage workflows, and JSON-mode fallback.

pub mod client;
pub mod fallback;
pub mod triage;
pub mod types;

pub use client::{JevClient, JevClientConfig, SystemOneClient};
pub use fallback::LlmFallbackSystemOne;
pub use triage::{
    ChatIntent, ChatIntentInput, ChatIntentResult, LifeEventSummary, NOUL_NO_THRESHOLD,
    NOUL_YES_THRESHOLD, PlanSafetyInput, PlanSafetyResult, PlannedSessionSummary,
    ProposedSessionCheck, SyncTriageInput, SyncTriageResult, classify_chat_intent,
    evaluate_sync_triage, verify_generated_plan_safety,
};
pub use types::{
    Answer, DEFAULT_JEV_BASE_URL, DEFAULT_JEV_MODEL, JevModelInfo, JevModelsResponse, JevUsage,
    MAX_JEV_BODY_BYTES, MAX_JEV_CHOICE_OPTIONS, MAX_JEV_JSON_DEPTH, MAX_JEV_SCORE_LEVELS,
    NoulCriteria, Question, SystemOneRequest, SystemOneResponse, json_finite_f64,
    json_opt_finite_f64, validate_system_one_request, validate_system_one_response,
};
