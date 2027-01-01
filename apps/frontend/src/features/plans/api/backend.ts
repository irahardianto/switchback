import type { ApiClient } from '@/lib/apiClient';
import {
  CreatePlanRequestSchema,
  PlanBenchmarksResponseSchema,
  PlanDetailResponseSchema,
  PlannedSessionSchema,
  PlansListResponseSchema,
  TelemetryBenchmarksResponseSchema,
  UnifiedScheduleResponseSchema,
  UpdatePlanPriorityRequestSchema,
  UpdatePlanRequestSchema,
  UpdateSessionRequestSchema,
} from '../types';
import type {
  CreatePlanRequest,
  ListPlansFilters,
  PlanBenchmarksResponse,
  PlanDetailResponse,
  PlannedSession,
  PlanPriority,
  PlansListResponse,
  ScheduleQueryParams,
  TelemetryBenchmarksResponse,
  UnifiedScheduleResponse,
  UpdatePlanRequest,
  UpdateSessionRequest,
} from '../types';
import type { PlansApi } from './index';

/**
 * Creates the production `PlansApi` adapter backed by `ApiClient` and Zod boundary parsing.
 *
 * @param client - Shared centralized HTTP client.
 */
export function createBackendPlansApi(client: ApiClient): PlansApi {
  return {
    async listPlans(filters?: ListPlansFilters): Promise<PlansListResponse> {
      const query = {
        ...(filters?.status !== undefined ? { status: filters.status } : {}),
        ...(filters?.kind !== undefined ? { kind: filters.kind } : {}),
      };
      const data: unknown = await client.get(
        '/api/v1/plans',
        Object.keys(query).length > 0 ? { query } : undefined,
      );
      return PlansListResponseSchema.parse(data);
    },

    async getSchedule(params?: ScheduleQueryParams): Promise<UnifiedScheduleResponse> {
      const query = {
        ...(params?.start_date !== undefined ? { start_date: params.start_date } : {}),
        ...(params?.end_date !== undefined ? { end_date: params.end_date } : {}),
      };
      const data: unknown = await client.get(
        '/api/v1/plans/schedule',
        Object.keys(query).length > 0 ? { query } : undefined,
      );
      return UnifiedScheduleResponseSchema.parse(data);
    },

    async getPlan(planId: string): Promise<PlanDetailResponse> {
      const data: unknown = await client.get(`/api/v1/plans/${encodeURIComponent(planId)}`);
      return PlanDetailResponseSchema.parse(data);
    },

    async createPlan(payload: CreatePlanRequest): Promise<PlanDetailResponse> {
      const validated = CreatePlanRequestSchema.parse(payload);
      const data: unknown = await client.post('/api/v1/plans', validated);
      return PlanDetailResponseSchema.parse(data);
    },

    async updatePlan(planId: string, payload: UpdatePlanRequest): Promise<PlanDetailResponse> {
      const validated = UpdatePlanRequestSchema.parse(payload);
      const data: unknown = await client.patch(
        `/api/v1/plans/${encodeURIComponent(planId)}`,
        validated,
      );
      return PlanDetailResponseSchema.parse(data);
    },

    async updatePlanPriority(planId: string, priority: PlanPriority): Promise<PlanDetailResponse> {
      const validated = UpdatePlanPriorityRequestSchema.parse({ priority });
      const data: unknown = await client.put(
        `/api/v1/plans/${encodeURIComponent(planId)}/priority`,
        validated,
      );
      return PlanDetailResponseSchema.parse(data);
    },

    async deletePlan(planId: string): Promise<void> {
      await client.delete(`/api/v1/plans/${encodeURIComponent(planId)}`);
    },

    async getPlanBenchmarks(planId: string): Promise<PlanBenchmarksResponse> {
      const data: unknown = await client.get(
        `/api/v1/plans/${encodeURIComponent(planId)}/benchmarks`,
      );
      return PlanBenchmarksResponseSchema.parse(data);
    },

    async updateSession(
      planId: string,
      sessionId: string,
      payload: UpdateSessionRequest,
    ): Promise<PlannedSession> {
      const validated = UpdateSessionRequestSchema.parse(payload);
      const data: unknown = await client.patch(
        `/api/v1/plans/${encodeURIComponent(planId)}/sessions/${encodeURIComponent(sessionId)}`,
        validated,
      );
      return PlannedSessionSchema.parse(data);
    },

    async getTelemetryBenchmarks(): Promise<TelemetryBenchmarksResponse> {
      const data: unknown = await client.get('/api/v1/telemetry/benchmarks');
      return TelemetryBenchmarksResponseSchema.parse(data);
    },
  };
}
