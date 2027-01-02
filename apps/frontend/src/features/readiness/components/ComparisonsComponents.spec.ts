import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mount } from '@vue/test-utils';
import { buildMockComparisonsResponse } from '../api/mockComparisons';
import AnnualComparisonTable from './AnnualComparisonTable.vue';
import ComparisonMetricCard from './ComparisonMetricCard.vue';
import ComparisonsSection from './ComparisonsSection.vue';
import HistoryUnlockCard from './HistoryUnlockCard.vue';
import YtdComparisonChart from './YtdComparisonChart.vue';

vi.mock('vue-chartjs', () => ({
  Bar: {
    name: 'MockBar',
    props: ['data', 'options'],
    template: '<div data-testid="mock-bar-chart" />',
  },
  Line: {
    name: 'MockLine',
    props: ['data', 'options'],
    template: '<div data-testid="mock-line-chart" />',
  },
}));

const RouterLinkStub = {
  props: { to: { type: String, required: true } },
  template: '<a :href="to"><slot /></a>',
};

describe('Comparisons components', () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it('HistoryUnlockCard renders dynamic CTA, hides for 2y+ history, and persists bucket dismissal', async () => {
    const shortWrapper = mount(HistoryUnlockCard, {
      props: {
        coverage: {
          earliest_activity_date: '2026-12-01',
          earliest_wellness_date: '2026-12-01',
          total_activities: 12,
          total_wellness_days: 33,
          years_covered: [2026],
        },
        asOfDate: '2027-01-02',
      },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(shortWrapper.text()).toContain('Showing 33 days of history');
    expect(shortWrapper.get('a').attributes('href')).toBe('/settings#data-sync');

    await shortWrapper.get('button[aria-label="Dismiss history suggestion"]').trigger('click');
    expect(shortWrapper.text()).toBe('');
    expect(window.localStorage.getItem('switchback-dismiss-history-hint-v1')).toBe('lt90');

    // Different bucket (< 1y) still displays despite lt90 dismissal
    const lt365Wrapper = mount(HistoryUnlockCard, {
      props: {
        coverage: {
          earliest_activity_date: '2026-06-01',
          earliest_wellness_date: '2026-06-01',
          total_activities: 100,
          total_wellness_days: 200,
          years_covered: [2026],
        },
        asOfDate: '2026-12-31',
      },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(lt365Wrapper.text()).toContain('Unlock Year-over-Year comparisons');

    const fullWrapper = mount(HistoryUnlockCard, {
      props: {
        coverage: {
          earliest_activity_date: '2024-01-04',
          earliest_wellness_date: '2024-01-04',
          total_activities: 800,
          total_wellness_days: 1090,
          years_covered: [2027, 2026, 2025, 2024],
        },
        asOfDate: '2027-01-02',
      },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(fullWrapper.text()).toBe('');
  });

  it('ComparisonMetricCard renders positive, caution, and missing-baseline delta rows', () => {
    const wrapper = mount(ComparisonMetricCard, {
      props: {
        card: {
          id: 'recovery',
          label: 'Recovery (HRV & RHR)',
          value: '64',
          unit: 'ms',
          secondary: 'RHR 48 bpm',
          deltas: [
            {
              prefix: 'MoM',
              text: '+3 ms',
              baselineLabel: 'Dec 2026',
              direction: 'up',
              tone: 'ready',
              missing: false,
            },
            {
              prefix: 'YoY',
              text: 'No Jan 2026 data',
              baselineLabel: 'Jan 2026',
              direction: 'flat',
              tone: 'neutral',
              missing: true,
            },
          ],
        },
      },
    });
    expect(wrapper.text()).toContain('Recovery (HRV & RHR)');
    expect(wrapper.text()).toContain('+3 ms');
    expect(wrapper.text()).toContain('No Jan 2026 data');
  });

  it('YtdComparisonChart switches modes, toggles legend pills, and expands accessible data table', async () => {
    const report = buildMockComparisonsResponse({ as_of_date: '2027-01-02', years: 3 });
    const wrapper = mount(YtdComparisonChart, {
      props: { report, units: 'metric' },
    });

    expect(wrapper.find('[data-testid="mock-bar-chart"]').exists()).toBe(true);
    const runPill = wrapper.findAll('button[aria-pressed]').find((b) => b.text().trim() === 'Run');
    expect(runPill?.attributes('aria-pressed')).toBe('true');
    await runPill?.trigger('click');
    expect(runPill?.attributes('aria-pressed')).toBe('false');

    await wrapper
      .findAll('button[role="radio"]')
      .find((b) => b.text().trim() === 'Distance')
      ?.trigger('click');
    await wrapper
      .findAll('button[role="radio"]')
      .find((b) => b.text().trim() === 'Annual Volume')
      ?.trigger('click');
    expect(wrapper.find('[data-testid="mock-bar-chart"]').exists()).toBe(true);

    await wrapper
      .findAll('button[role="radio"]')
      .find((b) => b.text().trim() === 'Benchmarks')
      ?.trigger('click');
    expect(wrapper.find('[data-testid="mock-line-chart"]').exists()).toBe(true);
    await wrapper
      .findAll('button[role="radio"]')
      .find((b) => b.text().trim() === 'CSS')
      ?.trigger('click');

    const tableToggle = wrapper.findAll('button').find((b) => b.text().includes('Show data table'));
    await tableToggle?.trigger('click');
    expect(wrapper.find('table').exists()).toBe(true);
    expect(wrapper.text()).toContain('/100m');
  });

  it('AnnualComparisonTable renders sortable 9-column desktop table and mobile cards', async () => {
    const report = buildMockComparisonsResponse({ as_of_date: '2027-01-02', years: 3 });
    const wrapper = mount(AnnualComparisonTable, {
      props: { report, units: 'metric' },
    });

    expect(wrapper.findAll('thead th')).toHaveLength(9);
    expect(wrapper.findAll('.sb-annual-mcard')).toHaveLength(3);
    expect(wrapper.text()).toContain('reflects Jan 1 – Jan 2 (YTD)');

    const yearTh = wrapper.findAll('thead th')[0];
    expect(yearTh?.attributes('aria-sort')).toBe('descending');
    await yearTh?.get('button').trigger('click');
    expect(yearTh?.attributes('aria-sort')).toBe('ascending');

    const hoursTh = wrapper.findAll('thead th')[2];
    await hoursTh?.get('button').trigger('click');
    expect(hoursTh?.attributes('aria-sort')).toBe('descending');
  });

  it('ComparisonsSection renders loading, error retry, empty state, and full loaded state', async () => {
    const loadWrapper = mount(ComparisonsSection, {
      props: { report: null, loading: true, error: null },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(loadWrapper.text()).toBe('');

    const errWrapper = mount(ComparisonsSection, {
      props: { report: null, loading: false, error: 'Backend offline' },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(errWrapper.text()).toContain('Backend offline');
    await errWrapper.get('button').trigger('click');
    expect(errWrapper.emitted('retry')).toHaveLength(1);

    const emptyReport = buildMockComparisonsResponse({ as_of_date: '2027-01-02', years: 2 });
    const emptyWrapper = mount(ComparisonsSection, {
      props: {
        report: {
          ...emptyReport,
          coverage: {
            earliest_activity_date: null,
            earliest_wellness_date: null,
            total_activities: 0,
            total_wellness_days: 0,
            years_covered: [],
          },
        },
        loading: false,
        error: null,
      },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(emptyWrapper.text()).toContain('No historical data yet');

    const fullWrapper = mount(ComparisonsSection, {
      props: { report: emptyReport, loading: false, error: null },
      global: { stubs: { RouterLink: RouterLinkStub } },
    });
    expect(fullWrapper.text()).toContain('Total Load & CTL');
    expect(fullWrapper.text()).toContain('Multi-Year Comparison');
    expect(fullWrapper.text()).toContain('Annual & Benchmark Summary');
  });
});
