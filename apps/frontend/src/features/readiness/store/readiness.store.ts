import { computed, inject } from 'vue';
import { defineStore } from 'pinia';
import { READINESS_API_KEY } from '../api';
import type {
  CreateLifeEventRequest,
  DailyWellnessItem,
  ReadinessStatus,
  UiBadgeTone,
  UpdateLifeEventRequest,
} from '../types';
import type { ComparisonsQueryParams, YearSpanOption } from '../comparisonsTypes';
import {
  changeComparisonsAsOfDate,
  changeComparisonsYears,
  changeReadinessWindowDays,
  createReadinessLifeEvent,
  createReadinessStoreState,
  deleteReadinessLifeEvent,
  fetchAllReadinessData,
  fetchLifeEvents,
  fetchReadinessComparisons,
  fetchReadinessOverview,
  fetchReadinessTrends,
  fetchReadinessWellness,
  updateReadinessLifeEvent,
} from './readinessActions';

function collectFinite<T>(items: readonly T[], pick: (item: T) => number | null): number[] {
  return items.map(pick).filter((val): val is number => val !== null && Number.isFinite(val));
}

/** Maps backend `ReadinessStatus` to semantic UI `UiBadgeTone`. */
export function readinessStatusToTone(status: ReadinessStatus): UiBadgeTone {
  switch (status) {
    case 'balanced':
      return 'ready';
    case 'caution':
      return 'caution';
    case 'overreaching':
      return 'rest';
    case 'insufficient_data':
      return 'neutral';
  }
}

/** Human-readable label for a `ReadinessStatus`. */
export function readinessStatusLabel(status: ReadinessStatus): string {
  switch (status) {
    case 'balanced':
      return 'Ready';
    case 'caution':
      return 'Caution';
    case 'overreaching':
      return 'Rest';
    case 'insufficient_data':
      return 'Insufficient Data';
  }
}

/** Pinia Setup Store managing readiness overview, trend curves, wellness series, comparisons, and life-event CRUD. */
export const useReadinessStore = defineStore('readiness', () => {
  const api = inject(READINESS_API_KEY);
  if (!api) {
    throw new Error(
      '[ReadinessStore] READINESS_API_KEY not provided — call app.provide(READINESS_API_KEY, ...) before accessing store.',
    );
  }

  const state = createReadinessStoreState(api);
  const {
    overview,
    trendPoints,
    wellnessItems,
    loadingOverview,
    loadingTrends,
    loadingWellness,
    loadingLifeEvents,
  } = state;

  const isLoading = computed(
    () =>
      loadingOverview.value ||
      loadingTrends.value ||
      loadingWellness.value ||
      loadingLifeEvents.value,
  );
  const statusTone = computed<UiBadgeTone>(() =>
    overview.value ? readinessStatusToTone(overview.value.status) : 'neutral',
  );
  const latestWellness = computed<DailyWellnessItem | null>(
    () => wellnessItems.value[wellnessItems.value.length - 1] ?? null,
  );

  return {
    overview: state.overview,
    trendPoints: state.trendPoints,
    wellnessItems: state.wellnessItems,
    wellnessAverages: state.wellnessAverages,
    lifeEvents: state.lifeEvents,
    selectedDays: state.selectedDays,
    comparisons: state.comparisons,
    comparisonsAsOfDate: state.comparisonsAsOfDate,
    comparisonsYears: state.comparisonsYears,
    loadingOverview: state.loadingOverview,
    loadingTrends: state.loadingTrends,
    loadingWellness: state.loadingWellness,
    loadingLifeEvents: state.loadingLifeEvents,
    loadingComparisons: state.loadingComparisons,
    mutatingLifeEvent: state.mutatingLifeEvent,
    errorOverview: state.errorOverview,
    errorTrends: state.errorTrends,
    errorWellness: state.errorWellness,
    errorLifeEvents: state.errorLifeEvents,
    errorComparisons: state.errorComparisons,
    isLoading,
    statusTone,
    latestWellness,
    hrvSeries: computed(() => collectFinite(trendPoints.value, (p) => p.hrv_ms)),
    rhrSeries: computed(() => collectFinite(trendPoints.value, (p) => p.resting_hr_bpm)),
    sleepMinutesSeries: computed(() =>
      collectFinite(wellnessItems.value, (i) => i.sleep_duration_min),
    ),
    bodyBatterySeries: computed(() =>
      collectFinite(wellnessItems.value, (i) => i.body_battery_morning),
    ),
    stressSeries: computed(() => collectFinite(wellnessItems.value, (i) => i.stress_avg)),
    spo2Series: computed(() => collectFinite(wellnessItems.value, (i) => i.spo2_avg_pct)),
    loadAll: (days?: typeof state.selectedDays.value) => fetchAllReadinessData(state, days),
    loadOverview: (date?: string) => fetchReadinessOverview(state, date),
    loadTrends: (days?: typeof state.selectedDays.value) => fetchReadinessTrends(state, days),
    loadWellness: (days?: typeof state.selectedDays.value) => fetchReadinessWellness(state, days),
    loadLifeEvents: () => fetchLifeEvents(state),
    loadComparisons: (params?: ComparisonsQueryParams) => fetchReadinessComparisons(state, params),
    setComparisonsAsOfDate: (date: string) => changeComparisonsAsOfDate(state, date),
    setComparisonsYears: (years: YearSpanOption) => changeComparisonsYears(state, years),
    setWindowDays: (days: typeof state.selectedDays.value) =>
      changeReadinessWindowDays(state, days),
    createLifeEvent: (payload: CreateLifeEventRequest) => createReadinessLifeEvent(state, payload),
    updateLifeEvent: (eventId: string, payload: UpdateLifeEventRequest) =>
      updateReadinessLifeEvent(state, eventId, payload),
    deleteLifeEvent: (eventId: string) => deleteReadinessLifeEvent(state, eventId),
  };
});
