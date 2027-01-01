import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import BaseToggle from './BaseToggle.vue';

describe('BaseToggle', () => {
  it('renders accessible switch role and emits toggled boolean', async () => {
    const wrapper = mount(BaseToggle, {
      props: {
        label: 'Auto-sync',
        description: 'Sync twice daily',
        modelValue: false,
      },
    });

    const switchBtn = wrapper.get('[role="switch"]');
    expect(switchBtn.attributes('aria-checked')).toBe('false');
    await switchBtn.trigger('click');
    expect(wrapper.emitted('update:modelValue')).toEqual([[true]]);
  });

  it('does not toggle when disabled', async () => {
    const wrapper = mount(BaseToggle, {
      props: { label: 'Locked', modelValue: true, disabled: true },
    });

    await wrapper.get('[role="switch"]').trigger('click');
    expect(wrapper.emitted('update:modelValue')).toBeUndefined();
  });
});
