import { afterEach, describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { nextTick } from 'vue';
import PlanFormModal from './PlanFormModal.vue';

describe('PlanFormModal', () => {
  afterEach(() => {
    document.body.innerHTML = '';
    document.body.style.overflow = '';
  });

  it('validates required title and date-bound target_date before emitting saveCreate', async () => {
    const wrapper = mount(PlanFormModal, {
      props: {
        modelValue: true,
        plan: null,
      },
      attachTo: document.body,
    });

    await nextTick();
    const form = document.body.querySelector<HTMLFormElement>('#plan-form');
    expect(form).not.toBeNull();
    form?.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    await nextTick();

    expect(document.body.textContent).toContain('Plan title is required.');
    expect(wrapper.emitted('saveCreate')).toBeUndefined();

    const titleInput = document.body.querySelector<HTMLInputElement>('input[type="text"]');
    expect(titleInput).not.toBeNull();
    if (titleInput) {
      titleInput.value = 'Alpine Trail 50K';
      titleInput.dispatchEvent(new Event('input', { bubbles: true }));
    }
    await nextTick();

    form?.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    await nextTick();

    const emitted = wrapper.emitted('saveCreate');
    expect(emitted).toHaveLength(1);
    expect(emitted?.[0]?.[0]).toMatchObject({
      title: 'Alpine Trail 50K',
      kind: 'date_bound',
      sports: ['running'],
    });
    wrapper.unmount();
  });

  it('hides target_date when switching to ongoing plan type', async () => {
    const wrapper = mount(PlanFormModal, {
      props: { modelValue: true, plan: null },
      attachTo: document.body,
    });

    await nextTick();
    expect(document.body.textContent).toContain('Target Race / Goal Date');

    const kindSelect = document.body.querySelector<HTMLSelectElement>('select');
    if (kindSelect) {
      kindSelect.value = 'ongoing';
      kindSelect.dispatchEvent(new Event('change', { bubbles: true }));
    }
    await nextTick();

    expect(document.body.textContent).not.toContain('Target Race / Goal Date');
    wrapper.unmount();
  });
});
