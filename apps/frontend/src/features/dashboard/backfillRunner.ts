import { ApiProblemError } from '@/lib/apiClient';
import { todayIsoDate } from '@/lib/format';
import type { DashboardApi } from './api';
import type { BackfillHorizon, BackfillState, SyncJobResponse } from './types';

/** Default historical chunk span (inclusive days) chained by the browser. */
export const HISTORICAL_CHUNK_DAYS = 60;

/** Default initial sync span (inclusive days) before opt-in backfill. */
export const DEFAULT_SYNC_DAYS = 42;

/** Skip FIT downloads by default for chunks ending older than this many days. */
export const HISTORICAL_FIT_SKIP_DAYS = 30;

/** Maximum consecutive 429/409 retry attempts on a single chunk before failing cleanly. */
export const MAX_CONSECUTIVE_RETRIES = 3;

/** Upper bound (seconds) for honoring a `Retry-After` header during backfill. */
export const MAX_RETRY_WAIT_SECS = 120;

const MS_PER_DAY = 86_400_000;
const MONTH_FMT = new Intl.DateTimeFormat('en-US', { month: 'short', timeZone: 'UTC' });

/** Reason a chunk is temporarily waiting before retry. */
export type BackfillRetryReason = 'rate_limit' | 'sync_busy';

/** Inclusive date window and FIT flag computed for a single historical chunk. */
export interface BackfillChunkWindow {
  readonly start_date: string;
  readonly end_date: string;
  readonly include_fit_streams: boolean;
}

/** Transient browser-side execution phase reported by `runBackfillLoop`. */
export type BackfillRunnerPhase =
  'idle' | 'running' | 'rate_limited' | 'paused' | 'completed' | 'failed' | 'cancelled';

/** Live progress snapshot emitted by `runBackfillLoop` to UI state. */
export interface BackfillProgressUpdate {
  readonly phase: BackfillRunnerPhase;
  readonly chunkLabel: string;
  readonly retryAfterSecs: number;
  readonly retryReason: BackfillRetryReason | null;
  readonly errorMessage: string | null;
  readonly failedChunkLabel: string | null;
  readonly failedChunkNumber: number | null;
}

/** Inputs required to run a sequential historical backfill loop. */
export interface BackfillLoopOptions {
  readonly api: Pick<DashboardApi, 'triggerSync'>;
  readonly initialState: BackfillState;
  readonly signal: AbortSignal;
  readonly onProgress: (update: BackfillProgressUpdate) => void;
  readonly onChunkCompleted: (job: SyncJobResponse) => Promise<BackfillState | null>;
  readonly todayIso?: string | undefined;
  readonly sleep?: ((ms: number, signal: AbortSignal) => Promise<void>) | undefined;
}

/** Result returned when `runBackfillLoop` exits. */
export interface BackfillLoopResult {
  readonly outcome: 'completed' | 'aborted' | 'stopped' | 'failed';
  readonly chunksExecuted: number;
}

function parseIsoUtc(isoDate: string): Date {
  const [y = 1970, m = 1, d = 1] = isoDate.split('-').map((part) => Number.parseInt(part, 10));
  return new Date(Date.UTC(y, m - 1, d));
}

function formatUtcIso(date: Date): string {
  const y = date.getUTCFullYear();
  const m = String(date.getUTCMonth() + 1).padStart(2, '0');
  const d = String(date.getUTCDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

/** Shifts a `YYYY-MM-DD` calendar date by `deltaDays` in UTC (DST-safe). */
export function addDaysIso(isoDate: string, deltaDays: number): string {
  const base = parseIsoUtc(isoDate);
  return formatUtcIso(new Date(base.getTime() + deltaDays * MS_PER_DAY));
}

/** Returns whole inclusive days between `startIso` and `endIso` (0 if reversed). */
export function diffDaysInclusive(startIso: string, endIso: string): number {
  const delta = parseIsoUtc(endIso).getTime() - parseIsoUtc(startIso).getTime();
  if (delta < 0) return 0;
  return Math.floor(delta / MS_PER_DAY) + 1;
}

/** Returns the chronologically later of two `YYYY-MM-DD` strings. */
export function maxIsoDate(a: string, b: string): string {
  return a >= b ? a : b;
}

/** Computes total chunks needed to walk backwards from `cursorIso` to `targetIso`. */
export function computeBackfillChunkCount(
  cursorIso: string,
  targetIso: string,
  chunkDays: number = HISTORICAL_CHUNK_DAYS,
): number {
  if (cursorIso < targetIso) return 0;
  return Math.ceil(diffDaysInclusive(targetIso, cursorIso) / chunkDays);
}

/** Estimates historical chunks required for a preset horizon beyond the 42-day default. */
export function estimateChunksForHorizon(horizonDays: BackfillHorizon): number {
  if (horizonDays <= DEFAULT_SYNC_DAYS) return 1;
  return Math.ceil((horizonDays - DEFAULT_SYNC_DAYS) / HISTORICAL_CHUNK_DAYS);
}

/**
 * Computes the next backwards 60-day chunk window from `cursorDate` down to `targetDate`.
 * Enables FIT stream parsing only within the recent 30-day window.
 */
export function computeNextChunkWindow(
  cursorDate: string,
  targetDate: string,
  todayIso: string = todayIsoDate(),
): BackfillChunkWindow {
  const rawStart = addDaysIso(cursorDate, -(HISTORICAL_CHUNK_DAYS - 1));
  const startDate = maxIsoDate(targetDate, rawStart);
  const fitCutoff = addDaysIso(todayIso, -HISTORICAL_FIT_SKIP_DAYS);
  return {
    start_date: startDate,
    end_date: cursorDate,
    include_fit_streams: cursorDate >= fitCutoff,
  };
}

/** Formats a chunk date span as `"Mar–Apr 2025"`, `"Dec 2025–Jan 2026"`, or `"Jan 2026"`. */
export function formatChunkWindowLabel(startDate: string, endDate: string): string {
  const start = parseIsoUtc(startDate);
  const end = parseIsoUtc(endDate);
  const sMonth = MONTH_FMT.format(start);
  const eMonth = MONTH_FMT.format(end);
  const sYear = start.getUTCFullYear();
  const eYear = end.getUTCFullYear();
  if (sYear !== eYear) {
    return `${sMonth} ${sYear}–${eMonth} ${eYear}`;
  }
  if (sMonth === eMonth) {
    return `${sMonth} ${sYear}`;
  }
  return `${sMonth}–${eMonth} ${sYear}`;
}

/** Default cancellable sleep honoring `AbortSignal`. */
export function abortableSleep(ms: number, signal: AbortSignal): Promise<void> {
  if (signal.aborted) {
    return Promise.reject(new DOMException('Aborted', 'AbortError'));
  }
  return new Promise((resolve, reject) => {
    const onAbort = (): void => {
      clearTimeout(timer);
      reject(new DOMException('Aborted', 'AbortError'));
    };
    const timer = setTimeout(() => {
      signal.removeEventListener('abort', onAbort);
      resolve();
    }, ms);
    signal.addEventListener('abort', onAbort, { once: true });
  });
}

function isAbortError(err: unknown): boolean {
  return err instanceof DOMException && err.name === 'AbortError';
}

function formatRunnerError(err: unknown): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return 'Historical chunk sync failed. Progress so far is saved.';
}

function makeRunningProgress(chunkLabel: string): BackfillProgressUpdate {
  return {
    phase: 'running',
    chunkLabel,
    retryAfterSecs: 0,
    retryReason: null,
    errorMessage: null,
    failedChunkLabel: null,
    failedChunkNumber: null,
  };
}

interface ChunkMeta {
  readonly label: string;
  readonly number: number;
  readonly consecutiveRetries: number;
}

interface RetryWaitSpec {
  readonly waitSecs: number;
  readonly reason: BackfillRetryReason;
  readonly chunkLabel: string;
}

function emitFailure(
  onProgress: (update: BackfillProgressUpdate) => void,
  chunkMeta: ChunkMeta,
  errorMessage: string,
): void {
  onProgress({
    phase: 'failed',
    chunkLabel: chunkMeta.label,
    retryAfterSecs: 0,
    retryReason: null,
    errorMessage,
    failedChunkLabel: chunkMeta.label,
    failedChunkNumber: chunkMeta.number,
  });
}

async function waitRetryCountdown(
  spec: RetryWaitSpec,
  signal: AbortSignal,
  onProgress: (update: BackfillProgressUpdate) => void,
  sleep: (ms: number, signal: AbortSignal) => Promise<void>,
): Promise<void> {
  const safeSecs = Math.min(MAX_RETRY_WAIT_SECS, Math.max(1, Math.round(spec.waitSecs)));
  for (let remaining = safeSecs; remaining > 0; remaining -= 1) {
    if (signal.aborted) {
      throw new DOMException('Aborted', 'AbortError');
    }
    onProgress({
      phase: 'rate_limited',
      chunkLabel: spec.chunkLabel,
      retryAfterSecs: remaining,
      retryReason: spec.reason,
      errorMessage: null,
      failedChunkLabel: null,
      failedChunkNumber: null,
    });
    await sleep(1000, signal);
  }
}

function canAdvanceState(state: BackfillState): boolean {
  if (state.status !== 'in_progress') return false;
  if (state.backfill_cursor_date === null) return false;
  return state.backfill_cursor_date >= state.backfill_target_date;
}

function isStalledCursor(previousCursor: string, nextState: BackfillState | null): boolean {
  return (
    nextState !== null &&
    nextState.status === 'in_progress' &&
    nextState.backfill_cursor_date === previousCursor
  );
}

function resolveRetryPolicy(
  err: unknown,
): { reason: BackfillRetryReason; waitSecs: number } | null {
  if (!(err instanceof ApiProblemError)) return null;
  if (err.status === 429) {
    return { reason: 'rate_limit', waitSecs: err.retryAfterSecs ?? 30 };
  }
  if (err.status === 409) {
    return { reason: 'sync_busy', waitSecs: 3 };
  }
  return null;
}

function exhaustedRetryMessage(reason: BackfillRetryReason): string {
  return reason === 'sync_busy'
    ? 'Another sync is still running after multiple retries. Please retry this chunk shortly.'
    : 'Rate limit persisted after multiple retries. Wait a moment and retry this chunk.';
}

interface ChunkAttemptOutcome {
  readonly kind: 'ok' | 'retry' | 'aborted' | 'failed';
  readonly nextState?: BackfillState | null;
}

async function handleChunkError(
  err: unknown,
  options: BackfillLoopOptions,
  chunkMeta: ChunkMeta,
  sleepFn: (ms: number, signal: AbortSignal) => Promise<void>,
): Promise<ChunkAttemptOutcome> {
  if (options.signal.aborted || isAbortError(err)) return { kind: 'aborted' };
  const policy = resolveRetryPolicy(err);
  if (policy) {
    if (chunkMeta.consecutiveRetries >= MAX_CONSECUTIVE_RETRIES) {
      emitFailure(options.onProgress, chunkMeta, exhaustedRetryMessage(policy.reason));
      return { kind: 'failed' };
    }
    await waitRetryCountdown(
      { waitSecs: policy.waitSecs, reason: policy.reason, chunkLabel: chunkMeta.label },
      options.signal,
      options.onProgress,
      sleepFn,
    );
    return { kind: 'retry' };
  }
  emitFailure(options.onProgress, chunkMeta, formatRunnerError(err));
  return { kind: 'failed' };
}

async function refreshAfterChunk(
  options: BackfillLoopOptions,
  job: SyncJobResponse,
  previousCursor: string,
  chunkMeta: ChunkMeta,
): Promise<ChunkAttemptOutcome> {
  try {
    const nextState = await options.onChunkCompleted(job);
    if (options.signal.aborted) return { kind: 'aborted' };
    if (isStalledCursor(previousCursor, nextState)) {
      emitFailure(options.onProgress, chunkMeta, 'Sync status did not advance. Please retry.');
      return { kind: 'failed' };
    }
    return { kind: 'ok', nextState };
  } catch (err: unknown) {
    if (options.signal.aborted || isAbortError(err)) return { kind: 'aborted' };
    emitFailure(options.onProgress, chunkMeta, formatRunnerError(err));
    return { kind: 'failed' };
  }
}

async function executeChunkWithHandling(
  options: BackfillLoopOptions,
  window: BackfillChunkWindow,
  chunkMeta: ChunkMeta,
  sleepFn: (ms: number, signal: AbortSignal) => Promise<void>,
): Promise<ChunkAttemptOutcome> {
  let job: SyncJobResponse;
  try {
    job = await options.api.triggerSync({
      start_date: window.start_date,
      end_date: window.end_date,
      historical_backfill: true,
      include_fit_streams: window.include_fit_streams,
    });
  } catch (err: unknown) {
    try {
      return await handleChunkError(err, options, chunkMeta, sleepFn);
    } catch (sleepErr: unknown) {
      if (isAbortError(sleepErr) || options.signal.aborted) return { kind: 'aborted' };
      throw sleepErr;
    }
  }
  if (options.signal.aborted) return { kind: 'aborted' };
  return refreshAfterChunk(options, job, window.end_date, chunkMeta);
}

function emitTerminalUpdate(
  state: BackfillState,
  onProgress: (update: BackfillProgressUpdate) => void,
): BackfillLoopResult['outcome'] {
  if (state.status === 'completed') {
    onProgress({
      phase: 'completed',
      chunkLabel: '',
      retryAfterSecs: 0,
      retryReason: null,
      errorMessage: null,
      failedChunkLabel: null,
      failedChunkNumber: null,
    });
    return 'completed';
  }
  return 'stopped';
}

function finalizeLoopOutcome(
  current: BackfillState | null,
  chunksExecuted: number,
  options: BackfillLoopOptions,
): BackfillLoopResult {
  if (options.signal.aborted) return { outcome: 'aborted', chunksExecuted };
  if (!current) return { outcome: 'stopped', chunksExecuted };
  return { outcome: emitTerminalUpdate(current, options.onProgress), chunksExecuted };
}

interface StepContext {
  readonly todayIso: string;
  readonly consecutiveRetries: number;
  readonly sleepFn: (ms: number, signal: AbortSignal) => Promise<void>;
}

async function stepBackfillChunk(
  options: BackfillLoopOptions,
  current: BackfillState,
  ctx: StepContext,
): Promise<ChunkAttemptOutcome> {
  const cursor = current.backfill_cursor_date;
  if (!cursor) return { kind: 'ok', nextState: null };
  const window = computeNextChunkWindow(cursor, current.backfill_target_date, ctx.todayIso);
  const chunkMeta: ChunkMeta = {
    label: formatChunkWindowLabel(window.start_date, window.end_date),
    number: current.chunks_completed + 1,
    consecutiveRetries: ctx.consecutiveRetries,
  };
  options.onProgress(makeRunningProgress(chunkMeta.label));
  return executeChunkWithHandling(options, window, chunkMeta, ctx.sleepFn);
}

/**
 * Sequentially chains historical 60-day sync chunks backwards until complete,
 * paused, cancelled, aborted, or halted by an unrecoverable error.
 */
export async function runBackfillLoop(options: BackfillLoopOptions): Promise<BackfillLoopResult> {
  const sleepFn = options.sleep ?? abortableSleep;
  const todayIso = options.todayIso ?? todayIsoDate();
  let current: BackfillState | null = options.initialState;
  let chunksExecuted = 0;
  let consecutiveRetries = 0;

  while (current && canAdvanceState(current) && !options.signal.aborted) {
    const outcome = await stepBackfillChunk(options, current, {
      todayIso,
      consecutiveRetries,
      sleepFn,
    });
    if (outcome.kind === 'aborted' || outcome.kind === 'failed') {
      return { outcome: outcome.kind, chunksExecuted };
    }
    if (outcome.kind === 'retry') {
      consecutiveRetries += 1;
      continue;
    }
    consecutiveRetries = 0;
    chunksExecuted += 1;
    current = outcome.nextState ?? null;
  }

  return finalizeLoopOutcome(current, chunksExecuted, options);
}
