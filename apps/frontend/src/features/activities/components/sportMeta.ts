import {
  formatBpm,
  formatDistance,
  formatDuration,
  formatPace,
  formatSwimPace,
  formatWatts,
} from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import type { BadgeTone } from '@/components/ui';
import type { ActivitySport, ActivitySummary } from '../types';

/** Visual metadata for each supported sport discipline. */
export interface SportMeta {
  readonly sport: ActivitySport;
  readonly label: string;
  readonly shortLabel: string;
  readonly seriesColorVar: string;
  readonly badgeTone: BadgeTone;
}

/** Ordered list of sport metadata entries for filter chips and badges. */
export const SPORT_META_LIST: readonly SportMeta[] = [
  {
    sport: 'running',
    label: 'Running',
    shortLabel: 'Run',
    seriesColorVar: 'var(--series-run)',
    badgeTone: 'brand',
  },
  {
    sport: 'cycling',
    label: 'Cycling',
    shortLabel: 'Bike',
    seriesColorVar: 'var(--series-bike)',
    badgeTone: 'info',
  },
  {
    sport: 'swimming',
    label: 'Swimming',
    shortLabel: 'Swim',
    seriesColorVar: 'var(--series-swim)',
    badgeTone: 'ready',
  },
  {
    sport: 'triathlon',
    label: 'Triathlon',
    shortLabel: 'Tri',
    seriesColorVar: 'var(--series-ctl)',
    badgeTone: 'brand',
  },
  {
    sport: 'strength',
    label: 'Strength',
    shortLabel: 'Strength',
    seriesColorVar: 'var(--series-strength)',
    badgeTone: 'caution',
  },
  {
    sport: 'other',
    label: 'Other',
    shortLabel: 'Other',
    seriesColorVar: 'var(--series-other)',
    badgeTone: 'neutral',
  },
];

const SPORT_META_MAP: ReadonlyMap<ActivitySport, SportMeta> = new Map(
  SPORT_META_LIST.map((entry) => [entry.sport, entry]),
);

/** Returns display metadata for a given `ActivitySport`. */
export function getSportMeta(sport: ActivitySport): SportMeta {
  return (
    SPORT_META_MAP.get(sport) ?? {
      sport: 'other',
      label: 'Other',
      shortLabel: 'Other',
      seriesColorVar: 'var(--series-other)',
      badgeTone: 'neutral',
    }
  );
}

/** Descriptor for a single physiological HR or Power zone row. */
export interface ZoneRowDescriptor {
  readonly code: string;
  readonly label: string;
  readonly seconds: number;
  readonly percent: number;
  readonly colorVar: string;
}

const HR_ZONE_DEFS: readonly {
  readonly code: string;
  readonly label: string;
  readonly colorVar: string;
}[] = [
  { code: 'Z1', label: 'Recovery', colorVar: 'var(--zone-1)' },
  { code: 'Z2', label: 'Aerobic', colorVar: 'var(--zone-2)' },
  { code: 'Z3', label: 'Tempo', colorVar: 'var(--zone-3)' },
  { code: 'Z4', label: 'Threshold', colorVar: 'var(--zone-4)' },
  { code: 'Z5', label: 'VO2 Max', colorVar: 'var(--zone-5)' },
];

const POWER_ZONE_DEFS: readonly {
  readonly code: string;
  readonly label: string;
  readonly colorVar: string;
}[] = [
  { code: 'Z1', label: 'Active Recovery', colorVar: 'var(--zone-1)' },
  { code: 'Z2', label: 'Endurance', colorVar: 'var(--zone-2)' },
  { code: 'Z3', label: 'Tempo', colorVar: 'var(--zone-3)' },
  { code: 'Z4', label: 'Threshold', colorVar: 'var(--zone-4)' },
  { code: 'Z5', label: 'VO2 Max', colorVar: 'var(--zone-5)' },
  { code: 'Z6', label: 'Anaerobic', colorVar: 'var(--series-bike)' },
  { code: 'Z7', label: 'Neuromuscular', colorVar: 'var(--signal-rest)' },
];

/** Builds normalized 5-zone HR distribution rows from `hr_zone_seconds`. */
export function buildHrZoneRows(
  secondsByZone: readonly number[] | null | undefined,
): ZoneRowDescriptor[] {
  if (!secondsByZone || secondsByZone.length === 0) {
    return [];
  }
  const total = secondsByZone.reduce((acc, sec) => acc + Math.max(0, sec), 0);
  return HR_ZONE_DEFS.map((def, idx) => {
    const sec = Math.max(0, secondsByZone[idx] ?? 0);
    const percent = total > 0 ? (sec / total) * 100 : 0;
    return {
      code: def.code,
      label: def.label,
      seconds: sec,
      percent,
      colorVar: def.colorVar,
    };
  });
}

/** Builds normalized 7-zone Power distribution rows from `power_zone_seconds`. */
export function buildPowerZoneRows(
  secondsByZone: readonly number[] | null | undefined,
): ZoneRowDescriptor[] {
  if (!secondsByZone || secondsByZone.length === 0) {
    return [];
  }
  const total = secondsByZone.reduce((acc, sec) => acc + Math.max(0, sec), 0);
  return POWER_ZONE_DEFS.map((def, idx) => {
    const sec = Math.max(0, secondsByZone[idx] ?? 0);
    const percent = total > 0 ? (sec / total) * 100 : 0;
    return {
      code: def.code,
      label: def.label,
      seconds: sec,
      percent,
      colorVar: def.colorVar,
    };
  });
}

/** Formats the primary intensity metric (pace, power, or HR) for an activity row. */
export function formatActivityIntensityMetric(
  activity: ActivitySummary,
  units: UnitSystem = 'metric',
): string {
  if (activity.sport === 'cycling' && activity.avg_power_watts !== null) {
    return formatWatts(activity.avg_power_watts);
  }
  if (activity.sport === 'swimming' && activity.avg_pace_sec_per_km !== null) {
    return formatSwimPace(activity.avg_pace_sec_per_km / 10);
  }
  if (
    (activity.sport === 'running' || activity.sport === 'other') &&
    activity.avg_pace_sec_per_km !== null
  ) {
    return formatPace(activity.avg_pace_sec_per_km, units);
  }
  if (activity.avg_power_watts !== null) {
    return formatWatts(activity.avg_power_watts);
  }
  if (activity.avg_hr_bpm !== null) {
    return formatBpm(activity.avg_hr_bpm);
  }
  return '—';
}

/** Formats secondary distance or strength volume cleanly for tabular cells. */
export function formatActivityVolumeOrDistance(
  activity: ActivitySummary,
  units: UnitSystem = 'metric',
): string {
  if (activity.sport === 'strength' && activity.strength_volume_kg !== null) {
    if (units === 'imperial') {
      return `${Math.round(activity.strength_volume_kg * 2.20462)} lb`;
    }
    return `${Math.round(activity.strength_volume_kg)} kg`;
  }
  if (activity.distance_m !== null && activity.distance_m > 0) {
    if (activity.sport === 'swimming') {
      return `${Math.round(activity.distance_m)} m`;
    }
    return formatDistance(activity.distance_m, units);
  }
  return '—';
}

/** Formats a sub-sport slug (`trail_running`) into title case (`Trail Running`). */
export function formatSubSport(subSport: string | null): string {
  if (!subSport) {
    return '';
  }
  return subSport
    .split('_')
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(' ');
}

/** Formats file size in human-readable KB / MB for the FIT upload modal. */
export function formatFileSize(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

/** Formats seconds into concise axis tick label (`12:30` or `1:05:00`). */
export function formatStreamAxisTime(seconds: number): string {
  return formatDuration(seconds);
}
