import type { InjectionKey } from 'vue';
import type { ApiClient } from '@/lib/apiClient';
import type {
  CreateLifeEventRequest,
  CreateLifeEventResponse,
  LifeEvent,
  LifeEventListResponse,
  ListLifeEventsParams,
  ReadinessOverview,
  ReadinessTrendsResponse,
  UpdateLifeEventRequest,
  WellnessQueryParams,
  WellnessResponse,
} from '../types';
import type { ComparisonsQueryParams, TrainingComparisonsResponse } from '../comparisonsTypes';
import { createBackendReadinessApi } from './backend';
import { createMockReadinessApi } from './mock';

/** Abstract readiness, physiological trends, wellness, comparisons, and life-event CRUD contract. */
export interface ReadinessApi {
  getOverview(date?: string): Promise<ReadinessOverview>;
  getTrends(days?: number): Promise<ReadinessTrendsResponse>;
  getWellness(params?: WellnessQueryParams): Promise<WellnessResponse>;
  getComparisons(params?: ComparisonsQueryParams): Promise<TrainingComparisonsResponse>;
  listLifeEvents(params?: ListLifeEventsParams): Promise<LifeEventListResponse>;
  createLifeEvent(payload: CreateLifeEventRequest): Promise<CreateLifeEventResponse>;
  updateLifeEvent(eventId: string, payload: UpdateLifeEventRequest): Promise<LifeEvent>;
  deleteLifeEvent(eventId: string): Promise<void>;
}

/** Vue dependency injection key for `ReadinessApi`. */
export const READINESS_API_KEY: InjectionKey<ReadinessApi> = Symbol('switchback:readiness-api');

/**
 * Creates the configured `ReadinessApi` adapter based on `VITE_API_MODE`.
 *
 * @param mode - `'backend'` for live REST or `'mock'` for seeded multi-week athlete data.
 * @param client - Shared `ApiClient` instance used by the backend adapter.
 */
export function createReadinessApi(mode: 'backend' | 'mock', client: ApiClient): ReadinessApi {
  if (mode === 'mock') {
    return createMockReadinessApi();
  }
  return createBackendReadinessApi(client);
}
