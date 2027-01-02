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

function buildListQuery(params: ListActivitiesParams): QueryParams {
  const query: Record<string, string | number> = {};
  if (params.start_date) query.start_date = params.start_date;
  if (params.end_date) query.end_date = params.end_date;
  if (params.sport) query.sport = params.sport;
  const trimmedQuery = params.q?.trim();
  if (trimmedQuery) query.q = trimmedQuery;
  if (params.limit !== undefined) query.limit = params.limit;
  if (params.cursor) query.cursor = params.cursor;
  return query;
}

class BackendActivitiesApi implements ActivitiesApi {
  constructor(private readonly client: ApiClient) {}

  async listActivities(params: ListActivitiesParams = {}): Promise<PaginatedActivitiesResponse> {
    const query = buildListQuery(params);
    const data: unknown = await this.client.get('/api/v1/telemetry/activities', { query });
    return PaginatedActivitiesResponseSchema.parse(data);
  }

  async getActivity(activityId: string): Promise<ActivityDetailResponse> {
    const encodedId = encodeURIComponent(activityId);
    const data: unknown = await this.client.get(`/api/v1/telemetry/activities/${encodedId}`);
    return ActivityDetailResponseSchema.parse(data);
  }

  async getActivityStreams(
    activityId: string,
    params: GetActivityStreamsParams = {},
  ): Promise<ActivityStreamsResponse> {
    const encodedId = encodeURIComponent(activityId);
    const query: QueryParams =
      params.downsample_max_points !== undefined
        ? { downsample_max_points: params.downsample_max_points }
        : {};
    const data: unknown = await this.client.get(
      `/api/v1/telemetry/activities/${encodedId}/streams`,
      {
        query,
      },
    );
    return ActivityStreamsResponseSchema.parse(data);
  }

  async parseActivityFit(activityId: string): Promise<ActivityDetailResponse> {
    const encodedId = encodeURIComponent(activityId);
    const data: unknown = await this.client.post(
      `/api/v1/telemetry/activities/${encodedId}/parse-fit`,
    );
    return ActivityDetailResponseSchema.parse(data);
  }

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

    const data: unknown = await this.client.postForm(
      '/api/v1/telemetry/activities/upload-fit',
      formData,
    );
    return ActivityDetailResponseSchema.parse(data);
  }
}

/**
 * Creates the production `ActivitiesApi` adapter backed by `ApiClient` and Zod boundary parsing.
 *
 * @param client - Centralized HTTP client configured with auth and W3C tracing headers.
 */
export function createBackendActivitiesApi(client: ApiClient): ActivitiesApi {
  return new BackendActivitiesApi(client);
}
