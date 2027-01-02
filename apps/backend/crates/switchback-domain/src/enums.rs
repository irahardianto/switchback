//! Canonical Switchback enums using lowercase `snake_case` wire serialization.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;

/// Supported BYOK external provider identifiers in deterministic UI/API order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    /// Garmin Connect Personal API token.
    GarminPersonalApi,
    /// `TypeSafe` Jev System One API key.
    TypesafeJev,
    /// Google Gemini API key.
    Gemini,
    /// `OpenRouter` API key.
    Openrouter,
}

impl ProviderId {
    /// Deterministic ordered list of all four BYOK provider slots.
    pub const ALL: [Self; 4] = [
        Self::GarminPersonalApi,
        Self::TypesafeJev,
        Self::Gemini,
        Self::Openrouter,
    ];

    /// Returns the canonical lowercase `snake_case` identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GarminPersonalApi => "garmin_personal_api",
            Self::TypesafeJev => "typesafe_jev",
            Self::Gemini => "gemini",
            Self::Openrouter => "openrouter",
        }
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProviderId {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "garmin_personal_api" => Ok(Self::GarminPersonalApi),
            "typesafe_jev" => Ok(Self::TypesafeJev),
            "gemini" => Ok(Self::Gemini),
            "openrouter" => Ok(Self::Openrouter),
            other => Err(DomainError::InvalidEnumValue {
                kind: "provider",
                value: other.to_owned(),
            }),
        }
    }
}

/// Configured status for a provider slot stored under `users/{uid}.providers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProviderStatus {
    /// Key is stored and healthy.
    Active,
    /// Last verification or sync failed.
    Error,
    /// No key is currently configured.
    #[default]
    Unconfigured,
}

/// Garmin Connect Personal API region (strict SSRF-safe allowlist).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GarminRegion {
    /// Global Garmin Connect (`https://personal.connectapi.garmin.com`).
    #[default]
    Global,
    /// Mainland China Garmin Connect (`https://personal.connectapi.garmin.cn`).
    #[serde(alias = "cn")]
    China,
}

impl GarminRegion {
    /// Returns the canonical wire value (`"global"` or `"china"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::China => "china",
        }
    }

    /// Returns the fixed HTTPS base URL for this region.
    #[must_use]
    pub const fn api_base_url(self) -> &'static str {
        match self {
            Self::Global => "https://personal.connectapi.garmin.com",
            Self::China => "https://personal.connectapi.garmin.cn",
        }
    }

    /// Parses `"global"`, `"china"`, or legacy DB alias `"cn"`.
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidEnumValue`] for any unrecognized region.
    pub fn parse_compat(raw: &str) -> Result<Self, DomainError> {
        match raw {
            "global" => Ok(Self::Global),
            "china" | "cn" => Ok(Self::China),
            other => Err(DomainError::InvalidEnumValue {
                kind: "garmin_region",
                value: other.to_owned(),
            }),
        }
    }
}

/// Activity ingestion source ecosystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivitySource {
    /// Synced from Garmin Connect Personal API.
    GarminPersonalApi,
    /// Seeded or simulated mock provider data.
    Mock,
    /// Uploaded manually via FIT/ZIP import.
    Manual,
}

/// Canonical Switchback sport bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SportCategory {
    /// Road, track, or trail running.
    Running,
    /// Road, gravel, mountain, or indoor cycling.
    Cycling,
    /// Pool or open-water swimming.
    Swimming,
    /// Multisport / triathlon / brick sessions.
    Triathlon,
    /// Resistance or mobility strength training.
    Strength,
    /// Other activities.
    Other,
}

impl SportCategory {
    /// All canonical sport categories in deterministic order.
    pub const ALL: [Self; 6] = [
        Self::Running,
        Self::Cycling,
        Self::Swimming,
        Self::Triathlon,
        Self::Strength,
        Self::Other,
    ];

    /// Returns the lowercase `snake_case` sport key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Cycling => "cycling",
            Self::Swimming => "swimming",
            Self::Triathlon => "triathlon",
            Self::Strength => "strength",
            Self::Other => "other",
        }
    }
}

/// Display unit preference (stored telemetry is always SI/metric).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    /// Metric units (km, kg, m).
    #[default]
    Metric,
    /// Imperial units (mi, lb, ft).
    Imperial,
}

/// Optional profile biological sex field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BiologicalSex {
    /// Female.
    Female,
    /// Male.
    Male,
    /// Non-binary.
    NonBinary,
    /// User chose not to specify.
    PreferNotToSay,
}

/// Active authentication mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    /// Production/staging Firebase Google Sign-In JWT verification.
    Firebase,
    /// Local-only development auth bypass.
    DevBypass,
}

/// Server-mirrored allowlist status on the user document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AllowlistStatus {
    /// Allowed to access the application.
    #[default]
    Allowed,
    /// Explicitly revoked.
    Revoked,
    /// Pending approval.
    Pending,
}

/// UI theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    /// Light theme (default).
    #[default]
    Light,
    /// Dark theme.
    Dark,
    /// Follow OS preference.
    System,
}

/// Preferred Layer 3 LLM provider for coaching and fallback triage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LlmProviderPreference {
    /// Automatic provider routing based on configured keys.
    #[default]
    Auto,
    /// Google Gemini API.
    Gemini,
    /// `OpenRouter` API.
    Openrouter,
}

/// AI coach tone preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CoachPersona {
    /// Crisp, grounded, alpine endurance tone.
    #[default]
    PragmaticAlpine,
    /// Quantitative metrics-first tone.
    DataDriven,
    /// Warm supportive coaching tone.
    Encouraging,
}

/// Adaptation sensitivity governing fatigue thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RecoverySensitivity {
    /// Favors early deloads and caution.
    Conservative,
    /// Balanced default threshold profile.
    #[default]
    Balanced,
    /// Higher tolerance for fatigue before trimming sessions.
    Aggressive,
}

/// Coarse readiness band stored in Firestore `readiness.band`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessBand {
    /// Cleared for prescribed load.
    Ready,
    /// Consider reducing intensity or volume.
    Caution,
    /// Prioritize rest and recovery.
    Rest,
}

/// Detailed readiness status exposed on readiness API endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessStatus {
    /// Well-recovered and balanced.
    Balanced,
    /// Moderate fatigue signal; proceed with care.
    Caution,
    /// Elevated overreaching risk.
    Overreaching,
    /// Insufficient history to classify reliably.
    InsufficientData,
}

/// Acute-to-chronic workload ratio zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcwrZone {
    /// Below optimal stimulus.
    Undertraining,
    /// Sweet spot load progression.
    Optimal,
    /// Elevated ramp rate.
    Elevated,
    /// High injury/overreaching ramp rate.
    HighRisk,
}

/// Overnight HRV status classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HrvStatus {
    /// Within personal baseline range.
    Balanced,
    /// Slightly outside baseline range.
    Unbalanced,
    /// Below baseline range.
    Low,
    /// Significantly suppressed.
    Poor,
    /// Baseline unavailable.
    #[default]
    Unknown,
}

/// Provenance for an activity's training load calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TssSource {
    /// Derived from cycling/running power meter data.
    Power,
    /// Derived from running/swim pace.
    Pace,
    /// Derived from heart rate TRIMP.
    Hr,
    /// Derived from user-reported RPE.
    Rpe,
    /// Reported directly by provider.
    Provider,
    /// Fallback duration-based estimate.
    Estimated,
}

/// Outcome of matching a completed activity to a planned workout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AdherenceStatus {
    /// Not linked to any planned session.
    #[default]
    Unlinked,
    /// Completed as prescribed.
    Matched,
    /// Partially completed relative to target.
    Partial,
    /// Substantially exceeded target duration or load.
    Exceeded,
    /// Unscheduled extra session.
    Extra,
}

/// Training plan duration archetype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanKind {
    /// Race or goal plan with a fixed `target_date`.
    DateBound,
    /// Indefinite maintenance or consistency plan (`target_date = null`).
    Ongoing,
}

/// Training plan adaptation priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanPriority {
    /// Protected first during fatigue conflicts.
    Primary,
    /// Trimmed first during fatigue conflicts.
    Supporting,
}

impl PlanPriority {
    /// Returns the numeric sort key (`1` for primary, `2` for supporting).
    #[must_use]
    pub const fn rank(self) -> i64 {
        match self {
            Self::Primary => 1,
            Self::Supporting => 2,
        }
    }
}

/// Lifecycle state of a training plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    /// Actively scheduled on the unified calendar.
    #[default]
    Active,
    /// Temporarily paused.
    Paused,
    /// Reached target date or completion.
    Completed,
    /// Soft-archived.
    Archived,
}

/// Periodization phase for a training plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlanPhase {
    /// Aerobic base accumulation.
    #[default]
    Base,
    /// Specific build block.
    Build,
    /// Peak race-specific load.
    Peak,
    /// Pre-event taper.
    Taper,
    /// Recovery block.
    Recovery,
    /// Ongoing maintenance.
    Maintenance,
}

/// Archetype of a planned workout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutType {
    /// Easy aerobic session.
    Easy,
    /// Tempo effort.
    Tempo,
    /// Lactate threshold effort.
    Threshold,
    /// VO2 max interval session.
    Vo2max,
    /// Long endurance session.
    Long,
    /// General structured intervals.
    Intervals,
    /// Active recovery session.
    Recovery,
    /// Strength or mobility session.
    Strength,
    /// Race or time trial.
    Race,
    /// Full rest day.
    Rest,
}

/// Intensity classification of a planned workout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutIntensity {
    /// Recovery intensity.
    Recovery,
    /// Easy Zone 2 effort.
    Easy,
    /// Moderate aerobic effort.
    Moderate,
    /// Tempo effort.
    Tempo,
    /// Threshold effort.
    Threshold,
    /// VO2 max effort.
    Vo2Max,
    /// Strength training.
    Strength,
}

/// Execution status of a planned workout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutStatus {
    /// Upcoming scheduled session (API wire value).
    #[default]
    Scheduled,
    /// Planned session (DB wire compatibility).
    Planned,
    /// Completed session.
    Completed,
    /// Partially completed session.
    Partial,
    /// Skipped session.
    Skipped,
    /// Modified by user or accepted proposal.
    Modified,
    /// Rest day.
    Rest,
}

/// Category of user-logged life event context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifeEventKind {
    /// Travel or time-zone disruption.
    Travel,
    /// Illness or infection symptoms.
    Illness,
    /// Acute or nagging injury.
    Injury,
    /// Late night or social sleep loss.
    LateNight,
    /// Elevated occupational stress.
    HighWorkStress,
    /// Poor sleep quality.
    PoorSleep,
    /// Altitude exposure.
    Altitude,
    /// Freeform context note.
    Note,
    /// Uncategorized event.
    Other,
}

/// Expected recovery impact severity for a life event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LifeEventSeverity {
    /// Minor disruption.
    Low,
    /// Noticeable recovery impact.
    #[default]
    Moderate,
    /// Major recovery impact.
    High,
}

/// Lifecycle status of an adaptive plan proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    /// Awaiting user decision.
    #[default]
    Pending,
    /// Accepted and atomically applied.
    Accepted,
    /// Dismissed by the user.
    Dismissed,
    /// Escalated to AI coach discussion (still decidable).
    Escalated,
    /// Replaced by a newer proposal.
    Superseded,
    /// Passed expiry window.
    Expired,
}

/// Origin trigger that created a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalTrigger {
    /// Created during automated or manual data sync.
    Sync,
    /// Created in response to a logged life event.
    LifeEvent,
    /// Created during an AI coach conversation.
    Coach,
    /// Requested manually.
    Manual,
}

/// Allowlisted atomic mutation operation inside a proposal diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalDiffOp {
    /// Modify an existing planned session.
    ModifySession,
    /// Move a planned session to a different date.
    MoveSession,
    /// Skip a planned session.
    SkipSession,
    /// Add a new session.
    AddSession,
    /// Scale a plan's target load/volume.
    ScaleLoad,
}

/// Initiation source for a sync job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncTrigger {
    /// User-triggered manual sync.
    Manual,
    /// Morning scheduled cron sync.
    CronMorning,
    /// Evening scheduled cron sync.
    CronEvening,
}

/// Execution outcome of a sync job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncStatus {
    /// Currently executing.
    Running,
    /// Finished successfully.
    Completed,
    /// Finished with non-fatal warnings or partial domain failures.
    Partial,
    /// Failed before completion.
    Failed,
    /// Skipped (e.g., duplicate slot or disabled user).
    Skipped,
}

/// Layer 2 triage recommended action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecommendedAction {
    /// Keep today's prescription unchanged.
    KeepPlan,
    /// Downgrade today's session intensity or duration.
    DowngradeToday,
    /// Swap today's session to rest.
    SwapRest,
    /// Restructure the upcoming week across plans.
    RestructureWeek,
}

/// Intelligence layer that produced a triage or coaching decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionLayer {
    /// Pure deterministic engine rules.
    Deterministic,
    /// `TypeSafe` Jev System One judgment.
    Jev,
    /// LLM JSON fallback.
    LlmFallback,
    /// Deterministic mock mode.
    Mock,
}

/// Author role for a coach conversation message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    /// Human athlete message.
    User,
    /// AI coach reply.
    Assistant,
    /// System context entry.
    System,
    /// Scoped tool invocation record.
    Tool,
}

/// Historical benchmark metric keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricKey {
    /// Running VDOT estimate.
    Vdot,
    /// Predicted 5K time (seconds).
    #[serde(rename = "pred_5k_sec")]
    Pred5kSec,
    /// Predicted 10K time (seconds).
    #[serde(rename = "pred_10k_sec")]
    Pred10kSec,
    /// Predicted half marathon time (seconds).
    PredHmSec,
    /// Predicted marathon time (seconds).
    PredMarathonSec,
    /// Cycling functional threshold power (W).
    FtpW,
    /// Cycling FTP power-to-weight ratio (W/kg).
    WPerKg,
    /// Peak 5-second power (W).
    #[serde(rename = "power_5s_w")]
    Power5sW,
    /// Peak 1-minute power (W).
    #[serde(rename = "power_1m_w")]
    Power1mW,
    /// Peak 5-minute power (W).
    #[serde(rename = "power_5m_w")]
    Power5mW,
    /// Peak 20-minute power (W).
    #[serde(rename = "power_20m_w")]
    Power20mW,
    /// Peak 60-minute power (W).
    #[serde(rename = "power_60m_w")]
    Power60mW,
    /// Critical swim speed (sec / 100m).
    CssSecPer100m,
    /// Running VO2 max.
    Vo2MaxRun,
    /// Cycling VO2 max.
    Vo2MaxBike,
    /// Weekly Zone 2 minutes.
    Zone2WeeklyMin,
    /// HRV stability index.
    HrvStabilityIndex,
    /// Fitness age (years).
    FitnessAgeYears,
}

/// Confidence tier for a computed benchmark snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchmarkConfidence {
    /// High evidence confidence.
    High,
    /// Medium evidence confidence.
    Medium,
    /// Low evidence confidence.
    Low,
}

/// Calculation provenance method for a benchmark snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchmarkMethod {
    /// Jack Daniels VDOT tables/formulas.
    Vdot,
    /// Riegel endurance scaling formula.
    Riegel,
    /// Power duration curve estimate.
    PowerCurve,
    /// Critical swim speed derivation.
    Css,
    /// Provider-reported metric.
    Garmin,
    /// Rolling statistical window.
    RollingStats,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_provider_id_all_order_and_serde_roundtrip() {
        let expected = [
            "\"garmin_personal_api\"",
            "\"typesafe_jev\"",
            "\"gemini\"",
            "\"openrouter\"",
        ];
        for (provider, expected_json) in ProviderId::ALL.into_iter().zip(expected) {
            let encoded = serde_json::to_string(&provider).unwrap();
            assert_eq!(encoded, expected_json);
            let decoded: ProviderId = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, provider);
            assert_eq!(ProviderId::from_str(provider.as_str()).unwrap(), provider);
        }
    }

    #[test]
    fn test_garmin_region_accepts_china_and_cn_alias() {
        assert_eq!(
            serde_json::to_string(&GarminRegion::China).unwrap(),
            "\"china\""
        );
        assert_eq!(
            serde_json::from_str::<GarminRegion>("\"china\"").unwrap(),
            GarminRegion::China
        );
        assert_eq!(
            serde_json::from_str::<GarminRegion>("\"cn\"").unwrap(),
            GarminRegion::China
        );
        assert_eq!(
            GarminRegion::parse_compat("cn").unwrap(),
            GarminRegion::China
        );
        assert_eq!(
            GarminRegion::parse_compat("china").unwrap(),
            GarminRegion::China
        );
        assert!(GarminRegion::parse_compat("eu").is_err());
    }

    #[test]
    fn test_plan_priority_rank_orders_primary_before_supporting() {
        assert!(PlanPriority::Primary.rank() < PlanPriority::Supporting.rank());
    }

    #[test]
    fn test_metric_key_numeric_variants_serialize_as_contract_snake_case() {
        assert_eq!(
            serde_json::to_string(&MetricKey::Pred5kSec).unwrap(),
            "\"pred_5k_sec\""
        );
        assert_eq!(
            serde_json::to_string(&MetricKey::Power20mW).unwrap(),
            "\"power_20m_w\""
        );
    }
}
