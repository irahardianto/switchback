/** Unit system supported by Switchback athlete preferences. */
export type UnitSystem = 'metric' | 'imperial';

const METERS_PER_KM = 1000;
const METERS_PER_MILE = 1609.344;
const LB_PER_KG = 2.2046226218;

/** Returns a fallback em-dash when a numeric value is missing or non-finite. */
function isValidNumber(value: number | null | undefined): value is number {
  return typeof value === 'number' && Number.isFinite(value);
}

/** Formats seconds as `mm:ss` (used inside pace formatters). */
function formatMinutesSeconds(totalSeconds: number): string {
  const rounded = Math.max(0, Math.round(totalSeconds));
  const minutes = Math.floor(rounded / 60);
  const seconds = rounded % 60;
  return `${minutes}:${String(seconds).padStart(2, '0')}`;
}

/**
 * Formats a running pace from seconds per kilometer.
 *
 * @param secPerKm - Pace in seconds per kilometer.
 * @param units - Display unit system (`metric` or `imperial`).
 * @returns Formatted string such as `4:59 /km` or `8:02 /mi`.
 */
export function formatPace(
  secPerKm: number | null | undefined,
  units: UnitSystem = 'metric',
): string {
  if (!isValidNumber(secPerKm) || secPerKm <= 0) {
    return '—';
  }
  const value = units === 'imperial' ? secPerKm * (METERS_PER_MILE / METERS_PER_KM) : secPerKm;
  const suffix = units === 'imperial' ? '/mi' : '/km';
  return `${formatMinutesSeconds(value)} ${suffix}`;
}

/**
 * Formats swimming Critical Swim Speed / pace from seconds per 100 meters.
 *
 * @param secPer100m - Pace in seconds per 100 meters.
 * @returns Formatted string such as `1:46 /100m`.
 */
export function formatSwimPace(secPer100m: number | null | undefined): string {
  if (!isValidNumber(secPer100m) || secPer100m <= 0) {
    return '—';
  }
  return `${formatMinutesSeconds(secPer100m)} /100m`;
}

/**
 * Formats a duration in seconds as `h:mm:ss` or `mm:ss`.
 *
 * @param totalSeconds - Duration in seconds.
 * @returns Clock-style duration string.
 */
export function formatDuration(totalSeconds: number | null | undefined): string {
  if (!isValidNumber(totalSeconds) || totalSeconds < 0) {
    return '—';
  }
  const rounded = Math.round(totalSeconds);
  const hours = Math.floor(rounded / 3600);
  const minutes = Math.floor((rounded % 3600) / 60);
  const seconds = rounded % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`;
  }
  return `${minutes}:${String(seconds).padStart(2, '0')}`;
}

/**
 * Formats a duration in minutes as human-compact telemetry (`6h 48m` or `42m`).
 *
 * @param minutes - Duration in minutes.
 * @returns Compact duration string.
 */
export function formatMinutesCompact(minutes: number | null | undefined): string {
  if (!isValidNumber(minutes) || minutes < 0) {
    return '—';
  }
  const rounded = Math.round(minutes);
  const hours = Math.floor(rounded / 60);
  const mins = rounded % 60;
  if (hours === 0) {
    return `${mins}m`;
  }
  return `${hours}h ${mins}m`;
}

/** Formats electrical power in watts (`268 W`). */
export function formatWatts(watts: number | null | undefined): string {
  if (!isValidNumber(watts) || watts < 0) {
    return '—';
  }
  return `${Math.round(watts)} W`;
}

/** Formats heart rate variability in milliseconds (`47.2 ms`). */
export function formatHrv(ms: number | null | undefined): string {
  if (!isValidNumber(ms) || ms < 0) {
    return '—';
  }
  return `${ms.toFixed(1)} ms`;
}

/** Formats resting or average heart rate in beats per minute (`55 bpm`). */
export function formatBpm(bpm: number | null | undefined): string {
  if (!isValidNumber(bpm) || bpm < 0) {
    return '—';
  }
  return `${Math.round(bpm)} bpm`;
}

/** Formats body mass from kilograms in metric (`72.4 kg`) or imperial (`159.6 lb`). */
export function formatWeight(
  weightKg: number | null | undefined,
  units: UnitSystem = 'metric',
): string {
  if (!isValidNumber(weightKg) || weightKg < 0) {
    return '—';
  }
  if (units === 'imperial') {
    return `${(weightKg * LB_PER_KG).toFixed(1)} lb`;
  }
  return `${weightKg.toFixed(1)} kg`;
}

/** Formats distance from meters in km (`10.42 km`) or miles (`6.47 mi`). */
export function formatDistance(
  meters: number | null | undefined,
  units: UnitSystem = 'metric',
): string {
  if (!isValidNumber(meters) || meters < 0) {
    return '—';
  }
  if (units === 'imperial') {
    return `${(meters / METERS_PER_MILE).toFixed(2)} mi`;
  }
  return `${(meters / METERS_PER_KM).toFixed(2)} km`;
}

/**
 * Formats a signed numeric delta with explicit `+` / `-` sign.
 *
 * @param delta - Delta value.
 * @param decimals - Number of fraction digits (default `1`).
 * @param suffix - Optional unit suffix (e.g. `'%'`, `' ms'`).
 */
export function formatDelta(delta: number | null | undefined, decimals = 1, suffix = ''): string {
  if (!isValidNumber(delta)) {
    return '—';
  }
  const fixed = Math.abs(delta).toFixed(decimals);
  if (delta > 0) {
    return `+${fixed}${suffix}`;
  }
  if (delta < 0) {
    return `−${fixed}${suffix}`;
  }
  return `0${decimals > 0 ? `.${'0'.repeat(decimals)}` : ''}${suffix}`;
}

/** Formats an ISO/RFC 3339 timestamp or `YYYY-MM-DD` date into a short readable date. */
export function formatShortDate(isoDate: string | null | undefined, timeZone?: string): string {
  if (!isoDate) {
    return '—';
  }
  const dateOnlyMatch = /^\d{4}-\d{2}-\d{2}$/.test(isoDate);
  const date = new Date(dateOnlyMatch ? `${isoDate}T12:00:00Z` : isoDate);
  if (Number.isNaN(date.getTime())) {
    return '—';
  }
  return new Intl.DateTimeFormat('en-US', {
    month: 'short',
    day: 'numeric',
    timeZone: dateOnlyMatch ? 'UTC' : timeZone,
  }).format(date);
}

/** Formats an RFC 3339 UTC timestamp into a concise local time label (`04:05` or `Dec 31, 04:05`). */
export function formatTimestampShort(
  isoTimestamp: string | null | undefined,
  timeZone?: string,
): string {
  if (!isoTimestamp) {
    return '—';
  }
  const date = new Date(isoTimestamp);
  if (Number.isNaN(date.getTime())) {
    return '—';
  }
  return new Intl.DateTimeFormat('en-US', {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
    ...(timeZone ? { timeZone } : {}),
  }).format(date);
}

/**
 * Returns today's calendar date as `YYYY-MM-DD` (shifted by `offsetDays` when specified).
 */
export function todayIsoDate(offsetDays = 0): string {
  const date = new Date();
  date.setDate(date.getDate() + offsetDays);
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  return `${year}-${month}-${day}`;
}
