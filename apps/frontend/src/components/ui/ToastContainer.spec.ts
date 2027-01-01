import { afterEach, describe, expect, it, vi } from 'vitest';
import { mount } from '@vue/test-utils';
import { nextTick } from 'vue';
import { useToast } from '@/composables/useToast';
import ToastContainer from './ToastContainer.vue';

describe('ToastContainer', () => {
  afterEach(() => {
    useToast().clearAll();
  });

  it('renders pushed toasts with proper live roles and dismisses on click', async () => {
    const toast = useToast();
    const wrapper = mount(ToastContainer);

    toast.error('Sync failed', 'Upstream returned 502.');
    await nextTick();

    const alertEl = wrapper.get('[role="alert"]');
    expect(alertEl.attributes('aria-live')).toBe('assertive');
    expect(alertEl.text()).toContain('Sync failed');

    await wrapper.get('[aria-label="Dismiss notification"]').trigger('click');
    await nextTick();

    expect(wrapper.find('[role="alert"]').exists()).toBe(false);
  });

  it('runs optional action callback and dismisses toast', async () => {
    const toast = useToast();
    const onUndo = vi.fn();
    const wrapper = mount(ToastContainer);

    toast.push({
      tone: 'success',
      title: 'Proposal applied',
      actionLabel: 'Undo',
      onAction: onUndo,
      durationMs: 0,
    });
    await nextTick();

    await wrapper.get('.sb-toast__action').trigger('click');
    await nextTick();

    expect(onUndo).toHaveBeenCalledTimes(1);
    expect(toast.toasts.value).toHaveLength(0);
  });
});
