import { describe, expect, it } from 'vitest';
import { readChartThemePalette } from './chartTheme';
import { buildMockComparisonsResponse } from './api/mockComparisons';
import {
  computeCoverageDays,
  formatDeltaPercent,
  formatGroupedDistance,
  formatGroupedElevation,
  formatMonthYearLabel,
  formatSleepSeconds,
  isAtOrAfterMonth,
  parseIsoDateParts,
  resolveDeltaPolarity,
  shiftMonthIso,
} from './comparisonsFormatting';
import {
  buildAnnualTableRows,
  buildComparisonCards,
  formatBenchmarksSrLabel,
  resolveHistoryUnlockState,
  sortAnnualRows,
} from './comparisonsModel';
import {
  buildAnnualVolumeChartData,
  buildBarChartOptions,
  buildBenchmarkChartData,
  buildBenchmarkChartOptions,
  buildBySportChartData,
  buildComparisonChartAriaLabel,
  buildComparisonChartTable,
  resolveMetricUnitLabel,
} from './comparisonsCharts';
import type { MetricDelta } from './comparisonsTypes';

const mkDelta = (abs: number | null, pct: number | null = null): MetricDelta => ({
  current: abs !== null ? 10 : null,
  baseline: abs !== null ? 10 - abs : null,
  abs,
  pct,
});

describe('comparisonsFormatting', () => {
  it('parses ISO dates, clamps month stepping, and formats month-year labels', () => {
    expect(parseIsoDateParts('2027-01-31')).toEqual({ year: 2027, month: 1, day: 31 });
    expect(parseIsoDateParts('bad-date')).toBeNull();
    expect(parseIsoDateParts('2027-13-01')).toBeNull();
    expect(shiftMonthIso('2027-01-31', 1)).toBe('2027-02-28');
    expect(shiftMonthIso('2027-03-31', -1)).toBe('2027-02-28');
    expect(shiftMonthIso('invalid', -1)).toBe('invalid');
    expect(formatMonthYearLabel('2027-01-15')).toBe('Jan 2027');
    expect(formatMonthYearLabel('invalid')).toBe('invalid');
    expect(isAtOrAfterMonth('2027-01-02', '2027-01-15')).toBe(true);
    expect(isAtOrAfterMonth('2026-12-31', '2027-01-02')).toBe(false);
  });

  it('computes coverage days and formats imperial/metric distances, elevation, and sleep', () => {
    expect(
      computeCoverageDays(
        {
          earliest_activity_date: '2026-12-01',
          earliest_wellness_date: '2026-12-10',
          total_activities: 12,
          total_wellness_days: 22,
          years_covered: [2026],
        },
        '2026-12-31',
      ),
    ).toBe(31);
    expect(
      computeCoverageDays(
        {
          earliest_activity_date: null,
          earliest_wellness_date: null,
          total_activities: 0,
          total_wellness_days: 0,
          years_covered: [],
        },
        '2026-12-31',
      ),
    ).toBe(0);

    expect(formatGroupedDistance(10_000, 'metric')).toBe('10 km');
    expect(formatGroupedDistance(16_093.44, 'imperial')).toBe('10 mi');
    expect(formatGroupedElevation(1000, 'metric')).toBe('1,000 m');
    expect(formatGroupedElevation(1000, 'imperial')).toBe('3,281 ft');
    expect(formatSleepSeconds(7 * 3600 + 18 * 60)).toBe('7h 18m');
    expect(formatSleepSeconds(45 * 60)).toBe('45m');
    expect(formatSleepSeconds(null)).toBe('—');
    expect(formatDeltaPercent(mkDelta(2, 12.5))).toBe('+12.5%');
    expect(formatDeltaPercent(mkDelta(-2, -4.2))).toBe('−4.2%');
    expect(formatDeltaPercent(mkDelta(0, 0))).toBe('0.0%');
    expect(formatDeltaPercent(mkDelta(null, null))).toBeNull();
  });

  it('resolves physiological delta polarity accurately (RHR↓=ready, CSS↓=ready, HRV≤-10%=rest, load>+20%=caution)', () => {
    expect(resolveDeltaPolarity('hrv', mkDelta(4, 7))).toEqual({ direction: 'up', tone: 'ready' });
    expect(resolveDeltaPolarity('hrv', mkDelta(-3, -5))).toEqual({
      direction: 'down',
      tone: 'caution',
    });
    expect(resolveDeltaPolarity('hrv', mkDelta(-8, -12))).toEqual({
      direction: 'down',
      tone: 'rest',
    });
    expect(resolveDeltaPolarity('rhr', mkDelta(-2, -4))).toEqual({
      direction: 'down',
      tone: 'ready',
    });
    expect(resolveDeltaPolarity('rhr', mkDelta(2, 4))).toEqual({
      direction: 'up',
      tone: 'caution',
    });
    expect(resolveDeltaPolarity('lower_better', mkDelta(-1.5, -1.5))).toEqual({
      direction: 'down',
      tone: 'ready',
    });
    expect(resolveDeltaPolarity('lower_better', mkDelta(2, 2))).toEqual({
      direction: 'up',
      tone: 'caution',
    });
    expect(resolveDeltaPolarity('higher_better', mkDelta(1.2, 2))).toEqual({
      direction: 'up',
      tone: 'ready',
    });
    expect(resolveDeltaPolarity('sleep', mkDelta(-2400, -9))).toEqual({
      direction: 'down',
      tone: 'caution',
    });
    expect(resolveDeltaPolarity('sleep', mkDelta(900, 3))).toEqual({
      direction: 'up',
      tone: 'ready',
    });
    expect(resolveDeltaPolarity('load', mkDelta(200, 25))).toEqual({
      direction: 'up',
      tone: 'caution',
    });
    expect(resolveDeltaPolarity('load', mkDelta(40, 8))).toEqual({
      direction: 'up',
      tone: 'neutral',
    });
    expect(resolveDeltaPolarity('neutral', mkDelta(null, null))).toEqual({
      direction: 'flat',
      tone: 'neutral',
    });
  });
});

describe('comparisonsModel', () => {
  it('builds 6 KPI cards with missing-baseline fallbacks and sorts annual table rows', () => {
    const report = buildMockComparisonsResponse({ as_of_date: '2027-01-02', years: 3 });
    const cards = buildComparisonCards(report, 'metric');
    expect(cards).toHaveLength(6);
    expect(cards.map((c) => c.id)).toEqual([
      'load',
      'volume',
      'recovery',
      'sleep',
      'vo2',
      'benchmarks',
    ]);
    const recoveryCard = cards.find((c) => c.id === 'recovery');
    expect(recoveryCard?.deltas.map((d) => `${d.prefix}:${d.baselineLabel}`)).toEqual([
      'MoM:Dec 2026',
      'YoY:Jan 2026',
      'MoM:Dec 2026 RHR',
      'YoY:Jan 2026 RHR',
    ]);

    const nullBaselineReport = {
      ...report,
      mom: {
        ...report.mom,
        vs_prior_year_month: {
          ...report.mom.vs_prior_year_month,
          total_tss: mkDelta(null, null),
        },
      },
    };
    const fallbackCards = buildComparisonCards(nullBaselineReport, 'imperial');
    const yoyDelta = fallbackCards[0]?.deltas.find((d) => d.prefix === 'YoY');
    expect(yoyDelta?.missing).toBe(true);
    expect(yoyDelta?.text).toContain('No Jan 2026 data');

    const rows = buildAnnualTableRows(report, 'metric');
    expect(rows).toHaveLength(3);
    expect(rows[0]?.isYtd).toBe(true);
    expect(sortAnnualRows(rows, 'year', 'asc')[0]?.year).toBe(2025);
    expect(sortAnnualRows(rows, 'hours', 'desc')[0]?.year).toBe(2026);
    const firstYear = report.calendar_years[0];
    if (!firstYear) throw new Error('Expected first calendar year');
    expect(formatBenchmarksSrLabel(firstYear)).toContain('VDOT');
  });

  it('resolves HistoryUnlockCard visibility and copy buckets cleanly', () => {
    expect(
      resolveHistoryUnlockState(
        {
          earliest_activity_date: null,
          earliest_wellness_date: null,
          total_activities: 0,
          total_wellness_days: 0,
          years_covered: [],
        },
        '2027-01-02',
      ),
    ).toMatchObject({ show: true, bucket: 'lt90' });

    expect(
      resolveHistoryUnlockState(
        {
          earliest_activity_date: '2026-12-01',
          earliest_wellness_date: '2026-12-01',
          total_activities: 18,
          total_wellness_days: 33,
          years_covered: [2026, 2027],
        },
        '2027-01-02',
      ),
    ).toMatchObject({ show: true, bucket: 'lt90', title: 'Showing 33 days of history' });

    expect(
      resolveHistoryUnlockState(
        {
          earliest_activity_date: '2026-08-01',
          earliest_wellness_date: '2026-08-01',
          total_activities: 90,
          total_wellness_days: 120,
          years_covered: [2026],
        },
        '2026-12-31',
      ),
    ).toMatchObject({ show: true, bucket: 'lt365' });

    expect(
      resolveHistoryUnlockState(
        {
          earliest_activity_date: '2024-01-04',
          earliest_wellness_date: '2024-01-04',
          total_activities: 800,
          total_wellness_days: 1090,
          years_covered: [2027, 2026, 2025, 2024],
        },
        '2027-01-02',
      ).show,
    ).toBe(false);
  });
});

describe('comparisonsCharts', () => {
  it('builds chart datasets, inverted CSS Y-axis, aria-labels, and accessible data tables', () => {
    const report = buildMockComparisonsResponse({ as_of_date: '2027-01-02', years: 3 });
    const palette = readChartThemePalette();

    const bySport = buildBySportChartData(
      report.ytd.series,
      'hours',
      'metric',
      palette,
      new Set(['other']),
    );
    expect(bySport.datasets).toHaveLength(4);
    expect(bySport.labels).toEqual(['2025 YTD', '2026 YTD', '2027 YTD']);

    const annual = buildAnnualVolumeChartData(
      report.calendar_years,
      report.as_of_date,
      'tss',
      'metric',
      palette,
    );
    expect(annual.datasets).toHaveLength(1);
    expect(annual.labels).toEqual(['2025', '2026', '2027 YTD']);

    const benchCss = buildBenchmarkChartData(report.calendar_years, 'css', palette);
    expect(benchCss.datasets[0]?.borderColor).toBe(palette.seriesSwim);

    const cssOpts = buildBenchmarkChartOptions(palette, 'css');
    expect((cssOpts.scales?.['y'] as { reverse?: boolean } | undefined)?.reverse).toBe(true);
    const barOpts = buildBarChartOptions(palette, 'hrs');
    expect(barOpts.plugins?.legend?.display).toBe(false);

    expect(resolveMetricUnitLabel('benchmarks', 'hours', 'ftp', 'metric')).toBe('W');
    expect(resolveMetricUnitLabel('by_sport', 'distance', 'vdot', 'imperial')).toBe('mi');
    expect(buildComparisonChartAriaLabel('by_sport', 'hours', 'vdot', report)).toContain('2027');
    expect(buildComparisonChartAriaLabel('benchmarks', 'hours', 'css', report)).toContain('CSS');

    const sportTable = buildComparisonChartTable('by_sport', 'hours', 'vdot', report, 'metric');
    expect(sportTable.headers).toHaveLength(6);
    expect(sportTable.rows).toHaveLength(3);

    const annualTable = buildComparisonChartTable(
      'annual_volume',
      'distance',
      'vdot',
      report,
      'metric',
    );
    expect(annualTable.headers).toEqual(['Year', 'Total (km)']);

    const cssTable = buildComparisonChartTable('benchmarks', 'hours', 'css', report, 'metric');
    expect(cssTable.rows[0]?.[1]).toContain('/100m');
  });
});
