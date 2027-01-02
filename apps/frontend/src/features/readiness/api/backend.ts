import type { ApiClient, QueryParams } from '@/lib/apiClient';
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
import {
  CreateLifeEventRequestSchema,
  CreateLifeEventResponseSchema,
  LifeEventListResponseSchema,
  LifeEventSchema,
  ReadinessOverviewSchema,
  ReadinessTrendsResponseSchema,
  UpdateLifeEventRequestSchema,
  WellnessResponseSchema,
} from '../types';
import { TrainingComparisonsResponseSchema } from '../comparisonsTypes';
import type { ComparisonsQueryParams, TrainingComparisonsResponse } from '../comparisonsTypes';
import type { ReadinessApi } from './index';

function toQuery(entries: Record<string, string | number | boolean | undefined>): QueryParams {
  const query: Record<string, string | number | boolean> = {};
  for (const [key, value] of Object.entries(entries)) {
    if (value !== undefined) {
      query[key] = value;
    }
  }
  return query;
}

class BackendReadinessApi implements ReadinessApi {
  constructor(private readonly client: ApiClient) {}

  async getOverview(date?: string): Promise<ReadinessOverview> {
    const options = date !== undefined ? { query: toQuery({ date }) } : undefined;
    const data: unknown = await this.client.get('/api/v1/readiness/overview', options);
    return ReadinessOverviewSchema.parse(data);
  }

  async getTrends(days = 30): Promise<ReadinessTrendsResponse> {
    const data: unknown = await this.client.get('/api/v1/readiness/trends', {
      query: toQuery({ days }),
    });
    return ReadinessTrendsResponseSchema.parse(data);
  }

  async getWellness(params?: WellnessQueryParams): Promise<WellnessResponse> {
    const query = toQuery({
      start_date: params?.start_date,
      end_date: params?.end_date,
    });
    const data: unknown = await this.client.get('/api/v1/telemetry/wellness', { query });
    return WellnessResponseSchema.parse(data);
  }

  async getComparisons(params?: ComparisonsQueryParams): Promise<TrainingComparisonsResponse> {
    const query = toQuery({
      as_of_date: params?.as_of_date,
      years: params?.years,
      sport: params?.sport,
    });
    const data: unknown = await this.client.get('/api/v1/telemetry/comparisons', { query });
    return TrainingComparisonsResponseSchema.parse(data);
  }

  async listLifeEvents(params?: ListLifeEventsParams): Promise<LifeEventListResponse> {
    const query = toQuery({
      start_date: params?.start_date,
      end_date: params?.end_date,
      active_only: params?.active_only,
    });
    const data: unknown = await this.client.get('/api/v1/readiness/life-events', { query });
    return LifeEventListResponseSchema.parse(data);
  }

  async createLifeEvent(payload: CreateLifeEventRequest): Promise<CreateLifeEventResponse> {
    const validated = CreateLifeEventRequestSchema.parse(payload);
    const data: unknown = await this.client.post('/api/v1/readiness/life-events', validated);
    return CreateLifeEventResponseSchema.parse(data);
  }

  async updateLifeEvent(eventId: string, payload: UpdateLifeEventRequest): Promise<LifeEvent> {
    const validated = UpdateLifeEventRequestSchema.parse(payload);
    const encodedId = encodeURIComponent(eventId);
    const data: unknown = await this.client.patch(
      `/api/v1/readiness/life-events/${encodedId}`,
      validated,
    );
    return LifeEventSchema.parse(data);
  }

  async deleteLifeEvent(eventId: string): Promise<void> {
    const encodedId = encodeURIComponent(eventId);
    await this.client.delete(`/api/v1/readiness/life-events/${encodedId}`);
  }
}

/**
 * Creates the production `ReadinessApi` adapter backed by `ApiClient`
 * with strict Zod runtime validation at every API boundary.
 */
export function createBackendReadinessApi(client: ApiClient): ReadinessApi {
  return new BackendReadinessApi(client);
}
