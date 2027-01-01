import type { InjectionKey } from 'vue';
import type { ApiClient } from '@/lib/apiClient';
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
import { createBackendPlansApi } from './backend';
import { createMockPlansApi } from './mock';

/** Abstract training plans, unified schedule, and benchmark projection API contract. */
export interface PlansApi {
  listPlans(filters?: ListPlansFilters): Promise<PlansListResponse>;
  getSchedule(params?: ScheduleQueryParams): Promise<UnifiedScheduleResponse>;
  getPlan(planId: string): Promise<PlanDetailResponse>;
  createPlan(payload: CreatePlanRequest): Promise<PlanDetailResponse>;
  updatePlan(planId: string, payload: UpdatePlanRequest): Promise<PlanDetailResponse>;
  updatePlanPriority(planId: string, priority: PlanPriority): Promise<PlanDetailResponse>;
  deletePlan(planId: string): Promise<void>;
  getPlanBenchmarks(planId: string): Promise<PlanBenchmarksResponse>;
  updateSession(
    planId: string,
    sessionId: string,
    payload: UpdateSessionRequest,
  ): Promise<PlannedSession>;
  getTelemetryBenchmarks(): Promise<TelemetryBenchmarksResponse>;
}

/** Vue dependency injection key for `PlansApi`. */
export const PLANS_API_KEY: InjectionKey<PlansApi> = Symbol('switchback:plans-api');

/**
 * Creates the configured `PlansApi` implementation based on `VITE_API_MODE`.
 *
 * @param mode - `'backend'` for live REST or `'mock'` for deterministic in-memory plans.
 * @param client - Shared `ApiClient` instance used by the backend adapter.
 */
export function createPlansApi(mode: 'backend' | 'mock', client: ApiClient): PlansApi {
  if (mode === 'mock') {
    return createMockPlansApi();
  }
  return createBackendPlansApi(client);
}
