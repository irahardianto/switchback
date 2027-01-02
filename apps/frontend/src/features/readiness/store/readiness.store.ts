import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { READINESS_API_KEY } from '../api';
import type {
  CreateLifeEventRequest,
  DailyWellnessItem,
  LifeEvent,
  ReadinessOverview,
  ReadinessStatus,
  ReadinessTrendPoint,
  ReadinessWindowDays,
  UiBadgeTone,
  UpdateLifeEventRequest,
  WellnessAverages,
} from '../types';
import {
  changeReadinessWindowDays,
  createReadinessLifeEvent,
  deleteReadinessLifeEvent,
  fetchAllReadinessData,
  fetchLifeEvents,
  fetchReadinessOverview,
  fetchReadinessTrends,
  fetchReadinessWellness,
  updateReadinessLifeEvent,
} from './readinessActions';
import type { ReadinessStoreState } from './readinessActions';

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

/** Pinia Setup Store managing readiness overview, trend curves, wellness series, and life-event CRUD. */
export const useReadinessStore = defineStore('readiness', () => {
  const api = inject(READINESS_API_KEY);
  if (!api) {
    throw new Error(
      '[ReadinessStore] READINESS_API_KEY not provided — call app.provide(READINESS_API_KEY, ...) before accessing store.',
    );
  }

  const overview = ref<ReadinessOverview | null>(null);
  const trendPoints = ref<ReadinessTrendPoint[]>([]);
  const wellnessItems = ref<DailyWellnessItem[]>([]);
  const wellnessAverages = ref<WellnessAverages | null>(null);
  const lifeEvents = ref<LifeEvent[]>([]);
  const selectedDays = ref<ReadinessWindowDays>(30);
  const loadingOverview = ref(false);
  const loadingTrends = ref(false);
  const loadingWellness = ref(false);
  const loadingLifeEvents = ref(false);
  const mutatingLifeEvent = ref(false);
  const errorOverview = ref<string | null>(null);
  const errorTrends = ref<string | null>(null);
  const errorWellness = ref<string | null>(null);
  const errorLifeEvents = ref<string | null>(null);

  const state: ReadinessStoreState = {
    api,
    overview,
    trendPoints,
    wellnessItems,
    wellnessAverages,
    lifeEvents,
    selectedDays,
    loadingOverview,
    loadingTrends,
    loadingWellness,
    loadingLifeEvents,
    mutatingLifeEvent,
    errorOverview,
    errorTrends,
    errorWellness,
    errorLifeEvents,
  };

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
    overview,
    trendPoints,
    wellnessItems,
    wellnessAverages,
    lifeEvents,
    selectedDays,
    loadingOverview,
    loadingTrends,
    loadingWellness,
    loadingLifeEvents,
    mutatingLifeEvent,
    errorOverview,
    errorTrends,
    errorWellness,
    errorLifeEvents,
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
    loadAll: (days?: ReadinessWindowDays) => fetchAllReadinessData(state, days),
    loadOverview: (date?: string) => fetchReadinessOverview(state, date),
    loadTrends: (days?: ReadinessWindowDays) => fetchReadinessTrends(state, days),
    loadWellness: (days?: ReadinessWindowDays) => fetchReadinessWellness(state, days),
    loadLifeEvents: () => fetchLifeEvents(state),
    setWindowDays: (days: ReadinessWindowDays) => changeReadinessWindowDays(state, days),
    createLifeEvent: (payload: CreateLifeEventRequest) => createReadinessLifeEvent(state, payload),
    updateLifeEvent: (eventId: string, payload: UpdateLifeEventRequest) =>
      updateReadinessLifeEvent(state, eventId, payload),
    deleteLifeEvent: (eventId: string) => deleteReadinessLifeEvent(state, eventId),
  };
});
