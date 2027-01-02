import { z } from 'zod';
import { ApiProblemError } from '@/lib/apiClient';
import type { ApiClient, QueryParams } from '@/lib/apiClient';
import {
  ReadinessOverviewSchema,
  ReadinessTrendsResponseSchema,
  WellnessResponseSchema,
} from '@/features/readiness/types';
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
import {
  AcceptProposalResponseSchema,
  ActivitiesListResponseSchema,
  BackfillStateSchema,
  EscalateProposalResponseSchema,
  HistoryCoverageSchema,
  PlanBenchmarksResponseSchema,
  PlansListResponseSchema,
  ProposalSchema,
  ProposalsListResponseSchema,
  SyncJobResponseSchema,
  SyncStatusResponseSchema,
  UnifiedScheduleResponseSchema,
} from '../types';
import type { DashboardApi } from './index';

const HistoryCoverageEnvelopeSchema = z.object({
  coverage: HistoryCoverageSchema.nullable().optional(),
});

function toQuery(entries: Record<string, string | number | boolean | undefined>): QueryParams {
  const query: Record<string, string | number | boolean> = {};
  for (const [key, value] of Object.entries(entries)) {
    if (value !== undefined) {
      query[key] = value;
    }
  }
  return query;
}

class BackendDashboardApi implements DashboardApi {
  constructor(private readonly client: ApiClient) {}

  async getReadinessOverview(date?: string): Promise<ReadinessOverview> {
    const options = date !== undefined ? { query: toQuery({ date }) } : undefined;
    const data: unknown = await this.client.get('/api/v1/readiness/overview', options);
    return ReadinessOverviewSchema.parse(data);
  }

  async getReadinessTrends(days = 42): Promise<ReadinessTrendsResponse> {
    const data: unknown = await this.client.get('/api/v1/readiness/trends', {
      query: toQuery({ days }),
    });
    return ReadinessTrendsResponseSchema.parse(data);
  }

  async getWellness(params?: WellnessQueryParams): Promise<WellnessResponse> {
    const data: unknown = await this.client.get('/api/v1/telemetry/wellness', {
      query: toQuery({
        start_date: params?.start_date,
        end_date: params?.end_date,
      }),
    });
    return WellnessResponseSchema.parse(data);
  }

  async getSchedule(params?: {
    start_date?: string;
    end_date?: string;
  }): Promise<UnifiedScheduleResponse> {
    const data: unknown = await this.client.get('/api/v1/plans/schedule', {
      query: toQuery({
        start_date: params?.start_date,
        end_date: params?.end_date,
      }),
    });
    return UnifiedScheduleResponseSchema.parse(data);
  }

  async listActivePlans(): Promise<PlansListResponse> {
    const data: unknown = await this.client.get('/api/v1/plans', {
      query: toQuery({ status: 'active' }),
    });
    return PlansListResponseSchema.parse(data);
  }

  async getPlanBenchmarks(planId: string): Promise<PlanBenchmarksResponse> {
    const data: unknown = await this.client.get(
      `/api/v1/plans/${encodeURIComponent(planId)}/benchmarks`,
    );
    return PlanBenchmarksResponseSchema.parse(data);
  }

  async listPendingProposals(): Promise<ProposalsListResponse> {
    const data: unknown = await this.client.get('/api/v1/proposals', {
      query: toQuery({ status: 'pending', limit: 10 }),
    });
    return ProposalsListResponseSchema.parse(data);
  }

  async acceptProposal(proposalId: string, note?: string): Promise<AcceptProposalResponse> {
    const body = note !== undefined ? { note } : {};
    const data: unknown = await this.client.post(
      `/api/v1/proposals/${encodeURIComponent(proposalId)}/accept`,
      body,
    );
    return AcceptProposalResponseSchema.parse(data);
  }

  async dismissProposal(proposalId: string, reason?: string): Promise<Proposal> {
    const body = reason !== undefined ? { reason } : {};
    const data: unknown = await this.client.post(
      `/api/v1/proposals/${encodeURIComponent(proposalId)}/dismiss`,
      body,
    );
    return ProposalSchema.parse(data);
  }

  async escalateProposal(proposalId: string, message?: string): Promise<EscalateProposalResponse> {
    const body = message !== undefined ? { message } : {};
    const data: unknown = await this.client.post(
      `/api/v1/proposals/${encodeURIComponent(proposalId)}/escalate`,
      body,
    );
    return EscalateProposalResponseSchema.parse(data);
  }

  async listRecentActivities(limit = 5): Promise<ActivitiesListResponse> {
    const data: unknown = await this.client.get('/api/v1/telemetry/activities', {
      query: toQuery({ limit }),
    });
    return ActivitiesListResponseSchema.parse(data);
  }

  async getSyncStatus(): Promise<SyncStatusResponse> {
    const data: unknown = await this.client.get('/api/v1/sync/status');
    return SyncStatusResponseSchema.parse(data);
  }

  async triggerSync(payload?: TriggerSyncRequest): Promise<SyncJobResponse> {
    const data: unknown = await this.client.post('/api/v1/sync', payload ?? {});
    return SyncJobResponseSchema.parse(data);
  }

  async configureBackfill(payload: ConfigureBackfillPayload): Promise<BackfillState> {
    const data: unknown = await this.client.post('/api/v1/sync/backfill', payload);
    return BackfillStateSchema.parse(data);
  }

  async updateBackfill(payload: UpdateBackfillPayload): Promise<BackfillState> {
    const data: unknown = await this.client.patch('/api/v1/sync/backfill', payload);
    return BackfillStateSchema.parse(data);
  }

  async getHistoryCoverage(): Promise<HistoryCoverage | null> {
    try {
      const data: unknown = await this.client.get('/api/v1/telemetry/comparisons', {
        query: toQuery({ years: 5 }),
      });
      if (data === undefined || data === null) return null;
      const parsed = HistoryCoverageEnvelopeSchema.safeParse(data);
      return parsed.success ? (parsed.data.coverage ?? null) : null;
    } catch (err: unknown) {
      if (err instanceof ApiProblemError && err.status === 404) {
        return null;
      }
      throw err;
    }
  }
}

/**
 * Creates the production `DashboardApi` adapter backed by `ApiClient`
 * with strict Zod validation at every response boundary.
 */
export function createBackendDashboardApi(client: ApiClient): DashboardApi {
  return new BackendDashboardApi(client);
}
