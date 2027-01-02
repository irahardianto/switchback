import { formatSwimPace } from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import type { UiDeltaDirection, UiDeltaTone } from './types';
import type {
  AnnualSortColumn,
  HistoryCoverage,
  MetricDelta,
  PeriodSnapshot,
  TrainingComparisonsResponse,
} from './comparisonsTypes';
import {
  computeCoverageDays,
  convertDistanceValue,
  convertElevationValue,
  formatDeltaPercent,
  formatGroupedDistance,
  formatGroupedElevation,
  formatHoursNumeric,
  formatMonthYearLabel,
  formatNoBaselineText,
  formatSignedValue,
  formatSleepSeconds,
  resolveDeltaPolarity,
} from './comparisonsFormatting';
import type { DeltaPolarityKind } from './comparisonsFormatting';

/** Single MoM or YoY comparison strip row inside `ComparisonMetricCard.vue`. */
export interface ComparisonDeltaRow {
  readonly prefix: 'MoM' | 'YoY';
  readonly text: string;
  readonly baselineLabel: string;
  readonly direction: UiDeltaDirection;
  readonly tone: UiDeltaTone;
  readonly missing: boolean;
}

/** View-model contract for one card in the 6-card MoM & YoY comparison KPI grid. */
export interface ComparisonCardViewModel {
  readonly id: string;
  readonly label: string;
  readonly value: string;
  readonly unit?: string | undefined;
  readonly secondary?: string | undefined;
  readonly deltas: readonly ComparisonDeltaRow[];
}

/** View-model contract for a row inside `AnnualComparisonTable.vue`. */
export interface AnnualTableRow {
  readonly year: number;
  readonly label: string;
  readonly isYtd: boolean;
  readonly sessions: number;
  readonly hoursNumeric: number;
  readonly hoursText: string;
  readonly distanceNumeric: number;
  readonly distanceText: string;
  readonly elevationNumeric: number;
  readonly elevationText: string;
  readonly totalTss: number;
  readonly totalTssText: string;
  readonly avgCtl: number | null;
  readonly avgCtlText: string;
  readonly avgHrv: number | null;
  readonly avgHrvText: string;
  readonly vdotText: string;
  readonly ftpText: string;
  readonly cssText: string;
  readonly benchmarksSrLabel: string;
}

/** View-model controlling the non-blocking `HistoryUnlockCard.vue` prompt. */
export interface HistoryUnlockViewModel {
  readonly show: boolean;
  readonly bucket: 'lt90' | 'lt365' | null;
  readonly title: string;
  readonly body: string;
  readonly ctaLabel: string;
}

function buildDeltaRow(
  prefix: 'MoM' | 'YoY',
  baselineLabel: string,
  delta: MetricDelta,
  kind: DeltaPolarityKind,
  formatter: (d: MetricDelta) => string | null,
): ComparisonDeltaRow {
  const formatted = formatter(delta);
  if (!formatted) {
    return {
      prefix,
      text: formatNoBaselineText(baselineLabel),
      baselineLabel,
      direction: 'flat',
      tone: 'neutral',
      missing: true,
    };
  }
  const appearance = resolveDeltaPolarity(kind, delta);
  return {
    prefix,
    text: formatted,
    baselineLabel,
    direction: appearance.direction,
    tone: appearance.tone,
    missing: false,
  };
}

function formatHoursDelta(delta: MetricDelta): string | null {
  if (delta.abs === null || !Number.isFinite(delta.abs)) {
    return null;
  }
  return formatSignedValue(delta.abs / 3600, 1, 'h');
}

function formatMinutesDelta(delta: MetricDelta): string | null {
  if (delta.abs === null || !Number.isFinite(delta.abs)) {
    return null;
  }
  return formatSignedValue(Math.round(delta.abs / 60), 0, 'm');
}

function formatRoundedDelta(suffix: string): (d: MetricDelta) => string | null {
  return (delta) =>
    delta.abs !== null && Number.isFinite(delta.abs)
      ? formatSignedValue(delta.abs, 0, suffix)
      : null;
}

function formatDecimalDelta(decimals: number, suffix: string): (d: MetricDelta) => string | null {
  return (delta) =>
    delta.abs !== null && Number.isFinite(delta.abs)
      ? formatSignedValue(delta.abs, decimals, suffix)
      : null;
}

function buildLoadAndVolumeCards(
  report: TrainingComparisonsResponse,
  units: UnitSystem,
  prevLabel: string,
  yoyLabel: string,
): ComparisonCardViewModel[] {
  const { current, vs_previous_month: vsMom, vs_prior_year_month: vsYoy } = report.mom;
  const ctlText =
    current.load.avg_ctl !== null ? `CTL ${current.load.avg_ctl.toFixed(1)}` : undefined;
  return [
    {
      id: 'load',
      label: 'Total Load & CTL',
      value: Math.round(current.load.total_tss).toLocaleString('en-US'),
      unit: 'TSS',
      secondary: ctlText,
      deltas: [
        buildDeltaRow('MoM', prevLabel, vsMom.total_tss, 'load', formatDeltaPercent),
        buildDeltaRow('YoY', yoyLabel, vsYoy.total_tss, 'load', formatDeltaPercent),
      ],
    },
    {
      id: 'volume',
      label: 'Total Volume',
      value: formatHoursNumeric(current.total_duration_sec),
      unit: 'hrs',
      secondary: formatGroupedDistance(current.total_distance_m, units),
      deltas: [
        buildDeltaRow('MoM', prevLabel, vsMom.duration_sec, 'neutral', formatHoursDelta),
        buildDeltaRow('YoY', yoyLabel, vsYoy.duration_sec, 'neutral', formatHoursDelta),
      ],
    },
  ];
}

function buildRecoveryCards(
  report: TrainingComparisonsResponse,
  prevLabel: string,
  yoyLabel: string,
): ComparisonCardViewModel[] {
  const { current, vs_previous_month: vsMom, vs_prior_year_month: vsYoy } = report.mom;
  const hrvValue =
    current.wellness.avg_hrv_ms !== null ? `${Math.round(current.wellness.avg_hrv_ms)}` : '—';
  const rhrText =
    current.wellness.avg_rhr_bpm !== null
      ? `RHR ${Math.round(current.wellness.avg_rhr_bpm)} bpm`
      : undefined;
  const sleepScore =
    current.wellness.avg_sleep_score !== null
      ? `Score ${Math.round(current.wellness.avg_sleep_score)}`
      : undefined;

  return [
    {
      id: 'recovery',
      label: 'Recovery (HRV & RHR)',
      value: hrvValue,
      unit: hrvValue === '—' ? undefined : 'ms',
      secondary: rhrText,
      deltas: [
        buildDeltaRow('MoM', prevLabel, vsMom.avg_hrv_ms, 'hrv', formatRoundedDelta(' ms')),
        buildDeltaRow('YoY', yoyLabel, vsYoy.avg_hrv_ms, 'hrv', formatRoundedDelta(' ms')),
        buildDeltaRow(
          'MoM',
          `${prevLabel} RHR`,
          vsMom.avg_rhr_bpm,
          'rhr',
          formatRoundedDelta(' bpm'),
        ),
        buildDeltaRow(
          'YoY',
          `${yoyLabel} RHR`,
          vsYoy.avg_rhr_bpm,
          'rhr',
          formatRoundedDelta(' bpm'),
        ),
      ],
    },
    {
      id: 'sleep',
      label: 'Sleep Duration',
      value: formatSleepSeconds(current.wellness.avg_sleep_sec),
      unit: current.wellness.avg_sleep_sec !== null ? '/ night' : undefined,
      secondary: sleepScore,
      deltas: [
        buildDeltaRow('MoM', prevLabel, vsMom.avg_sleep_sec, 'sleep', formatMinutesDelta),
        buildDeltaRow('YoY', yoyLabel, vsYoy.avg_sleep_sec, 'sleep', formatMinutesDelta),
      ],
    },
  ];
}

function formatCssDelta(delta: MetricDelta): string | null {
  if (delta.abs === null || !Number.isFinite(delta.abs)) {
    return null;
  }
  return formatSignedValue(delta.abs, 1, 's/100m');
}

function buildFitnessAndBenchmarkCards(
  report: TrainingComparisonsResponse,
  prevLabel: string,
  yoyLabel: string,
): ComparisonCardViewModel[] {
  const { current, vs_previous_month: vsMom, vs_prior_year_month: vsYoy } = report.mom;
  const vo2Run = current.wellness.avg_vo2_max_running;
  const vo2Bike = current.wellness.avg_vo2_max_cycling;
  const primaryVo2 = vo2Run ?? vo2Bike;
  const vo2Secondary =
    vo2Run !== null && vo2Bike !== null ? `Bike ${vo2Bike.toFixed(1)}` : undefined;
  const vo2Mom = vo2Run !== null ? vsMom.avg_vo2_max_running : vsMom.avg_vo2_max_cycling;
  const vo2Yoy = vo2Run !== null ? vsYoy.avg_vo2_max_running : vsYoy.avg_vo2_max_cycling;

  const { best_vdot: vdot, best_ftp_watts: ftp, best_css_sec_per_100m: css } = current.benchmarks;
  const benchParts = [
    vdot !== null ? `VDOT ${vdot.toFixed(1)}` : 'VDOT —',
    ftp !== null ? `FTP ${Math.round(ftp)}W` : 'FTP —',
  ];

  return [
    {
      id: 'vo2',
      label: 'VO2 Max',
      value: primaryVo2 !== null ? primaryVo2.toFixed(1) : '—',
      unit: primaryVo2 !== null ? 'mL/kg/min' : undefined,
      secondary: vo2Secondary,
      deltas: [
        buildDeltaRow('MoM', prevLabel, vo2Mom, 'higher_better', formatDecimalDelta(1, '')),
        buildDeltaRow('YoY', yoyLabel, vo2Yoy, 'higher_better', formatDecimalDelta(1, '')),
      ],
    },
    {
      id: 'benchmarks',
      label: 'Benchmark Progression',
      value: benchParts.join(' · '),
      secondary: css !== null ? `CSS ${formatSwimPace(css)}` : 'CSS —',
      deltas: [
        buildDeltaRow(
          'YoY',
          `${yoyLabel} VDOT`,
          vsYoy.best_vdot,
          'higher_better',
          formatDecimalDelta(1, ''),
        ),
        buildDeltaRow(
          'YoY',
          `${yoyLabel} FTP`,
          vsYoy.best_ftp_watts,
          'higher_better',
          formatRoundedDelta('W'),
        ),
        buildDeltaRow(
          'YoY',
          `${yoyLabel} CSS`,
          vsYoy.best_css_sec_per_100m,
          'lower_better',
          formatCssDelta,
        ),
      ],
    },
  ];
}

/** Builds the 6-card MoM & YoY KPI view model strictly from `TrainingComparisonsResponse`. */
export function buildComparisonCards(
  report: TrainingComparisonsResponse,
  units: UnitSystem,
): ComparisonCardViewModel[] {
  const prevLabel = formatMonthYearLabel(report.mom.previous_month.start_date);
  const yoyLabel = formatMonthYearLabel(report.mom.prior_year_month.start_date);
  return [
    ...buildLoadAndVolumeCards(report, units, prevLabel, yoyLabel),
    ...buildRecoveryCards(report, prevLabel, yoyLabel),
    ...buildFitnessAndBenchmarkCards(report, prevLabel, yoyLabel),
  ];
}

function parseSnapshotYear(snapshot: PeriodSnapshot): number {
  const parsed = Number.parseInt(snapshot.start_date.slice(0, 4), 10);
  return Number.isFinite(parsed) ? parsed : 0;
}

/** Builds screen-reader label describing a year's best VDOT, FTP, and CSS benchmarks. */
export function formatBenchmarksSrLabel(snapshot: PeriodSnapshot): string {
  const vdot =
    snapshot.benchmarks.best_vdot !== null
      ? `VDOT ${snapshot.benchmarks.best_vdot.toFixed(1)}`
      : 'VDOT unavailable';
  const ftp =
    snapshot.benchmarks.best_ftp_watts !== null
      ? `FTP ${Math.round(snapshot.benchmarks.best_ftp_watts)} watts`
      : 'FTP unavailable';
  const css =
    snapshot.benchmarks.best_css_sec_per_100m !== null
      ? `CSS ${formatSwimPace(snapshot.benchmarks.best_css_sec_per_100m)}`
      : 'CSS unavailable';
  return `${vdot}, ${ftp}, ${css}`;
}

/** Maps `calendar_years` snapshots into sortable desktop table and mobile card rows. */
export function buildAnnualTableRows(
  report: TrainingComparisonsResponse,
  units: UnitSystem,
): AnnualTableRow[] {
  const currentYear = Number.parseInt(report.as_of_date.slice(0, 4), 10);
  return report.calendar_years.map((snapshot) => {
    const year = parseSnapshotYear(snapshot);
    const isYtd = year === currentYear;
    const hoursNumeric = snapshot.total_duration_sec / 3600;
    return {
      year,
      label: String(year),
      isYtd,
      sessions: snapshot.total_sessions,
      hoursNumeric,
      hoursText: `${hoursNumeric.toFixed(1)} h`,
      distanceNumeric: convertDistanceValue(snapshot.total_distance_m, units),
      distanceText: formatGroupedDistance(snapshot.total_distance_m, units),
      elevationNumeric: convertElevationValue(snapshot.total_elevation_gain_m, units),
      elevationText: formatGroupedElevation(snapshot.total_elevation_gain_m, units),
      totalTss: snapshot.load.total_tss,
      totalTssText: Math.round(snapshot.load.total_tss).toLocaleString('en-US'),
      avgCtl: snapshot.load.avg_ctl,
      avgCtlText: snapshot.load.avg_ctl !== null ? snapshot.load.avg_ctl.toFixed(1) : '—',
      avgHrv: snapshot.wellness.avg_hrv_ms,
      avgHrvText:
        snapshot.wellness.avg_hrv_ms !== null
          ? `${Math.round(snapshot.wellness.avg_hrv_ms)} ms`
          : '—',
      vdotText:
        snapshot.benchmarks.best_vdot !== null ? snapshot.benchmarks.best_vdot.toFixed(1) : '—',
      ftpText:
        snapshot.benchmarks.best_ftp_watts !== null
          ? `${Math.round(snapshot.benchmarks.best_ftp_watts)}W`
          : '—',
      cssText:
        snapshot.benchmarks.best_css_sec_per_100m !== null
          ? formatSwimPace(snapshot.benchmarks.best_css_sec_per_100m).replace(' /100m', '')
          : '—',
      benchmarksSrLabel: formatBenchmarksSrLabel(snapshot),
    };
  });
}

const ANNUAL_SORT_ACCESSORS: Record<AnnualSortColumn, (row: AnnualTableRow) => number> = {
  year: (row) => row.year,
  sessions: (row) => row.sessions,
  hours: (row) => row.hoursNumeric,
  distance: (row) => row.distanceNumeric,
  elevation: (row) => row.elevationNumeric,
  tss: (row) => row.totalTss,
  avg_ctl: (row) => row.avgCtl ?? -1,
  avg_hrv: (row) => row.avgHrv ?? -1,
};

function readAnnualSortValue(row: AnnualTableRow, column: AnnualSortColumn): number {
  return ANNUAL_SORT_ACCESSORS[column](row);
}

/** Immutably sorts annual summary rows by column and direction. */
export function sortAnnualRows(
  rows: readonly AnnualTableRow[],
  column: AnnualSortColumn,
  direction: 'asc' | 'desc',
): AnnualTableRow[] {
  const multiplier = direction === 'asc' ? 1 : -1;
  return rows.toSorted(
    (a, b) => (readAnnualSortValue(a, column) - readAnnualSortValue(b, column)) * multiplier,
  );
}

/** Resolves whether `HistoryUnlockCard` should show and which copy/bucket applies. */
export function resolveHistoryUnlockState(
  coverage: HistoryCoverage,
  asOfDate: string,
): HistoryUnlockViewModel {
  const coverageDays = computeCoverageDays(coverage, asOfDate);
  if (coverageDays === 0) {
    return {
      show: true,
      bucket: 'lt90',
      title: 'Sync data to unlock period comparisons',
      body: 'Start with the 42-day default for recovery baselines, or import 90 days to 5 years for Month-over-Month and Year-over-Year trends.',
      ctaLabel: 'Open Data & Sync',
    };
  }
  if (coverageDays < 90) {
    return {
      show: true,
      bucket: 'lt90',
      title: `Showing ${coverageDays} days of history`,
      body: 'Optional deeper history unlocks Month-over-Month trends (90d+), Year-over-Year comparisons (1y+), seasonal load baselines, and richer AI Coach planning. Summaries import first — FIT streams load on demand.',
      ctaLabel: 'Expand history in Settings',
    };
  }
  if (coverage.years_covered.length < 2) {
    return {
      show: true,
      bucket: 'lt365',
      title: 'MoM active · Unlock Year-over-Year comparisons',
      body: `You have ${coverageDays} days synced. Import 1+ year to compare this month against last year, track seasonal HRV baselines, and give AI Coach multi-year context.`,
      ctaLabel: 'Expand history in Settings',
    };
  }
  return {
    show: false,
    bucket: null,
    title: '',
    body: '',
    ctaLabel: '',
  };
}
