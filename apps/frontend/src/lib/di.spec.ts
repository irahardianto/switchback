import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { defineComponent, inject } from 'vue';
import { createApiClient } from './apiClient';
import { API_CLIENT_KEY } from './di';

describe('API_CLIENT_KEY', () => {
  it('should provide and inject the same ApiClient instance', () => {
    const client = createApiClient({
      baseUrl: 'http://localhost:8080',
      getAccessToken: () => null,
    });

    let injected: unknown;
    const Consumer = defineComponent({
      setup() {
        injected = inject(API_CLIENT_KEY);
        return () => null;
      },
    });

    const wrapper = mount(Consumer, {
      global: {
        provide: {
          [API_CLIENT_KEY as symbol]: client,
        },
      },
    });

    expect(injected).toBe(client);
    wrapper.unmount();
  });
});
