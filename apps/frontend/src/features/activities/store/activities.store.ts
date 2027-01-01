import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { ApiProblemError } from '@/lib/apiClient';
import { ACTIVITIES_API_KEY } from '../api';
import { resolveDateRangeBounds } from '../types';
import type {
  ActivityDateRangePreset,
  ActivityDetailResponse,
  ActivitySortField,
  ActivitySport,
  ActivityStreamsResponse,
  ActivitySummary,
  ListActivitiesParams,
  SortDirection,
  UploadFitParams,
} from '../types';

/** Reactive filter state for the activities feed. */
export interface ActivityFiltersState {
  readonly sport: ActivitySport | 'all';
  readonly q: string;
  readonly dateRange: ActivityDateRangePreset;
}

const DEFAULT_PAGE_SIZE = 20;

function formatActivityError(err: unknown, fallback: string): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return fallback;
}

function compareValues(a: ActivitySummary, b: ActivitySummary, field: ActivitySortField): number {
  switch (field) {
    case 'start_time':
      return a.start_time.localeCompare(b.start_time);
    case 'duration_sec':
      return a.duration_sec - b.duration_sec;
    case 'distance_m':
      return (a.distance_m ?? -1) - (b.distance_m ?? -1);
    case 'training_load':
      return (a.training_load ?? -1) - (b.training_load ?? -1);
  }
}

/** Pinia Setup Store managing multi-sport activity feed, detail telemetry, streams, and FIT uploads. */
export const useActivitiesStore = defineStore('activities', () => {
  const api = inject(ACTIVITIES_API_KEY);
  if (!api) {
    throw new Error(
      '[ActivitiesStore] ACTIVITIES_API_KEY not provided — call app.provide(ACTIVITIES_API_KEY, ...) before accessing store.',
    );
  }
  const activitiesApi = api;

  const items = ref<ActivitySummary[]>([]);
  const nextCursor = ref<string | null>(null);
  const hasMore = ref(false);
  const totalCount = ref<number | null>(null);

  const filters = ref<ActivityFiltersState>({
    sport: 'all',
    q: '',
    dateRange: 'all',
  });
  const sortBy = ref<ActivitySortField>('start_time');
  const sortDir = ref<SortDirection>('desc');

  const loadingList = ref(false);
  const loadingMore = ref(false);
  const listError = ref<string | null>(null);

  const currentDetail = ref<ActivityDetailResponse | null>(null);
  const currentStreams = ref<ActivityStreamsResponse | null>(null);
  const loadingDetail = ref(false);
  const loadingStreams = ref(false);
  const detailError = ref<string | null>(null);
  const detailNotFound = ref(false);
  const streamsError = ref<string | null>(null);

  const uploadingFit = ref(false);
  const uploadError = ref<string | null>(null);

  const hasActiveFilters = computed(
    () =>
      filters.value.sport !== 'all' ||
      filters.value.q.trim() !== '' ||
      filters.value.dateRange !== 'all',
  );

  const sortedItems = computed<readonly ActivitySummary[]>(() => {
    const field = sortBy.value;
    const multiplier = sortDir.value === 'asc' ? 1 : -1;
    return items.value.toSorted((a, b) => compareValues(a, b, field) * multiplier);
  });

  function buildListParams(cursor?: string): ListActivitiesParams {
    const bounds = resolveDateRangeBounds(filters.value.dateRange);
    const trimmedQuery = filters.value.q.trim();
    return {
      limit: DEFAULT_PAGE_SIZE,
      ...(filters.value.sport !== 'all' ? { sport: filters.value.sport } : {}),
      ...(trimmedQuery ? { q: trimmedQuery } : {}),
      ...(bounds.start_date ? { start_date: bounds.start_date } : {}),
      ...(bounds.end_date ? { end_date: bounds.end_date } : {}),
      ...(cursor ? { cursor } : {}),
    };
  }

  async function fetchActivities(reset = true): Promise<void> {
    if (reset) {
      loadingList.value = true;
    } else {
      loadingMore.value = true;
    }
    listError.value = null;

    try {
      const cursor = reset ? undefined : (nextCursor.value ?? undefined);
      const response = await activitiesApi.listActivities(buildListParams(cursor));
      items.value = reset ? response.items : [...items.value, ...response.items];
      nextCursor.value = response.next_cursor;
      hasMore.value = response.has_more;
      totalCount.value = response.total_count;
    } catch (err: unknown) {
      listError.value = formatActivityError(err, 'Unable to load activities.');
    } finally {
      loadingList.value = false;
      loadingMore.value = false;
    }
  }

  async function loadMore(): Promise<void> {
    if (!hasMore.value || !nextCursor.value || loadingMore.value || loadingList.value) {
      return;
    }
    await fetchActivities(false);
  }

  async function setFilters(patch: Partial<ActivityFiltersState>): Promise<void> {
    filters.value = {
      ...filters.value,
      ...patch,
    };
    await fetchActivities(true);
  }

  async function clearFilters(): Promise<void> {
    filters.value = {
      sport: 'all',
      q: '',
      dateRange: 'all',
    };
    await fetchActivities(true);
  }

  function setSort(field: ActivitySortField): void {
    if (sortBy.value === field) {
      sortDir.value = sortDir.value === 'desc' ? 'asc' : 'desc';
      return;
    }
    sortBy.value = field;
    sortDir.value = 'desc';
  }

  async function fetchStreams(activityId: string): Promise<void> {
    loadingStreams.value = true;
    streamsError.value = null;
    try {
      currentStreams.value = await activitiesApi.getActivityStreams(activityId, {
        downsample_max_points: 500,
      });
    } catch (err: unknown) {
      streamsError.value = formatActivityError(err, 'Unable to load telemetry stream.');
      currentStreams.value = null;
    } finally {
      loadingStreams.value = false;
    }
  }

  async function fetchActivityDetail(activityId: string): Promise<void> {
    loadingDetail.value = true;
    detailError.value = null;
    detailNotFound.value = false;
    streamsError.value = null;
    currentStreams.value = null;

    try {
      const detail = await activitiesApi.getActivity(activityId);
      currentDetail.value = detail;
      if (detail.has_streams) {
        await fetchStreams(activityId);
      }
    } catch (err: unknown) {
      currentDetail.value = null;
      if (err instanceof ApiProblemError && err.status === 404) {
        detailNotFound.value = true;
      } else {
        detailError.value = formatActivityError(err, 'Unable to load activity details.');
      }
    } finally {
      loadingDetail.value = false;
    }
  }

  async function retryStreams(): Promise<void> {
    const id = currentDetail.value?.activity_id;
    if (!id || !currentDetail.value?.has_streams) {
      return;
    }
    await fetchStreams(id);
  }

  async function uploadFitFile(payload: UploadFitParams): Promise<ActivityDetailResponse> {
    uploadingFit.value = true;
    uploadError.value = null;
    try {
      const created = await activitiesApi.uploadFit(payload);
      const summary: ActivitySummary = {
        activity_id: created.activity_id,
        source: created.source,
        sport: created.sport,
        sub_sport: created.sub_sport,
        name: created.name,
        start_time: created.start_time,
        local_date: created.local_date,
        duration_sec: created.duration_sec,
        moving_time_sec: created.moving_time_sec,
        distance_m: created.distance_m,
        elevation_gain_m: created.elevation_gain_m,
        avg_hr_bpm: created.avg_hr_bpm,
        max_hr_bpm: created.max_hr_bpm,
        avg_power_watts: created.avg_power_watts,
        normalized_power_watts: created.normalized_power_watts,
        avg_pace_sec_per_km: created.avg_pace_sec_per_km,
        avg_cadence: created.avg_cadence,
        calories: created.calories,
        training_load: created.training_load,
        training_load_method: created.training_load_method,
        strength_volume_kg: created.strength_volume_kg,
        matched_plan_id: created.matched_plan_id,
        matched_session_id: created.matched_session_id,
        has_streams: created.has_streams,
      };
      items.value = [
        summary,
        ...items.value.filter((entry) => entry.activity_id !== created.activity_id),
      ];
      if (totalCount.value !== null) {
        totalCount.value += 1;
      }
      return created;
    } catch (err: unknown) {
      const msg = formatActivityError(err, 'FIT upload failed.');
      uploadError.value = msg;
      throw err;
    } finally {
      uploadingFit.value = false;
    }
  }

  function clearUploadError(): void {
    uploadError.value = null;
  }

  return {
    items,
    nextCursor,
    hasMore,
    totalCount,
    filters,
    sortBy,
    sortDir,
    loadingList,
    loadingMore,
    listError,
    currentDetail,
    currentStreams,
    loadingDetail,
    loadingStreams,
    detailError,
    detailNotFound,
    streamsError,
    uploadingFit,
    uploadError,
    hasActiveFilters,
    sortedItems,
    fetchActivities,
    loadMore,
    setFilters,
    clearFilters,
    setSort,
    fetchActivityDetail,
    retryStreams,
    uploadFitFile,
    clearUploadError,
  };
});
