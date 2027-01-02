import { ApiProblemError } from '@/lib/apiClient';
import {
  addDaysIso,
  computeBackfillChunkCount,
  DEFAULT_SYNC_DAYS,
  diffDaysInclusive,
  HISTORICAL_CHUNK_DAYS,
} from '../backfillRunner';
import type {
  BackfillAction,
  BackfillHorizon,
  BackfillState,
  ConfigureBackfillPayload,
  HistoryCoverage,
  TriggerSyncRequest,
  UpdateBackfillPayload,
} from '../types';

const MOCK_TODAY = '2026-12-31';

/** Creates initial deterministic 42-day coverage matching seeded mock sync status. */
export function createInitialCoverage(): HistoryCoverage {
  return {
    earliest_activity_date: addDaysIso(MOCK_TODAY, -(DEFAULT_SYNC_DAYS - 1)),
    earliest_wellness_date: addDaysIso(MOCK_TODAY, -(DEFAULT_SYNC_DAYS - 1)),
    total_activities: 18,
    total_wellness_days: DEFAULT_SYNC_DAYS,
    years_covered: [2026],
  };
}

function listYearsBetween(startIso: string, endIso: string): number[] {
  const startYear = Number.parseInt(startIso.slice(0, 4), 10);
  const endYear = Number.parseInt(endIso.slice(0, 4), 10);
  const years: number[] = [];
  for (let year = endYear; year >= startYear; year -= 1) {
    years.push(year);
  }
  return years;
}

function buildBackfillProblem(status: number, title: string, detail: string): ApiProblemError {
  return new ApiProblemError({
    status,
    problemType: 'urn:switchback:problem:backfill',
    title,
    detail,
    instance: '/api/v1/sync/backfill',
    correlationId: 'mock-backfill-err',
  });
}

function resolveAnchorCursor(existing: BackfillState | null): string {
  const base = existing?.earliest_synced_date
    ? addDaysIso(existing.earliest_synced_date, -1)
    : addDaysIso(MOCK_TODAY, -DEFAULT_SYNC_DAYS);
  if (existing?.backfill_cursor_date && existing.backfill_cursor_date < base) {
    return existing.backfill_cursor_date;
  }
  return base;
}

function buildResetFortyTwoState(
  existing: BackfillState | null,
  horizonDays: BackfillHorizon,
  now: string,
): BackfillState {
  const target = addDaysIso(MOCK_TODAY, -(horizonDays - 1));
  const earliest = existing?.earliest_synced_date ?? null;
  const isCovered = earliest !== null && earliest <= target;
  return {
    horizon_days: horizonDays,
    status: isCovered ? 'completed' : 'idle',
    backfill_target_date: target,
    backfill_cursor_date: null,
    background_assist: false,
    chunks_completed: 0,
    chunks_total: 0,
    activities_imported: existing?.activities_imported ?? 0,
    wellness_days_imported: existing?.wellness_days_imported ?? 0,
    earliest_synced_date: earliest,
    updated_at: now,
  };
}

/** Deterministic mock mirror of backend `configure_backfill_state`. */
export function configureMockBackfill(
  existing: BackfillState | null,
  payload: ConfigureBackfillPayload,
  now: string,
): BackfillState {
  if (payload.horizon_days === 42) {
    return buildResetFortyTwoState(existing, payload.horizon_days, now);
  }
  const target = addDaysIso(MOCK_TODAY, -(payload.horizon_days - 1));
  const anchorCursor = resolveAnchorCursor(existing);
  const done = existing?.chunks_completed ?? 0;
  const remaining = computeBackfillChunkCount(anchorCursor, target, HISTORICAL_CHUNK_DAYS);
  const isDone = anchorCursor < target;
  return {
    horizon_days: payload.horizon_days,
    status: isDone ? 'completed' : 'in_progress',
    backfill_target_date: target,
    backfill_cursor_date: isDone ? null : anchorCursor,
    background_assist: payload.background_assist ?? true,
    chunks_completed: done,
    chunks_total: isDone ? done : done + remaining,
    activities_imported: existing?.activities_imported ?? 0,
    wellness_days_imported: existing?.wellness_days_imported ?? 0,
    earliest_synced_date:
      existing?.earliest_synced_date ?? addDaysIso(MOCK_TODAY, -(DEFAULT_SYNC_DAYS - 1)),
    updated_at: now,
  };
}

function pauseMockState(current: BackfillState): BackfillState {
  if (current.status === 'paused') return current;
  if (current.status !== 'in_progress') {
    throw buildBackfillProblem(409, 'Conflict', 'Only an active import can be paused.');
  }
  return { ...current, status: 'paused' };
}

function resumeMockState(current: BackfillState): BackfillState {
  if (current.status === 'in_progress') return current;
  if (current.status !== 'paused' || current.backfill_cursor_date === null) {
    throw buildBackfillProblem(409, 'Conflict', 'Only a paused import can be resumed.');
  }
  return { ...current, status: 'in_progress' };
}

function cancelMockState(current: BackfillState): BackfillState {
  if (current.status === 'cancelled') return current;
  if (current.status !== 'in_progress' && current.status !== 'paused') {
    throw buildBackfillProblem(409, 'Conflict', 'Import is not active or paused.');
  }
  return { ...current, status: 'cancelled', backfill_cursor_date: null, background_assist: false };
}

function applyMockAction(current: BackfillState, action: BackfillAction): BackfillState {
  if (action === 'pause') return pauseMockState(current);
  if (action === 'resume') return resumeMockState(current);
  return cancelMockState(current);
}

/** Deterministic mock mirror of backend `PATCH /api/v1/sync/backfill`. */
export function updateMockBackfill(
  existing: BackfillState | null,
  payload: UpdateBackfillPayload,
  now: string,
): BackfillState {
  if (!existing) {
    throw buildBackfillProblem(404, 'Not Found', 'No historical backfill has been configured.');
  }
  const hasAction = payload.action !== undefined;
  const hasAssist = payload.background_assist !== undefined;
  if (!hasAction && !hasAssist) {
    throw buildBackfillProblem(400, 'Bad Request', 'Provide action or background_assist.');
  }
  const afterAction = payload.action ? applyMockAction(existing, payload.action) : existing;
  const assist =
    afterAction.status === 'cancelled'
      ? false
      : (payload.background_assist ?? afterAction.background_assist);
  return { ...afterAction, background_assist: assist, updated_at: now };
}

/** Advances mock backfill and coverage records after a historical chunk sync. */
export function advanceMockBackfillChunk(
  backfill: BackfillState | null,
  coverage: HistoryCoverage,
  payload: TriggerSyncRequest,
  now: string,
): {
  backfill: BackfillState | null;
  coverage: HistoryCoverage;
  activitiesAdded: number;
  wellnessAdded: number;
  startDate: string;
  endDate: string;
} {
  const startDate = payload.start_date ?? '2026-12-24';
  const endDate = payload.end_date ?? MOCK_TODAY;
  const isHistorical = payload.historical_backfill === true;
  if (!isHistorical) {
    return {
      backfill,
      coverage,
      activitiesAdded: 1,
      wellnessAdded: payload.backfill_days ?? 7,
      startDate,
      endDate,
    };
  }
  const spanDays = Math.max(1, diffDaysInclusive(startDate, endDate));
  const activitiesAdded = Math.max(1, Math.round(spanDays * 0.45));
  const wellnessAdded = spanDays;
  const earliest =
    coverage.earliest_activity_date && coverage.earliest_activity_date <= startDate
      ? coverage.earliest_activity_date
      : startDate;
  const nextCoverage: HistoryCoverage = {
    earliest_activity_date: earliest,
    earliest_wellness_date: earliest,
    total_activities: coverage.total_activities + activitiesAdded,
    total_wellness_days: coverage.total_wellness_days + wellnessAdded,
    years_covered: listYearsBetween(earliest, MOCK_TODAY),
  };
  if (backfill?.status !== 'in_progress') {
    return { backfill, coverage: nextCoverage, activitiesAdded, wellnessAdded, startDate, endDate };
  }
  const newCursor = addDaysIso(startDate, -1);
  const chunksDone = backfill.chunks_completed + 1;
  const isDone = newCursor < backfill.backfill_target_date;
  const remaining = isDone
    ? 0
    : computeBackfillChunkCount(newCursor, backfill.backfill_target_date, HISTORICAL_CHUNK_DAYS);
  const nextBackfill: BackfillState = {
    ...backfill,
    status: isDone ? 'completed' : 'in_progress',
    backfill_cursor_date: isDone ? null : newCursor,
    chunks_completed: chunksDone,
    chunks_total: isDone ? chunksDone : Math.max(backfill.chunks_total, chunksDone + remaining),
    activities_imported: backfill.activities_imported + activitiesAdded,
    wellness_days_imported: backfill.wellness_days_imported + wellnessAdded,
    earliest_synced_date: earliest,
    updated_at: now,
  };
  return {
    backfill: nextBackfill,
    coverage: nextCoverage,
    activitiesAdded,
    wellnessAdded,
    startDate,
    endDate,
  };
}
