import { describe, expect, it } from 'vitest';
import type { BackfillRunSnapshot, BackfillState, HistoryCoverage } from '@/features/dashboard';
import {
  HORIZON_OPTIONS,
  buildBackfillAnnouncement,
  computeCoveredDays,
  computeProgressPercent,
  computeProgressScale,
  formatChunkPreviewText,
  formatCoverageRangeLabel,
  formatDateLong,
  formatHorizonLabel,
  formatHorizonSpanLabel,
  formatRemainingEstimate,
  isHorizonAlreadyCovered,
  resolveBackfillPanelMode,
  resolveEarliestDate,
} from './dataSyncHelpers';

const BASE_RUN: BackfillRunSnapshot = {
  phase: 'idle',
  currentChunkLabel: '',
  retryAfterSecs: 0,
  retryReason: null,
  errorMessage: null,
  failedChunkLabel: null,
  failedChunkNumber: null,
  completionDismissed: false,
};

function makeBackfill(overrides: Partial<BackfillState> = {}): BackfillState {
  return {
    horizon_days: 1095,
    status: 'in_progress',
    backfill_target_date: '2024-01-01',
    backfill_cursor_date: '2025-04-30',
    background_assist: true,
    chunks_completed: 6,
    chunks_total: 18,
    activities_imported: 412,
    wellness_days_imported: 780,
    earliest_synced_date: '2025-05-01',
    updated_at: '2027-01-02T00:00:00Z',
    ...overrides,
  };
}

describe('dataSyncHelpers', () => {
  it('formats dates, coverage ranges, horizon spans, and chunk previews', () => {
    expect(HORIZON_OPTIONS).toHaveLength(5);
    expect(formatDateLong('2027-01-02')).toBe('Jan 2, 2027');
    expect(formatDateLong('invalid')).toBe('—');
    expect(formatDateLong(null)).toBe('—');
    expect(formatCoverageRangeLabel(null, null)).toBe('No data yet');
    expect(formatCoverageRangeLabel('2024-01-01', '2027-01-02')).toBe('Jan 1, 2024 – Jan 2, 2027');
    expect(formatHorizonSpanLabel(42, '2027-01-02')).toContain('2027');
    expect(formatHorizonLabel(1095)).toBe('3 Years');
    expect(formatChunkPreviewText(42)).toBe('1 chunk');
    expect(formatChunkPreviewText(1095)).toBe('18 chunks (60d each)');
  });

  it('computes earliest date, covered days, horizon coverage, and clamped progress', () => {
    const coverage: HistoryCoverage = {
      earliest_activity_date: '2026-11-21',
      earliest_wellness_date: '2026-11-20',
      total_activities: 18,
      total_wellness_days: 42,
      years_covered: [2026],
    };
    expect(resolveEarliestDate(coverage, null)).toBe('2026-11-20');
    expect(resolveEarliestDate(null, makeBackfill())).toBe('2025-05-01');
    expect(resolveEarliestDate(null, null)).toBeNull();

    expect(computeCoveredDays('2026-11-20', '2026-12-31')).toBe(42);
    expect(computeCoveredDays(null, '2026-12-31')).toBe(0);
    expect(isHorizonAlreadyCovered(42, '2026-11-20', '2026-12-31')).toBe(true);
    expect(isHorizonAlreadyCovered(90, '2026-11-20', '2026-12-31')).toBe(false);

    expect(computeProgressPercent(0, 0)).toBe(0);
    expect(computeProgressPercent(6, 18)).toBe(33);
    expect(computeProgressPercent(25, 18)).toBe(100);
    expect(computeProgressScale(9, 18)).toBe(0.5);
    expect(formatRemainingEstimate(6, 18)).toBe('~2 min left');
    expect(formatRemainingEstimate(16, 18)).toBe('~20 sec left');
    expect(formatRemainingEstimate(18, 18)).toBe('Finishing…');
  });

  it('resolves panel mode and discrete screen-reader milestone announcements', () => {
    expect(resolveBackfillPanelMode(null, BASE_RUN)).toBe('hidden');
    expect(resolveBackfillPanelMode(makeBackfill(), BASE_RUN)).toBe('interrupted');
    expect(resolveBackfillPanelMode(makeBackfill(), { ...BASE_RUN, phase: 'running' })).toBe(
      'running',
    );
    expect(resolveBackfillPanelMode(makeBackfill(), { ...BASE_RUN, phase: 'rate_limited' })).toBe(
      'rate_limited',
    );
    expect(resolveBackfillPanelMode(makeBackfill(), { ...BASE_RUN, phase: 'failed' })).toBe(
      'failed',
    );
    expect(resolveBackfillPanelMode(makeBackfill({ status: 'paused' }), BASE_RUN)).toBe('paused');
    expect(resolveBackfillPanelMode(makeBackfill({ status: 'completed' }), BASE_RUN)).toBe(
      'completed',
    );
    expect(
      resolveBackfillPanelMode(makeBackfill({ status: 'completed' }), {
        ...BASE_RUN,
        completionDismissed: true,
      }),
    ).toBe('hidden');

    const bf = makeBackfill();
    expect(
      buildBackfillAnnouncement('running', bf, { ...BASE_RUN, currentChunkLabel: 'Mar–Apr 2025' }),
    ).toContain('chunk 7 of 18: Mar–Apr 2025');
    expect(buildBackfillAnnouncement('interrupted', bf, BASE_RUN)).toContain('Resume in this tab');
    expect(
      buildBackfillAnnouncement('rate_limited', bf, { ...BASE_RUN, retryReason: 'rate_limit' }),
    ).toContain('Rate limit reached');
    expect(
      buildBackfillAnnouncement('rate_limited', bf, { ...BASE_RUN, retryReason: 'sync_busy' }),
    ).toContain('Another sync is currently running');
    expect(buildBackfillAnnouncement('paused', bf, BASE_RUN)).toContain('Import paused');
    expect(buildBackfillAnnouncement('completed', bf, BASE_RUN)).toContain('412 activities');
    expect(
      buildBackfillAnnouncement('failed', bf, { ...BASE_RUN, failedChunkNumber: 7 }),
    ).toContain('chunk 7');
    expect(buildBackfillAnnouncement('hidden', null, BASE_RUN)).toBe('');
  });
});
