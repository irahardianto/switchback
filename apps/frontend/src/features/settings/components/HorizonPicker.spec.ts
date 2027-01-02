import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import HorizonPicker from './HorizonPicker.vue';

describe('HorizonPicker', () => {
  it('renders accessible radiogroup with roving tabindex and keyboard navigation', async () => {
    const wrapper = mount(HorizonPicker, {
      props: {
        modelValue: 42,
        earliestSyncedDate: '2026-11-20',
        latestSyncedDate: '2026-12-31',
        providerConnected: true,
      },
    });

    const radios = wrapper.findAll('[role="radio"]');
    expect(radios).toHaveLength(5);
    expect(radios[0]?.attributes('aria-checked')).toBe('true');
    expect(radios[0]?.attributes('tabindex')).toBe('0');
    expect(radios[1]?.attributes('tabindex')).toBe('-1');
    expect(wrapper.text()).toContain('Already covered');
    expect(wrapper.text()).toContain('Summary metrics first · FIT streams fetched on demand');

    await radios[0]?.trigger('keydown', { key: 'ArrowRight' });
    expect(wrapper.emitted('update:modelValue')?.[0]).toEqual([90]);

    await radios[0]?.trigger('keydown', { key: 'End' });
    expect(wrapper.emitted('update:modelValue')?.[1]).toEqual([1825]);

    await radios[2]?.trigger('keydown', { key: 'ArrowLeft' });
    expect(wrapper.emitted('update:modelValue')?.[2]).toEqual([90]);

    await radios[2]?.trigger('keydown', { key: 'Home' });
    expect(wrapper.emitted('update:modelValue')?.[3]).toEqual([42]);
  });

  it('emits start when clicking Import button and disables action when disconnected', async () => {
    const wrapper = mount(HorizonPicker, {
      props: {
        modelValue: 1095,
        earliestSyncedDate: '2026-11-20',
        latestSyncedDate: '2026-12-31',
        providerConnected: true,
      },
    });

    const importBtn = wrapper.findAll('button').find((b) => b.text().includes('Import 3 Years'));
    expect(importBtn).toBeDefined();
    await importBtn?.trigger('click');
    expect(wrapper.emitted('start')).toEqual([[1095]]);

    const disconnected = mount(HorizonPicker, {
      props: {
        modelValue: 1095,
        earliestSyncedDate: null,
        providerConnected: false,
      },
    });
    expect(disconnected.text()).toContain('Connect Garmin to start importing');
  });
});
