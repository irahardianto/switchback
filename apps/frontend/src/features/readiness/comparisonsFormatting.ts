import type { UnitSystem } from '@/lib/format';
import type { UiDeltaDirection, UiDeltaTone } from './types';
import type { HistoryCoverage, MetricDelta } from './comparisonsTypes';

const METERS_PER_KM = 1000;
const METERS_PER_MILE = 1609.344;
const FEET_PER_METER = 3.28084;
const DAY_MS = 86_400_000;

/** Polarity rule controlling whether an upward or downward delta is favorable. */
export type DeltaPolarityKind =
  'neutral' | 'load' | 'hrv' | 'rhr' | 'sleep' | 'higher_better' | 'lower_better';

/** Resolved visual direction and semantic tone for a comparison delta. */
export interface DeltaAppearance {
  readonly direction: UiDeltaDirection;
  readonly tone: UiDeltaTone;
}

/** Parsed calendar date components (`month` is 1-indexed). */
export interface IsoDateParts {
  readonly year: number;
  readonly month: number;
  readonly day: number;
}

/** Parses a `YYYY-MM-DD` string into validated numeric parts, or `null` if invalid. */
export function parseIsoDateParts(isoDate: string): IsoDateParts | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(isoDate);
  if (!match || !match[1] || !match[2] || !match[3]) {
    return null;
  }
  const year = Number.parseInt(match[1], 10);
  const month = Number.parseInt(match[2], 10);
  const day = Number.parseInt(match[3], 10);
  if (month < 1 || month > 12 || day < 1 || day > 31) {
    return null;
  }
  return { year, month, day };
}

function daysInUtcMonth(year: number, month1Based: number): number {
  return new Date(Date.UTC(year, month1Based, 0)).getUTCDate();
}

/** Shifts an ISO `YYYY-MM-DD` date by `deltaMonths`, clamping end-of-month days safely. */
export function shiftMonthIso(isoDate: string, deltaMonths: number): string {
  const parts = parseIsoDateParts(isoDate);
  if (!parts) {
    return isoDate;
  }
  const totalMonths = parts.year * 12 + (parts.month - 1) + deltaMonths;
  const targetYear = Math.floor(totalMonths / 12);
  const targetMonth = (((totalMonths % 12) + 12) % 12) + 1;
  const maxDay = daysInUtcMonth(targetYear, targetMonth);
  const targetDay = Math.min(parts.day, maxDay);
  const mm = String(targetMonth).padStart(2, '0');
  const dd = String(targetDay).padStart(2, '0');
  return `${targetYear}-${mm}-${dd}`;
}

/** Formats an ISO date into a concise month-year label (`Jan 2027`). */
export function formatMonthYearLabel(isoDate: string): string {
  const parts = parseIsoDateParts(isoDate);
  if (!parts) {
    return isoDate;
  }
  const date = new Date(Date.UTC(parts.year, parts.month - 1, 15));
  return new Intl.DateTimeFormat('en-US', {
    month: 'short',
    year: 'numeric',
    timeZone: 'UTC',
  }).format(date);
}

/** Returns `true` when `targetIso` is in the same month as or later than `ceilingIso`. */
export function isAtOrAfterMonth(targetIso: string, ceilingIso: string): boolean {
  return targetIso.slice(0, 7) >= ceilingIso.slice(0, 7);
}

/** Computes total inclusive calendar days covered from the earliest synced activity or wellness date. */
export function computeCoverageDays(coverage: HistoryCoverage, asOfDate: string): number {
  const candidates = [coverage.earliest_activity_date, coverage.earliest_wellness_date].filter(
    (d): d is string => d !== null,
  );
  if (candidates.length === 0) {
    return 0;
  }
  const earliest = candidates.toSorted((a, b) => a.localeCompare(b))[0];
  if (!earliest) {
    return 0;
  }
  const startMs = Date.parse(`${earliest}T12:00:00Z`);
  const endMs = Date.parse(`${asOfDate}T12:00:00Z`);
  if (Number.isNaN(startMs) || Number.isNaN(endMs) || endMs < startMs) {
    return 0;
  }
  return Math.floor((endMs - startMs) / DAY_MS) + 1;
}

/** Formats seconds into 1-decimal hours (`34.5`). */
export function formatHoursNumeric(durationSec: number): string {
  return (durationSec / 3600).toFixed(1);
}

/** Converts distance in meters into km or mi numeric value. */
export function convertDistanceValue(meters: number, units: UnitSystem): number {
  return units === 'imperial' ? meters / METERS_PER_MILE : meters / METERS_PER_KM;
}

/** Converts elevation in meters into m or ft numeric value. */
export function convertElevationValue(meters: number, units: UnitSystem): number {
  return units === 'imperial' ? meters * FEET_PER_METER : meters;
}

/** Formats distance with grouped integer thousands (`5,420 km` / `3,368 mi`). */
export function formatGroupedDistance(meters: number, units: UnitSystem): string {
  const value = Math.round(convertDistanceValue(meters, units));
  const suffix = units === 'imperial' ? 'mi' : 'km';
  return `${value.toLocaleString('en-US')} ${suffix}`;
}

/** Formats elevation gain with grouped integer thousands (`42,810 m` / `140,453 ft`). */
export function formatGroupedElevation(meters: number, units: UnitSystem): string {
  const value = Math.round(convertElevationValue(meters, units));
  const suffix = units === 'imperial' ? 'ft' : 'm';
  return `${value.toLocaleString('en-US')} ${suffix}`;
}

/** Formats sleep duration in seconds as `7h 18m`. */
export function formatSleepSeconds(sleepSec: number | null | undefined): string {
  if (sleepSec === null || sleepSec === undefined || !Number.isFinite(sleepSec)) {
    return '—';
  }
  const totalMin = Math.max(0, Math.round(sleepSec / 60));
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  return hours > 0 ? `${hours}h ${mins}m` : `${mins}m`;
}

/** Formats a signed numeric value using typographic minus (`−`). */
export function formatSignedValue(value: number, decimals: number, suffix = ''): string {
  const fixed = Math.abs(value).toFixed(decimals);
  if (value > 0) return `+${fixed}${suffix}`;
  if (value < 0) return `−${fixed}${suffix}`;
  return `0${decimals > 0 ? `.${'0'.repeat(decimals)}` : ''}${suffix}`;
}

/** Formats a percentage delta safely (`+11.6%`) or returns `null` when unavailable. */
export function formatDeltaPercent(delta: MetricDelta): string | null {
  if (delta.pct === null || !Number.isFinite(delta.pct)) {
    return null;
  }
  return formatSignedValue(delta.pct, 1, '%');
}

function directionFromDiff(abs: number | null): UiDeltaDirection {
  if (abs === null || !Number.isFinite(abs) || Math.abs(abs) < 1e-6) {
    return 'flat';
  }
  return abs > 0 ? 'up' : 'down';
}

function resolveHrvTone(delta: MetricDelta): UiDeltaTone {
  const abs = delta.abs;
  if (abs === null || Math.abs(abs) < 1e-6) return 'neutral';
  if (abs > 0) return 'ready';
  if (delta.pct !== null && delta.pct <= -10) return 'rest';
  return 'caution';
}

function resolveSleepTone(absSec: number | null): UiDeltaTone {
  if (absSec === null || Math.abs(absSec) < 60) return 'neutral';
  if (absSec > 0) return 'ready';
  return absSec <= -1800 ? 'caution' : 'neutral';
}

const POLARITY_TONE_RESOLVERS: Record<DeltaPolarityKind, (delta: MetricDelta) => UiDeltaTone> = {
  neutral: () => 'neutral',
  load: (delta) => (delta.pct !== null && delta.pct > 20 ? 'caution' : 'neutral'),
  hrv: (delta) => resolveHrvTone(delta),
  rhr: (delta) => (delta.abs !== null && delta.abs < 0 ? 'ready' : 'caution'),
  lower_better: (delta) => (delta.abs !== null && delta.abs < 0 ? 'ready' : 'caution'),
  sleep: (delta) => resolveSleepTone(delta.abs),
  higher_better: (delta) => (delta.abs !== null && delta.abs > 0 ? 'ready' : 'caution'),
};

/**
 * Resolves icon direction and semantic tone for a comparison delta honoring physiological polarity
 * (HRV↑ = ready, RHR↓ = ready, CSS↓ = ready, load spike >+20% = caution).
 */
export function resolveDeltaPolarity(kind: DeltaPolarityKind, delta: MetricDelta): DeltaAppearance {
  const direction = directionFromDiff(delta.abs);
  if (delta.abs === null || direction === 'flat') {
    return { direction: 'flat', tone: 'neutral' };
  }
  return { direction, tone: POLARITY_TONE_RESOLVERS[kind](delta) };
}

/** Formats a missing-baseline label safely (`No Dec 2026 data`). */
export function formatNoBaselineText(baselineLabel: string): string {
  return `No ${baselineLabel} data`;
}
