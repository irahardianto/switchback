import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import ProposalStatusTabs from './ProposalStatusTabs.vue';

describe('ProposalStatusTabs', () => {
  it('renders counts and supports click and keyboard arrow navigation', async () => {
    const wrapper = mount(ProposalStatusTabs, {
      props: {
        active: 'pending',
        pendingCount: 2,
        acceptedCount: 4,
        dismissedCount: 1,
        totalCount: 7,
      },
    });

    const tabs = wrapper.findAll('[role="tab"]');
    expect(tabs).toHaveLength(4);
    expect(tabs[0]?.attributes('aria-selected')).toBe('true');

    await tabs[1]?.trigger('click');
    expect(wrapper.emitted('update:active')?.[0]).toEqual(['accepted']);

    await tabs[0]?.trigger('keydown', { key: 'ArrowRight' });
    expect(wrapper.emitted('update:active')?.[1]).toEqual(['accepted']);

    await tabs[0]?.trigger('keydown', { key: 'End' });
    expect(wrapper.emitted('update:active')?.[2]).toEqual(['all']);
  });
});
