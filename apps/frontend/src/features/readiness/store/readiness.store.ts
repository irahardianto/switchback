import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { ApiProblemError } from '@/lib/apiClient';
import { READINESS_API_KEY } from '../api';
import type {
  CreateLifeEventRequest,
  CreateLifeEventResponse,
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

function formatReadinessError(err: unknown, fallback: string): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return fallback;
}

function addDaysToIso(isoDate: string, deltaDays: number): string {
  const date = new Date(`${isoDate}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + deltaDays);
  return date.toISOString().slice(0, 10);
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
  const readinessApi = api;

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

  const latestWellness = computed<DailyWellnessItem | null>(() => {
    const items = wellnessItems.value;
    return items.length > 0 ? (items[items.length - 1] ?? null) : null;
  });

  const hrvSeries = computed<number[]>(() =>
    trendPoints.value
      .map((point) => point.hrv_ms)
      .filter((val): val is number => val !== null && Number.isFinite(val)),
  );

  const rhrSeries = computed<number[]>(() =>
    trendPoints.value
      .map((point) => point.resting_hr_bpm)
      .filter((val): val is number => val !== null && Number.isFinite(val)),
  );

  const sleepMinutesSeries = computed<number[]>(() =>
    wellnessItems.value
      .map((item) => item.sleep_duration_min)
      .filter((val): val is number => val !== null && Number.isFinite(val)),
  );

  const bodyBatterySeries = computed<number[]>(() =>
    wellnessItems.value
      .map((item) => item.body_battery_morning)
      .filter((val): val is number => val !== null && Number.isFinite(val)),
  );

  const stressSeries = computed<number[]>(() =>
    wellnessItems.value
      .map((item) => item.stress_avg)
      .filter((val): val is number => val !== null && Number.isFinite(val)),
  );

  const spo2Series = computed<number[]>(() =>
    wellnessItems.value
      .map((item) => item.spo2_avg_pct)
      .filter((val): val is number => val !== null && Number.isFinite(val)),
  );

  async function loadOverview(date?: string): Promise<void> {
    loadingOverview.value = true;
    errorOverview.value = null;
    try {
      overview.value = await readinessApi.getOverview(date);
    } catch (err: unknown) {
      errorOverview.value = formatReadinessError(err, 'Unable to load readiness overview.');
    } finally {
      loadingOverview.value = false;
    }
  }

  async function loadTrends(days: ReadinessWindowDays = selectedDays.value): Promise<void> {
    loadingTrends.value = true;
    errorTrends.value = null;
    try {
      const response = await readinessApi.getTrends(days);
      trendPoints.value = response.points;
    } catch (err: unknown) {
      errorTrends.value = formatReadinessError(err, 'Unable to load readiness trends.');
    } finally {
      loadingTrends.value = false;
    }
  }

  async function loadWellness(days: ReadinessWindowDays = selectedDays.value): Promise<void> {
    loadingWellness.value = true;
    errorWellness.value = null;
    try {
      const endDate = overview.value?.date;
      const startDate = endDate ? addDaysToIso(endDate, -(days - 1)) : undefined;
      const response = await readinessApi.getWellness(
        startDate && endDate ? { start_date: startDate, end_date: endDate } : undefined,
      );
      wellnessItems.value = response.items.slice(-days);
      wellnessAverages.value = response.averages;
    } catch (err: unknown) {
      errorWellness.value = formatReadinessError(err, 'Unable to load wellness history.');
    } finally {
      loadingWellness.value = false;
    }
  }

  async function loadLifeEvents(): Promise<void> {
    loadingLifeEvents.value = true;
    errorLifeEvents.value = null;
    try {
      const response = await readinessApi.listLifeEvents();
      lifeEvents.value = response.items;
    } catch (err: unknown) {
      errorLifeEvents.value = formatReadinessError(err, 'Unable to load life events.');
    } finally {
      loadingLifeEvents.value = false;
    }
  }

  async function loadAll(days: ReadinessWindowDays = selectedDays.value): Promise<void> {
    selectedDays.value = days;
    await Promise.all([loadOverview(), loadTrends(days), loadLifeEvents()]);
    await loadWellness(days);
  }

  async function setWindowDays(days: ReadinessWindowDays): Promise<void> {
    if (selectedDays.value === days && trendPoints.value.length > 0) {
      return;
    }
    selectedDays.value = days;
    await Promise.all([loadTrends(days), loadWellness(days)]);
  }

  async function createLifeEvent(
    payload: CreateLifeEventRequest,
  ): Promise<CreateLifeEventResponse> {
    mutatingLifeEvent.value = true;
    errorLifeEvents.value = null;
    try {
      const created = await readinessApi.createLifeEvent(payload);
      lifeEvents.value = [created.event, ...lifeEvents.value];
      await loadOverview();
      return created;
    } catch (err: unknown) {
      errorLifeEvents.value = formatReadinessError(err, 'Unable to log life event.');
      throw err;
    } finally {
      mutatingLifeEvent.value = false;
    }
  }

  async function updateLifeEvent(
    eventId: string,
    payload: UpdateLifeEventRequest,
  ): Promise<LifeEvent> {
    mutatingLifeEvent.value = true;
    errorLifeEvents.value = null;
    try {
      const updated = await readinessApi.updateLifeEvent(eventId, payload);
      lifeEvents.value = lifeEvents.value.map((evt) => (evt.event_id === eventId ? updated : evt));
      await loadOverview();
      return updated;
    } catch (err: unknown) {
      errorLifeEvents.value = formatReadinessError(err, 'Unable to update life event.');
      throw err;
    } finally {
      mutatingLifeEvent.value = false;
    }
  }

  async function deleteLifeEvent(eventId: string): Promise<void> {
    mutatingLifeEvent.value = true;
    errorLifeEvents.value = null;
    try {
      await readinessApi.deleteLifeEvent(eventId);
      lifeEvents.value = lifeEvents.value.filter((evt) => evt.event_id !== eventId);
      await loadOverview();
    } catch (err: unknown) {
      errorLifeEvents.value = formatReadinessError(err, 'Unable to delete life event.');
      throw err;
    } finally {
      mutatingLifeEvent.value = false;
    }
  }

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
    hrvSeries,
    rhrSeries,
    sleepMinutesSeries,
    bodyBatterySeries,
    stressSeries,
    spo2Series,
    loadAll,
    loadOverview,
    loadTrends,
    loadWellness,
    loadLifeEvents,
    setWindowDays,
    createLifeEvent,
    updateLifeEvent,
    deleteLifeEvent,
  };
});
