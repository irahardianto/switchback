export { DASHBOARD_API_KEY, createDashboardApi } from './api';
export type { DashboardApi } from './api';
export { useDashboardStore } from './store/dashboard.store';
export { default as ParallelPlanProgressCard } from './components/ParallelPlanProgressCard.vue';
export { default as ProactiveProposalBanner } from './components/ProactiveProposalBanner.vue';
export { default as RecentActivitiesCard } from './components/RecentActivitiesCard.vue';
export { default as SyncNowControl } from './components/SyncNowControl.vue';
export { default as TelemetryMetricsGrid } from './components/TelemetryMetricsGrid.vue';
export { default as UnifiedScheduleCard } from './components/UnifiedScheduleCard.vue';
export {
  DEFAULT_SYNC_DAYS,
  HISTORICAL_CHUNK_DAYS,
  MAX_CONSECUTIVE_RETRIES,
  MAX_RETRY_WAIT_SECS,
  computeNextChunkWindow,
  estimateChunksForHorizon,
  formatChunkWindowLabel,
} from './backfillRunner';
export type {
  BackfillChunkWindow,
  BackfillProgressUpdate,
  BackfillRetryReason,
  BackfillRunnerPhase,
} from './backfillRunner';
export type { BackfillRunSnapshot } from './store/dashboardBackfill';
export type {
  AcceptProposalResponse,
  ActivitiesListResponse,
  ActivitySummary,
  BackfillAction,
  BackfillHorizon,
  BackfillState,
  BackfillStatus,
  ConfigureBackfillPayload,
  DashboardSport,
  EscalateProposalResponse,
  GoalMetric,
  HistoryCoverage,
  PlanBenchmarksResponse,
  PlanKind,
  PlanPriority,
  PlansListResponse,
  PlanStatus,
  PlanSummary,
  Proposal,
  ProposalDiff,
  ProposalDiffOperation,
  ProposalRiskScores,
  ProposalSessionSnapshot,
  ProposalSeverity,
  ProposalsListResponse,
  ProposalStatus,
  ScheduleActivitySummary,
  ScheduleDay,
  ScheduleSession,
  SessionIntensity,
  SessionStatus,
  SyncJobResponse,
  SyncJobStatus,
  SyncJobSummary,
  SyncStatusResponse,
  SyncTrigger,
  TriggerSyncRequest,
  UnifiedScheduleResponse,
  UpdateBackfillPayload,
} from './types';
