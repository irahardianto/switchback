import type { InjectionKey } from 'vue';
import type { ApiClient } from '@/lib/apiClient';
import type {
  ActivityDetailResponse,
  ActivityStreamsResponse,
  GetActivityStreamsParams,
  ListActivitiesParams,
  PaginatedActivitiesResponse,
  UploadFitParams,
} from '../types';
import { createBackendActivitiesApi } from './backend';
import { createMockActivitiesApi } from './mock';

/** Abstract telemetry activity feed, detail, streams, and FIT upload API contract. */
export interface ActivitiesApi {
  listActivities(params?: ListActivitiesParams): Promise<PaginatedActivitiesResponse>;
  getActivity(activityId: string): Promise<ActivityDetailResponse>;
  getActivityStreams(
    activityId: string,
    params?: GetActivityStreamsParams,
  ): Promise<ActivityStreamsResponse>;
  parseActivityFit(activityId: string): Promise<ActivityDetailResponse>;
  uploadFit(payload: UploadFitParams): Promise<ActivityDetailResponse>;
}

/** Vue dependency injection key for `ActivitiesApi`. */
export const ACTIVITIES_API_KEY: InjectionKey<ActivitiesApi> = Symbol('switchback:activities-api');

/**
 * Creates the configured `ActivitiesApi` implementation based on `VITE_API_MODE`.
 *
 * @param mode - `'backend'` for live REST or `'mock'` for seeded multi-sport telemetry.
 * @param client - Shared `ApiClient` instance used by the backend adapter.
 */
export function createActivitiesApi(mode: 'backend' | 'mock', client: ApiClient): ActivitiesApi {
  if (mode === 'mock') {
    return createMockActivitiesApi();
  }
  return createBackendActivitiesApi(client);
}
