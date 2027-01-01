import { describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import { COACH_API_KEY } from '../api';
import type { CoachApi } from '../api';
import { createMockCoachApi } from '../api/mock';
import type { CoachSseEvent } from '../types';
import { useCoachStore } from './coach.store';

const DummyRoot = { template: '<div />' };

function setupStoreWithApi(api: CoachApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const app = createApp(DummyRoot);
  app.use(pinia);
  app.provide(COACH_API_KEY, api);
  const store = app.runWithContext(() => useCoachStore());
  return { store, app };
}

describe('useCoachStore', () => {
  it('throws a clear error when COACH_API_KEY is not provided', () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp(DummyRoot);
    app.use(pinia);

    expect(() => app.runWithContext(() => useCoachStore())).toThrow(/COACH_API_KEY not provided/);
  });

  it('loads conversations, streams reply with tool calls, proposal card, and form cues', async () => {
    const mockApi = createMockCoachApi({ chunkDelayMs: 0 });
    const { store } = setupStoreWithApi(mockApi);

    await store.loadConversations();
    expect(store.conversations.length).toBeGreaterThanOrEqual(2);

    await store.selectConversation('conv-8821');
    expect(store.activeConversation?.messages).toHaveLength(2);

    await store.sendMessage('Please swap today to easy Z2 and give me a glute drill');
    expect(store.streaming).toBe(false);
    expect(store.streamError).toBeNull();

    const lastMessage = store.messages.at(-1);
    expect(lastMessage?.role).toBe('assistant');
    expect(lastMessage?.tool_calls.length).toBeGreaterThanOrEqual(2);
    expect(lastMessage?.proposal_cards).toHaveLength(1);
    expect(lastMessage?.form_cues).toHaveLength(1);
    expect(lastMessage?.usage?.provider).toBe('mock');
    expect(['modify_plan', 'form_guidance']).toContain(lastMessage?.usage?.intent);
  });

  it('aborts active streaming cleanly via stopGenerating without surfacing an error', async () => {
    const mockApi = createMockCoachApi({ chunkDelayMs: 0 });
    let notifyPaused!: () => void;
    const pausedPromise = new Promise<void>((resolve) => {
      notifyPaused = resolve;
    });

    vi.spyOn(mockApi, 'streamMessage').mockImplementation(
      async function* (_convId, _payload, options): AsyncGenerator<CoachSseEvent> {
        yield {
          type: 'meta',
          data: {
            conversation_id: 'conv-8821',
            user_message_id: 'u-100',
            assistant_message_id: 'a-100',
            decision_layer: 'mock',
            intent: 'general_qa',
            provider: 'mock',
            model: 'mock-v1',
            correlation_id: 'corr-1',
          },
        };
        yield { type: 'delta', data: { message_id: 'a-100', text: 'First token ' } };

        await new Promise<void>((_resolve, reject) => {
          if (options?.signal?.aborted) {
            reject(new DOMException('Aborted', 'AbortError'));
            return;
          }
          options?.signal?.addEventListener('abort', () => {
            reject(new DOMException('Aborted', 'AbortError'));
          });
          notifyPaused();
        });
      },
    );

    const { store } = setupStoreWithApi(mockApi);
    await store.selectConversation('conv-8821');

    const sendPromise = store.sendMessage('Keep going until aborted');
    await pausedPromise;

    expect(store.streaming).toBe(true);
    store.stopGenerating();
    await sendPromise;

    expect(store.streaming).toBe(false);
    expect(store.streamError).toBeNull();
    expect(store.messages.at(-1)?.content).toBe('First token ');
  });

  it('accepts and dismisses inline proposal cards and updates message state', async () => {
    const mockApi = createMockCoachApi({ chunkDelayMs: 0 });
    const { store } = setupStoreWithApi(mockApi);

    await store.selectConversation('conv-8821');
    const acceptRes = await store.acceptProposal('prop-001');
    expect(acceptRes.proposal.status).toBe('accepted');

    const updatedCard = store.messages.at(-1)?.proposal_cards[0];
    expect(updatedCard?.status).toBe('accepted');

    // Second decision fails with 409 Conflict
    await expect(store.dismissProposal('prop-001')).rejects.toBeInstanceOf(ApiProblemError);
  });

  it('prefills draftPrompt and attaches context via openWithContext', async () => {
    const mockApi = createMockCoachApi({ chunkDelayMs: 0 });
    const createSpy = vi.spyOn(mockApi, 'createConversation');
    const { store } = setupStoreWithApi(mockApi);

    await store.selectConversation('conv-8821');
    store.openWithContext('Can we move Thursday threshold to Friday?', {
      proposalId: 'prop-999',
      planId: 'plan-hm-2027',
      title: 'Proposal prop-999 discussion',
    });

    expect(store.activeConversationId).toBeNull();
    expect(store.draftPrompt).toBe('Can we move Thursday threshold to Friday?');

    await store.sendMessage(store.draftPrompt);
    expect(createSpy).toHaveBeenCalledWith({
      title: 'Proposal prop-999 discussion',
      proposal_id: 'prop-999',
      plan_id: 'plan-hm-2027',
    });
    expect(store.draftPrompt).toBe('');
  });

  it('deletes active conversation and clears selection cleanly', async () => {
    const mockApi = createMockCoachApi({ chunkDelayMs: 0 });
    const { store } = setupStoreWithApi(mockApi);

    await store.loadConversations();
    await store.selectConversation('conv-8821');
    await store.deleteConversation('conv-8821');

    expect(store.activeConversationId).toBeNull();
    expect(store.activeConversation).toBeNull();
    expect(store.conversations.some((c) => c.conversation_id === 'conv-8821')).toBe(false);
  });
});
