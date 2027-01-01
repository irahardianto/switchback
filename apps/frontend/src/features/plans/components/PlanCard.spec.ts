import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import type { PlanBenchmarksResponse, PlanSummary } from '../types';
import PlanCard from './PlanCard.vue';

const PRIMARY_PLAN: PlanSummary = {
  plan_id: 'plan-hm-2027',
  title: 'Sub-1:45 Half Marathon',
  kind: 'date_bound',
  priority: 'primary',
  status: 'active',
  sports: ['running'],
  start_date: '2026-12-01',
  target_date: '2027-04-18',
  goal_metric: {
    metric_type: 'race_time_sec',
    distance_label: 'Half Marathon',
    target_value: 6300,
    unit: 'sec',
  },
  weekly_target_hours: 6.0,
  weekly_target_load: 320,
  progress_pct: 28,
  adherence_pct: 88,
  current_phase: 'Base Build · Week 4',
  notes: 'Protect threshold quality.',
};

const SUPPORTING_PLAN: PlanSummary = {
  plan_id: 'plan-z2-strength',
  title: 'Zone 2 Aerobic Base & Strength',
  kind: 'ongoing',
  priority: 'supporting',
  status: 'active',
  sports: ['cycling', 'strength'],
  start_date: '2026-11-15',
  target_date: null,
  goal_metric: {
    metric_type: 'weekly_zone2_min',
    distance_label: 'Weekly Z2 Aerobic',
    target_value: 180,
    unit: 'min',
  },
  weekly_target_hours: 4.5,
  weekly_target_load: 150,
  progress_pct: 74,
  adherence_pct: 92,
  current_phase: 'Ongoing Maintenance',
  notes: null,
};

const PLAN_BENCHMARKS: PlanBenchmarksResponse = {
  plan_id: 'plan-hm-2027',
  kind: 'date_bound',
  computed_at: '2026-12-31T08:10:03Z',
  goal_metric: PRIMARY_PLAN.goal_metric,
  current_projection: 5740,
  delta_to_goal: -560,
  on_track: true,
  benchmarks: [
    { label: '5K Projection', value: 1248, unit: 'sec', trend_30d: -18 },
    { label: 'HM Projection', value: 5740, unit: 'sec', trend_30d: -85 },
  ],
};

describe('PlanCard', () => {
  it('renders Primary date-bound plan with countdown, progress, and tabular benchmarks', () => {
    const wrapper = mount(PlanCard, {
      props: {
        plan: PRIMARY_PLAN,
        benchmarks: PLAN_BENCHMARKS,
        referenceDate: '2026-12-31',
      },
    });

    expect(wrapper.text()).toContain('Primary');
    expect(wrapper.text()).toContain('Date-bound');
    expect(wrapper.text()).toContain('Sub-1:45 Half Marathon');
    expect(wrapper.text()).toContain('108d left');
    expect(wrapper.text()).toContain('28%');
    expect(wrapper.text()).toContain('On track');
    expect(wrapper.text()).toContain('1:35:40');
    expect(wrapper.find('[role="progressbar"]').attributes('aria-valuenow')).toBe('28');
    expect(wrapper.text()).not.toContain('Promote to Primary');
  });

  it('renders Supporting ongoing plan with Promote to Primary action and emits events', async () => {
    const wrapper = mount(PlanCard, {
      props: { plan: SUPPORTING_PLAN },
    });

    expect(wrapper.text()).toContain('Supporting');
    expect(wrapper.text()).toContain('Ongoing');
    expect(wrapper.text()).toContain('Promote to Primary');

    const promoteBtn = wrapper.findAll('button').find((b) => b.text().includes('Promote'));
    await promoteBtn?.trigger('click');
    expect(wrapper.emitted('promote')?.[0]).toEqual([SUPPORTING_PLAN]);

    await wrapper.get(`[aria-label="Edit ${SUPPORTING_PLAN.title}"]`).trigger('click');
    expect(wrapper.emitted('edit')?.[0]).toEqual([SUPPORTING_PLAN]);

    await wrapper.get(`[aria-label="Delete ${SUPPORTING_PLAN.title}"]`).trigger('click');
    expect(wrapper.emitted('delete')?.[0]).toEqual([SUPPORTING_PLAN]);
  });

  it('filters out Swim CSS and Cycling FTP from a Running plan and formats CSS for Swim plans', () => {
    const mixedBenchmarks: PlanBenchmarksResponse = {
      ...PLAN_BENCHMARKS,
      benchmarks: [
        { label: '5K Projection', value: 1248, unit: 'sec', trend_30d: -18 },
        { label: 'HM Projection', value: 5740, unit: 'sec', trend_30d: -85 },
        { label: 'Estimated FTP', value: 268, unit: 'W', trend_30d: 8 },
        { label: 'Power / Weight', value: 3.7, unit: 'W/kg', trend_30d: 0.14 },
        { label: 'Critical Swim Speed', value: 106, unit: 'sec/100m', trend_30d: -2 },
        { label: 'Weekly Zone 2', value: 184, unit: 'min', trend_30d: 22 },
      ],
    };

    const runWrapper = mount(PlanCard, {
      props: { plan: PRIMARY_PLAN, benchmarks: mixedBenchmarks },
    });
    expect(runWrapper.text()).toContain('HM Projection');
    expect(runWrapper.text()).toContain('Weekly Zone 2');
    expect(runWrapper.text()).not.toContain('Critical Swim Speed');
    expect(runWrapper.text()).not.toContain('106 sec/100m');
    expect(runWrapper.text()).not.toContain('Estimated FTP');

    const swimPlan: PlanSummary = {
      ...SUPPORTING_PLAN,
      plan_id: 'plan-swim',
      title: 'Masters 1500m Build',
      sports: ['swimming'],
      goal_metric: null,
    };
    const swimWrapper = mount(PlanCard, {
      props: { plan: swimPlan, benchmarks: mixedBenchmarks },
    });
    expect(swimWrapper.text()).toContain('Critical Swim Speed');
    expect(swimWrapper.text()).toContain('1:46 /100m');
    expect(swimWrapper.text()).toContain('−2s');
    expect(swimWrapper.text()).not.toContain('HM Projection');
    expect(swimWrapper.text()).not.toContain('Estimated FTP');

    const bikePlan: PlanSummary = {
      ...SUPPORTING_PLAN,
      plan_id: 'plan-bike',
      title: 'Gravel Threshold Build',
      sports: ['cycling'],
      goal_metric: null,
    };
    const bikeWrapper = mount(PlanCard, {
      props: { plan: bikePlan, benchmarks: mixedBenchmarks },
    });
    expect(bikeWrapper.text()).toContain('Estimated FTP');
    expect(bikeWrapper.text()).toContain('3.70 W/kg');
    expect(bikeWrapper.text()).not.toContain('Critical Swim Speed');
    expect(bikeWrapper.text()).not.toContain('HM Projection');
  });
});
