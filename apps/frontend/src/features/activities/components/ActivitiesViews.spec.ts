import { describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { AUTH_API_KEY } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import ActivitiesView from '@/views/ActivitiesView.vue';
import ActivityDetailView from '@/views/ActivityDetailView.vue';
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

    // Strength activity without high-res stream data shows crisp inline notice
    const noStreamWrapper = mountActivityDetailView('17823400110');
    await flushPromises();
    expect(noStreamWrapper.text()).toContain("High-resolution stream data isn't available");

    // Non-existent activity shows 404 recovery empty state
    const notFoundWrapper = mountActivityDetailView('unknown-id-404');
    await flushPromises();
    expect(notFoundWrapper.text()).toContain('Activity not found');
  });
});
