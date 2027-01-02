import { describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { AUTH_API_KEY } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import ActivitiesView from '@/views/ActivitiesView.vue';
import ActivityDetailView from '@/views/ActivityDetailView.vue';
import ActivityFeedList from './ActivityFeedList.vue';
import ActivityFilterBar from './ActivityFilterBar.vue';
import FitUploadModal from './FitUploadModal.vue';
import { ACTIVITIES_API_KEY } from '../api';
import { createMockActivitiesApi } from '../api/mock';

let mockRouteParams: Record<string, string> = { id: '17823400123' };

vi.mock('vue-router', () => ({
  useRoute: () => ({
    path: '/activities',
    params: mockRouteParams,
    query: {},
  }),
  useRouter: () => ({
    push: vi.fn(),
  }),
}));

vi.mock('vue-chartjs', () => ({
  Line: {
    template: '<div data-testid="mock-chart-line" />',
  },
}));

const AppShellStub = {
  props: ['title'],
  template: '<div><slot /></div>',
};

const RouterLinkStub = {
  props: ['to'],
  template: '<a :href="to"><slot /></a>',
};

function mountActivitiesView(api = createMockActivitiesApi()) {
  const pinia = createPinia();
  setActivePinia(pinia);
  return mount(ActivitiesView, {
    global: {
      plugins: [pinia],
      provide: {
        [AUTH_API_KEY as symbol]: createMockAuthApi(),
        [ACTIVITIES_API_KEY as symbol]: api,
      },
      stubs: {
        AppShell: AppShellStub,
        RouterLink: RouterLinkStub,
        Teleport: true,
      },
    },
  });
}

function mountActivityDetailView(activityId: string, api = createMockActivitiesApi()) {
  mockRouteParams = { id: activityId };
  const pinia = createPinia();
  setActivePinia(pinia);
  return mount(ActivityDetailView, {
    global: {
      plugins: [pinia],
      provide: {
        [AUTH_API_KEY as symbol]: createMockAuthApi(),
        [ACTIVITIES_API_KEY as symbol]: api,
      },
      stubs: {
        AppShell: AppShellStub,
        RouterLink: RouterLinkStub,
        Teleport: true,
      },
    },
  });
}

describe('Activities views', () => {
  it('ActivitiesView loads and renders multi-sport activities and empty filter state', async () => {
    const wrapper = mountActivitiesView();
    await flushPromises();

    expect(wrapper.text()).toContain('Morning Table Mesa Threshold');
    expect(wrapper.text()).toContain('Lefthand Canyon Gravel Tempo');

    const searchInput = wrapper.find('input[type="search"]');
    await searchInput.setValue('nonexistent-workout-xyz');
    await wrapper.find('form').trigger('submit');
    await flushPromises();

    expect(wrapper.text()).toContain('No matching activities');
    expect(wrapper.text()).toContain('Clear filters');
  });

  it('ActivityDetailView renders detail header, stream charts, zones, and handles missing streams & 404', async () => {
    const wrapper = mountActivityDetailView('17823400123');
    await flushPromises();

    expect(wrapper.text()).toContain('Morning Table Mesa Threshold');
    expect(wrapper.text()).toContain('Telemetry Streams');
    expect(wrapper.text()).toContain('Time in Zones');
    expect(wrapper.text()).toContain('Laps & Splits');

    // Strength activity without FIT archive shows calm unavailable notice with upload fallback
    const noStreamWrapper = mountActivityDetailView('17823400110');
    await flushPromises();
    expect(noStreamWrapper.text()).toContain('No FIT archive is available from Garmin');
    expect(noStreamWrapper.text()).toContain('Upload .fit file');

    // Non-existent activity shows 404 recovery empty state
    const notFoundWrapper = mountActivityDetailView('unknown-id-404');
    await flushPromises();
    expect(notFoundWrapper.text()).toContain('Activity not found');
  });

  it('ActivitiesView handles sport/date filter changes, sort, error retry, and FIT upload modal', async () => {
    const errApi = createMockActivitiesApi();
    const listSpy = vi
      .spyOn(errApi, 'listActivities')
      .mockRejectedValueOnce(new Error('Activities offline'))
      .mockImplementation((params) => createMockActivitiesApi().listActivities(params));

    const errWrapper = mountActivitiesView(errApi);
    await flushPromises();
    expect(errWrapper.text()).toContain('Unable to load activities');
    expect(errWrapper.text()).toContain('Activities offline');

    await errWrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry'))
      ?.trigger('click');
    await flushPromises();
    expect(listSpy).toHaveBeenCalledTimes(2);
    expect(errWrapper.text()).toContain('Morning Table Mesa Threshold');

    const filterBar = errWrapper.findComponent(ActivityFilterBar);
    filterBar.vm.$emit('update:sport', 'running');
    filterBar.vm.$emit('update:dateRange', '30d');
    filterBar.vm.$emit('clear');
    await flushPromises();

    const feed = errWrapper.findComponent(ActivityFeedList);
    feed.vm.$emit('sort', 'distance_m');
    await flushPromises();

    // Trigger FIT upload modal success and error clear paths.
    await errWrapper
      .findAll('button')
      .find((b) => b.text().includes('Upload FIT'))
      ?.trigger('click');
    await flushPromises();
    const uploadModal = errWrapper.findComponent(FitUploadModal);
    const fitFile = new File([new Uint8Array(64)], 'tempo.fit', {
      type: 'application/octet-stream',
    });
    uploadModal.vm.$emit('upload', { file: fitFile, name: 'Uploaded Tempo' });
    await flushPromises();
    expect(errWrapper.text()).toContain('Uploaded Tempo');
    uploadModal.vm.$emit('clearError');
    errWrapper.unmount();
  });

  it('ActivityDetailView surfaces detail error with retry and stream error with retry', async () => {
    const detailErrApi = createMockActivitiesApi();
    vi.spyOn(detailErrApi, 'getActivity')
      .mockRejectedValueOnce(new Error('Detail service down'))
      .mockImplementation((id) => createMockActivitiesApi().getActivity(id));

    const wrapper = mountActivityDetailView('17823400123', detailErrApi);
    await flushPromises();
    expect(wrapper.text()).toContain('Unable to load activity');
    expect(wrapper.text()).toContain('Detail service down');

    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry'))
      ?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('Morning Table Mesa Threshold');
    wrapper.unmount();

    const streamErrApi = createMockActivitiesApi();
    vi.spyOn(streamErrApi, 'getActivityStreams')
      .mockRejectedValueOnce(new Error('Stream timeout'))
      .mockImplementation((id, params) => createMockActivitiesApi().getActivityStreams(id, params));

    const streamWrapper = mountActivityDetailView('17823400123', streamErrApi);
    await flushPromises();
    expect(streamWrapper.text()).toContain('Stream telemetry unavailable');
    expect(streamWrapper.text()).toContain('Stream timeout');

    await streamWrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry stream'))
      ?.trigger('click');
    await flushPromises();
    expect(streamWrapper.text()).toContain('Telemetry Streams');
    streamWrapper.unmount();
  });

  it('ActivityDetailView auto-fetches lazy FIT, shows retry banner on error, and mounts FitUploadModal', async () => {
    const api = createMockActivitiesApi();
    const origParse = api.parseActivityFit.bind(api);
    vi.spyOn(api, 'parseActivityFit')
      .mockRejectedValueOnce(new Error('Provider temporarily unavailable'))
      .mockImplementation((id) => origParse(id));

    const wrapper = mountActivityDetailView('17823400075', api);
    await flushPromises();

    // Summary KPIs stay readable above the caution retry banner
    expect(wrapper.text()).toContain('Cherry Creek Steady Progression');
    expect(wrapper.text()).toContain("Couldn't fetch FIT telemetry");
    expect(wrapper.text()).toContain('Provider temporarily unavailable');

    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Fetch FIT Telemetry'))
      ?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('FIT Parsed');
    expect(wrapper.text()).toContain('Telemetry Streams');

    // Open FitUploadModal via Upload .fit file on a summary-only unavailable session
    const uploadWrapper = mountActivityDetailView('17823400110', api);
    await flushPromises();
    await uploadWrapper
      .findAll('button')
      .find((b) => b.text().includes('Upload .fit file'))
      ?.trigger('click');
    await flushPromises();
    const modal = uploadWrapper.findComponent(FitUploadModal);
    expect(modal.props('modelValue')).toBe(true);
    const fitFile = new File([new Uint8Array(64)], 'strength.fit', {
      type: 'application/octet-stream',
    });
    modal.vm.$emit('upload', { file: fitFile, name: 'Uploaded Strength FIT' });
    await flushPromises();

    uploadWrapper.unmount();
    wrapper.unmount();
  });
});
