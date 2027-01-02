import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import type { TelemetryBenchmarksResponse } from '../types';
import BenchmarkProjectionStrip from './BenchmarkProjectionStrip.vue';

const BENCHMARKS: TelemetryBenchmarksResponse = {
  computed_at: '2026-12-31T08:10:03Z',
  running: {
    vdot: 48.6,
    source_method: 'recent_best_effort_plus_ctl',
    predictions: [
      { distance_label: '5K', distance_m: 5000, projected_time_sec: 1248, pace_sec_per_km: 249.6 },
      {
        distance_label: '10K',
        distance_m: 10000,
        projected_time_sec: 2592,
        pace_sec_per_km: 259.2,
      },
      {
        distance_label: 'Half Marathon',
        distance_m: 21097,
        projected_time_sec: 5740,
        pace_sec_per_km: 272.1,
      },
      {
        distance_label: 'Marathon',
        distance_m: 42195,
        projected_time_sec: 12010,
        pace_sec_per_km: 284.6,
      },
    ],
  },
  cycling: {
    estimated_ftp_watts: 268,
    w_per_kg: 3.7,
    power_curve: [
      { duration_sec: 5, label: '5s', watts: 910, w_per_kg: 12.57 },
      { duration_sec: 1200, label: '20m', watts: 282, w_per_kg: 3.9 },
    ],
  },
  swimming: {
    critical_swim_speed_sec_per_100m: 106,
    projected_400m_sec: 416,
    projected_1500m_sec: 1625,
    projected_1900m_sec: 2070,
  },
  general_health: {
    vo2_max_latest: 53.2,
    vo2_max_delta_30d: 0.9,
    zone2_weekly_minutes: 184,
    hrv_stability_index: 0.82,
  },
};

describe('BenchmarkProjectionStrip', () => {
  it('displays VDOT, FTP/power curve, CSS, and VO2/Z2/HRV metrics in tabular mono', () => {
    const wrapper = mount(BenchmarkProjectionStrip, {
      props: { benchmarks: BENCHMARKS, units: 'metric' },
    });

    expect(wrapper.text()).toContain('VDOT 48.6');
    expect(wrapper.text()).toContain('20:48');
    expect(wrapper.text()).toContain('1:35:40');
    expect(wrapper.text()).toContain('FTP 268 W');
    expect(wrapper.text()).toContain('3.70 W/kg');
    expect(wrapper.text()).toContain('910 W');
    expect(wrapper.text()).toContain('1:46 /100m');
    expect(wrapper.text()).toContain('VO2 53.2');
    expect(wrapper.text()).toContain('184 min');
    expect(wrapper.text()).toContain('82%');
    expect(wrapper.findAll('.font-telemetry').length).toBeGreaterThan(8);
  });

  it('renders cleanly when running benchmarks and cycling W/kg are null', () => {
    const sparseBenchmarks: TelemetryBenchmarksResponse = {
      computed_at: '2027-01-02T03:00:00Z',
      running: null,
      cycling: {
        estimated_ftp_watts: null,
        w_per_kg: null,
        power_curve: [{ duration_sec: 5, label: '5s', watts: 287, w_per_kg: null }],
      },
      swimming: {
        critical_swim_speed_sec_per_100m: null,
        projected_400m_sec: null,
        projected_1500m_sec: null,
        projected_1900m_sec: null,
      },
      general_health: {
        vo2_max_latest: null,
        vo2_max_delta_30d: null,
        zone2_weekly_minutes: 0,
        hrv_stability_index: null,
      },
    };

    const wrapper = mount(BenchmarkProjectionStrip, {
      props: { benchmarks: sparseBenchmarks, units: 'metric' },
    });

    expect(wrapper.text()).toContain('VDOT —');
    expect(wrapper.text()).toContain('No qualifying running effort recorded yet.');
    expect(wrapper.text()).toContain('287 W');
  });
});
