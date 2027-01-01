import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import type { ApiKeyStatus, UpsertApiKeyRequest } from '../types';
import ByokApiKeysCard from './ByokApiKeysCard.vue';

const seededKeys: ApiKeyStatus[] = [
  {
    provider: 'garmin_personal_api',
    configured: true,
    masked_suffix: '9f2A',
    label: 'Fenix 8 Personal Token',
    region: 'global',
    updated_at: '2026-12-15T10:22:00Z',
  },
  {
    provider: 'typesafe_jev',
    configured: false,
    masked_suffix: null,
    label: null,
    region: null,
    updated_at: null,
  },
  {
    provider: 'gemini',
    configured: false,
    masked_suffix: null,
    label: null,
    region: null,
    updated_at: null,
  },
  {
    provider: 'openrouter',
    configured: false,
    masked_suffix: null,
    label: null,
    region: null,
    updated_at: null,
  },
];

describe('ByokApiKeysCard', () => {
  it('renders all 4 BYOK slots with masked suffix only and never exposes plaintext', () => {
    const wrapper = mount(ByokApiKeysCard, {
      props: {
        apiKeys: seededKeys,
        timeZone: 'UTC',
      },
      global: { stubs: { Teleport: true } },
    });

    expect(wrapper.find('[data-testid="byok-slot-garmin_personal_api"]').exists()).toBe(true);
    expect(wrapper.find('[data-testid="byok-slot-typesafe_jev"]').exists()).toBe(true);
    expect(wrapper.find('[data-testid="byok-slot-gemini"]').exists()).toBe(true);
    expect(wrapper.find('[data-testid="byok-slot-openrouter"]').exists()).toBe(true);

    expect(wrapper.text()).toContain('••••9f2A');
    expect(wrapper.text()).toContain('Fenix 8 Personal Token');
    expect(wrapper.text()).toContain('Configured');
    expect(wrapper.text()).toContain('Not configured');
  });

  it('uses an empty write-only password input, validates length, and clears input immediately on submit', async () => {
    const wrapper = mount(ByokApiKeysCard, {
      props: {
        apiKeys: seededKeys,
      },
      global: { stubs: { Teleport: true } },
    });

    const geminiSlot = wrapper.find('[data-testid="byok-slot-gemini"]');
    const addBtn = geminiSlot.findAll('button').find((b) => b.text().includes('Add Key'));
    await addBtn?.trigger('click');

    const form = wrapper.find('[data-testid="byok-form-gemini"]');
    const secretInput = form.find('input[type="password"]');
    expect((secretInput.element as HTMLInputElement).value).toBe('');

    // Reject <12 chars without emitting
    await secretInput.setValue('too-short');
    await form.trigger('submit');
    expect(wrapper.emitted('saveKey')).toBeUndefined();
    expect(wrapper.text()).toContain('at least 12 characters');

    // Submit valid secret and verify immediate wipe + emission
    const plaintextSecret = 'AIzaSyTestSecretKeyValue-9911';
    await secretInput.setValue(plaintextSecret);
    await form.trigger('submit');

    const emitted = wrapper.emitted('saveKey');
    expect(emitted).toHaveLength(1);
    expect(emitted?.[0]?.[0]).toBe('gemini');
    expect((emitted?.[0]?.[1] as UpsertApiKeyRequest).api_key).toBe(plaintextSecret);

    // Input buffer & DOM must never retain plaintext after submit
    expect((secretInput.element as HTMLInputElement).value).toBe('');
    expect(wrapper.find('[data-testid="byok-form-gemini"]').exists()).toBe(false);
    expect(wrapper.text()).not.toContain(plaintextSecret);
  });

  it('emits verifyKey and requires confirmation modal before deleteKey', async () => {
    const wrapper = mount(ByokApiKeysCard, {
      props: {
        apiKeys: seededKeys,
      },
      global: { stubs: { Teleport: true } },
    });

    const garminSlot = wrapper.find('[data-testid="byok-slot-garmin_personal_api"]');
    const verifyBtn = garminSlot.findAll('button').find((b) => b.text().includes('Verify'));
    await verifyBtn?.trigger('click');
    expect(wrapper.emitted('verifyKey')?.[0]).toEqual(['garmin_personal_api']);

    const deleteBtn = garminSlot.findAll('button').find((b) => b.text().includes('Delete'));
    await deleteBtn?.trigger('click');
    expect(wrapper.emitted('deleteKey')).toBeUndefined();

    const confirmBtn = wrapper.findAll('button').find((b) => b.text().includes('Remove Key'));
    await confirmBtn?.trigger('click');
    expect(wrapper.emitted('deleteKey')?.[0]).toEqual(['garmin_personal_api']);
  });
});
