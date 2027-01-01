import { describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { AUTH_API_KEY, useAuthStore } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import SettingsView from '@/views/SettingsView.vue';

const routerPush = vi.fn();

vi.mock('vue-router', () => ({
  useRoute: () => ({
    path: '/settings',
    params: {},
    query: {},
  }),
  useRouter: () => ({
    push: routerPush,
  }),
}));

const AppShellStub = {
  props: ['title'],
  template: '<div><slot /></div>',
};

describe('SettingsView', () => {
  it('renders appearance, sync cadence, all 4 BYOK slots, visibility toggles, and saves BYOK key with immediate mask', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const mockAuthApi = createMockAuthApi();

    const wrapper = mount(SettingsView, {
      global: {
        plugins: [pinia],
        provide: {
          [AUTH_API_KEY as symbol]: mockAuthApi,
        },
        stubs: {
          AppShell: AppShellStub,
          Teleport: true,
        },
      },
    });

    const authStore = useAuthStore();
    await authStore.signInDev();
    await flushPromises();

    expect(wrapper.text()).toContain('Appearance & Coaching Preferences');
    expect(wrapper.text()).toContain('Sync Cadence & Garmin Region');
    expect(wrapper.text()).toContain('Integrations & API Keys (BYOK)');
    expect(wrapper.text()).toContain('Visible Sports & Curated Metrics');
    expect(wrapper.text()).toContain('Alex Mercer');

    const openrouterSlot = wrapper.find('[data-testid="byok-slot-openrouter"]');
    const addBtn = openrouterSlot.findAll('button').find((b) => b.text().includes('Add Key'));
    await addBtn?.trigger('click');

    const form = wrapper.find('[data-testid="byok-form-openrouter"]');
    const secretInput = form.find('input[type="password"]');
    const secret = 'sk-or-v1-test-key-7744';
    await secretInput.setValue(secret);
    await form.trigger('submit');
    await flushPromises();

    expect(wrapper.text()).toContain('••••7744');
    expect(wrapper.text()).not.toContain(secret);
  });
});
