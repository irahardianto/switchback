import { ApiProblemError } from '@/lib/apiClient';
import { toActivitySummary } from '../summary';
import { isActivityFitParsed, validateFitFile } from '../types';
import type {
  ActivityDetailResponse,
  ActivityStreamsResponse,
  GetActivityStreamsParams,
  ListActivitiesParams,
  PaginatedActivitiesResponse,
  UploadFitParams,
} from '../types';
import type { ActivitiesApi } from './index';
import {
  createSeedRecords,
  createUploadedActivityRecord,
  hydrateMockFitEnrichment,
  type SeedActivityRecord,
} from './mockFixtures';

function matchesActivityFilter(
  detail: ActivityDetailResponse,
  params: ListActivitiesParams,
  normalizedQuery: string,
): boolean {
  if (params.sport && detail.sport !== params.sport) {
    return false;
  }
  if (params.start_date && detail.local_date < params.start_date) {
    return false;
  }
  if (params.end_date && detail.local_date > params.end_date) {
    return false;
  }
  if (!normalizedQuery) {
    return true;
  }
  const haystack = `${detail.name} ${detail.sub_sport ?? ''} ${detail.sport}`.toLowerCase();
  return haystack.includes(normalizedQuery);
}

function pickDownsampled<T>(arr: readonly T[], maxPoints: number, step: number): T[] {
  const out: T[] = [];
  for (let i = 0; i < maxPoints; i += 1) {
    const idx = Math.min(arr.length - 1, Math.floor(i * step));
    const val = arr[idx];
    if (val !== undefined) {
      out.push(val);
    }
  }
  return out;
}

function downsampleStreams(
  streams: ActivityStreamsResponse,
  maxPoints: number,
): ActivityStreamsResponse {
  if (streams.sample_count <= maxPoints || maxPoints < 2) {
    return streams;
  }
  const step = streams.sample_count / maxPoints;
  return {
    activity_id: streams.activity_id,
    sample_count: maxPoints,
    original_sample_count: streams.original_sample_count,
    timestamps_sec: pickDownsampled(streams.timestamps_sec, maxPoints, step),
    heart_rate_bpm: pickDownsampled(streams.heart_rate_bpm, maxPoints, step),
    power_watts: pickDownsampled(streams.power_watts, maxPoints, step),
    cadence: pickDownsampled(streams.cadence, maxPoints, step),
    speed_mps: pickDownsampled(streams.speed_mps, maxPoints, step),
    altitude_m: pickDownsampled(streams.altitude_m, maxPoints, step),
    lat: pickDownsampled(streams.lat, maxPoints, step),
    lon: pickDownsampled(streams.lon, maxPoints, step),
    temperature_c: pickDownsampled(streams.temperature_c, maxPoints, step),
  };
}

function createNotFoundError(
  detail: string,
  instance: string,
  correlationId: string,
): ApiProblemError {
  return new ApiProblemError({
    status: 404,
    problemType: 'urn:switchback:problem:not-found',
    title: 'Not Found',
    detail,
    instance,
    correlationId,
  });
}

class MockActivitiesApi implements ActivitiesApi {
  private readonly records: SeedActivityRecord[] = createSeedRecords();
  private uploadCounter = 1;

  listActivities(params: ListActivitiesParams = {}): Promise<PaginatedActivitiesResponse> {
    const query = params.q?.trim().toLowerCase() ?? '';
    const filtered = this.records.filter(({ detail }) =>
      matchesActivityFilter(detail, params, query),
    );
    const limit = Math.min(Math.max(params.limit ?? 20, 1), 100);
    const offset = params.cursor ? Number.parseInt(params.cursor, 10) : 0;
    const safeOffset = Number.isFinite(offset) && offset >= 0 ? offset : 0;
    const page = filtered.slice(safeOffset, safeOffset + limit);
    const nextOffset = safeOffset + page.length;
    const hasMore = nextOffset < filtered.length;

    return Promise.resolve({
      items: page.map((entry) => toActivitySummary(entry.detail)),
      next_cursor: hasMore ? String(nextOffset) : null,
      has_more: hasMore,
      total_count: filtered.length,
    });
  }

  getActivity(activityId: string): Promise<ActivityDetailResponse> {
    const found = this.records.find((entry) => entry.detail.activity_id === activityId);
    if (!found) {
      return Promise.reject(
        createNotFoundError(
          `Activity ${activityId} was not found.`,
          `/api/v1/telemetry/activities/${activityId}`,
          'mock-activity-404',
        ),
      );
    }
    return Promise.resolve(structuredClone(found.detail));
  }

  getActivityStreams(
    activityId: string,
    params: GetActivityStreamsParams = {},
  ): Promise<ActivityStreamsResponse> {
    const found = this.records.find((entry) => entry.detail.activity_id === activityId);
    if (!found?.streams) {
      return Promise.reject(
        createNotFoundError(
          `Streams for activity ${activityId} are not available.`,
          `/api/v1/telemetry/activities/${activityId}/streams`,
          'mock-streams-404',
        ),
      );
    }
    const maxPoints = params.downsample_max_points ?? 500;
    return Promise.resolve(downsampleStreams(structuredClone(found.streams), maxPoints));
  }

  parseActivityFit(activityId: string): Promise<ActivityDetailResponse> {
    const idx = this.records.findIndex((entry) => entry.detail.activity_id === activityId);
    const found = idx >= 0 ? this.records[idx] : undefined;
    if (!found || activityId === '17823400110') {
      return Promise.reject(
        createNotFoundError(
          `No FIT archive is available from Garmin for activity ${activityId}.`,
          `/api/v1/telemetry/activities/${activityId}/parse-fit`,
          'mock-parse-fit-404',
        ),
      );
    }
    if (isActivityFitParsed(found.detail)) {
      return Promise.resolve(structuredClone(found.detail));
    }
    if (found.detail.source === 'manual' || found.detail.source === 'fit_upload') {
      return Promise.reject(
        new ApiProblemError({
          status: 400,
          problemType: 'urn:switchback:problem:bad-request',
          title: 'Bad Request',
          detail: 'Manual FIT uploads cannot be re-fetched from a health provider.',
          instance: `/api/v1/telemetry/activities/${activityId}/parse-fit`,
          correlationId: 'mock-parse-fit-400',
        }),
      );
    }
    const hydrated = hydrateMockFitEnrichment(found.detail);
    this.records[idx] = hydrated;
    return Promise.resolve(structuredClone(hydrated.detail));
  }

  uploadFit(payload: UploadFitParams): Promise<ActivityDetailResponse> {
    const validationError = validateFitFile(payload.file);
    if (validationError) {
      return Promise.reject(new Error(validationError));
    }
    const id = `fit-upload-${this.uploadCounter}`;
    this.uploadCounter += 1;
    const baseName = payload.file.name.replace(/\.(fit|zip)$/i, '') || 'Uploaded FIT Session';
    const displayName = payload.name?.trim() || baseName;
    const record = createUploadedActivityRecord(id, payload.file.name, displayName);
    this.records.unshift(record);
    return Promise.resolve(structuredClone(record.detail));
  }
}

/**
 * Creates a deterministic seeded `ActivitiesApi` double for `VITE_API_MODE=mock` and tests.
 */
export function createMockActivitiesApi(): ActivitiesApi {
  return new MockActivitiesApi();
}
