import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { ProposalSessionSnapshotSchema } from '../types';
import type { ProposalResponse } from '../types';
import ProposalDiffCard from './ProposalDiffCard.vue';

const PENDING_PROPOSAL: ProposalResponse = {
  proposal_id: 'prop-001',
  status: 'pending',
  trigger: 'sync',
  severity: 'caution',
  title: 'Swap today’s threshold intervals for Easy Zone 2 recovery',
  situational_brief: 'HRV -19%, sleep 4.8h, ACWR 1.42.',
  rationale: 'Protects Primary plan while trimming Supporting accessory work.',
  recommended_action: 'downgrade_today',
  decision_layer: 'jev',
  risk_scores: {
    overtraining_risk: 0.78,
    missed_key_session: 0.12,
    schedule_conflict: 0.64,
    confidence: 0.86,
  },
  affected_plan_ids: ['plan-hm-2027', 'plan-z2-strength'],
  diffs: [
    {
      diff_id: 'diff-1',
      operation: 'modify_session',
      plan_id: 'plan-hm-2027',
      plan_priority: 'primary',
      session_id: 'sess-045',
      before: {
        date: '2026-12-31',
        title: 'Threshold Intervals 3x10m',
        intensity: 'threshold',
        planned_duration_min: 55,
        planned_load: 62,
      },
      after: {
        date: '2026-12-31',
        title: 'Easy Aerobic Zone 2',
        intensity: 'easy',
        planned_duration_min: 35,
        planned_load: 26,
      },
    },
    {
      diff_id: 'diff-3',
      operation: 'scale_load',
      plan_id: 'plan-z2-strength',
      plan_priority: 'supporting',
      session_id: 'sess-203',
      before: {
        date: '2026-12-31',
        title: 'Core & Posterior Durability',
        intensity: 'strength',
        planned_duration_min: 45,
        planned_load: 22,
      },
      after: {
        date: '2026-12-31',
        title: 'Mobility & Hip Activation Trim',
        intensity: 'recovery',
        planned_duration_min: 25,
        planned_load: 12,
      },
    },
  ],
  escalated_conversation_id: null,
  decision_note: null,
  decided_at: null,
  expires_at: '2027-01-01T10:59:59Z',
  created_at: '2026-12-31T08:10:03Z',
  updated_at: '2026-12-31T08:10:03Z',
};

describe('ProposalDiffCard', () => {
  it('renders before/after diff rows, ripple strip, and emits accept/dismiss/discuss', async () => {
    const wrapper = mount(ProposalDiffCard, {
      props: { proposal: PENDING_PROPOSAL },
    });

    expect(wrapper.text()).toContain('Swap');
    expect(wrapper.text()).toContain('Trim');
    expect(wrapper.text()).toContain('−36 TSS');
    expect(wrapper.text()).toContain('Threshold Intervals 3x10m');
    expect(wrapper.text()).toContain('Easy Aerobic Zone 2');
    expect(wrapper.text()).toContain('Core & Posterior Durability trimmed 45m → 25m');

    const acceptBtn = wrapper.findAll('button').find((b) => b.text().includes('Accept Adaptation'));
    await acceptBtn?.trigger('click');
    expect(wrapper.emitted('accept')?.[0]).toEqual([PENDING_PROPOSAL]);

    const dismissBtn = wrapper.findAll('button').find((b) => b.text().includes('Dismiss'));
    await dismissBtn?.trigger('click');
    expect(wrapper.emitted('dismiss')?.[0]).toEqual([PENDING_PROPOSAL]);

    const coachBtn = wrapper
      .findAll('button')
      .find((b) => b.text().includes('Discuss with AI Coach'));
    await coachBtn?.trigger('click');
    expect(wrapper.emitted('discuss')?.[0]).toEqual([PENDING_PROPOSAL]);
  });

  it('disables triage buttons and displays loading spinner when busy accepting', () => {
    const wrapper = mount(ProposalDiffCard, {
      props: {
        proposal: PENDING_PROPOSAL,
        busy: true,
        busyAction: 'accept',
      },
    });

    const buttons = wrapper.findAll('button');
    for (const btn of buttons) {
      expect(btn.attributes('disabled')).toBeDefined();
    }
    expect(wrapper.find('.spinner').exists()).toBe(true);
  });

  it('hides accept/dismiss buttons and shows Applied state for accepted proposals', () => {
    const accepted: ProposalResponse = {
      ...PENDING_PROPOSAL,
      status: 'accepted',
      decision_note: 'Confirmed after flight.',
      decided_at: '2026-12-31T08:30:00Z',
    };

    const wrapper = mount(ProposalDiffCard, {
      props: { proposal: accepted },
    });

    expect(wrapper.text()).toContain('Applied');
    expect(wrapper.text()).toContain('Confirmed after flight.');
    expect(wrapper.text()).not.toContain('Accept Adaptation');
    expect(wrapper.text()).toContain('Discuss with AI Coach');
  });

  it('accepts and renders null optional snapshot fields safely', () => {
    const parsedAfter = ProposalSessionSnapshotSchema.parse({
      date: null,
      title: 'Easy Aerobic Zone 2',
      intensity: null,
      planned_duration_min: null,
      planned_load: null,
    });
    expect(parsedAfter.date).toBeNull();

    const nullFieldProposal: ProposalResponse = {
      ...PENDING_PROPOSAL,
      diffs: [
        {
          diff_id: 'diff-null',
          operation: 'modify_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: 'sess-045',
          before: null,
          after: parsedAfter,
        },
      ],
    };

    const wrapper = mount(ProposalDiffCard, {
      props: { proposal: nullFieldProposal },
    });

    expect(wrapper.text()).toContain('Easy Aerobic Zone 2');
    expect(wrapper.text()).not.toContain('0 TSS');
    expect(wrapper.find('.sb-diff-item__tss-delta').exists()).toBe(false);
    expect(wrapper.find('.sb-diff-item__shift-tag').exists()).toBe(false);
    expect(wrapper.find('.sb-diff-cell__metrics').exists()).toBe(false);
  });

  it('renders structured labels for add, skip, and missing-title snapshots', () => {
    const structuredProposal: ProposalResponse = {
      ...PENDING_PROPOSAL,
      diffs: [
        {
          diff_id: 'diff-add',
          operation: 'add_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: null,
          before: null,
          after: {
            date: '2027-01-01',
            title: null,
            intensity: 'recovery',
            planned_duration_min: 20,
            planned_load: 10,
          },
        },
        {
          diff_id: 'diff-skip',
          operation: 'skip_session',
          plan_id: 'plan-z2-strength',
          plan_priority: 'supporting',
          session_id: 'sess-203',
          before: {
            date: '2026-12-31',
            title: null,
            intensity: 'strength',
            planned_duration_min: 45,
            planned_load: 22,
          },
          after: null,
        },
      ],
    };

    const wrapper = mount(ProposalDiffCard, {
      props: { proposal: structuredProposal },
    });

    expect(wrapper.text()).toContain('New session added');
    expect(wrapper.text()).toContain('Recovery session');
    expect(wrapper.text()).toContain('Strength session');
    expect(wrapper.text()).toContain('Session skipped for recovery');
    expect(wrapper.text()).not.toContain('Original session');
    expect(wrapper.text()).not.toContain('Adjusted session');
  });
});
