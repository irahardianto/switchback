import { describe, expect, it } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import type { LifeEvent } from '../types';
import LifeEventModal from './LifeEventModal.vue';

const sampleEvent: LifeEvent = {
  event_id: 'evt-1',
  kind: 'travel',
  title: 'Red-eye flight to Denver',
  start_date: '2026-12-30',
  end_date: '2026-12-31',
  severity: 'moderate',
  notes: 'Only 4.5h sleep',
  created_at: '2026-12-30T06:00:00Z',
  updated_at: '2026-12-30T06:00:00Z',
};

describe('LifeEventModal', () => {
  it('should validate required fields and emit create payload for valid input', async () => {
    const wrapper = mount(LifeEventModal, {
      props: {
        modelValue: true,
        defaultDate: '2026-12-31',
      },
      global: {
        stubs: {
          Teleport: true,
        },
      },
    });

    // Empty title triggers Zod field error without emitting create.
    await wrapper.get('#life-event-form').trigger('submit');
    await flushPromises();
    expect(wrapper.emitted('create')).toBeUndefined();
    expect(wrapper.find('[role="alert"]').exists()).toBe(true);

    // Fill valid fields and submit.
    await wrapper.get('input[placeholder*="Red-eye"]').setValue('Altitude trip');
    await wrapper.get('#life-event-notes').setValue('Sleeping at 2500m');
    await wrapper.get('#life-event-form').trigger('submit');
    await flushPromises();

    const emitted = wrapper.emitted('create');
    expect(emitted).toHaveLength(1);
    expect(emitted?.[0]?.[0]).toMatchObject({
      title: 'Altitude trip',
      start_date: '2026-12-31',
      notes: 'Sleeping at 2500m',
      evaluate_proposals: true,
    });
    wrapper.unmount();
  });

  it('should populate existing event fields, emit update, display serverError, and emit cancel', async () => {
    const wrapper = mount(LifeEventModal, {
      props: {
        modelValue: true,
        editingEvent: sampleEvent,
        serverError: 'Server rejected update',
      },
      global: {
        stubs: {
          Teleport: true,
        },
      },
    });

    expect(wrapper.text()).toContain('Edit Life Event');
    expect(wrapper.find('[role="alert"]').text()).toContain('Server rejected update');
    expect(wrapper.find('.sb-life-form__checkbox').exists()).toBe(false);

    await wrapper.get('input[placeholder*="Red-eye"]').setValue('Delayed flight to Denver');
    await wrapper.get('#life-event-form').trigger('submit');
    await flushPromises();

    const updated = wrapper.emitted('update');
    expect(updated).toHaveLength(1);
    expect(updated?.[0]?.[0]).toBe('evt-1');
    expect(updated?.[0]?.[1]).toMatchObject({
      title: 'Delayed flight to Denver',
    });

    // Clear title to exercise update Zod validation branch.
    await wrapper.get('input[placeholder*="Red-eye"]').setValue('');
    await wrapper.get('#life-event-form').trigger('submit');
    await flushPromises();
    expect(wrapper.emitted('update')).toHaveLength(1);

    await wrapper
      .findAll('button')
      .find((b) => b.text().trim() === 'Cancel')
      ?.trigger('click');
    expect(wrapper.emitted('cancel')).toBeTruthy();
    wrapper.unmount();
  });
});
