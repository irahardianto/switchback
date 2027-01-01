import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import type { ProposalResponse } from '../types';
import CoachInlineProposalCard from './CoachInlineProposalCard.vue';

function makeProposal(status: ProposalResponse['status']): ProposalResponse {
  return {
    proposal_id: 'prop-001',
    status,
    trigger: 'coach',
    severity: 'caution',
    title: 'Swap Threshold for Easy Zone 2',
    situational_brief: 'HRV dropped 19.2% below 30d baseline.',
    rationale: 'Protects primary Half Marathon block.',
    recommended_action: 'downgrade_today',
    decision_layer: 'jev',
    risk_scores: {
      overtraining_risk: 0.78,
      missed_key_session: 0.12,
      schedule_conflict: 0.22,
      confidence: 0.86,
    },
    affected_plan_ids: ['plan-hm-2027'],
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
          planned_duration_min: 55,
          planned_load: 62,
        },
        after: {
          date: '2026-12-31',
          title: 'Easy Aerobic Zone 2',
          planned_duration_min: 35,
          planned_load: 26,
        },
      },
    ],
    escalated_conversation_id: 'conv-8821',
    decision_note: null,
    decided_at: status === 'accepted' ? '2026-12-31T08:25:00Z' : null,
    expires_at: '2027-01-01T10:59:59Z',
    created_at: '2026-12-31T08:10:03Z',
    updated_at: '2026-12-31T08:10:03Z',
  };
}

describe('CoachInlineProposalCard', () => {
  it('emits accept and dismiss when pending', async () => {
    const wrapper = mount(CoachInlineProposalCard, {
      props: { proposal: makeProposal('pending') },
    });

    expect(wrapper.text()).toContain('Threshold Intervals 3x10m');
    expect(wrapper.text()).toContain('Easy Aerobic Zone 2');

    const buttons = wrapper.findAll('button');
    const dismissBtn = buttons.find((b) => b.text().includes('Dismiss'));
    const acceptBtn = buttons.find((b) => b.text().includes('Accept Adaptation'));

    await dismissBtn?.trigger('click');
    await acceptBtn?.trigger('click');

    expect(wrapper.emitted('dismiss')).toEqual([['prop-001']]);
    expect(wrapper.emitted('accept')).toEqual([['prop-001']]);
  });

  it('hides action buttons and displays Applied badge when accepted', () => {
    const wrapper = mount(CoachInlineProposalCard, {
      props: { proposal: makeProposal('accepted') },
    });

    expect(wrapper.findAll('button')).toHaveLength(0);
    expect(wrapper.text()).toContain('Applied');
  });

  it('renders null optional diff snapshot fields safely without 0 TSS or broken dates', () => {
    const proposal = makeProposal('pending');
    const nullFieldProposal: ProposalResponse = {
      ...proposal,
      diffs: [
        {
          diff_id: 'diff-null',
          operation: 'modify_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: 'sess-045',
          before: null,
          after: {
            date: null,
            title: 'Easy Aerobic Zone 2',
            intensity: null,
            planned_duration_min: null,
            planned_load: null,
          },
        },
      ],
    };

    const wrapper = mount(CoachInlineProposalCard, {
      props: { proposal: nullFieldProposal },
    });

    expect(wrapper.text()).toContain('Easy Aerobic Zone 2');
    expect(wrapper.text()).not.toContain('0 TSS');
    expect(wrapper.find('.sb-inline-prop__date').exists()).toBe(false);
    expect(wrapper.find('.sb-inline-prop__cell-metrics').exists()).toBe(false);
  });

  it('renders structured labels for added and skipped sessions without generic placeholders', () => {
    const proposal = makeProposal('pending');
    const structuredProposal: ProposalResponse = {
      ...proposal,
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
            intensity: 'easy',
            planned_duration_min: 30,
            planned_load: 20,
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
            title: 'Core & Posterior Durability',
            intensity: 'strength',
            planned_duration_min: 45,
            planned_load: 22,
          },
          after: null,
        },
      ],
    };

    const wrapper = mount(CoachInlineProposalCard, {
      props: { proposal: structuredProposal },
    });

    expect(wrapper.text()).toContain('New session added');
    expect(wrapper.text()).toContain('Easy Zone 2 session');
    expect(wrapper.text()).toContain('Session skipped for recovery');
    expect(wrapper.text()).not.toContain('Original session');
    expect(wrapper.text()).not.toContain('Adjusted session');
    expect(wrapper.findAll('.sb-inline-prop__strike')).toHaveLength(1);
  });
});
