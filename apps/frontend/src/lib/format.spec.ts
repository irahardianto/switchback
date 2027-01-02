import { describe, expect, it } from 'vitest';
import {
  formatBpm,
  formatDelta,
  formatDistance,
  formatDuration,
  formatHrv,
  formatMinutesCompact,
  formatPace,
  formatShortDate,
  formatSwimPace,
  formatWatts,
  formatWeight,
  todayIsoDate,
} from './format';

describe('format helpers', () => {
  it('formats metric and imperial running pace and handles empty values', () => {
    expect(formatPace(299.4, 'metric')).toBe('4:59 /km');
    expect(formatPace(300, 'imperial')).toBe('8:03 /mi');
    expect(formatPace(null)).toBe('—');
    expect(formatPace(0)).toBe('—');
  });

  it('formats swim pace', () => {
    expect(formatSwimPace(106)).toBe('1:46 /100m');
    expect(formatSwimPace(undefined)).toBe('—');
  });

  it('formats durations in clock and compact forms', () => {
    expect(formatDuration(3120)).toBe('52:00');
    expect(formatDuration(5740)).toBe('1:35:40');
    expect(formatDuration(-5)).toBe('—');
    expect(formatMinutesCompact(318)).toBe('5h 18m');
    expect(formatMinutesCompact(45)).toBe('45m');
  });

  it('formats physiological metrics accurately', () => {
    expect(formatWatts(268.4)).toBe('268 W');
    expect(formatHrv(47.24)).toBe('47.2 ms');
    expect(formatBpm(55.2)).toBe('55 bpm');
    expect(formatWeight(72.4, 'metric')).toBe('72.4 kg');
    expect(formatWeight(72.4, 'imperial')).toBe('159.6 lb');
    expect(formatDistance(10420, 'metric')).toBe('10.42 km');
    expect(formatDistance(10000, 'imperial')).toBe('6.21 mi');
  });

  it('formats signed deltas and calendar dates', () => {
    expect(formatDelta(4.8, 1, ' bpm')).toBe('+4.8 bpm');
    expect(formatDelta(-19.2, 1, '%')).toBe('−19.2%');
    expect(formatDelta(0, 1)).toBe('0.0');
    expect(formatShortDate('2026-12-31')).toBe('Dec 31');
    expect(formatShortDate('not-a-date')).toBe('—');
  });

  it('returns YYYY-MM-DD calendar dates with optional offsets via todayIsoDate', () => {
    const today = todayIsoDate();
    const nextWeek = todayIsoDate(7);
    expect(today).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(nextWeek).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(nextWeek > today).toBe(true);
  });
});
