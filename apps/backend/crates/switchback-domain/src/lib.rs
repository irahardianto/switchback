//! Canonical Switchback domain types, clock abstraction, ID validation, and errors.
//!
//! This crate intentionally has zero I/O, HTTP, database, TLS, or async runtime
//! dependencies so every other crate can depend on it cleanly.

pub mod clock;
pub mod enums;
pub mod error;
pub mod ids;
pub mod planning;
pub mod sanitize;
pub mod telemetry;
pub mod user;

pub use clock::{Clock, FixedClock, SystemClock};
pub use enums::{
    ActivitySource, AcwrZone, AdherenceStatus, AllowlistStatus, AuthMode, BenchmarkConfidence,
    BenchmarkMethod, BiologicalSex, CoachPersona, DecisionLayer, GarminRegion, HrvStatus,
    LifeEventKind, LifeEventSeverity, LlmProviderPreference, MessageRole, MetricKey, PlanKind,
    PlanPhase, PlanPriority, PlanStatus, ProposalDiffOp, ProposalStatus, ProposalTrigger,
    ProviderId, ProviderStatus, ReadinessBand, ReadinessStatus, RecommendedAction,
    RecoverySensitivity, SportCategory, SyncStatus, SyncTrigger, ThemePreference, TssSource, Units,
    WorkoutIntensity, WorkoutStatus, WorkoutType,
};
pub use error::DomainError;
pub use ids::{
    ActivityId, ConversationId, LifeEventId, MessageId, PlanId, ProposalId, SyncJobId, UserId,
    WorkoutId, validate_date_str, validate_doc_id, validate_time_hhmm, validate_timezone,
};
pub use planning::{
    CoachConversation, CoachMessage, GoalMetric, LifeEvent, PlannedWorkout, Proposal, ProposalDiff,
    SyncCounts, SyncJob, TrainingPlan, UsageMonthly,
};
pub use sanitize::scrub_secret_patterns;
pub use telemetry::{
    Activity, Benchmark, BodyBatterySummary, DailyWellness, HrZone, HrvSummary, LapSummary,
    PhysioZones, PowerZone, ReadinessSnapshot, SleepSummary, Spo2Summary, StreamChunk,
    StreamSeries, StressSummary, Vo2MaxSummary,
};
pub use user::{
    BACKFILL_HORIZON_PRESETS, BackfillState, BackfillStatus, MetricToggleKey, MetricToggles,
    Profile, SecretMetadata, SportToggles, SyncCadence, User, UserSettings, UserToggles,
};
