import { mount } from '@vue/test-utils';
import { describe, expect, it, vi } from 'vitest';
import CoachComposer from './CoachComposer.vue';

describe('CoachComposer', () => {
  it('sends on Enter, preserves newline on Shift+Enter, and emits stop while streaming', async () => {
    const wrapper = mount(CoachComposer, {
      props: {
        modelValue: 'Why is my HRV down?',
        streaming: false,
        showQuickPrompts: true,
      },
    });

    const textarea = wrapper.find('textarea');
    await textarea.trigger('keydown', { key: 'Enter', shiftKey: true });
    expect(wrapper.emitted('send')).toBeUndefined();

    await textarea.trigger('keydown', { key: 'Enter', shiftKey: false });
    expect(wrapper.emitted('send')).toEqual([['Why is my HRV down?']]);

    await wrapper.setProps({ streaming: true });
    const stopBtn = wrapper.find('button[aria-label="Stop generating"]');
    expect(stopBtn.exists()).toBe(true);
    await stopBtn.trigger('click');
    expect(wrapper.emitted('stop')).toHaveLength(1);
  });

  it('emits send when a quick-prompt chip is clicked', async () => {
    const wrapper = mount(CoachComposer, {
      props: {
        modelValue: '',
        streaming: false,
        showQuickPrompts: true,
      },
    });

    const firstChip = wrapper.find('.sb-composer__chip');
    expect(firstChip.exists()).toBe(true);
    await firstChip.trigger('click');
    expect(wrapper.emitted('send')).toHaveLength(1);
  });

  it('calls focus with preventScroll: true to avoid scrolling headings under sticky top bar', () => {
    const wrapper = mount(CoachComposer, {
      props: { modelValue: '' },
    });
    const el = wrapper.get('textarea').element;
    const focusSpy = vi.spyOn(el, 'focus');

    (wrapper.vm as unknown as { focus: () => void }).focus();
    expect(focusSpy).toHaveBeenCalledWith({ preventScroll: true });
  });

  it('ignores Enter during IME composition, disables send for whitespace-only input, and sizes prefilled text on mount', async () => {
    const wrapper = mount(CoachComposer, {
      props: {
        modelValue: '   \n  ',
        streaming: false,
      },
    });

    const sendBtn = wrapper.get('button[aria-label="Send message"]');
    expect(sendBtn.attributes('disabled')).toBeDefined();

    await wrapper.setProps({ modelValue: 'Hello coach' });
    const textarea = wrapper.get('textarea');
    await textarea.trigger('keydown', { key: 'Enter', isComposing: true });
    expect(wrapper.emitted('send')).toBeUndefined();

    const prefilled = mount(CoachComposer, {
      props: {
        modelValue: 'Line 1\nLine 2\nLine 3',
        streaming: false,
      },
    });
    expect(prefilled.get('textarea').element.style.height).toMatch(/^\d+px$/);
  });
});
