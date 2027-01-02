import type { ChartData, ChartOptions } from 'chart.js';
import { formatSwimPace } from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import { buildBaseTooltipAndScales, colorWithAlpha } from './chartTheme';
import type { ChartThemePalette } from './chartTheme';
import { convertDistanceValue } from './comparisonsFormatting';
import type {
  BenchmarkMetric,
  ComparisonChartMode,
  ComparisonSport,
  PeriodSnapshot,
  TrainingComparisonsResponse,
  VolumeMetric,
} from './comparisonsTypes';

/** Metadata defining a toggleable sport series in `By Sport (YTD)` mode. */
export interface SportSeriesMeta {
  readonly sport: ComparisonSport;
  readonly label: string;
  readonly color: string;
}

/** Semantic accessible table rows for the `"Show data table"` disclosure. */
export interface ChartDataTableModel {
  readonly headers: readonly string[];
  readonly rows: readonly (readonly string[])[];
}

/** Returns ordered sport series metadata mapped 1:1 to `tokens.css` variables. */
export function buildSportSeriesMeta(palette: ChartThemePalette): SportSeriesMeta[] {
  return [
    { sport: 'running', label: 'Run', color: palette.seriesRun },
    { sport: 'cycling', label: 'Bike', color: palette.seriesBike },
    { sport: 'swimming', label: 'Swim', color: palette.seriesSwim },
    { sport: 'strength', label: 'Strength', color: palette.seriesStrength },
    { sport: 'other', label: 'Other', color: palette.seriesOther },
  ];
}

function pickSportMetric(
  snapshot: PeriodSnapshot,
  sport: ComparisonSport,
  metric: VolumeMetric,
  units: UnitSystem,
): number {
  const row = snapshot.by_sport.find((entry) => entry.sport === sport);
  if (!row) return 0;
  if (metric === 'hours') return Number((row.duration_sec / 3600).toFixed(1));
  if (metric === 'distance') return Math.round(convertDistanceValue(row.distance_m, units));
  return Math.round(row.total_tss);
}

function pickTotalMetric(
  snapshot: PeriodSnapshot,
  metric: VolumeMetric,
  units: UnitSystem,
): number {
  if (metric === 'hours') return Number((snapshot.total_duration_sec / 3600).toFixed(1));
  if (metric === 'distance')
    return Math.round(convertDistanceValue(snapshot.total_distance_m, units));
  return Math.round(snapshot.load.total_tss);
}

function pickBenchmarkValue(snapshot: PeriodSnapshot, metric: BenchmarkMetric): number | null {
  if (metric === 'vdot') return snapshot.benchmarks.best_vdot;
  if (metric === 'ftp') return snapshot.benchmarks.best_ftp_watts;
  return snapshot.benchmarks.best_css_sec_per_100m;
}

function snapshotYearLabel(snapshot: PeriodSnapshot, suffix = ''): string {
  const year = snapshot.start_date.slice(0, 4);
  return suffix ? `${year} ${suffix}` : year;
}

const BENCHMARK_UNIT_LABELS: Record<BenchmarkMetric, string> = {
  vdot: 'VDOT',
  ftp: 'W',
  css: '/100m',
};

/** Unit label displayed in axis tooltips and accessible data tables. */
export function resolveMetricUnitLabel(
  mode: ComparisonChartMode,
  volumeMetric: VolumeMetric,
  benchmarkMetric: BenchmarkMetric,
  units: UnitSystem,
): string {
  if (mode === 'benchmarks') {
    return BENCHMARK_UNIT_LABELS[benchmarkMetric];
  }
  if (volumeMetric === 'distance') {
    return units === 'imperial' ? 'mi' : 'km';
  }
  return volumeMetric === 'hours' ? 'hrs' : 'TSS';
}

/** Builds grouped bar Chart.js data for `By Sport (YTD)` mode (chronological left→right). */
export function buildBySportChartData(
  ytdSeries: readonly PeriodSnapshot[],
  metric: VolumeMetric,
  units: UnitSystem,
  palette: ChartThemePalette,
  hiddenSports: ReadonlySet<ComparisonSport>,
): ChartData<'bar'> {
  const ordered = ytdSeries.toReversed();
  const labels = ordered.map((s) => snapshotYearLabel(s, 'YTD'));
  const datasets = buildSportSeriesMeta(palette)
    .filter((meta) => !hiddenSports.has(meta.sport))
    .map((meta) => ({
      label: meta.label,
      data: ordered.map((snapshot) => pickSportMetric(snapshot, meta.sport, metric, units)),
      backgroundColor: meta.color,
      borderRadius: { topLeft: 4, topRight: 4 },
      borderSkipped: 'bottom' as const,
      barPercentage: 0.8,
      categoryPercentage: 0.72,
    }));
  return { labels, datasets };
}

/** Builds single-series bar Chart.js data for `Annual Volume` mode. */
export function buildAnnualVolumeChartData(
  calendarYears: readonly PeriodSnapshot[],
  asOfDate: string,
  metric: VolumeMetric,
  units: UnitSystem,
  palette: ChartThemePalette,
): ChartData<'bar'> {
  const currentYear = asOfDate.slice(0, 4);
  const ordered = calendarYears.toReversed();
  const labels = ordered.map((s) => {
    const yr = s.start_date.slice(0, 4);
    return yr === currentYear ? `${yr} YTD` : yr;
  });
  const colors = ordered.map((s) =>
    s.start_date.slice(0, 4) === currentYear
      ? palette.brandPrimary
      : colorWithAlpha(palette.brandPrimary, 0.55),
  );
  return {
    labels,
    datasets: [
      {
        label: metric === 'hours' ? 'Hours' : metric === 'distance' ? 'Distance' : 'Total TSS',
        data: ordered.map((snapshot) => pickTotalMetric(snapshot, metric, units)),
        backgroundColor: colors,
        borderRadius: { topLeft: 4, topRight: 4 },
        borderSkipped: 'bottom' as const,
        maxBarThickness: 56,
      },
    ],
  };
}

/** Builds line Chart.js data for `Benchmarks` mode (single benchmark per canvas). */
export function buildBenchmarkChartData(
  calendarYears: readonly PeriodSnapshot[],
  metric: BenchmarkMetric,
  palette: ChartThemePalette,
): ChartData<'line'> {
  const ordered = calendarYears.toReversed();
  const color =
    metric === 'vdot'
      ? palette.seriesRun
      : metric === 'ftp'
        ? palette.seriesBike
        : palette.seriesSwim;
  const label =
    metric === 'vdot' ? 'Best VDOT' : metric === 'ftp' ? 'Best FTP (W)' : 'Best CSS (/100m)';

  return {
    labels: ordered.map((s) => snapshotYearLabel(s)),
    datasets: [
      {
        label,
        data: ordered.map((snapshot) => pickBenchmarkValue(snapshot, metric)),
        borderColor: color,
        backgroundColor: color,
        borderWidth: 2.25,
        pointRadius: 4,
        pointHoverRadius: 6,
        pointBackgroundColor: color,
        pointBorderColor: palette.bgSurface,
        pointBorderWidth: 1.5,
        tension: 0.25,
        spanGaps: true,
        fill: false,
      },
    ],
  };
}

/** Builds Chart.js options for bar modes (`By Sport` and `Annual Volume`). */
export function buildBarChartOptions(
  palette: ChartThemePalette,
  unitLabel: string,
): ChartOptions<'bar'> {
  const base = buildBaseTooltipAndScales(palette);
  return {
    responsive: true,
    maintainAspectRatio: false,
    animation: { duration: palette.animationDurationMs },
    interaction: { mode: 'index', intersect: false },
    plugins: {
      legend: { display: false },
      tooltip: {
        ...base.tooltip,
        callbacks: {
          label: (ctx) => `${ctx.dataset.label ?? ''}: ${ctx.parsed.y ?? 0} ${unitLabel}`,
        },
      },
    },
    scales: {
      x: { ...base.xScale, border: { color: palette.chartAxisLine } },
      y: {
        beginAtZero: true,
        grid: base.yGridStyle,
        border: { display: false },
        ticks: { ...base.yTickStyle, maxTicksLimit: 5 },
      },
    },
  };
}

/** Builds Chart.js options for `Benchmarks` line mode (inverts Y-axis when `metric === 'css'`). */
export function buildBenchmarkChartOptions(
  palette: ChartThemePalette,
  metric: BenchmarkMetric,
): ChartOptions<'line'> {
  const base = buildBaseTooltipAndScales(palette);
  const isCss = metric === 'css';
  return {
    responsive: true,
    maintainAspectRatio: false,
    animation: { duration: palette.animationDurationMs },
    interaction: { mode: 'index', intersect: false },
    plugins: {
      legend: { display: false },
      tooltip: {
        ...base.tooltip,
        callbacks: {
          label: (ctx) => {
            const val = ctx.parsed.y;
            if (val === null) return `${ctx.dataset.label ?? ''}: —`;
            if (isCss) return `CSS: ${formatSwimPace(val)}`;
            const unit = metric === 'ftp' ? 'W' : '';
            return `${ctx.dataset.label ?? ''}: ${metric === 'ftp' ? Math.round(val) : val.toFixed(1)}${unit}`;
          },
        },
      },
    },
    scales: {
      x: { ...base.xScale, border: { color: palette.chartAxisLine } },
      y: {
        reverse: isCss,
        grid: base.yGridStyle,
        border: { display: false },
        ticks: {
          ...base.yTickStyle,
          maxTicksLimit: 5,
          callback: (val) =>
            isCss ? formatSwimPace(Number(val)).replace(' /100m', '') : String(val),
        },
        ...(isCss
          ? {
              title: {
                display: true,
                text: 'Faster ↑',
                color: palette.textMuted,
                font: { family: palette.fontBody, size: 11, weight: 500 },
              },
            }
          : {}),
      },
    },
  };
}

/** Builds dynamic screen-reader `aria-label` summarizing the active comparison chart. */
export function buildComparisonChartAriaLabel(
  mode: ComparisonChartMode,
  volumeMetric: VolumeMetric,
  benchmarkMetric: BenchmarkMetric,
  report: TrainingComparisonsResponse,
): string {
  const years = report.ytd.series
    .map((s) => s.start_date.slice(0, 4))
    .toReversed()
    .join(', ');
  if (mode === 'by_sport') {
    return `Year-to-date ${volumeMetric} by sport across ${years}.`;
  }
  if (mode === 'annual_volume') {
    return `Annual total ${volumeMetric} across ${years}.`;
  }
  const benchName = benchmarkMetric === 'vdot' ? 'VDOT' : benchmarkMetric === 'ftp' ? 'FTP' : 'CSS';
  return `Annual best ${benchName} benchmark progression across ${years}.`;
}

/** Builds semantic data table rows matching the active chart mode for accessibility disclosure. */
export function buildComparisonChartTable(
  mode: ComparisonChartMode,
  volumeMetric: VolumeMetric,
  benchmarkMetric: BenchmarkMetric,
  report: TrainingComparisonsResponse,
  units: UnitSystem,
): ChartDataTableModel {
  const unit = resolveMetricUnitLabel(mode, volumeMetric, benchmarkMetric, units);
  if (mode === 'by_sport') {
    const sports: readonly ComparisonSport[] = [
      'running',
      'cycling',
      'swimming',
      'strength',
      'other',
    ];
    const headers = ['Year (YTD)', 'Run', 'Bike', 'Swim', 'Strength', 'Other'];
    const rows = report.ytd.series.map((snapshot) => [
      snapshotYearLabel(snapshot, 'YTD'),
      ...sports.map((sp) => `${pickSportMetric(snapshot, sp, volumeMetric, units)} ${unit}`),
    ]);
    return { headers, rows };
  }
  if (mode === 'annual_volume') {
    const currentYear = report.as_of_date.slice(0, 4);
    const rows = report.calendar_years.map((snapshot) => {
      const yr = snapshot.start_date.slice(0, 4);
      const label = yr === currentYear ? `${yr} YTD` : yr;
      return [label, `${pickTotalMetric(snapshot, volumeMetric, units)} ${unit}`];
    });
    return { headers: ['Year', `Total (${unit})`], rows };
  }
  const rows = report.calendar_years.map((snapshot) => {
    const val = pickBenchmarkValue(snapshot, benchmarkMetric);
    const text =
      val === null
        ? '—'
        : benchmarkMetric === 'css'
          ? formatSwimPace(val)
          : benchmarkMetric === 'ftp'
            ? `${Math.round(val)} W`
            : val.toFixed(1);
    return [snapshotYearLabel(snapshot), text];
  });
  return { headers: ['Year', `Best ${unit}`], rows };
}
