import type { InjectionKey } from 'vue';
import type { ApiClient } from '@/lib/apiClient';
import type {
  ReadinessOverview,
  ReadinessTrendsResponse,
  WellnessQueryParams,
  WellnessResponse,
} from '@/features/readiness';
import type {
  AcceptProposalResponse,
  ActivitiesListResponse,
  BackfillState,
  ConfigureBackfillPayload,
  EscalateProposalResponse,
  HistoryCoverage,
  PlanBenchmarksResponse,
  PlansListResponse,
  Proposal,
  ProposalsListResponse,
  SyncJobResponse,
  SyncStatusResponse,
  TriggerSyncRequest,
  UnifiedScheduleResponse,
  UpdateBackfillPayload,
} from '../types';
import { createBackendDashboardApi } from './backend';
import { createMockDashboardApi } from './mock';

/** Abstract dashboard executive-brief, unified schedule, proposal actions, and sync contract. */
export interface DashboardApi {
  getReadinessOverview(date?: string): Promise<ReadinessOverview>;
  getReadinessTrends(days?: number): Promise<ReadinessTrendsResponse>;
  getWellness(params?: WellnessQueryParams): Promise<WellnessResponse>;
  getSchedule(params?: {
    start_date?: string;
    end_date?: string;
  }): Promise<UnifiedScheduleResponse>;
  listActivePlans(): Promise<PlansListResponse>;
  getPlanBenchmarks(planId: string): Promise<PlanBenchmarksResponse>;
  listPendingProposals(): Promise<ProposalsListResponse>;
  acceptProposal(proposalId: string, note?: string): Promise<AcceptProposalResponse>;
  dismissProposal(proposalId: string, reason?: string): Promise<Proposal>;
  escalateProposal(proposalId: string, message?: string): Promise<EscalateProposalResponse>;
  listRecentActivities(limit?: number): Promise<ActivitiesListResponse>;
  getSyncStatus(): Promise<SyncStatusResponse>;
  triggerSync(payload?: TriggerSyncRequest): Promise<SyncJobResponse>;
  configureBackfill(payload: ConfigureBackfillPayload): Promise<BackfillState>;
  updateBackfill(payload: UpdateBackfillPayload): Promise<BackfillState>;
  getHistoryCoverage(): Promise<HistoryCoverage | null>;
}

/** Vue dependency injection key for `DashboardApi`. */
export const DASHBOARD_API_KEY: InjectionKey<DashboardApi> = Symbol('switchback:dashboard-api');

/**
 * Creates the configured `DashboardApi` adapter based on `VITE_API_MODE`.
 *
 * @param mode - `'backend'` for live REST or `'mock'` for seeded athlete executive data.
 * @param client - Shared `ApiClient` instance used by the backend adapter.
 */
export function createDashboardApi(mode: 'backend' | 'mock', client: ApiClient): DashboardApi {
  if (mode === 'mock') {
    return createMockDashboardApi();
  }
  return createBackendDashboardApi(client);
}
