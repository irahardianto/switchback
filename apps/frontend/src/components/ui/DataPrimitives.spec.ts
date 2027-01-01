import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import MetricValue from './MetricValue.vue';
import BaseEmptyState from './BaseEmptyState.vue';
import SparklineSvg from './SparklineSvg.vue';

describe('MetricValue', () => {
  it('applies tabular font-telemetry class to value and delta', () => {
    const wrapper = mount(MetricValue, {
      props: {
        label: 'HRV (7d)',
        value: '47.2',
        unit: 'ms',
        size: 'hero',
        delta: '-19.2%',
        deltaTone: 'caution',
        deltaDirection: 'down',
        baselineNote: 'vs 30d avg 58.4 ms',
      },
    });

    expect(wrapper.get('.sb-metric__value').classes()).toContain('font-telemetry');
    expect(wrapper.get('.sb-metric__delta').classes()).toContain('font-telemetry');
    expect(wrapper.text()).toContain('47.2');
    expect(wrapper.text()).toContain('ms');
    expect(wrapper.text()).toContain('vs 30d avg 58.4 ms');
  });
});

describe('BaseEmptyState', () => {
  it('renders topographic contour SVG motif, title, description, and CTA slot', () => {
    const wrapper = mount(BaseEmptyState, {
      props: {
        title: 'No plans yet',
        description: 'Create your first training plan to begin.',
      },
      slots: { action: '<button type="button">New Plan</button>' },
    });

    expect(wrapper.find('svg.sb-empty__motif').exists()).toBe(true);
    expect(wrapper.text()).toContain('No plans yet');
    expect(wrapper.text()).toContain('New Plan');
  });
});

describe('SparklineSvg', () => {
  it('renders polyline, area fill, baseline band, and endpoint dot for multiple values', () => {
    const wrapper = mount(SparklineSvg, {
      props: {
        values: [50, 54, 49, 58],
        baseline: 55,
        baselineBand: [52, 58],
        ariaLabel: 'HRV trend rising',
      },
    });

    expect(wrapper.get('svg').attributes('role')).toBe('img');
    expect(wrapper.get('svg').attributes('aria-label')).toBe('HRV trend rising');
    expect(wrapper.find('polyline').exists()).toBe(true);
    expect(wrapper.find('path').exists()).toBe(true);
    expect(wrapper.find('rect').exists()).toBe(true);
    expect(wrapper.find('circle').exists()).toBe(true);
  });

  it('handles empty and single-point series cleanly without crashing', () => {
    const empty = mount(SparklineSvg, { props: { values: [] } });
    expect(empty.find('polyline').exists()).toBe(false);
    expect(empty.find('line').exists()).toBe(true);

    const single = mount(SparklineSvg, { props: { values: [60] } });
    expect(single.find('polyline').exists()).toBe(false);
    expect(single.find('circle').exists()).toBe(true);
  });
});
