export { ACTIVITIES_API_KEY, createActivitiesApi } from './api';
export type { ActivitiesApi } from './api';
export { useActivitiesStore } from './store/activities.store';
export type { ActivityFiltersState } from './store/activities.store';
export {
  ALLOWED_FIT_EXTENSIONS,
  MAX_FIT_UPLOAD_BYTES,
  resolveDateRangeBounds,
  validateFitFile,
} from './types';
export type {
  ActivityDateRangePreset,
  ActivityDetailResponse,
  ActivityLap,
  ActivitySortField,
  ActivitySport,
  ActivityStreamsResponse,
  ActivitySummary,
  GetActivityStreamsParams,
  ListActivitiesParams,
  PaginatedActivitiesResponse,
  SortDirection,
  UploadFitParams,
} from './types';
export { default as ActivityDetailHeader } from './components/ActivityDetailHeader.vue';
export { default as ActivityFeedList } from './components/ActivityFeedList.vue';
export { default as ActivityFilterBar } from './components/ActivityFilterBar.vue';
export { default as ActivityLapsCard } from './components/ActivityLapsCard.vue';
export { default as FitUploadModal } from './components/FitUploadModal.vue';
export { default as TelemetryStreamChart } from './components/TelemetryStreamChart.vue';
export { default as ZoneDistributionBars } from './components/ZoneDistributionBars.vue';
