import { computed, inject } from 'vue';
import { defineStore } from 'pinia';
import { ACTIVITIES_API_KEY } from '../api';
import type { ActivitySortField, ActivitySummary, UploadFitParams } from '../types';
import {
  compareActivityValues,
  createActivitiesStoreState,
  fetchActivityList,
  fetchActivityStreams,
  fetchAndParseFit,
  loadActivityDetail,
  loadMoreActivities,
  uploadFitActivity,
} from './activitiesActions';
import type { ActivityFiltersState } from './activitiesActions';

export type { ActivityFiltersState } from './activitiesActions';

/** Pinia Setup Store managing multi-sport activity feed, detail telemetry, streams, and FIT uploads. */
export const useActivitiesStore = defineStore('activities', () => {
  const api = inject(ACTIVITIES_API_KEY);
  if (!api) {
    throw new Error(
      '[ActivitiesStore] ACTIVITIES_API_KEY not provided — call app.provide(ACTIVITIES_API_KEY, ...) before accessing store.',
    );
  }

  const state = createActivitiesStoreState(api);
  const { filters, sortBy, sortDir, items, currentDetail, uploadError } = state;

  const hasActiveFilters = computed(
    () =>
      filters.value.sport !== 'all' ||
      filters.value.q.trim() !== '' ||
      filters.value.dateRange !== 'all',
  );
  const sortedItems = computed<readonly ActivitySummary[]>(() => {
    const multiplier = sortDir.value === 'asc' ? 1 : -1;
    return items.value.toSorted((a, b) => compareActivityValues(a, b, sortBy.value) * multiplier);
  });

  const setFilters = async (patch: Partial<ActivityFiltersState>): Promise<void> => {
    filters.value = { ...filters.value, ...patch };
    await fetchActivityList(state, true);
  };
  const clearFilters = async (): Promise<void> => {
    filters.value = { sport: 'all', q: '', dateRange: 'all' };
    await fetchActivityList(state, true);
  };
  const setSort = (field: ActivitySortField): void => {
    sortDir.value = sortBy.value === field && sortDir.value === 'desc' ? 'asc' : 'desc';
    sortBy.value = field;
  };
  const retryStreams = async (): Promise<void> => {
    if (currentDetail.value?.has_streams) {
      await fetchActivityStreams(state, currentDetail.value.activity_id);
    }
  };
  const parseCurrentFit = async (): Promise<void> => {
    if (currentDetail.value) {
      await fetchAndParseFit(state, currentDetail.value.activity_id);
    }
  };

  return {
    items: state.items,
    nextCursor: state.nextCursor,
    hasMore: state.hasMore,
    totalCount: state.totalCount,
    filters: state.filters,
    sortBy: state.sortBy,
    sortDir: state.sortDir,
    loadingList: state.loadingList,
    loadingMore: state.loadingMore,
    listError: state.listError,
    currentDetail: state.currentDetail,
    currentStreams: state.currentStreams,
    loadingDetail: state.loadingDetail,
    loadingStreams: state.loadingStreams,
    detailError: state.detailError,
    detailNotFound: state.detailNotFound,
    streamsError: state.streamsError,
    uploadingFit: state.uploadingFit,
    uploadError: state.uploadError,
    fitFetchState: state.fitFetchState,
    fitFetchError: state.fitFetchError,
    fitRetryAfterSecs: state.fitRetryAfterSecs,
    attemptedAutoFetchIds: state.attemptedAutoFetchIds,
    hasActiveFilters,
    sortedItems,
    fetchActivities: (reset = true) => fetchActivityList(state, reset),
    loadMore: () => loadMoreActivities(state),
    setFilters,
    clearFilters,
    setSort,
    fetchActivityDetail: (activityId: string) => loadActivityDetail(state, activityId),
    parseActivityFit: (activityId: string) => fetchAndParseFit(state, activityId),
    parseCurrentFit,
    retryStreams,
    uploadFitFile: (payload: UploadFitParams) => uploadFitActivity(state, payload),
    clearUploadError: () => {
      uploadError.value = null;
    },
  };
});
