import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import type { UnifiedScheduleResponse } from '../types';
import UnifiedScheduleGrid from './UnifiedScheduleGrid.vue';

const SCHEDULE: UnifiedScheduleResponse = {
  start_date: '2026-12-28',
  end_date: '2027-01-03',
  weekly_budget_load: 420,
  weekly_planned_load: 395,
  weekly_completed_load: 188,
  days: [
    {
      date: '2026-12-31',
      readiness_score: 52,
      daily_budget_load: 60,
      planned_load: 84,
      completed_load: 0,
      has_conflict: true,
      conflict_reason: 'Stacked threshold and strength sessions exceed caution envelope.',
      sessions: [
        {
          session_id: 'sess-045',
          plan_id: 'plan-hm-2027',
          plan_title: 'Sub-1:45 Half Marathon',
          plan_priority: 'primary',
          sport: 'running',
          title: 'Threshold Intervals 3x10m',
          intensity: 'threshold',
          planned_duration_min: 55,
          planned_load: 62,
          status: 'scheduled',
        },
        {
          session_id: 'sess-203',
          plan_id: 'plan-z2-strength',
          plan_title: 'Zone 2 Aerobic Base & Strength',
          plan_priority: 'supporting',
          sport: 'strength',
          title: 'Core & Posterior Durability',
          intensity: 'strength',
          planned_duration_min: 45,
          planned_load: 22,
          status: 'scheduled',
        },
      ],
      completed_activities: [],
    },
    {
      date: '2027-01-01',
      readiness_score: 74,
      daily_budget_load: 65,
      planned_load: 0,
      completed_load: 0,
      has_conflict: false,
      conflict_reason: null,
      sessions: [],
      completed_activities: [],
    },
  ],
};

describe('UnifiedScheduleGrid', () => {
  it('renders unified weekly budget breakdown, conflict alerts, and rest day fallback', () => {
    const wrapper = mount(UnifiedScheduleGrid, {
      props: { schedule: SCHEDULE },
    });

    expect(wrapper.text()).toContain('1 conflict day');
    expect(wrapper.text()).toContain('Planned 395 / Budget 420 TSS');
    expect(wrapper.text()).toContain('52 Caution');
    expect(wrapper.text()).toContain('84 / 60 TSS');
    expect(wrapper.text()).toContain(
      'Stacked threshold and strength sessions exceed caution envelope.',
    );
    expect(wrapper.text()).toContain('Threshold Intervals 3x10m');
    expect(wrapper.text()).toContain('Core & Posterior Durability');
    expect(wrapper.text()).toContain('Recovery / Unscheduled');
    expect(wrapper.find('[aria-label="Weekly unified schedule"]').attributes('tabindex')).toBe('0');
  });
});
