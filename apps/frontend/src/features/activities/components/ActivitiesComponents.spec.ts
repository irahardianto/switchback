import { describe, expect, it, vi } from 'vitest';
import { mount } from '@vue/test-utils';
import ActivityFeedList from './ActivityFeedList.vue';
import ActivityFilterBar from './ActivityFilterBar.vue';
import FitUploadModal from './FitUploadModal.vue';
import TelemetryStreamChart from './TelemetryStreamChart.vue';
import ZoneDistributionBars from './ZoneDistributionBars.vue';
import type { ActivityStreamsResponse, ActivitySummary } from '../types';

vi.mock('vue-chartjs', () => ({
  Line: {
    template: '<div data-testid="mock-chart-line" />',
  },
}));

const RouterLinkStub = {
  props: { to: { type: String, required: true } },
  template: '<a :href="to"><slot /></a>',
};

const sampleActivity: ActivitySummary = {
  activity_id: 'act-123',
  source: 'fit_upload',
  sport: 'running',
  sub_sport: 'trail_running',
  name: 'Mesa Trail Tempo',
  start_time: '2026-12-29T13:30:00Z',
  local_date: '2026-12-29',
  duration_sec: 3120,
  moving_time_sec: 3085,
  distance_m: 10_420,
  elevation_gain_m: 142,
  avg_hr_bpm: 158,
  max_hr_bpm: 177,
  avg_power_watts: 312,
  normalized_power_watts: 320,
  avg_pace_sec_per_km: 299.4,
  avg_cadence: 176,
  calories: 684,
  training_load: 68.5,
  training_load_method: 'hr_trimp',
  strength_volume_kg: null,
  matched_plan_id: 'plan-hm-2027',
  matched_session_id: 'sess-042',
  has_streams: true,
};

describe('Activities components', () => {
  it('ActivityFilterBar emits sport chip, search, date range, and clear events', async () => {
    const wrapper = mount(ActivityFilterBar, {
      props: {
        sport: 'all',
        query: '',
        dateRange: 'all',
        hasActiveFilters: true,
      },
    });

    const cyclingBtn = wrapper.findAll('button').find((b) => b.text().includes('Cycling'));
    await cyclingBtn?.trigger('click');
    expect(wrapper.emitted('update:sport')?.[0]).toEqual(['cycling']);

    const searchInput = wrapper.find('input[type="search"]');
    await searchInput.setValue('Mesa');
    await wrapper.find('form').trigger('submit');
    expect(wrapper.emitted('update:query')?.[0]).toEqual(['Mesa']);

    const select = wrapper.find('select');
    await select.setValue('30d');
    expect(wrapper.emitted('update:dateRange')?.[0]).toEqual(['30d']);

    const clearBtn = wrapper.findAll('button').find((b) => b.text().includes('Clear'));
    await clearBtn?.trigger('click');
    expect(wrapper.emitted('clear')).toHaveLength(1);
  });

  it('ActivityFeedList renders tabular mono metrics, matched/FIT badges, and emits sort', async () => {
    const wrapper = mount(ActivityFeedList, {
      props: {
        activities: [sampleActivity],
        sortBy: 'start_time',
        sortDir: 'desc',
        units: 'metric',
      },
      global: {
        stubs: { RouterLink: RouterLinkStub },
      },
    });

    const text = wrapper.text();
    expect(text).toContain('Mesa Trail Tempo');
    expect(text).toContain('52:00');
    expect(text).toContain('10.42 km');
    expect(text).toContain('Matched');
    expect(text).toContain('FIT');

    const loadSortBtn = wrapper.findAll('button').find((b) => b.text().includes('Load'));
    await loadSortBtn?.trigger('click');
    expect(wrapper.emitted('sort')?.[0]).toEqual(['training_load']);
  });

  it('FitUploadModal rejects invalid extension client-side and emits valid file', async () => {
    const wrapper = mount(FitUploadModal, {
      props: {
        modelValue: true,
        uploading: false,
      },
      global: {
        stubs: { Teleport: true },
      },
    });

    const input = wrapper.find('input[type="file"]');
    const badFile = new File(['bad'], 'notes.txt', { type: 'text/plain' });
    Object.defineProperty(input.element, 'files', { value: [badFile], configurable: true });
    await input.trigger('change');
    expect(wrapper.text()).toContain('Unsupported file type');

    const goodFile = new File([new Uint8Array([1, 2, 3])], 'ride.fit');
    Object.defineProperty(input.element, 'files', { value: [goodFile], configurable: true });
    await input.trigger('change');
    expect(wrapper.text()).toContain('ride.fit');

    await wrapper.find('form').trigger('submit');
    const emitted = wrapper.emitted('upload');
    expect(emitted).toHaveLength(1);
    expect((emitted?.[0]?.[0] as { file: File }).file.name).toBe('ride.fit');
  });

  it('ZoneDistributionBars renders 5-zone HR and switches to 7-zone Power', async () => {
    const wrapper = mount(ZoneDistributionBars, {
      props: {
        hrZoneSeconds: [100, 400, 300, 150, 50],
        powerZoneSeconds: [50, 200, 300, 250, 100, 75, 25],
      },
    });

    expect(wrapper.text()).toContain('5-zone heart rate distribution');
    expect(wrapper.findAll('[role="listitem"]')).toHaveLength(5);

    const powerTab = wrapper
      .findAll('button[aria-pressed]')
      .find((t) => t.text().includes('Power'));
    await powerTab?.trigger('click');
    expect(wrapper.text()).toContain('7-zone cycling / running power distribution');
    expect(wrapper.findAll('[role="listitem"]')).toHaveLength(7);
    expect(wrapper.text()).toContain('Z7');
  });

  it('TelemetryStreamChart renders available stream channels and toggles data table', async () => {
    const streams: ActivityStreamsResponse = {
      activity_id: 'act-123',
      sample_count: 3,
      original_sample_count: 300,
      timestamps_sec: [0, 150, 300],
      heart_rate_bpm: [120, 148, 162],
      power_watts: [210, 280, 305],
      cadence: [172, 176, 178],
      speed_mps: [3.1, 3.3, 3.4],
      altitude_m: [1620, 1645, 1660],
      lat: [39.9, 39.91, 39.92],
      lon: [-105.2, -105.21, -105.22],
      temperature_c: [6.0, 6.0, 5.9],
    };

    const wrapper = mount(TelemetryStreamChart, {
      props: {
        streams,
        sport: 'running',
        units: 'metric',
      },
    });

    expect(wrapper.text()).toContain('Heart Rate');
    expect(wrapper.text()).toContain('Power');
    expect(wrapper.text()).toContain('Elevation');
    expect(wrapper.text()).toContain('Cadence');
    expect(wrapper.find('table').exists()).toBe(false);

    const toggleBtn = wrapper.findAll('button').find((b) => b.text().includes('Show data table'));
    await toggleBtn?.trigger('click');
    expect(wrapper.find('table').exists()).toBe(true);
    expect(wrapper.text()).toContain('162');
  });

  it('TelemetryStreamChart renders calm notice card when streams contain zero renderable channels', async () => {
    const emptyStreams: ActivityStreamsResponse = {
      activity_id: 'act-empty',
      sample_count: 2,
      original_sample_count: 120,
      timestamps_sec: [0, 60],
      heart_rate_bpm: [null, null],
      power_watts: [null, null],
      cadence: [null, null],
      speed_mps: [null, null],
      altitude_m: [null, null],
      lat: [null, null],
      lon: [null, null],
      temperature_c: [null, null],
    };

    const wrapper = mount(TelemetryStreamChart, {
      props: {
        streams: emptyStreams,
        sport: 'running',
        allowUpload: true,
      },
    });

    expect(wrapper.text()).toContain('no continuous telemetry channels');
    expect(wrapper.find('[data-testid="mock-chart-line"]').exists()).toBe(false);

    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Upload .fit file'))
      ?.trigger('click');
    expect(wrapper.emitted('uploadFit')).toHaveLength(1);
  });

  it('ActivityDetailHeader renders FIT Parsed, Loading FIT…, and Summary Only badges', async () => {
    const { default: ActivityDetailHeader } = await import('./ActivityDetailHeader.vue');
    const baseDetail = {
      ...sampleActivity,
      description: null,
      laps: [],
      hr_zone_seconds: null,
      power_zone_seconds: null,
      aerobic_te: null,
      anaerobic_te: null,
      raw_fit_available: false,
      has_streams: false,
      fit_parsed: false,
      updated_at: '2026-12-29T15:00:00Z',
    };

    const summaryWrapper = mount(ActivityDetailHeader, {
      props: { activity: baseDetail, fitFetchState: 'idle' },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(summaryWrapper.text()).toContain('Summary Only');

    const loadingWrapper = mount(ActivityDetailHeader, {
      props: { activity: baseDetail, fitFetchState: 'fetching' },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(loadingWrapper.text()).toContain('Loading FIT…');

    const parsedWrapper = mount(ActivityDetailHeader, {
      props: { activity: { ...baseDetail, fit_parsed: true, has_streams: true } },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(parsedWrapper.text()).toContain('FIT Parsed');
  });

  it('FitTelemetryStatusBanner renders fetching, rate_limited, unavailable, and idle states cleanly', async () => {
    const { default: FitTelemetryStatusBanner } = await import('./FitTelemetryStatusBanner.vue');

    const fetching = mount(FitTelemetryStatusBanner, {
      props: { fitFetchState: 'fetching', providerLabel: 'Garmin' },
    });
    expect(fetching.text()).toContain('Fetching high-resolution FIT telemetry from Garmin');
    expect(fetching.find('[role="status"]').attributes('aria-busy')).toBe('true');

    const rl = mount(FitTelemetryStatusBanner, {
      props: {
        fitFetchState: 'rate_limited',
        errorMessage: 'Too many requests.',
        retryAfterSecs: 30,
        canFetchFromProvider: true,
      },
    });
    expect(rl.text()).toContain('Suggested wait: 30s');
    await rl
      .findAll('button')
      .find((b) => b.text().includes('Fetch FIT Telemetry'))
      ?.trigger('click');
    expect(rl.emitted('fetchFit')).toHaveLength(1);

    const idle = mount(FitTelemetryStatusBanner, {
      props: { fitFetchState: 'idle', canFetchFromProvider: true },
    });
    await idle
      .findAll('button')
      .find((b) => b.text().includes('Upload .fit file'))
      ?.trigger('click');
    expect(idle.emitted('uploadFit')).toHaveLength(1);

    const parsedNoChannels = mount(FitTelemetryStatusBanner, {
      props: {
        fitFetchState: 'idle',
        canFetchFromProvider: false,
        parsedNoChannels: true,
      },
    });
    expect(parsedNoChannels.text()).toContain(
      'FIT file parsed, but no continuous telemetry channels were recorded for this activity.',
    );
    expect(parsedNoChannels.text()).not.toContain('Fetch FIT Telemetry');
    await parsedNoChannels
      .findAll('button')
      .find((b) => b.text().includes('Upload .fit file'))
      ?.trigger('click');
    expect(parsedNoChannels.emitted('uploadFit')).toHaveLength(1);
  });
});
