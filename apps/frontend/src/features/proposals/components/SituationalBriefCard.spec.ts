import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import type { ProposalResponse } from '../types';
import SituationalBriefCard from './SituationalBriefCard.vue';

const PROPOSAL: ProposalResponse = {
  proposal_id: 'prop-001',
  status: 'pending',
  trigger: 'sync',
  severity: 'caution',
  title: 'Swap today’s threshold intervals',
  situational_brief:
    'Overnight HRV dropped -19% below your 30-day baseline (47.2 vs 58.4 ms), sleep contracted to 4.8h, and ACWR reached 1.42.',
  rationale: 'Protects Primary Half Marathon block.',
  recommended_action: 'downgrade_today',
  decision_layer: 'jev',
  risk_scores: {
    overtraining_risk: 0.78,
    missed_key_session: 0.12,
    schedule_conflict: 0.64,
    confidence: 0.86,
  },
  affected_plan_ids: ['plan-hm-2027', 'plan-z2-strength'],
  diffs: [],
  escalated_conversation_id: null,
  decision_note: null,
  decided_at: null,
  expires_at: '2027-01-01T10:59:59Z',
  created_at: '2026-12-31T08:10:03Z',
  updated_at: '2026-12-31T08:10:03Z',
};

describe('SituationalBriefCard', () => {
  it('renders telemetry delta chips and Jev triage summary in tabular mono', () => {
    const wrapper = mount(SituationalBriefCard, {
      props: { proposal: PROPOSAL },
    });

    expect(wrapper.text()).toContain('Jev System One');
    expect(wrapper.text()).toContain('Downgrade Today');
    expect(wrapper.text()).toContain('86% confidence');
    expect(wrapper.text()).toContain('-19%');
    expect(wrapper.text()).toContain('4.8h');
    expect(wrapper.text()).toContain('1.42');
    expect(wrapper.text()).toContain('78%');
    expect(wrapper.text()).toContain('64%');
  });
});
