import { ref, type Ref } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import type { ReadinessApi } from '../api';
import type {
  CreateLifeEventRequest,
  CreateLifeEventResponse,
  DailyWellnessItem,
  LifeEvent,
  ReadinessOverview,
  ReadinessTrendPoint,
  ReadinessWindowDays,
  UpdateLifeEventRequest,
  WellnessAverages,
} from '../types';
import type {
  ComparisonsQueryParams,
  TrainingComparisonsResponse,
  YearSpanOption,
} from '../comparisonsTypes';

/** Reactive state container shared across readiness store action helpers. */
export interface ReadinessStoreState {
  readonly api: ReadinessApi;
  readonly overview: Ref<ReadinessOverview | null>;
  readonly trendPoints: Ref<ReadinessTrendPoint[]>;
  readonly wellnessItems: Ref<DailyWellnessItem[]>;
  readonly wellnessAverages: Ref<WellnessAverages | null>;
  readonly lifeEvents: Ref<LifeEvent[]>;
  readonly selectedDays: Ref<ReadinessWindowDays>;
  readonly comparisons: Ref<TrainingComparisonsResponse | null>;
  readonly comparisonsAsOfDate: Ref<string>;
  readonly comparisonsYears: Ref<YearSpanOption>;
  readonly loadingOverview: Ref<boolean>;
  readonly loadingTrends: Ref<boolean>;
  readonly loadingWellness: Ref<boolean>;
  readonly loadingLifeEvents: Ref<boolean>;
  readonly loadingComparisons: Ref<boolean>;
  readonly mutatingLifeEvent: Ref<boolean>;
  readonly errorOverview: Ref<string | null>;
  readonly errorTrends: Ref<string | null>;
  readonly errorWellness: Ref<string | null>;
  readonly errorLifeEvents: Ref<string | null>;
  readonly errorComparisons: Ref<string | null>;
}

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

/** Loads the readiness overview snapshot for the given or latest date. */
export async function fetchReadinessOverview(
  state: ReadinessStoreState,
  date?: string,
): Promise<void> {
  state.loadingOverview.value = true;
  state.errorOverview.value = null;
  try {
    state.overview.value = await state.api.getOverview(date);
  } catch (err: unknown) {
    state.errorOverview.value = formatReadinessError(err, 'Unable to load readiness overview.');
  } finally {
    state.loadingOverview.value = false;
  }
}

/** Loads trend points for the specified window length. */
export async function fetchReadinessTrends(
  state: ReadinessStoreState,
  days: ReadinessWindowDays = state.selectedDays.value,
): Promise<void> {
  state.loadingTrends.value = true;
  state.errorTrends.value = null;
  try {
    const response = await state.api.getTrends(days);
    state.trendPoints.value = response.points;
  } catch (err: unknown) {
    state.errorTrends.value = formatReadinessError(err, 'Unable to load readiness trends.');
  } finally {
    state.loadingTrends.value = false;
  }
}

/** Loads daily wellness entries aligned to the overview anchor date and selected window. */
export async function fetchReadinessWellness(
  state: ReadinessStoreState,
  days: ReadinessWindowDays = state.selectedDays.value,
): Promise<void> {
  state.loadingWellness.value = true;
  state.errorWellness.value = null;
  try {
    const endDate = state.overview.value?.date;
    const startDate = endDate ? addDaysToIso(endDate, -(days - 1)) : undefined;
    const response = await state.api.getWellness(
      startDate && endDate ? { start_date: startDate, end_date: endDate } : undefined,
    );
    state.wellnessItems.value = response.items.slice(-days);
    state.wellnessAverages.value = response.averages;
  } catch (err: unknown) {
    state.errorWellness.value = formatReadinessError(err, 'Unable to load wellness history.');
  } finally {
    state.loadingWellness.value = false;
  }
}

/** Loads all logged life events. */
export async function fetchLifeEvents(state: ReadinessStoreState): Promise<void> {
  state.loadingLifeEvents.value = true;
  state.errorLifeEvents.value = null;
  try {
    const response = await state.api.listLifeEvents();
    state.lifeEvents.value = response.items;
  } catch (err: unknown) {
    state.errorLifeEvents.value = formatReadinessError(err, 'Unable to load life events.');
  } finally {
    state.loadingLifeEvents.value = false;
  }
}

/** Loads overview, trends, life events, and aligned wellness history for the window. */
export async function fetchAllReadinessData(
  state: ReadinessStoreState,
  days: ReadinessWindowDays = state.selectedDays.value,
): Promise<void> {
  state.selectedDays.value = days;
  await Promise.all([
    fetchReadinessOverview(state),
    fetchReadinessTrends(state, days),
    fetchLifeEvents(state),
  ]);
  await fetchReadinessWellness(state, days);
}

/** Switches the active trend window and reloads trend and wellness series. */
export async function changeReadinessWindowDays(
  state: ReadinessStoreState,
  days: ReadinessWindowDays,
): Promise<void> {
  if (state.selectedDays.value === days && state.trendPoints.value.length > 0) {
    return;
  }
  state.selectedDays.value = days;
  await Promise.all([fetchReadinessTrends(state, days), fetchReadinessWellness(state, days)]);
}

/** Fetches deterministic MoM & YoY comparisons for the given or active reference parameters. */
export async function fetchReadinessComparisons(
  state: ReadinessStoreState,
  params?: ComparisonsQueryParams,
): Promise<TrainingComparisonsResponse | null> {
  state.loadingComparisons.value = true;
  state.errorComparisons.value = null;
  const resolvedAsOf = params?.as_of_date ?? (state.comparisonsAsOfDate.value || undefined);
  const resolvedYears = params?.years ?? state.comparisonsYears.value;
  try {
    const query: ComparisonsQueryParams = {
      years: resolvedYears,
      ...(resolvedAsOf ? { as_of_date: resolvedAsOf } : {}),
      ...(params?.sport ? { sport: params.sport } : {}),
    };
    const response = await state.api.getComparisons(query);
    state.comparisons.value = response;
    if (!state.comparisonsAsOfDate.value) {
      state.comparisonsAsOfDate.value = response.as_of_date;
    }
    return response;
  } catch (err: unknown) {
    state.errorComparisons.value = formatReadinessError(
      err,
      'Unable to load training comparisons.',
    );
    return null;
  } finally {
    state.loadingComparisons.value = false;
  }
}

/** Creates the initial reactive state container for the readiness Pinia store. */
export function createReadinessStoreState(api: ReadinessApi): ReadinessStoreState {
  return {
    api,
    overview: ref<ReadinessOverview | null>(null),
    trendPoints: ref<ReadinessTrendPoint[]>([]),
    wellnessItems: ref<DailyWellnessItem[]>([]),
    wellnessAverages: ref<WellnessAverages | null>(null),
    lifeEvents: ref<LifeEvent[]>([]),
    selectedDays: ref<ReadinessWindowDays>(30),
    comparisons: ref<TrainingComparisonsResponse | null>(null),
    comparisonsAsOfDate: ref<string>(''),
    comparisonsYears: ref<YearSpanOption>(5),
    loadingOverview: ref(false),
    loadingTrends: ref(false),
    loadingWellness: ref(false),
    loadingLifeEvents: ref(false),
    loadingComparisons: ref(false),
    mutatingLifeEvent: ref(false),
    errorOverview: ref<string | null>(null),
    errorTrends: ref<string | null>(null),
    errorWellness: ref<string | null>(null),
    errorLifeEvents: ref<string | null>(null),
    errorComparisons: ref<string | null>(null),
  };
}

/** Updates the reference `as_of_date` and reloads comparison rollups. */
export async function changeComparisonsAsOfDate(
  state: ReadinessStoreState,
  asOfDate: string,
): Promise<void> {
  state.comparisonsAsOfDate.value = asOfDate;
  await fetchReadinessComparisons(state, {
    as_of_date: asOfDate,
    years: state.comparisonsYears.value,
  });
}

/** Updates the year span selector (`2y | 3y | 5y`) and reloads comparison rollups. */
export async function changeComparisonsYears(
  state: ReadinessStoreState,
  years: YearSpanOption,
): Promise<void> {
  if (state.comparisonsYears.value === years && state.comparisons.value !== null) {
    return;
  }
  state.comparisonsYears.value = years;
  await fetchReadinessComparisons(state, {
    years,
    ...(state.comparisonsAsOfDate.value ? { as_of_date: state.comparisonsAsOfDate.value } : {}),
  });
}

/** Creates a life event and refreshes the readiness overview. */
export async function createReadinessLifeEvent(
  state: ReadinessStoreState,
  payload: CreateLifeEventRequest,
): Promise<CreateLifeEventResponse> {
  state.mutatingLifeEvent.value = true;
  state.errorLifeEvents.value = null;
  try {
    const created = await state.api.createLifeEvent(payload);
    state.lifeEvents.value = [created.event, ...state.lifeEvents.value];
    await fetchReadinessOverview(state);
    return created;
  } catch (err: unknown) {
    state.errorLifeEvents.value = formatReadinessError(err, 'Unable to log life event.');
    throw err;
  } finally {
    state.mutatingLifeEvent.value = false;
  }
}

/** Updates a life event and refreshes the readiness overview. */
export async function updateReadinessLifeEvent(
  state: ReadinessStoreState,
  eventId: string,
  payload: UpdateLifeEventRequest,
): Promise<LifeEvent> {
  state.mutatingLifeEvent.value = true;
  state.errorLifeEvents.value = null;
  try {
    const updated = await state.api.updateLifeEvent(eventId, payload);
    state.lifeEvents.value = state.lifeEvents.value.map((evt) =>
      evt.event_id === eventId ? updated : evt,
    );
    await fetchReadinessOverview(state);
    return updated;
  } catch (err: unknown) {
    state.errorLifeEvents.value = formatReadinessError(err, 'Unable to update life event.');
    throw err;
  } finally {
    state.mutatingLifeEvent.value = false;
  }
}

/** Deletes a life event and refreshes the readiness overview. */
export async function deleteReadinessLifeEvent(
  state: ReadinessStoreState,
  eventId: string,
): Promise<void> {
  state.mutatingLifeEvent.value = true;
  state.errorLifeEvents.value = null;
  try {
    await state.api.deleteLifeEvent(eventId);
    state.lifeEvents.value = state.lifeEvents.value.filter((evt) => evt.event_id !== eventId);
    await fetchReadinessOverview(state);
  } catch (err: unknown) {
    state.errorLifeEvents.value = formatReadinessError(err, 'Unable to delete life event.');
    throw err;
  } finally {
    state.mutatingLifeEvent.value = false;
  }
}
