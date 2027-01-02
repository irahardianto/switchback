import { describe, expect, it } from 'vitest';
import { ApiProblemError } from '@/lib/apiClient';
import { createMockProposalsApi } from './mock';

describe('createMockProposalsApi', () => {
  it('should filter proposals by status and plan_id and reject missing proposals with 404', async () => {
    const api = createMockProposalsApi();
    const all = await api.listProposals({ limit: 50 });
    expect(all.items.length).toBeGreaterThanOrEqual(1);

    const pending = await api.listProposals({ status: 'pending' });
    expect(pending.items.every((p) => p.status === 'pending')).toBe(true);

    const unknownPlan = await api.listProposals({ plan_id: 'plan-nonexistent' });
    expect(unknownPlan.items).toHaveLength(0);

    await expect(api.getProposal('missing')).rejects.toBeInstanceOf(ApiProblemError);
    await expect(api.acceptProposal('missing')).rejects.toBeInstanceOf(ApiProblemError);
    await expect(api.dismissProposal('missing')).rejects.toBeInstanceOf(ApiProblemError);
    await expect(api.escalateProposal('missing')).rejects.toBeInstanceOf(ApiProblemError);
  });

  it('should enforce decidable state transitions and return 409 conflicts on already decided proposals', async () => {
    const api = createMockProposalsApi();
    const pending = (await api.listProposals({ status: 'pending' })).items[0];
    if (!pending) throw new Error('Expected pending proposal');

    const loaded = await api.getProposal(pending.proposal_id);
    expect(loaded.proposal_id).toBe(pending.proposal_id);

    const escalated = await api.escalateProposal(pending.proposal_id, {
      message: 'Should I rest completely?',
    });
    expect(escalated.proposal.status).toBe('escalated');
    expect(escalated.conversation_id).toBeTruthy();

    const accepted = await api.acceptProposal(pending.proposal_id, { note: 'Taking it easy' });
    expect(accepted.proposal.status).toBe('accepted');

    await expect(api.acceptProposal(pending.proposal_id)).rejects.toMatchObject({ status: 409 });
    await expect(api.dismissProposal(pending.proposal_id)).rejects.toMatchObject({ status: 409 });
    await expect(api.escalateProposal(pending.proposal_id)).rejects.toMatchObject({ status: 409 });
  });

  it('should dismiss a pending proposal with reason', async () => {
    const api = createMockProposalsApi();
    const pending = (await api.listProposals({ status: 'pending' })).items[0];
    if (!pending) throw new Error('Expected pending proposal');

    const dismissed = await api.dismissProposal(pending.proposal_id, { reason: 'Feel strong' });
    expect(dismissed.status).toBe('dismissed');
    expect(dismissed.decision_note).toBe('Feel strong');
  });
});
