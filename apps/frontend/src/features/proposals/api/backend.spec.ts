import { describe, expect, it, vi } from 'vitest';
import type { ApiClient, RequestOptions } from '@/lib/apiClient';
import { createBackendProposalsApi } from './backend';

function createStubClient() {
  const get = vi.fn<(path: string, options?: RequestOptions) => Promise<unknown>>();
  const post =
    vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const put = vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const patch =
    vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const del = vi
    .fn<(path: string, options?: RequestOptions) => Promise<void>>()
    .mockResolvedValue(undefined);
  const postForm =
    vi.fn<(path: string, formData: FormData, options?: RequestOptions) => Promise<unknown>>();
  const openStream = vi.fn<ApiClient['openStream']>();

  const client: ApiClient = {
    get: <T>(path: string, options?: RequestOptions) =>
      (options !== undefined ? get(path, options) : get(path)) as Promise<T>,
    post: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? post(path, body, options) : post(path, body)) as Promise<T>,
    put: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? put(path, body, options) : put(path, body)) as Promise<T>,
    patch: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? patch(path, body, options) : patch(path, body)) as Promise<T>,
    delete: (path: string, options?: RequestOptions) =>
      options !== undefined ? del(path, options) : del(path),
    postForm: <T>(path: string, formData: FormData, options?: RequestOptions) =>
      (options !== undefined
        ? postForm(path, formData, options)
        : postForm(path, formData)) as Promise<T>,
    openStream: (path: string, body: unknown, options?: RequestOptions) =>
      options !== undefined ? openStream(path, body, options) : openStream(path, body),
  };

  return { client, get, post };
}

const VALID_PROPOSAL = {
  proposal_id: 'prop-001',
  status: 'pending',
  trigger: 'sync',
  severity: 'caution',
  title: 'Swap today’s threshold run for Easy Zone 2',
  situational_brief: 'HRV dropped 19.2%, 4.8h sleep, ACWR 1.42.',
  rationale: 'Protects Primary HM plan.',
  recommended_action: 'downgrade_today',
  decision_layer: 'jev',
  risk_scores: {
    overtraining_risk: 0.78,
    missed_key_session: 0.12,
    schedule_conflict: 0.22,
    confidence: 0.86,
  },
  affected_plan_ids: ['plan-hm-2027'],
  diffs: [],
  escalated_conversation_id: null,
  decision_note: null,
  decided_at: null,
  expires_at: '2027-01-01T10:59:59Z',
  created_at: '2026-12-31T08:10:03Z',
  updated_at: '2026-12-31T08:10:03Z',
};

describe('createBackendProposalsApi', () => {
  it('lists proposals with optional status filter and validates envelope', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({
      items: [VALID_PROPOSAL],
      next_cursor: null,
      has_more: false,
      total_count: 1,
    });
    const api = createBackendProposalsApi(client);

    const list = await api.listProposals({ status: 'pending', limit: 20 });
    expect(list.items).toHaveLength(1);
    expect(get).toHaveBeenCalledWith('/api/v1/proposals', {
      query: { status: 'pending', limit: 20 },
    });
  });

  it('posts 1-click accept and validates updated proposal response', async () => {
    const { client, post } = createStubClient();
    post.mockResolvedValue({
      proposal: { ...VALID_PROPOSAL, status: 'accepted', decided_at: '2026-12-31T09:00:00Z' },
      updated_plan_ids: ['plan-hm-2027'],
      updated_session_ids: ['sess-045'],
    });
    const api = createBackendProposalsApi(client);

    const result = await api.acceptProposal('prop-001', { note: 'Confirmed' });
    expect(result.proposal.status).toBe('accepted');
    expect(result.updated_session_ids).toEqual(['sess-045']);
    expect(post).toHaveBeenCalledWith('/api/v1/proposals/prop-001/accept', { note: 'Confirmed' });
  });

  it('escalates a proposal to AI Coach and validates conversation_id', async () => {
    const { client, post } = createStubClient();
    post.mockResolvedValue({
      proposal: {
        ...VALID_PROPOSAL,
        status: 'escalated',
        escalated_conversation_id: 'conv-8821',
      },
      conversation_id: 'conv-8821',
    });
    const api = createBackendProposalsApi(client);

    const escalated = await api.escalateProposal('prop-001');
    expect(escalated.conversation_id).toBe('conv-8821');
    expect(escalated.proposal.status).toBe('escalated');
    expect(post).toHaveBeenCalledWith('/api/v1/proposals/prop-001/escalate', {});
  });

  it('rejects malformed proposal payloads via Zod', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({ proposal_id: 'prop-001', status: 'invalid-status' });
    const api = createBackendProposalsApi(client);

    await expect(api.getProposal('prop-001')).rejects.toThrow();
  });

  it('validates aligned intensity enum and nullish session_id on proposal diffs', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({
      ...VALID_PROPOSAL,
      diffs: [
        {
          diff_id: 'diff-add-1',
          operation: 'add_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: null,
          before: null,
          after: {
            date: '2027-01-01',
            title: 'Easy Shakeout',
            intensity: 'easy',
            planned_duration_min: 30,
            planned_load: 20,
          },
        },
      ],
    });
    const api = createBackendProposalsApi(client);

    const parsed = await api.getProposal('prop-001');
    expect(parsed.diffs[0]?.session_id).toBeNull();
    expect(parsed.diffs[0]?.after?.intensity).toBe('easy');

    get.mockResolvedValueOnce({
      ...VALID_PROPOSAL,
      diffs: [
        {
          diff_id: 'diff-bad-intensity',
          operation: 'add_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: null,
          before: null,
          after: {
            intensity: 'sprint_max',
          },
        },
      ],
    });
    await expect(api.getProposal('prop-001')).rejects.toThrow();
  });
});
