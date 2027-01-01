export { DASHBOARD_API_KEY, createDashboardApi } from './api';
export type { DashboardApi } from './api';
export { useDashboardStore } from './store/dashboard.store';
export { default as ParallelPlanProgressCard } from './components/ParallelPlanProgressCard.vue';
export { default as ProactiveProposalBanner } from './components/ProactiveProposalBanner.vue';
export { default as RecentActivitiesCard } from './components/RecentActivitiesCard.vue';
export { default as SyncNowControl } from './components/SyncNowControl.vue';
export { default as TelemetryMetricsGrid } from './components/TelemetryMetricsGrid.vue';
export { default as UnifiedScheduleCard } from './components/UnifiedScheduleCard.vue';
export type {
  AcceptProposalResponse,
  ActivitiesListResponse,
  ActivitySummary,
  DashboardSport,
  EscalateProposalResponse,
  GoalMetric,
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
} from './types';
