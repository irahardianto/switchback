import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import BaseInput from './BaseInput.vue';

describe('BaseInput', () => {
  it('wires label, error alert, aria-invalid, and aria-describedby', () => {
    const wrapper = mount(BaseInput, {
      props: {
        id: 'api-key',
        label: 'Garmin Token',
        error: 'Token must be at least 12 characters.',
        modelValue: 'short',
      },
    });

    const input = wrapper.get('input');
    const errorEl = wrapper.get('[role="alert"]');
    expect(wrapper.get('label').attributes('for')).toBe('api-key');
    expect(input.attributes('aria-invalid')).toBe('true');
    expect(input.attributes('aria-describedby')).toBe(errorEl.attributes('id'));
    expect(errorEl.text()).toContain('at least 12 characters');
  });

  it('toggles password visibility when revealable is enabled', async () => {
    const wrapper = mount(BaseInput, {
      props: {
        label: 'API Key',
        type: 'password',
        revealable: true,
        modelValue: 'secret-value-1234',
      },
    });

    expect(wrapper.get('input').attributes('type')).toBe('password');
    const toggleBtn = wrapper.get('button.sb-input-wrap__reveal');
    await toggleBtn.trigger('click');
    expect(wrapper.get('input').attributes('type')).toBe('text');
    expect(toggleBtn.attributes('aria-pressed')).toBe('true');
  });
});
