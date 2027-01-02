import { describe, expect, it, vi } from 'vitest';
import { ApiProblemError } from '@/lib/apiClient';
import {
  abortableSleep,
  addDaysIso,
  computeBackfillChunkCount,
  computeNextChunkWindow,
  diffDaysInclusive,
  estimateChunksForHorizon,
  formatChunkWindowLabel,
  maxIsoDate,
  runBackfillLoop,
} from './backfillRunner';
import type { BackfillProgressUpdate } from './backfillRunner';
import type { BackfillState, SyncJobResponse } from './types';

function makeBackfill(overrides: Partial<BackfillState> = {}): BackfillState {
  return {
    horizon_days: 365,
    status: 'in_progress',
    backfill_target_date: '2026-01-01',
    backfill_cursor_date: '2026-04-30',
    background_assist: true,
    chunks_completed: 0,
    chunks_total: 2,
    activities_imported: 0,
    wellness_days_imported: 0,
    earliest_synced_date: '2026-05-01',
    updated_at: '2026-12-31T10:00:00Z',
    ...overrides,
  };
}

function makeSyncJob(start: string, end: string): SyncJobResponse {
  return {
    job_id: `job-${start}`,
    trigger: 'manual',
    provider: 'garmin_personal_api',
    status: 'completed',
    started_at: '2026-12-31T10:00:00Z',
    completed_at: '2026-12-31T10:00:01Z',
    duration_ms: 1000,
    date_range: { start_date: start, end_date: end },
    counts: {
      wellness_days_upserted: 60,
      activities_upserted: 20,
      streams_parsed: 0,
      benchmarks_updated: 0,
      proposals_created: 0,
    },
    triage: null,
    warnings: [],
    error_message: null,
  };
}

describe('backfillRunner helpers', () => {
  it('performs UTC-safe date arithmetic, counts chunks, and formats labels', () => {
    expect(addDaysIso('2026-03-01', -1)).toBe('2026-02-28');
    expect(diffDaysInclusive('2026-01-01', '2026-01-10')).toBe(10);
    expect(diffDaysInclusive('2026-02-01', '2026-01-01')).toBe(0);
    expect(maxIsoDate('2026-01-01', '2026-03-01')).toBe('2026-03-01');
    expect(computeBackfillChunkCount('2026-01-01', '2026-03-01')).toBe(0);
    expect(computeBackfillChunkCount('2026-04-30', '2026-01-01')).toBe(2);
    expect(estimateChunksForHorizon(42)).toBe(1);
    expect(estimateChunksForHorizon(365)).toBe(6);
    expect(estimateChunksForHorizon(1095)).toBe(18);
    expect(estimateChunksForHorizon(1825)).toBe(30);

    expect(formatChunkWindowLabel('2025-03-01', '2025-04-29')).toBe('Mar–Apr 2025');
    expect(formatChunkWindowLabel('2025-12-01', '2026-01-29')).toBe('Dec 2025–Jan 2026');
    expect(formatChunkWindowLabel('2026-01-05', '2026-01-25')).toBe('Jan 2026');
  });

  it('computes 60-day chunk windows and enables FIT only within 30 days', () => {
    const recent = computeNextChunkWindow('2026-12-15', '2026-01-01', '2026-12-31');
    expect(recent.start_date).toBe('2026-10-17');
    expect(recent.end_date).toBe('2026-12-15');
    expect(recent.include_fit_streams).toBe(true);

    const old = computeNextChunkWindow('2026-10-16', '2026-09-01', '2026-12-31');
    expect(old.start_date).toBe('2026-09-01');
    expect(old.end_date).toBe('2026-10-16');
    expect(old.include_fit_streams).toBe(false);
  });

  it('supports abortableSleep resolution and abort cancellation', async () => {
    const controller = new AbortController();
    await abortableSleep(5, controller.signal);

    controller.abort();
    await expect(abortableSleep(50, controller.signal)).rejects.toThrow(/Aborted/);

    const midController = new AbortController();
    const promise = abortableSleep(500, midController.signal);
    midController.abort();
    await expect(promise).rejects.toThrow(/Aborted/);
  });
});

describe('runBackfillLoop', () => {
  it('chains 60-day chunks backwards until completed', async () => {
    const states: BackfillState[] = [
      makeBackfill({
        chunks_completed: 1,
        backfill_cursor_date: '2026-03-01',
        activities_imported: 20,
        wellness_days_imported: 60,
      }),
      makeBackfill({
        status: 'completed',
        chunks_completed: 2,
        backfill_cursor_date: null,
        activities_imported: 40,
        wellness_days_imported: 120,
      }),
    ];
    let step = 0;
    const triggerSync = vi.fn((req: { start_date?: string; end_date?: string }) =>
      Promise.resolve(makeSyncJob(req.start_date ?? '2026-01-01', req.end_date ?? '2026-03-01')),
    );
    const updates: BackfillProgressUpdate[] = [];
    const controller = new AbortController();

    const result = await runBackfillLoop({
      api: { triggerSync },
      initialState: makeBackfill(),
      signal: controller.signal,
      todayIso: '2026-12-31',
      onProgress: (u) => updates.push(u),
      onChunkCompleted: () => Promise.resolve(states[step++] ?? null),
    });

    expect(result).toEqual({ outcome: 'completed', chunksExecuted: 2 });
    expect(triggerSync).toHaveBeenCalledTimes(2);
    expect(triggerSync).toHaveBeenNthCalledWith(1, {
      start_date: '2026-03-02',
      end_date: '2026-04-30',
      historical_backfill: true,
      include_fit_streams: false,
    });
    expect(updates.at(-1)?.phase).toBe('completed');
  });

  it('retries the same chunk on 429 Retry-After and 409 conflict without losing progress', async () => {
    const triggerSync = vi
      .fn()
      .mockRejectedValueOnce(
        new ApiProblemError({
          status: 429,
          problemType: 'urn:switchback:problem:rate-limited',
          title: 'Too Many Requests',
          detail: 'Rate limited',
          instance: '/api/v1/sync',
          correlationId: 'c1',
          retryAfterSecs: 2,
        }),
      )
      .mockRejectedValueOnce(
        new ApiProblemError({
          status: 409,
          problemType: 'urn:switchback:problem:conflict',
          title: 'Conflict',
          detail: 'Lease held',
          instance: '/api/v1/sync',
          correlationId: 'c2',
        }),
      )
      .mockResolvedValueOnce(makeSyncJob('2026-03-02', '2026-04-30'));

    const updates: BackfillProgressUpdate[] = [];
    const sleep = vi.fn().mockResolvedValue(undefined);
    const controller = new AbortController();

    const result = await runBackfillLoop({
      api: { triggerSync },
      initialState: makeBackfill({ chunks_total: 1 }),
      signal: controller.signal,
      todayIso: '2026-12-31',
      sleep,
      onProgress: (u) => updates.push(u),
      onChunkCompleted: () =>
        Promise.resolve(makeBackfill({ status: 'completed', chunks_completed: 1 })),
    });

    expect(result).toEqual({ outcome: 'completed', chunksExecuted: 1 });
    expect(triggerSync).toHaveBeenCalledTimes(3);
    expect(
      updates.some(
        (u) =>
          u.phase === 'rate_limited' && u.retryReason === 'rate_limit' && u.retryAfterSecs === 2,
      ),
    ).toBe(true);
    expect(
      updates.some(
        (u) =>
          u.phase === 'rate_limited' && u.retryReason === 'sync_busy' && u.retryAfterSecs === 3,
      ),
    ).toBe(true);
  });

  it('caps consecutive 429/409 retries and clamps excessive Retry-After sleep', async () => {
    const rateLimited = new ApiProblemError({
      status: 429,
      problemType: 'urn:switchback:problem:rate-limited',
      title: 'Too Many Requests',
      detail: 'Rate limited',
      instance: '/api/v1/sync',
      correlationId: 'c-rl',
      retryAfterSecs: 999,
    });
    const rlTrigger = vi.fn().mockRejectedValue(rateLimited);
    const rlUpdates: BackfillProgressUpdate[] = [];
    const rlSleep = vi.fn().mockResolvedValue(undefined);

    const rlResult = await runBackfillLoop({
      api: { triggerSync: rlTrigger },
      initialState: makeBackfill({ chunks_total: 1 }),
      signal: new AbortController().signal,
      todayIso: '2026-12-31',
      sleep: rlSleep,
      onProgress: (u) => rlUpdates.push(u),
      onChunkCompleted: () => Promise.resolve(null),
    });
    expect(rlResult).toEqual({ outcome: 'failed', chunksExecuted: 0 });
    expect(rlTrigger).toHaveBeenCalledTimes(4);
    expect(rlUpdates.find((u) => u.phase === 'rate_limited')?.retryAfterSecs).toBe(120);
    expect(rlUpdates.at(-1)).toMatchObject({
      phase: 'failed',
      retryReason: null,
      failedChunkNumber: 1,
    });
    expect(rlUpdates.at(-1)?.errorMessage).toContain('Rate limit persisted');

    const conflictErr = new ApiProblemError({
      status: 409,
      problemType: 'urn:switchback:problem:conflict',
      title: 'Conflict',
      detail: 'Lease held',
      instance: '/api/v1/sync',
      correlationId: 'c-409',
    });
    const busyTrigger = vi.fn().mockRejectedValue(conflictErr);
    const busyUpdates: BackfillProgressUpdate[] = [];

    const busyResult = await runBackfillLoop({
      api: { triggerSync: busyTrigger },
      initialState: makeBackfill({ chunks_total: 1 }),
      signal: new AbortController().signal,
      todayIso: '2026-12-31',
      sleep: vi.fn().mockResolvedValue(undefined),
      onProgress: (u) => busyUpdates.push(u),
      onChunkCompleted: () => Promise.resolve(null),
    });
    expect(busyResult).toEqual({ outcome: 'failed', chunksExecuted: 0 });
    expect(busyTrigger).toHaveBeenCalledTimes(4);
    expect(busyUpdates.at(-1)?.errorMessage).toContain('Another sync is still running');
  });

  it('fails cleanly when cursor does not advance or status refresh throws without re-triggering chunk', async () => {
    const stalledTrigger = vi.fn().mockResolvedValue(makeSyncJob('2026-03-02', '2026-04-30'));
    const stalledUpdates: BackfillProgressUpdate[] = [];
    const stalled = await runBackfillLoop({
      api: { triggerSync: stalledTrigger },
      initialState: makeBackfill(),
      signal: new AbortController().signal,
      todayIso: '2026-12-31',
      onProgress: (u) => stalledUpdates.push(u),
      onChunkCompleted: () =>
        Promise.resolve(
          makeBackfill({ status: 'in_progress', backfill_cursor_date: '2026-04-30' }),
        ),
    });
    expect(stalled).toEqual({ outcome: 'failed', chunksExecuted: 0 });
    expect(stalledTrigger).toHaveBeenCalledTimes(1);
    expect(stalledUpdates.at(-1)?.errorMessage).toBe('Sync status did not advance. Please retry.');

    const refreshFailTrigger = vi.fn().mockResolvedValue(makeSyncJob('2026-03-02', '2026-04-30'));
    const refreshUpdates: BackfillProgressUpdate[] = [];
    const refreshed = await runBackfillLoop({
      api: { triggerSync: refreshFailTrigger },
      initialState: makeBackfill(),
      signal: new AbortController().signal,
      todayIso: '2026-12-31',
      onProgress: (u) => refreshUpdates.push(u),
      onChunkCompleted: () => Promise.reject(new Error('Status endpoint unreachable')),
    });
    expect(refreshed).toEqual({ outcome: 'failed', chunksExecuted: 0 });
    expect(refreshFailTrigger).toHaveBeenCalledTimes(1);
    expect(refreshUpdates.at(-1)?.errorMessage).toBe('Status endpoint unreachable');
  });

  it('stops cleanly on abort signal or reports failed chunk metadata on error', async () => {
    const controller = new AbortController();
    controller.abort();
    const aborted = await runBackfillLoop({
      api: { triggerSync: vi.fn() },
      initialState: makeBackfill(),
      signal: controller.signal,
      onProgress: vi.fn(),
      onChunkCompleted: () => Promise.resolve(null),
    });
    expect(aborted).toEqual({ outcome: 'aborted', chunksExecuted: 0 });

    const updates: BackfillProgressUpdate[] = [];
    const failed = await runBackfillLoop({
      api: {
        triggerSync: vi.fn().mockRejectedValue(
          new ApiProblemError({
            status: 500,
            problemType: 'urn:switchback:problem:internal',
            title: 'Server Error',
            detail: 'Garmin upstream error',
            instance: '/api/v1/sync',
            correlationId: 'c3',
          }),
        ),
      },
      initialState: makeBackfill(),
      signal: new AbortController().signal,
      todayIso: '2026-12-31',
      onProgress: (u) => updates.push(u),
      onChunkCompleted: () => Promise.resolve(null),
    });
    expect(failed).toEqual({ outcome: 'failed', chunksExecuted: 0 });
    expect(updates.at(-1)).toMatchObject({
      phase: 'failed',
      failedChunkNumber: 1,
      errorMessage: 'Garmin upstream error',
    });
  });

  it('returns stopped when onChunkCompleted yields null or paused state', async () => {
    const stopped = await runBackfillLoop({
      api: { triggerSync: vi.fn().mockResolvedValue(makeSyncJob('2026-03-02', '2026-04-30')) },
      initialState: makeBackfill(),
      signal: new AbortController().signal,
      todayIso: '2026-12-31',
      onProgress: vi.fn(),
      onChunkCompleted: () => Promise.resolve(null),
    });
    expect(stopped).toEqual({ outcome: 'stopped', chunksExecuted: 1 });
  });
});
