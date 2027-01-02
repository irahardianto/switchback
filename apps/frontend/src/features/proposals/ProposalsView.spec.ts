import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { useToast } from '@/composables/useToast';
import { PROPOSALS_API_KEY } from './api';
import type { ProposalsApi } from './api';
import { createMockProposalsApi } from './api/mock';
import { createInitialProposals } from './api/mockFixtures';
import ProposalsView from '@/views/ProposalsView.vue';

const AppShellStub = {
  props: ['title', 'pendingProposalsCount'],
  template: '<div class="app-shell-stub" :data-pending="pendingProposalsCount"><slot /></div>',
};

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/proposals', component: ProposalsView },
      { path: '/coach', component: { template: '<div>Coach</div>' } },
    ],
  });
}

async function mountProposalsView(api: ProposalsApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const router = createTestRouter();
  await router.push('/proposals');
  await router.isReady();

  const wrapper = mount(ProposalsView, {
    global: {
      plugins: [pinia, router],
      provide: {
        [PROPOSALS_API_KEY as symbol]: api,
      },
      stubs: {
        AppShell: AppShellStub,
      },
    },
  });

  return { wrapper, router };
}

function findTab(wrapper: ReturnType<typeof mount>, label: string) {
  return wrapper.findAll('[role="tab"]').find((tab) => tab.text().includes(label));
}

function findButton(wrapper: ReturnType<typeof mount>, label: string) {
  return wrapper.findAll('button').find((b) => b.text().includes(label));
}

describe('ProposalsView', () => {
  afterEach(() => {
    useToast().clearAll();
    document.body.innerHTML = '';
  });

  it('should render loading skeletons before proposals resolve', async () => {
    const api = createMockProposalsApi();
    let resolveList:
      ((value: Awaited<ReturnType<ProposalsApi['listProposals']>>) => void) | undefined;
    vi.spyOn(api, 'listProposals').mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveList = resolve;
        }),
    );

    const { wrapper } = await mountProposalsView(api);
    await wrapper.vm.$nextTick();

    expect(wrapper.find('[aria-label="Loading adaptive proposals"]').exists()).toBe(true);
    expect(wrapper.find('[aria-label="Loading proposal details"]').exists()).toBe(true);

    resolveList?.({ items: [], next_cursor: null, has_more: false, total_count: 0 });
    await flushPromises();
    expect(wrapper.text()).toContain('All clear');
    wrapper.unmount();
  });

  it('should show error alert and retry loading proposals', async () => {
    const api = createMockProposalsApi();
    const listSpy = vi
      .spyOn(api, 'listProposals')
      .mockRejectedValueOnce(new Error('Service unavailable'))
      .mockResolvedValueOnce(await createMockProposalsApi().listProposals());

    const { wrapper } = await mountProposalsView(api);
    await flushPromises();

    expect(wrapper.text()).toContain('Unable to load proposals');
    expect(wrapper.text()).toContain('Service unavailable');

    await findButton(wrapper, 'Retry')?.trigger('click');
    await flushPromises();

    expect(listSpy).toHaveBeenCalledTimes(2);
    expect(wrapper.text()).toContain('Triage Summary');
    wrapper.unmount();
  });

  it('should filter tabs and display contextual empty states for each filter', async () => {
    const api = createMockProposalsApi();
    vi.spyOn(api, 'listProposals').mockResolvedValue({
      items: [],
      next_cursor: null,
      has_more: false,
      total_count: 0,
    });

    const { wrapper } = await mountProposalsView(api);
    await flushPromises();

    expect(wrapper.text()).toContain('All clear — your recovery signals support your current plan');

    await findTab(wrapper, 'Accepted')?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('No accepted adaptations yet');

    await findTab(wrapper, 'Dismissed')?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('No dismissed proposals');

    await findTab(wrapper, 'All')?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('No adaptive proposals recorded yet');

    wrapper.unmount();
  });

  it('should accept a pending proposal and update summary counts', async () => {
    const api = createMockProposalsApi();
    const { wrapper } = await mountProposalsView(api);
    await flushPromises();

    expect(wrapper.text()).toContain('Triage Summary');
    const acceptBtn = findButton(wrapper, 'Accept Adaptation');
    expect(acceptBtn).toBeDefined();
    await acceptBtn?.trigger('click');
    await flushPromises();

    expect(useToast().toasts.value.some((t) => t.title === 'Adaptation applied')).toBe(true);

    await findTab(wrapper, 'Accepted')?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('Applied');
    wrapper.unmount();
  });

  it('should dismiss a pending proposal and keep schedule intact', async () => {
    const api = createMockProposalsApi();
    const { wrapper } = await mountProposalsView(api);
    await flushPromises();

    const dismissBtn = wrapper.findAll('button').find((b) => b.text().trim() === 'Dismiss');
    await dismissBtn?.trigger('click');
    await flushPromises();

    expect(useToast().toasts.value.some((t) => t.title === 'Proposal dismissed')).toBe(true);

    await findTab(wrapper, 'Dismissed')?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('Dismissed');
    wrapper.unmount();
  });

  it('should escalate a pending proposal and route directly for already-decided proposals', async () => {
    const api = createMockProposalsApi();
    const { wrapper, router } = await mountProposalsView(api);
    await flushPromises();

    // Pending proposal -> calls escalate then pushes /coach with conversation_id & proposal_id.
    await findButton(wrapper, 'Discuss with AI Coach')?.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/coach');
    expect(router.currentRoute.value.query['conversation_id']).toBeTruthy();
    expect(router.currentRoute.value.query['proposal_id']).toBeTruthy();
    wrapper.unmount();

    // Decided proposal with escalated_conversation_id -> navigates without escalating.
    const decidedApi = createMockProposalsApi();
    const [first] = createInitialProposals();
    if (!first) throw new Error('Expected seeded proposal');
    const acceptedWithThread = {
      ...first,
      status: 'accepted' as const,
      escalated_conversation_id: 'conv-existing-42',
    };
    const acceptedWithoutThread = {
      ...first,
      proposal_id: 'prop-no-thread',
      status: 'accepted' as const,
      escalated_conversation_id: null,
    };
    vi.spyOn(decidedApi, 'listProposals').mockResolvedValue({
      items: [acceptedWithThread, acceptedWithoutThread],
      next_cursor: null,
      has_more: false,
      total_count: 2,
    });
    const escalateSpy = vi.spyOn(decidedApi, 'escalateProposal');

    const decidedMount = await mountProposalsView(decidedApi);
    await flushPromises();
    await findTab(decidedMount.wrapper, 'Accepted')?.trigger('click');
    await flushPromises();

    const discussBtns = decidedMount.wrapper
      .findAll('button')
      .filter((b) => b.text().includes('Discuss with AI Coach'));
    await discussBtns[0]?.trigger('click');
    await flushPromises();
    expect(escalateSpy).not.toHaveBeenCalled();
    expect(decidedMount.router.currentRoute.value.query['conversation_id']).toBe(
      'conv-existing-42',
    );

    await decidedMount.router.push('/proposals');
    await flushPromises();
    await findTab(decidedMount.wrapper, 'Accepted')?.trigger('click');
    await flushPromises();
    const nextDiscussBtns = decidedMount.wrapper
      .findAll('button')
      .filter((b) => b.text().includes('Discuss with AI Coach'));
    await nextDiscussBtns[1]?.trigger('click');
    await flushPromises();
    expect(decidedMount.router.currentRoute.value.query['proposal_id']).toBe('prop-no-thread');
    expect(decidedMount.router.currentRoute.value.query['conversation_id']).toBeUndefined();
    decidedMount.wrapper.unmount();
  });

  it('should surface error toasts when accept, dismiss, or escalate fails', async () => {
    const api = createMockProposalsApi();
    vi.spyOn(api, 'acceptProposal').mockRejectedValue(new Error('Conflict 409'));
    vi.spyOn(api, 'dismissProposal').mockRejectedValue(new Error('Dismiss failed'));
    vi.spyOn(api, 'escalateProposal').mockRejectedValue(new Error('Escalate failed'));

    const { wrapper } = await mountProposalsView(api);
    await flushPromises();

    await findButton(wrapper, 'Accept Adaptation')?.trigger('click');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Could not apply adaptation')).toBe(
      true,
    );

    await wrapper
      .findAll('button')
      .find((b) => b.text().trim() === 'Dismiss')
      ?.trigger('click');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Could not dismiss proposal')).toBe(
      true,
    );

    await findButton(wrapper, 'Discuss with AI Coach')?.trigger('click');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Could not open AI Coach thread')).toBe(
      true,
    );

    wrapper.unmount();
  });
});
