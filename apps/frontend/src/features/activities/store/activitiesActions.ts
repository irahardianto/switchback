import { ref, type Ref } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import type { ActivitiesApi } from '../api';
import { toActivitySummary } from '../summary';
import { isActivityFitParsed, resolveDateRangeBounds } from '../types';
import type {
  ActivityDateRangePreset,
  ActivityDetailResponse,
  ActivitySortField,
  ActivitySport,
  ActivityStreamsResponse,
  ActivitySummary,
  FitFetchState,
  ListActivitiesParams,
  SortDirection,
  UploadFitParams,
} from '../types';

/** Cached outcome for an attempted on-demand FIT parse within the current session. */
export interface FitFetchOutcome {
  readonly state: FitFetchState;
  readonly error: string | null;
  readonly retryAfterSecs: number | null;
}

/** Reactive filter state for the activities feed. */
export interface ActivityFiltersState {
  readonly sport: ActivitySport | 'all';
  readonly q: string;
  readonly dateRange: ActivityDateRangePreset;
}

/** Reactive state container shared across activities store action helpers. */
export interface ActivitiesStoreState {
  readonly api: ActivitiesApi;
  readonly items: Ref<ActivitySummary[]>;
  readonly nextCursor: Ref<string | null>;
  readonly hasMore: Ref<boolean>;
  readonly totalCount: Ref<number | null>;
  readonly filters: Ref<ActivityFiltersState>;
  readonly sortBy: Ref<ActivitySortField>;
  readonly sortDir: Ref<SortDirection>;
  readonly loadingList: Ref<boolean>;
  readonly loadingMore: Ref<boolean>;
  readonly listError: Ref<string | null>;
  readonly currentDetail: Ref<ActivityDetailResponse | null>;
  readonly currentStreams: Ref<ActivityStreamsResponse | null>;
  readonly loadingDetail: Ref<boolean>;
  readonly loadingStreams: Ref<boolean>;
  readonly detailError: Ref<string | null>;
  readonly detailNotFound: Ref<boolean>;
  readonly streamsError: Ref<string | null>;
  readonly uploadingFit: Ref<boolean>;
  readonly uploadError: Ref<string | null>;
  readonly fitFetchState: Ref<FitFetchState>;
  readonly fitFetchError: Ref<string | null>;
  readonly fitRetryAfterSecs: Ref<number | null>;
  readonly attemptedAutoFetchIds: Set<string>;
  readonly fitFetchOutcomes: Map<string, FitFetchOutcome>;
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

function classifyFitFetchError(err: unknown): FitFetchOutcome {
  const error = formatActivityError(err, "Couldn't fetch FIT telemetry right now.");
  if (err instanceof ApiProblemError && err.status === 404) {
    return { state: 'unavailable', error, retryAfterSecs: null };
  }
  if (err instanceof ApiProblemError && err.status === 429) {
    return { state: 'rate_limited', error, retryAfterSecs: err.retryAfterSecs ?? null };
  }
  return { state: 'error', error, retryAfterSecs: null };
}

function canAutoFetchFit(detail: ActivityDetailResponse): boolean {
  if (isActivityFitParsed(detail)) {
    return false;
  }
  return detail.source !== 'manual' && detail.source !== 'fit_upload';
}

function setFitOutcome(state: ActivitiesStoreState, outcome: FitFetchOutcome): void {
  state.fitFetchState.value = outcome.state;
  state.fitFetchError.value = outcome.error;
  state.fitRetryAfterSecs.value = outcome.retryAfterSecs;
}

function resetFitOutcome(state: ActivitiesStoreState): void {
  setFitOutcome(state, { state: 'idle', error: null, retryAfterSecs: null });
}

/** Compares two activity summaries by the selected sort column. */
export function compareActivityValues(
  a: ActivitySummary,
  b: ActivitySummary,
  field: ActivitySortField,
): number {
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

function buildListParams(filters: ActivityFiltersState, cursor?: string): ListActivitiesParams {
  const bounds = resolveDateRangeBounds(filters.dateRange);
  const trimmedQuery = filters.q.trim();
  return {
    limit: DEFAULT_PAGE_SIZE,
    ...(filters.sport !== 'all' ? { sport: filters.sport } : {}),
    ...(trimmedQuery ? { q: trimmedQuery } : {}),
    ...(bounds.start_date ? { start_date: bounds.start_date } : {}),
    ...(bounds.end_date ? { end_date: bounds.end_date } : {}),
    ...(cursor ? { cursor } : {}),
  };
}

function syncSummaryInList(state: ActivitiesStoreState, detail: ActivityDetailResponse): void {
  const summary = toActivitySummary(detail);
  const exists = state.items.value.some((entry) => entry.activity_id === detail.activity_id);
  if (!exists) {
    return;
  }
  state.items.value = state.items.value.map((entry) =>
    entry.activity_id === detail.activity_id ? summary : entry,
  );
}

/** Fetches the first or next page of activities matching current filters. */
export async function fetchActivityList(state: ActivitiesStoreState, reset = true): Promise<void> {
  if (reset) {
    state.loadingList.value = true;
  } else {
    state.loadingMore.value = true;
  }
  state.listError.value = null;

  try {
    const cursor = reset ? undefined : (state.nextCursor.value ?? undefined);
    const response = await state.api.listActivities(buildListParams(state.filters.value, cursor));
    state.items.value = reset ? response.items : [...state.items.value, ...response.items];
    state.nextCursor.value = response.next_cursor;
    state.hasMore.value = response.has_more;
    state.totalCount.value = response.total_count;
  } catch (err: unknown) {
    state.listError.value = formatActivityError(err, 'Unable to load activities.');
  } finally {
    state.loadingList.value = false;
    state.loadingMore.value = false;
  }
}

/** Loads the next paginated slice when more records are available. */
export async function loadMoreActivities(state: ActivitiesStoreState): Promise<void> {
  if (
    !state.hasMore.value ||
    !state.nextCursor.value ||
    state.loadingMore.value ||
    state.loadingList.value
  ) {
    return;
  }
  await fetchActivityList(state, false);
}

/** Fetches downsampled telemetry streams for a specific activity. */
export async function fetchActivityStreams(
  state: ActivitiesStoreState,
  activityId: string,
): Promise<void> {
  state.loadingStreams.value = true;
  state.streamsError.value = null;
  try {
    state.currentStreams.value = await state.api.getActivityStreams(activityId, {
      downsample_max_points: 500,
    });
  } catch (err: unknown) {
    state.streamsError.value = formatActivityError(err, 'Unable to load telemetry stream.');
    state.currentStreams.value = null;
  } finally {
    state.loadingStreams.value = false;
  }
}

/** Triggers on-demand backend FIT parsing and hydrates detail + streams in place. */
export async function fetchAndParseFit(
  state: ActivitiesStoreState,
  activityId: string,
): Promise<void> {
  state.attemptedAutoFetchIds.add(activityId);
  setFitOutcome(state, { state: 'fetching', error: null, retryAfterSecs: null });

  try {
    const updated = await state.api.parseActivityFit(activityId);
    state.currentDetail.value = updated;
    syncSummaryInList(state, updated);
    const successOutcome: FitFetchOutcome = { state: 'idle', error: null, retryAfterSecs: null };
    state.fitFetchOutcomes.set(activityId, successOutcome);
    setFitOutcome(state, successOutcome);
    if (updated.has_streams) {
      await fetchActivityStreams(state, activityId);
    }
  } catch (err: unknown) {
    const outcome = classifyFitFetchError(err);
    state.fitFetchOutcomes.set(activityId, outcome);
    setFitOutcome(state, outcome);
  }
}

async function resolveDetailStreamsOrFit(
  state: ActivitiesStoreState,
  activityId: string,
  detail: ActivityDetailResponse,
): Promise<void> {
  if (isActivityFitParsed(detail) && detail.has_streams) {
    resetFitOutcome(state);
    await fetchActivityStreams(state, activityId);
    return;
  }
  if (!canAutoFetchFit(detail)) {
    resetFitOutcome(state);
    return;
  }
  if (state.attemptedAutoFetchIds.has(activityId)) {
    const cached = state.fitFetchOutcomes.get(activityId);
    setFitOutcome(state, cached ?? { state: 'idle', error: null, retryAfterSecs: null });
    return;
  }
  await fetchAndParseFit(state, activityId);
}

/** Loads full detail metadata and hydrates streams or runs deduplicated on-demand FIT parsing. */
export async function loadActivityDetail(
  state: ActivitiesStoreState,
  activityId: string,
): Promise<void> {
  state.loadingDetail.value = true;
  state.detailError.value = null;
  state.detailNotFound.value = false;
  state.streamsError.value = null;
  state.currentStreams.value = null;
  resetFitOutcome(state);

  let detail: ActivityDetailResponse;
  try {
    detail = await state.api.getActivity(activityId);
    state.currentDetail.value = detail;
  } catch (err: unknown) {
    state.currentDetail.value = null;
    if (err instanceof ApiProblemError && err.status === 404) {
      state.detailNotFound.value = true;
    } else {
      state.detailError.value = formatActivityError(err, 'Unable to load activity details.');
    }
    return;
  } finally {
    state.loadingDetail.value = false;
  }

  await resolveDetailStreamsOrFit(state, activityId, detail);
}

/** Creates the initial reactive state container for the activities Pinia store. */
export function createActivitiesStoreState(api: ActivitiesApi): ActivitiesStoreState {
  return {
    api,
    items: ref<ActivitySummary[]>([]),
    nextCursor: ref<string | null>(null),
    hasMore: ref(false),
    totalCount: ref<number | null>(null),
    filters: ref<ActivityFiltersState>({ sport: 'all', q: '', dateRange: 'all' }),
    sortBy: ref<ActivitySortField>('start_time'),
    sortDir: ref<SortDirection>('desc'),
    loadingList: ref(false),
    loadingMore: ref(false),
    listError: ref<string | null>(null),
    currentDetail: ref<ActivityDetailResponse | null>(null),
    currentStreams: ref<ActivityStreamsResponse | null>(null),
    loadingDetail: ref(false),
    loadingStreams: ref(false),
    detailError: ref<string | null>(null),
    detailNotFound: ref(false),
    streamsError: ref<string | null>(null),
    uploadingFit: ref(false),
    uploadError: ref<string | null>(null),
    fitFetchState: ref<FitFetchState>('idle'),
    fitFetchError: ref<string | null>(null),
    fitRetryAfterSecs: ref<number | null>(null),
    attemptedAutoFetchIds: new Set<string>(),
    fitFetchOutcomes: new Map<string, FitFetchOutcome>(),
  };
}

/** Uploads a FIT file, prepends its summary row into the feed, and hydrates current detail if matching. */
export async function uploadFitActivity(
  state: ActivitiesStoreState,
  payload: UploadFitParams,
): Promise<ActivityDetailResponse> {
  state.uploadingFit.value = true;
  state.uploadError.value = null;
  try {
    const created = await state.api.uploadFit(payload);
    const summary = toActivitySummary(created);
    const alreadyInList = state.items.value.some(
      (entry) => entry.activity_id === created.activity_id,
    );
    state.items.value = [
      summary,
      ...state.items.value.filter((entry) => entry.activity_id !== created.activity_id),
    ];
    if (state.totalCount.value !== null && !alreadyInList) {
      state.totalCount.value += 1;
    }
    if (state.currentDetail.value?.activity_id === created.activity_id) {
      state.currentDetail.value = created;
      resetFitOutcome(state);
      if (created.has_streams) {
        await fetchActivityStreams(state, created.activity_id);
      }
    }
    return created;
  } catch (err: unknown) {
    state.uploadError.value = formatActivityError(err, 'FIT upload failed.');
    throw err;
  } finally {
    state.uploadingFit.value = false;
  }
}
