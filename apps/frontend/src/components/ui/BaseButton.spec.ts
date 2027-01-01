import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import BaseButton from './BaseButton.vue';

describe('BaseButton', () => {
  it('renders slot label and variant class', () => {
    const wrapper = mount(BaseButton, {
      props: { variant: 'caution', size: 'lg' },
      slots: { default: 'Adjust Today' },
    });

    const btn = wrapper.get('button');
    expect(btn.text()).toContain('Adjust Today');
    expect(btn.classes()).toContain('sb-btn--caution');
    expect(btn.classes()).toContain('sb-btn--lg');
    expect(btn.attributes('disabled')).toBeUndefined();
  });

  it('disables button and sets aria-busy when loading', () => {
    const wrapper = mount(BaseButton, {
      props: { loading: true },
      slots: { default: 'Syncing' },
    });

    const btn = wrapper.get('button');
    expect(btn.attributes('disabled')).toBeDefined();
    expect(btn.attributes('aria-busy')).toBe('true');
    expect(wrapper.find('.spinner').exists()).toBe(true);
  });

  it('respects disabled prop', () => {
    const wrapper = mount(BaseButton, {
      props: { disabled: true },
      slots: { default: 'Save' },
    });

    expect(wrapper.get('button').attributes('disabled')).toBeDefined();
  });
});
