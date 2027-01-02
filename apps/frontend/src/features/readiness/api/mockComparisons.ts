import type {
  ComparisonsQueryParams,
  ComparisonSport,
  MetricDelta,
  PeriodDeltas,
  PeriodSnapshot,
  SportVolumeSummary,
  TrainingComparisonsResponse,
} from '../comparisonsTypes';
import { parseIsoDateParts, shiftMonthIso } from '../comparisonsFormatting';

const ANCHOR_DATE = '2026-12-31';

const SPORT_SHARES: readonly {
  sport: ComparisonSport;
  dur: number;
  dist: number;
  elev: number;
  tss: number;
  sess: number;
}[] = [
  { sport: 'running', dur: 0.42, dist: 0.24, elev: 0.34, tss: 0.44, sess: 0.42 },
  { sport: 'cycling', dur: 0.32, dist: 0.68, elev: 0.56, tss: 0.35, sess: 0.22 },
  { sport: 'swimming', dur: 0.11, dist: 0.04, elev: 0, tss: 0.1, sess: 0.15 },
  { sport: 'strength', dur: 0.09, dist: 0, elev: 0, tss: 0.07, sess: 0.14 },
  { sport: 'other', dur: 0.06, dist: 0.04, elev: 0.1, tss: 0.04, sess: 0.07 },
];

function round1(val: number): number {
  return Math.round(val * 10) / 10;
}

function makeDelta(current: number | null, baseline: number | null): MetricDelta {
  if (current === null || baseline === null) {
    return { current, baseline, abs: null, pct: null };
  }
  const abs = round1(current - baseline);
  const pct =
    Math.abs(baseline) > 1e-9 ? round1(((current - baseline) / Math.abs(baseline)) * 100) : null;
  return { current, baseline, abs, pct };
}

function computePeriodDeltas(curr: PeriodSnapshot, base: PeriodSnapshot): PeriodDeltas {
  return {
    sessions: makeDelta(curr.total_sessions, base.total_sessions),
    duration_sec: makeDelta(curr.total_duration_sec, base.total_duration_sec),
    distance_m: makeDelta(curr.total_distance_m, base.total_distance_m),
    elevation_gain_m: makeDelta(curr.total_elevation_gain_m, base.total_elevation_gain_m),
    total_tss: makeDelta(curr.load.total_tss, base.load.total_tss),
    avg_ctl: makeDelta(curr.load.avg_ctl, base.load.avg_ctl),
    end_ctl: makeDelta(curr.load.end_ctl, base.load.end_ctl),
    active_days: makeDelta(curr.load.active_days, base.load.active_days),
    avg_hrv_ms: makeDelta(curr.wellness.avg_hrv_ms, base.wellness.avg_hrv_ms),
    avg_rhr_bpm: makeDelta(curr.wellness.avg_rhr_bpm, base.wellness.avg_rhr_bpm),
    avg_sleep_sec: makeDelta(curr.wellness.avg_sleep_sec, base.wellness.avg_sleep_sec),
    avg_sleep_score: makeDelta(curr.wellness.avg_sleep_score, base.wellness.avg_sleep_score),
    avg_vo2_max_running: makeDelta(
      curr.wellness.avg_vo2_max_running,
      base.wellness.avg_vo2_max_running,
    ),
    avg_vo2_max_cycling: makeDelta(
      curr.wellness.avg_vo2_max_cycling,
      base.wellness.avg_vo2_max_cycling,
    ),
    best_vdot: makeDelta(curr.benchmarks.best_vdot, base.benchmarks.best_vdot),
    best_ftp_watts: makeDelta(curr.benchmarks.best_ftp_watts, base.benchmarks.best_ftp_watts),
    best_css_sec_per_100m: makeDelta(
      curr.benchmarks.best_css_sec_per_100m,
      base.benchmarks.best_css_sec_per_100m,
    ),
  };
}

function seasonFactor(month: number): number {
  if (month >= 6 && month <= 8) return 1.12;
  if (month === 4 || month === 5 || month === 9 || month === 10) return 1.04;
  return 0.92;
}

function buildSnapshot(params: {
  label: string;
  startDate: string;
  endDate: string;
  daysInWindow: number;
  yearOffset: number;
  month: number;
  sportFilter: ComparisonSport | null;
}): PeriodSnapshot {
  const prog = Math.max(0.76, 1 - params.yearOffset * 0.045);
  const seasonal = seasonFactor(params.month);
  const scale = (params.daysInWindow / 365) * prog * seasonal;
  const allSports: SportVolumeSummary[] = SPORT_SHARES.map((share) => ({
    sport: share.sport,
    sessions: Math.max(1, Math.round(330 * scale * share.sess)),
    duration_sec: Math.round(420 * 3600 * scale * share.dur),
    distance_m: Math.round(5450 * 1000 * scale * share.dist),
    elevation_gain_m: Math.round(43000 * scale * share.elev),
    total_tss: round1(19400 * scale * share.tss),
  }));

  const bySport = params.sportFilter
    ? allSports.filter((entry) => entry.sport === params.sportFilter)
    : allSports;

  const totalSessions = bySport.reduce((s, e) => s + e.sessions, 0);
  const totalDuration = bySport.reduce((s, e) => s + e.duration_sec, 0);
  const totalDistance = bySport.reduce((s, e) => s + e.distance_m, 0);
  const totalElevation = bySport.reduce((s, e) => s + e.elevation_gain_m, 0);
  const totalTss = round1(bySport.reduce((s, e) => s + e.total_tss, 0));

  return {
    label: params.label,
    start_date: params.startDate,
    end_date: params.endDate,
    has_data: totalSessions > 0,
    total_sessions: totalSessions,
    total_duration_sec: totalDuration,
    total_distance_m: totalDistance,
    total_elevation_gain_m: totalElevation,
    load: {
      total_tss: totalTss,
      avg_ctl: round1((59 - params.yearOffset * 3.1) * seasonal),
      end_ctl: round1((61 - params.yearOffset * 3.0) * seasonal),
      active_days: Math.max(
        1,
        Math.min(params.daysInWindow, Math.round(params.daysInWindow * 0.72)),
      ),
    },
    by_sport: bySport,
    wellness: {
      avg_hrv_ms: round1(60.4 - params.yearOffset * 1.4 + (params.month % 3) * 0.6),
      avg_rhr_bpm: Math.round(49 + Math.floor(params.yearOffset / 2)),
      avg_sleep_sec: Math.round((438 - params.yearOffset * 4 + (params.month % 2) * 8) * 60),
      avg_sleep_score: Math.round(81 - params.yearOffset * 1.2),
      avg_vo2_max_running: round1(54.2 - params.yearOffset * 0.6),
      avg_vo2_max_cycling: round1(56.0 - params.yearOffset * 0.7),
      wellness_days: params.daysInWindow,
    },
    benchmarks: {
      best_vdot: round1(52.4 - params.yearOffset * 0.9),
      best_ftp_watts: Math.round(288 - params.yearOffset * 9),
      best_css_sec_per_100m: round1(98.5 + params.yearOffset * 2.1),
    },
  };
}

function dayOfYear(isoDate: string): number {
  const parts = parseIsoDateParts(isoDate);
  if (!parts) return 1;
  const start = Date.UTC(parts.year, 0, 1);
  const curr = Date.UTC(parts.year, parts.month - 1, parts.day);
  return Math.max(1, Math.floor((curr - start) / 86_400_000) + 1);
}

/** Builds a deterministic 5-year mock `TrainingComparisonsResponse` for `VITE_API_MODE=mock`. */
export function buildMockComparisonsResponse(
  params?: ComparisonsQueryParams,
): TrainingComparisonsResponse {
  const asOfDate = params?.as_of_date ?? ANCHOR_DATE;
  const years = Math.min(Math.max(params?.years ?? 5, 1), 5);
  const sportFilter = params?.sport ?? null;
  const parts = parseIsoDateParts(asOfDate) ?? { year: 2026, month: 12, day: 31 };
  const elapsedMonthDays = parts.day;
  const elapsedYearDays = dayOfYear(asOfDate);

  const prevMonthEnd = shiftMonthIso(asOfDate, -1);
  const yoyMonthEnd = shiftMonthIso(asOfDate, -12);
  const current = buildSnapshot({
    label: `${asOfDate.slice(0, 7)} MTD`,
    startDate: `${asOfDate.slice(0, 7)}-01`,
    endDate: asOfDate,
    daysInWindow: elapsedMonthDays,
    yearOffset: 0,
    month: parts.month,
    sportFilter,
  });
  const previousMonth = buildSnapshot({
    label: `${prevMonthEnd.slice(0, 7)} MTD`,
    startDate: `${prevMonthEnd.slice(0, 7)}-01`,
    endDate: prevMonthEnd,
    daysInWindow: elapsedMonthDays,
    yearOffset: 0.08,
    month: parseIsoDateParts(prevMonthEnd)?.month ?? 11,
    sportFilter,
  });
  const priorYearMonth = buildSnapshot({
    label: `${yoyMonthEnd.slice(0, 7)} MTD`,
    startDate: `${yoyMonthEnd.slice(0, 7)}-01`,
    endDate: yoyMonthEnd,
    daysInWindow: elapsedMonthDays,
    yearOffset: 1,
    month: parts.month,
    sportFilter,
  });

  const ytdSeries = Array.from({ length: years }, (_, idx) => {
    const yr = parts.year - idx;
    const endDate = `${yr}-${String(parts.month).padStart(2, '0')}-${String(Math.min(parts.day, 28)).padStart(2, '0')}`;
    return buildSnapshot({
      label: `${yr} YTD`,
      startDate: `${yr}-01-01`,
      endDate,
      daysInWindow: elapsedYearDays,
      yearOffset: idx,
      month: parts.month,
      sportFilter,
    });
  });

  const calendarYears = Array.from({ length: years }, (_, idx) => {
    const yr = parts.year - idx;
    const isCurr = idx === 0;
    return buildSnapshot({
      label: isCurr ? `${yr} YTD` : String(yr),
      startDate: `${yr}-01-01`,
      endDate: isCurr ? asOfDate : `${yr}-12-31`,
      daysInWindow: isCurr ? elapsedYearDays : 365,
      yearOffset: idx,
      month: isCurr ? parts.month : 7,
      sportFilter,
    });
  });

  const priorYtd = ytdSeries[1];
  const currYtd = ytdSeries[0];
  return {
    as_of_date: asOfDate,
    years,
    sport: sportFilter,
    coverage: {
      earliest_activity_date: `${parts.year - 4}-01-04`,
      earliest_wellness_date: `${parts.year - 4}-01-04`,
      total_activities: 1642,
      total_wellness_days: 1825,
      years_covered: Array.from({ length: 5 }, (_, idx) => parts.year - idx),
    },
    mom: {
      current,
      previous_month: previousMonth,
      prior_year_month: priorYearMonth,
      vs_previous_month: computePeriodDeltas(current, previousMonth),
      vs_prior_year_month: computePeriodDeltas(current, priorYearMonth),
    },
    ytd: {
      series: ytdSeries,
      vs_prior_year: currYtd && priorYtd ? computePeriodDeltas(currYtd, priorYtd) : null,
    },
    calendar_years: calendarYears,
  };
}
