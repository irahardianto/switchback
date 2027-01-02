import { afterEach, describe, expect, it, vi } from 'vitest';
import { mount } from '@vue/test-utils';
import { nextTick } from 'vue';
import { createMockReadinessApi } from '../api/mock';
import ReadinessHeroCard from './ReadinessHeroCard.vue';
import PhysiologyTrendsGrid from './PhysiologyTrendsGrid.vue';
import LifeEventModal from './LifeEventModal.vue';
import LifeEventsLogCard from './LifeEventsLogCard.vue';
import PmcFormChart from './PmcFormChart.vue';
import AcwrRiskChart from './AcwrRiskChart.vue';

vi.mock('vue-chartjs', () => ({
  Chart: {
    name: 'MockChart',
    props: ['data', 'options', 'type'],
    template: '<div class="mock-chart-canvas" :data-datasets="data?.datasets?.length ?? 0" />',
  },
  Line: {
    name: 'MockLine',
    props: ['data', 'options', 'plugins'],
    template: '<div class="mock-line-canvas" :data-datasets="data?.datasets?.length ?? 0" />',
  },
}));

describe('Readiness components', () => {
  afterEach(() => {
    document.body.innerHTML = '';
    document.body.style.overflow = '';
  });

  it('renders ReadinessHeroCard with score, badge, guardrails, and tabular load stats', async () => {
    const api = createMockReadinessApi();
    const overview = await api.getOverview();

    const wrapper = mount(ReadinessHeroCard, {
      props: {
        overview,
        todaySessionSummary: 'Threshold Intervals 3x10m · 55m · 62 TSS',
      },
    });

    expect(wrapper.text()).toContain('52');
    expect(wrapper.text()).toContain('Caution');
    expect(wrapper.text()).toContain('HRV Balance');
    expect(wrapper.text()).toContain('1.42');
    expect(wrapper.find('.font-telemetry').exists()).toBe(true);

    // Info icon beside ATL opens brief glossary popover
    const atlInfoBtn = wrapper.find('button[aria-label*="ATL"]');
    expect(atlInfoBtn.exists()).toBe(true);
    await atlInfoBtn.trigger('click');
    await nextTick();
    expect(document.body.textContent).toContain('Acute Training Load');
    expect(document.body.textContent).toContain('Learn more in Glossary');

    const logLifeEventBtn = wrapper
      .findAll('button')
      .find((b) => b.text().includes('Log Life Event'));
    await logLifeEventBtn?.trigger('click');
    expect(wrapper.emitted('logLifeEvent')).toHaveLength(1);
  });

  it('filters PhysiologyTrendsGrid cards according to visibleMetrics toggles', async () => {
    const api = createMockReadinessApi();
    const [overview, trends, wellness] = await Promise.all([
      api.getOverview(),
      api.getTrends(30),
      api.getWellness(),
    ]);

    const wrapper = mount(PhysiologyTrendsGrid, {
      props: {
        overview,
        trendPoints: trends.points,
        wellnessItems: wellness.items,
        visibleMetrics: {
          hrv: true,
          resting_hr: true,
          sleep: true,
          body_battery: false,
          stress: false,
          spo2: false,
        },
      },
    });

    expect(wrapper.text()).toContain('HRV (Overnight)');
    expect(wrapper.text()).toContain('Resting HR');
    expect(wrapper.text()).toContain('Sleep Duration');
    expect(wrapper.text()).not.toContain('Body Battery');
    expect(wrapper.text()).not.toContain('SpO2 Saturation');
  });

  it('renders PmcFormChart and AcwrRiskChart with accessible aria-label and data table toggle', async () => {
    const api = createMockReadinessApi();
    const trends = await api.getTrends(30);

    const pmc = mount(PmcFormChart, {
      props: { points: trends.points, showWindowToggle: true, selectedDays: 42 },
    });
    expect(pmc.find('[role="img"]').attributes('aria-label')).toContain('CTL 58.4');
    expect(pmc.find('table').exists()).toBe(false);
    const pmcTableBtn = pmc.findAll('button').find((b) => b.text().includes('Data table'));
    await pmcTableBtn?.trigger('click');
    expect(pmc.find('table').exists()).toBe(true);

    const acwr = mount(AcwrRiskChart, {
      props: { points: trends.points },
    });
    expect(acwr.find('[role="img"]').attributes('aria-label')).toContain('1.42');
    expect(acwr.text()).toContain('Caution');
    expect(acwr.find('button[aria-label*="ACWR"]').exists()).toBe(true);
  });

  it('renders em-dash gracefully when acwr and acwr_zone are null', async () => {
    const api = createMockReadinessApi();
    const [overview, trends] = await Promise.all([api.getOverview(), api.getTrends(30)]);

    const nullOverview = {
      ...overview,
      training_load: { ...overview.training_load, acwr: null, acwr_zone: null },
    };
    const hero = mount(ReadinessHeroCard, { props: { overview: nullOverview } });
    expect(hero.text()).toContain('— (building 28d baseline)');

    const nullPoints = trends.points.map((pt) => ({ ...pt, acwr: null }));
    const acwr = mount(AcwrRiskChart, { props: { points: nullPoints } });
    expect(acwr.find('[role="img"]').attributes('aria-label')).toContain('unavailable');
    expect(acwr.text()).toContain('No data');
    const acwrTableBtn = acwr.findAll('button').find((b) => b.text().includes('Data table'));
    await acwrTableBtn?.trigger('click');
    const firstRowCells = acwr.findAll('tbody tr')[0]?.findAll('td');
    expect(firstRowCells?.[1]?.text()).toBe('—');
    expect(firstRowCells?.[2]?.text()).toBe('—');
  });

  it('validates and emits create payload from LifeEventModal', async () => {
    const wrapper = mount(LifeEventModal, {
      props: {
        modelValue: true,
        defaultDate: '2026-12-31',
      },
      attachTo: document.body,
    });

    await nextTick();
    const form = document.body.querySelector<HTMLFormElement>('#life-event-form');
    expect(form).not.toBeNull();

    // Submit empty title should surface validation error and not emit create
    form?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await nextTick();
    expect(wrapper.emitted('create')).toBeUndefined();
    expect(document.body.textContent).toContain('Title is required.');

    const titleInput = document.body.querySelector<HTMLInputElement>('input[type="text"]');
    expect(titleInput).not.toBeNull();
    if (titleInput) {
      titleInput.value = 'Flight to Boulder';
      titleInput.dispatchEvent(new Event('input', { bubbles: true }));
    }
    await nextTick();

    form?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await nextTick();

    const emitted = wrapper.emitted('create');
    expect(emitted).toHaveLength(1);
    expect(emitted?.[0]?.[0]).toMatchObject({
      kind: 'travel',
      title: 'Flight to Boulder',
      start_date: '2026-12-31',
      severity: 'moderate',
    });
    wrapper.unmount();
  });

  it('renders LifeEventsLogCard empty state and event actions', async () => {
    const emptyWrapper = mount(LifeEventsLogCard, { props: { events: [] } });
    expect(emptyWrapper.text()).toContain('No life events logged');

    const api = createMockReadinessApi();
    const { items } = await api.listLifeEvents();
    const listWrapper = mount(LifeEventsLogCard, { props: { events: items } });
    expect(listWrapper.text()).toContain('Red-eye flight to Denver');

    const deleteButtons = listWrapper.findAll('button').filter((b) => b.text().includes('Delete'));
    await deleteButtons[0]?.trigger('click');
    expect(listWrapper.emitted('delete')).toHaveLength(1);
  });
});
