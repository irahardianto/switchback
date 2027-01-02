import { estimateChunksForHorizon } from '@/features/dashboard';
import type {
  BackfillHorizon,
  BackfillRunSnapshot,
  BackfillState,
  HistoryCoverage,
} from '@/features/dashboard';
import { todayIsoDate } from '@/lib/format';

const DATE_LONG_FMT = new Intl.DateTimeFormat('en-US', {
  month: 'short',
  day: 'numeric',
  year: 'numeric',
  timeZone: 'UTC',
});

const MONTH_YEAR_FMT = new Intl.DateTimeFormat('en-US', {
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
});

const MS_PER_DAY = 86_400_000;

/** Metadata describing one historical lookback preset in `HorizonPicker`. */
export interface HorizonOptionMeta {
  readonly days: BackfillHorizon;
  readonly label: string;
  readonly approxDuration: string;
  readonly unlocks: string;
  readonly isDefault: boolean;
}

/** Ordered lookback horizon options shown in Settings → Data & Sync. */
export const HORIZON_OPTIONS: readonly HorizonOptionMeta[] = [
  {
    days: 42,
    label: '42d Default',
    approxDuration: '~10 sec',
    unlocks: 'Daily readiness, 30d HRV/RHR baselines, and acute/chronic load (CTL/ATL/TSB).',
    isDefault: true,
  },
  {
    days: 90,
    label: '90 Days',
    approxDuration: '~20 sec',
    unlocks: 'Quarter trends plus Month-over-Month (MoM) load and recovery deltas.',
    isDefault: false,
  },
  {
    days: 365,
    label: '1 Year',
    approxDuration: '~1 min',
    unlocks: 'Full seasonal baseline and your first Year-over-Year (YoY) comparison.',
    isDefault: false,
  },
  {
    days: 1095,
    label: '3 Years',
    approxDuration: '~3 min',
    unlocks: 'Multi-year progression, YoY benchmark tracking, and deeper AI Coach context.',
    isDefault: false,
  },
  {
    days: 1825,
    label: '5 Years',
    approxDuration: '~5 min',
    unlocks: 'Long-term athletic arc across multiple seasons and race cycles.',
    isDefault: false,
  },
];

/** Visual mode resolved for `BackfillProgressPanel`. */
export type BackfillPanelMode =
  'hidden' | 'running' | 'interrupted' | 'rate_limited' | 'paused' | 'completed' | 'failed';

function parseIsoUtc(isoDate: string): Date | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(isoDate)) return null;
  const [y = 0, m = 0, d = 0] = isoDate.split('-').map((part) => Number.parseInt(part, 10));
  const date = new Date(Date.UTC(y, m - 1, d));
  return Number.isNaN(date.getTime()) ? null : date;
}

/** Formats a single `YYYY-MM-DD` date into `"Jan 2, 2027"`. */
export function formatDateLong(isoDate: string | null | undefined): string {
  if (!isoDate) return '—';
  const date = parseIsoUtc(isoDate);
  return date ? DATE_LONG_FMT.format(date) : '—';
}

/** Formats a coverage range as `"Jan 1, 2024 – Jan 2, 2027"` or `"No data yet"`. */
export function formatCoverageRangeLabel(
  earliest: string | null | undefined,
  latest: string | null | undefined,
): string {
  if (!earliest) return 'No data yet';
  const startLabel = formatDateLong(earliest);
  const endLabel = formatDateLong(latest ?? todayIsoDate());
  return `${startLabel} – ${endLabel}`;
}

/** Formats the approximate horizon preview span (`"Jan 2024 – Jan 2027"`). */
export function formatHorizonSpanLabel(
  days: BackfillHorizon,
  anchorIso: string = todayIsoDate(),
): string {
  const end = parseIsoUtc(anchorIso) ?? new Date();
  const start = new Date(end.getTime() - (days - 1) * MS_PER_DAY);
  return `${MONTH_YEAR_FMT.format(start)} – ${MONTH_YEAR_FMT.format(end)}`;
}

/** Returns earliest available synced date from coverage metadata or backfill state. */
export function resolveEarliestDate(
  coverage: HistoryCoverage | null,
  backfill: BackfillState | null,
): string | null {
  const candidates = [
    coverage?.earliest_activity_date ?? null,
    coverage?.earliest_wellness_date ?? null,
    backfill?.earliest_synced_date ?? null,
  ].filter((value): value is string => value !== null);
  if (candidates.length === 0) return null;
  return candidates.reduce((min, cur) => (cur < min ? cur : min));
}

/** Computes whole covered calendar days between earliest date and `latestIso`. */
export function computeCoveredDays(
  earliestIso: string | null,
  latestIso: string = todayIsoDate(),
): number {
  if (!earliestIso) return 0;
  const start = parseIsoUtc(earliestIso);
  const end = parseIsoUtc(latestIso);
  if (!start || !end) return 0;
  const diff = Math.floor((end.getTime() - start.getTime()) / MS_PER_DAY);
  return diff >= 0 ? diff + 1 : 0;
}

/** Returns true when synced coverage already meets or exceeds the selected horizon. */
export function isHorizonAlreadyCovered(
  horizonDays: BackfillHorizon,
  earliestIso: string | null,
  latestIso: string = todayIsoDate(),
): boolean {
  if (!earliestIso) return false;
  return computeCoveredDays(earliestIso, latestIso) >= horizonDays;
}

/** Returns a clamped 0..100 integer progress percentage. */
export function computeProgressPercent(done: number, total: number): number {
  if (total <= 0) return 0;
  const raw = Math.round((done / total) * 100);
  return Math.min(100, Math.max(0, raw));
}

/** Returns a `0..1` scaleX ratio for GPU-composited progress bars. */
export function computeProgressScale(done: number, total: number): number {
  return computeProgressPercent(done, total) / 100;
}

/** Returns user-friendly horizon label (`"3 Years"`) for a preset day count. */
export function formatHorizonLabel(days: BackfillHorizon): string {
  return HORIZON_OPTIONS.find((opt) => opt.days === days)?.label ?? `${days} Days`;
}

/** Returns chunk-count display copy (`"1 chunk"` vs `"18 chunks (60d each)"`). */
export function formatChunkPreviewText(days: BackfillHorizon): string {
  const count = estimateChunksForHorizon(days);
  if (count === 1) return '1 chunk';
  return `${count} chunks (60d each)`;
}

const TRANSIENT_PANEL_MODES: Partial<Record<BackfillRunSnapshot['phase'], BackfillPanelMode>> = {
  rate_limited: 'rate_limited',
  failed: 'failed',
  running: 'running',
};

function resolvePersistedPanelMode(
  backfill: BackfillState,
  runState: BackfillRunSnapshot,
): BackfillPanelMode {
  if (backfill.status === 'paused') return 'paused';
  if (backfill.status === 'in_progress') {
    return runState.phase === 'idle' ? 'interrupted' : 'running';
  }
  if (backfill.status === 'completed' && !runState.completionDismissed) return 'completed';
  return 'hidden';
}

/** Single-source resolution of which progress panel state to render. */
export function resolveBackfillPanelMode(
  backfill: BackfillState | null,
  runState: BackfillRunSnapshot,
): BackfillPanelMode {
  const transient = TRANSIENT_PANEL_MODES[runState.phase];
  if (transient) return transient;
  return backfill ? resolvePersistedPanelMode(backfill, runState) : 'hidden';
}

const ANNOUNCEMENT_BUILDERS: Record<
  BackfillPanelMode,
  (bf: BackfillState, run: BackfillRunSnapshot) => string
> = {
  hidden: () => '',
  running: (bf, run) => {
    const label = run.currentChunkLabel ? `: ${run.currentChunkLabel}` : '';
    return `Importing chunk ${bf.chunks_completed + 1} of ${bf.chunks_total}${label}`;
  },
  interrupted: (bf) =>
    `Import in progress at ${bf.chunks_completed} of ${bf.chunks_total} chunks completed. Resume in this tab or let scheduled sync continue in background.`,
  rate_limited: (bf, run) =>
    run.retryReason === 'sync_busy'
      ? `Another sync is currently running. Retrying chunk ${bf.chunks_completed + 1} of ${bf.chunks_total}. Progress is saved.`
      : `Rate limit reached on chunk ${bf.chunks_completed + 1} of ${bf.chunks_total}. Progress is saved.`,
  paused: (bf) => `Import paused at ${bf.chunks_completed} of ${bf.chunks_total} chunks completed.`,
  completed: (bf) => `Historical import complete: ${bf.activities_imported} activities synced.`,
  failed: (bf, run) =>
    `Import paused due to an error on chunk ${run.failedChunkNumber ?? bf.chunks_completed + 1}.`,
};

/** Returns discrete screen-reader milestone announcement (never ticking seconds). */
export function buildBackfillAnnouncement(
  mode: BackfillPanelMode,
  backfill: BackfillState | null,
  runState: BackfillRunSnapshot,
): string {
  return backfill ? ANNOUNCEMENT_BUILDERS[mode](backfill, runState) : '';
}

/** Estimates remaining duration string for an active backfill job. */
export function formatRemainingEstimate(done: number, total: number): string {
  const remainingChunks = Math.max(0, total - done);
  if (remainingChunks === 0) return 'Finishing…';
  const secs = remainingChunks * 10;
  if (secs < 60) return `~${secs} sec left`;
  return `~${Math.ceil(secs / 60)} min left`;
}
