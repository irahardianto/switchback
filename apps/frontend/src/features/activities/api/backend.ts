import type { ApiClient, QueryParams } from '@/lib/apiClient';
import {
  ActivityDetailResponseSchema,
  ActivityStreamsResponseSchema,
  PaginatedActivitiesResponseSchema,
  validateFitFile,
} from '../types';
import type {
  ActivityDetailResponse,
  ActivityStreamsResponse,
  GetActivityStreamsParams,
  ListActivitiesParams,
  PaginatedActivitiesResponse,
  UploadFitParams,
} from '../types';
import type { ActivitiesApi } from './index';

/**
 * Creates the production `ActivitiesApi` adapter backed by `ApiClient` and Zod boundary parsing.
 *
 * @param client - Centralized HTTP client configured with auth and W3C tracing headers.
 */
export function createBackendActivitiesApi(client: ApiClient): ActivitiesApi {
  return {
    async listActivities(params: ListActivitiesParams = {}): Promise<PaginatedActivitiesResponse> {
      const query: QueryParams = {
        ...(params.start_date ? { start_date: params.start_date } : {}),
        ...(params.end_date ? { end_date: params.end_date } : {}),
        ...(params.sport ? { sport: params.sport } : {}),
        ...(params.q?.trim() ? { q: params.q.trim() } : {}),
        ...(params.limit !== undefined ? { limit: params.limit } : {}),
        ...(params.cursor ? { cursor: params.cursor } : {}),
      };
      const data: unknown = await client.get('/api/v1/telemetry/activities', { query });
      return PaginatedActivitiesResponseSchema.parse(data);
    },

    async getActivity(activityId: string): Promise<ActivityDetailResponse> {
      const encodedId = encodeURIComponent(activityId);
      const data: unknown = await client.get(`/api/v1/telemetry/activities/${encodedId}`);
      return ActivityDetailResponseSchema.parse(data);
    },

    async getActivityStreams(
      activityId: string,
      params: GetActivityStreamsParams = {},
    ): Promise<ActivityStreamsResponse> {
      const encodedId = encodeURIComponent(activityId);
      const query: QueryParams = {
        ...(params.downsample_max_points !== undefined
          ? { downsample_max_points: params.downsample_max_points }
          : {}),
      };
      const data: unknown = await client.get(`/api/v1/telemetry/activities/${encodedId}/streams`, {
        query,
      });
      return ActivityStreamsResponseSchema.parse(data);
    },

    async uploadFit(payload: UploadFitParams): Promise<ActivityDetailResponse> {
      const validationError = validateFitFile(payload.file);
      if (validationError) {
        throw new Error(validationError);
      }

      const formData = new FormData();
      formData.append('file', payload.file);
      const trimmedName = payload.name?.trim();
      if (trimmedName) {
        formData.append('name', trimmedName);
      }

      const data: unknown = await client.postForm(
        '/api/v1/telemetry/activities/upload-fit',
        formData,
      );
      return ActivityDetailResponseSchema.parse(data);
    },
  };
}
