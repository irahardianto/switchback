import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { AUTH_API_KEY } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { useToast } from '@/composables/useToast';
import { PLANS_API_KEY } from './api';
import type { PlansApi } from './api';
import { createMockPlansApi } from './api/mock';
import PlansView from '@/views/PlansView.vue';

const AppShellStub = {
  props: ['title'],
  template: '<div class="app-shell-stub"><slot /></div>',
};

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/plans', component: PlansView },
      { path: '/coach', component: { template: '<div>Coach</div>' } },
    ],
  });
}

async function mountPlansView(api: PlansApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const router = createTestRouter();
  await router.push('/plans');
  await router.isReady();

  const wrapper = mount(PlansView, {
    global: {
      plugins: [pinia, router],
      provide: {
        [AUTH_API_KEY as symbol]: createMockAuthApi(),
        [PLANS_API_KEY as symbol]: api,
      },
      stubs: {
        AppShell: AppShellStub,
        Teleport: true,
      },
    },
  });

  return { wrapper, router };
}

function findButton(wrapper: ReturnType<typeof mount>, text: string) {
  return wrapper.findAll('button').find((b) => b.text().includes(text));
}

describe('PlansView', () => {
  afterEach(() => {
    useToast().clearAll();
    document.body.innerHTML = '';
    document.body.style.overflow = '';
  });

  it('should show loading skeletons while initial plans request is pending', async () => {
    const api = createMockPlansApi();
    let resolveList: ((value: Awaited<ReturnType<PlansApi['listPlans']>>) => void) | undefined;
    vi.spyOn(api, 'listPlans').mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveList = resolve;
        }),
    );

    const { wrapper } = await mountPlansView(api);
    await wrapper.vm.$nextTick();

    expect(wrapper.find('[aria-label="Loading training plans"]').exists()).toBe(true);
    expect(wrapper.find('[aria-label="Loading weekly unified schedule"]').exists()).toBe(true);

    resolveList?.({ items: [] });
    await flushPromises();
    expect(wrapper.text()).toContain('No training plans configured');
    wrapper.unmount();
  });

  it('should display error card and retry when loading plans fails', async () => {
    const api = createMockPlansApi();
    const listSpy = vi
      .spyOn(api, 'listPlans')
      .mockRejectedValueOnce(new Error('Network offline'))
      .mockResolvedValueOnce({ items: (await createMockPlansApi().listPlans()).items });

    const { wrapper } = await mountPlansView(api);
    await flushPromises();

    expect(wrapper.text()).toContain('Unable to load training plans');
    expect(wrapper.text()).toContain('Network offline');

    const retryBtn = findButton(wrapper, 'Retry');
    await retryBtn?.trigger('click');
    await flushPromises();

    expect(listSpy).toHaveBeenCalledTimes(2);
    expect(wrapper.text()).toContain('Sub-1:45 Half Marathon');
    wrapper.unmount();
  });

  it('should render empty state and navigate to coach when requested', async () => {
    const api = createMockPlansApi();
    vi.spyOn(api, 'listPlans').mockResolvedValue({ items: [] });
    const { wrapper, router } = await mountPlansView(api);
    await flushPromises();

    expect(wrapper.text()).toContain('No training plans configured');
    expect(findButton(wrapper, 'Create First Plan')).toBeDefined();

    await findButton(wrapper, 'Design with AI Coach')?.trigger('click');
    await flushPromises();

    expect(router.currentRoute.value.path).toBe('/coach');
    expect(router.currentRoute.value.query['context']).toBe('plans');
    expect(router.currentRoute.value.query['prompt']).toBe('Help me build a new training plan');
    wrapper.unmount();
  });

  it('should order active primary plans ahead of supporting and paused plans', async () => {
    const api = createMockPlansApi();
    const { wrapper } = await mountPlansView(api);
    await flushPromises();

    const cards = wrapper.findAll('article');
    expect(cards.length).toBeGreaterThanOrEqual(2);
    expect(cards[0]?.text()).toContain('Primary');

    // Pause primary plan so it drops behind the remaining active supporting plan.
    const firstPause = cards[0]?.findAll('button').find((b) => b.text().trim() === 'Pause');
    await firstPause?.trigger('click');
    await flushPromises();

    const reordered = wrapper.findAll('article');
    expect(reordered[0]?.text()).toContain('Supporting');
    expect(reordered[1]?.text()).toContain('Paused');
    expect(useToast().toasts.value.some((t) => t.title === 'Plan paused')).toBe(true);

    // Resume the paused plan.
    const resumeBtn = reordered[1]?.findAll('button').find((b) => b.text().trim() === 'Resume');
    await resumeBtn?.trigger('click');
    await flushPromises();

    expect(useToast().toasts.value.some((t) => t.title === 'Plan resumed')).toBe(true);
    wrapper.unmount();
  });

  it('should create a new ongoing plan through PlanFormModal and show success toast', async () => {
    const api = createMockPlansApi();
    const { wrapper } = await mountPlansView(api);
    await flushPromises();

    await findButton(wrapper, 'New Plan')?.trigger('click');
    await flushPromises();

    expect(wrapper.text()).toContain('New Training Plan');
    await wrapper
      .get('input[placeholder*="Sub-1:45 Half Marathon"]')
      .setValue('Winter Gravel Base');

    const kindSelect = wrapper.findAll('select')[0];
    await kindSelect?.setValue('ongoing');

    const cyclingChip = wrapper.findAll('button').find((b) => b.text().trim() === 'Cycling');
    await cyclingChip?.trigger('click');

    await wrapper.get('#plan-notes-input').setValue('Steady Z2 rides');
    await wrapper.get('input[placeholder*="180 min/wk Z2"]').setValue('6h/wk aerobic');

    await wrapper.get('#plan-form').trigger('submit');
    await flushPromises();

    expect(wrapper.text()).toContain('Winter Gravel Base');
    expect(useToast().toasts.value.some((t) => t.title === 'Training plan created')).toBe(true);
    wrapper.unmount();
  });

  it('should surface validation errors when creating an invalid plan and handle server failure', async () => {
    const api = createMockPlansApi();
    vi.spyOn(api, 'createPlan').mockRejectedValueOnce(new Error('Quota exceeded'));
    const { wrapper } = await mountPlansView(api);
    await flushPromises();

    await findButton(wrapper, 'New Plan')?.trigger('click');
    await flushPromises();

    // Submit empty title first to trigger Zod field error.
    await wrapper.get('#plan-form').trigger('submit');
    await flushPromises();
    expect(wrapper.find('.sb-plan-form__err, [role="alert"]').exists()).toBe(true);

    // Fill valid title, submit to hit server failure toast.
    await wrapper.get('input[placeholder*="Sub-1:45"]').setValue('Summer Trail 50K');
    await wrapper.get('#plan-form').trigger('submit');
    await flushPromises();

    expect(useToast().toasts.value.some((t) => t.title === 'Failed to create plan')).toBe(true);
    expect(wrapper.text()).toContain('Quota exceeded');

    // Cancel closes the modal cleanly.
    await findButton(wrapper, 'Cancel')?.trigger('click');
    await flushPromises();
    expect(wrapper.find('#plan-form').exists()).toBe(false);
    wrapper.unmount();
  });

  it('should edit, promote, and delete plans with confirmation modal and error handling', async () => {
    const api = createMockPlansApi();
    const { wrapper } = await mountPlansView(api);
    await flushPromises();

    // Edit the first plan.
    const firstEdit = wrapper.findAll('button[aria-label^="Edit "]')[0];
    await firstEdit?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('Edit Training Plan');

    const titleInput = wrapper.get('input[placeholder*="Sub-1:45"]');
    await titleInput.setValue('Sub-1:42 Half Marathon');
    await wrapper.get('#plan-form').trigger('submit');
    await flushPromises();

    expect(wrapper.text()).toContain('Sub-1:42 Half Marathon');
    expect(useToast().toasts.value.some((t) => t.title === 'Plan updated')).toBe(true);

    // Promote supporting plan to primary.
    await findButton(wrapper, 'Promote to Primary')?.trigger('click');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Primary plan updated')).toBe(true);

    // Request delete then cancel.
    const deleteButtons = wrapper.findAll('button[aria-label^="Delete "]');
    await deleteButtons[0]?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('Delete Training Plan');

    const cancelDelete = wrapper.findAll('button').find((b) => b.text().trim() === 'Cancel');
    await cancelDelete?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).not.toContain('Are you sure you want to delete');

    // Confirm delete removes plan.
    await wrapper.findAll('button[aria-label^="Delete "]')[0]?.trigger('click');
    await flushPromises();
    const confirmDelete = wrapper.findAll('button').find((b) => b.text().trim() === 'Delete Plan');
    await confirmDelete?.trigger('click');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Plan deleted')).toBe(true);

    wrapper.unmount();
  });

  it('should show error toasts when edit, promote, pause, or delete mutations fail', async () => {
    const api = createMockPlansApi();
    vi.spyOn(api, 'updatePlan').mockRejectedValue(new Error('Update failed'));
    vi.spyOn(api, 'updatePlanPriority').mockRejectedValue(new Error('Promote failed'));
    vi.spyOn(api, 'deletePlan').mockRejectedValue(new Error('Delete failed'));

    const { wrapper } = await mountPlansView(api);
    await flushPromises();

    // Edit failure
    await wrapper.findAll('button[aria-label^="Edit "]')[0]?.trigger('click');
    await flushPromises();
    await wrapper.get('#plan-form').trigger('submit');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Failed to update plan')).toBe(true);
    await findButton(wrapper, 'Cancel')?.trigger('click');
    await flushPromises();

    // Promote failure
    await findButton(wrapper, 'Promote to Primary')?.trigger('click');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Failed to promote plan')).toBe(true);

    // Pause failure
    const pauseBtn = wrapper.findAll('button').find((b) => b.text().trim() === 'Pause');
    await pauseBtn?.trigger('click');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Failed to update plan status')).toBe(
      true,
    );

    // Delete failure
    await wrapper.findAll('button[aria-label^="Delete "]')[0]?.trigger('click');
    await flushPromises();
    await wrapper
      .findAll('button')
      .find((b) => b.text().trim() === 'Delete Plan')
      ?.trigger('click');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Failed to delete plan')).toBe(true);

    wrapper.unmount();
  });
});
