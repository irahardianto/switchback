import { afterEach, describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { nextTick } from 'vue';
import BaseModal from './BaseModal.vue';

describe('BaseModal', () => {
  afterEach(() => {
    document.body.innerHTML = '';
    document.body.style.overflow = '';
  });

  it('teleports accessible dialog and closes on Escape key', async () => {
    const wrapper = mount(BaseModal, {
      props: {
        title: 'Log Life Event',
        modelValue: true,
      },
      slots: { default: '<p>Modal body</p>' },
      attachTo: document.body,
    });

    await nextTick();
    const dialog = document.body.querySelector('[role="dialog"]');
    expect(dialog).not.toBeNull();
    expect(dialog?.getAttribute('aria-modal')).toBe('true');
    expect(dialog?.textContent).toContain('Log Life Event');

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await nextTick();

    expect(wrapper.emitted('update:modelValue')).toEqual([[false]]);
    expect(wrapper.emitted('close')).toHaveLength(1);
    wrapper.unmount();
  });

  it('emits close when clicking close button', async () => {
    const wrapper = mount(BaseModal, {
      props: { title: 'Confirm', modelValue: true },
      attachTo: document.body,
    });

    await nextTick();
    const closeBtn = document.body.querySelector<HTMLButtonElement>('[aria-label="Close dialog"]');
    closeBtn?.click();
    await nextTick();

    expect(wrapper.emitted('update:modelValue')).toEqual([[false]]);
    wrapper.unmount();
  });
});
