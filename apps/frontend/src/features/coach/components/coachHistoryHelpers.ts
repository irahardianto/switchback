import type { BackfillState, HistoryCoverage, SyncStatusResponse } from '@/features/dashboard';
import { formatDateLong } from '@/features/settings';
import { todayIsoDate } from '@/lib/format';

/** Default Coach quick-prompt chips for athletes with less than 2 years synced. */
export const DEFAULT_QUICK_PROMPTS: readonly string[] = [
  'Why is my HRV dipping?',
  "Swap today's threshold for easy Z2",
  'Glute activation cues before running',
  'Adjust this week for travel',
];

/** Multi-year quick prompt promoted to slot #1 once `years_covered.length >= 2`. */
export const MULTI_YEAR_QUICK_PROMPT = 'Compare my fitness & volume vs last year';

const MS_PER_DAY = 86_400_000;

/** View model driving `CoachHistoryChip.vue`. */
export interface CoachHistoryChipModel {
  readonly prefix: string;
  readonly metricSpan: string | null;
  readonly activitiesText: string | null;
  readonly statusText: string | null;
  readonly actionLabel: string | null;
  readonly ariaLabel: string | null;
  readonly tooltip: string;
  readonly isImporting: boolean;
}

/** Returns the 4 quick-prompt chips tailored to synced history depth. */
export function buildCoachQuickPrompts(yearsCoveredCount: number): readonly string[] {
  if (yearsCoveredCount >= 2) {
    return [
      MULTI_YEAR_QUICK_PROMPT,
      'Why is my HRV dipping?',
      "Swap today's threshold for easy Z2",
      'Adjust this week for travel',
    ];
  }
  return DEFAULT_QUICK_PROMPTS;
}

function parseUtcDate(isoDate: string): Date | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(isoDate)) return null;
  const [y = 0, m = 0, d = 0] = isoDate.split('-').map((part) => Number.parseInt(part, 10));
  const dt = new Date(Date.UTC(y, m - 1, d));
  return Number.isNaN(dt.getTime()) ? null : dt;
}

function resolveSpanDays(earliest: string | null, latest: string): number {
  if (!earliest) return 0;
  const start = parseUtcDate(earliest);
  const end = parseUtcDate(latest);
  if (!start || !end) return 0;
  const diff = Math.floor((end.getTime() - start.getTime()) / MS_PER_DAY);
  return diff >= 0 ? diff + 1 : 0;
}

function resolveEarliest(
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

function formatSpanToken(days: number): string {
  if (days >= 365) {
    return `${Math.max(1, Math.round(days / 365))}y synced`;
  }
  return `${days}d synced`;
}

function formatProviderLabel(syncStatus: SyncStatusResponse | null): string {
  if (!syncStatus?.provider_connected) return 'Provider not connected';
  return syncStatus.provider_mode === 'mock' ? 'Garmin (Mock)' : 'Garmin Connect';
}

function buildTooltip(
  earliest: string | null,
  latest: string,
  wellnessDays: number,
  syncStatus: SyncStatusResponse | null,
): string {
  const provider = formatProviderLabel(syncStatus);
  if (!earliest) return `No synced data yet · ${provider}`;
  return `${formatDateLong(earliest)} – ${formatDateLong(latest)} · ${wellnessDays} wellness days · ${provider}`;
}

function buildActiveBackfillChip(
  backfill: BackfillState,
  days: number,
  tooltip: string,
): CoachHistoryChipModel | null {
  if (backfill.status === 'in_progress') {
    const progress = `${backfill.chunks_completed}/${backfill.chunks_total}`;
    return {
      prefix: 'History:',
      metricSpan: days > 0 ? formatSpanToken(days) : 'Syncing',
      activitiesText: null,
      statusText: `Importing ${progress}`,
      actionLabel: 'View',
      ariaLabel: `View historical import progress (${progress}) in Settings`,
      tooltip,
      isImporting: true,
    };
  }
  if (backfill.status === 'paused') {
    return {
      prefix: 'History:',
      metricSpan: days > 0 ? formatSpanToken(days) : '42d synced',
      activitiesText: null,
      statusText: 'Import paused',
      actionLabel: 'Resume',
      ariaLabel: 'Resume paused historical import in Settings',
      tooltip,
      isImporting: false,
    };
  }
  return null;
}

function buildStaticCoverageChip(
  days: number,
  activities: number,
  tooltip: string,
): CoachHistoryChipModel {
  if (days === 0 && activities === 0) {
    return {
      prefix: 'No history synced yet',
      metricSpan: null,
      activitiesText: null,
      statusText: null,
      actionLabel: 'Connect',
      ariaLabel: 'Connect Garmin history in Settings',
      tooltip,
      isImporting: false,
    };
  }
  const hasFullYear = days >= 365;
  return {
    prefix: 'History:',
    metricSpan: formatSpanToken(days),
    activitiesText: `${activities} activities`,
    statusText: null,
    actionLabel: hasFullYear ? null : 'Expand',
    ariaLabel: hasFullYear ? null : 'Expand synced training history in Settings',
    tooltip,
    isImporting: false,
  };
}

/** Builds the single-line `CoachHistoryChip` display model from coverage and backfill state. */
export function buildCoachHistoryChipModel(
  coverage: HistoryCoverage | null,
  backfill: BackfillState | null,
  syncStatus: SyncStatusResponse | null,
): CoachHistoryChipModel {
  const latest = syncStatus?.last_synced_date ?? todayIsoDate();
  const earliest = resolveEarliest(coverage, backfill);
  const days = resolveSpanDays(earliest, latest);
  const activities = coverage?.total_activities ?? backfill?.activities_imported ?? 0;
  const wellnessDays = coverage?.total_wellness_days ?? backfill?.wellness_days_imported ?? 0;
  const tooltip = buildTooltip(earliest, latest, wellnessDays, syncStatus);

  const activeChip = backfill ? buildActiveBackfillChip(backfill, days, tooltip) : null;
  if (activeChip) return activeChip;
  return buildStaticCoverageChip(days, activities, tooltip);
}
