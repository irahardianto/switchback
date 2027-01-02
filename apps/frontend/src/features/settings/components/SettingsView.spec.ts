import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { useToast } from '@/composables/useToast';
import { AUTH_API_KEY, useAuthStore } from '@/features/auth';
import type { AuthApi } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { ApiProblemError } from '@/lib/apiClient';
import AccountDataCard from './AccountDataCard.vue';
import AppearanceCard from './AppearanceCard.vue';
import ByokApiKeysCard from './ByokApiKeysCard.vue';
import SyncCadenceCard from './SyncCadenceCard.vue';
import VisibilityTogglesCard from './VisibilityTogglesCard.vue';
import SettingsView from '@/views/SettingsView.vue';

const AppShellStub = {
  props: ['title'],
  template: '<div><slot /></div>',
};

async function mountSettings(api: AuthApi, signIn = true) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/settings', component: SettingsView },
      { path: '/login', component: { template: '<div>Login</div>' } },
    ],
  });
  await router.push('/settings');
  await router.isReady();

  const wrapper = mount(SettingsView, {
    global: {
      plugins: [pinia, router],
      provide: {
        [AUTH_API_KEY as symbol]: api,
      },
      stubs: {
        AppShell: AppShellStub,
        Teleport: true,
      },
    },
  });

  const store = useAuthStore();
  if (signIn) {
    await store.signInDev();
    await flushPromises();
  }
  return { wrapper, router, store };
}

describe('SettingsView', () => {
  afterEach(() => {
    useToast().clearAll();
  });

  it('should render all settings cards, jump sections, and save BYOK key with immediate mask', async () => {
    const api = createMockAuthApi();
    const { wrapper } = await mountSettings(api);

    expect(wrapper.text()).toContain('Appearance & Coaching Preferences');
    expect(wrapper.text()).toContain('Sync Cadence & Garmin Region');
    expect(wrapper.text()).toContain('Integrations & API Keys (BYOK)');
    expect(wrapper.text()).toContain('Visible Sports & Curated Metrics');
    expect(wrapper.text()).toContain('Alex Mercer');

    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;
    const apiKeysNav = wrapper
      .findAll('.sb-settings-nav__item')
      .find((b) => b.text().trim() === 'API Keys');
    await apiKeysNav?.trigger('click');
    expect(apiKeysNav?.attributes('aria-current')).toBe('location');

    const openrouterSlot = wrapper.find('[data-testid="byok-slot-openrouter"]');
    await openrouterSlot
      .findAll('button')
      .find((b) => b.text().includes('Add Key'))
      ?.trigger('click');

    const form = wrapper.find('[data-testid="byok-form-openrouter"]');
    const secret = 'sk-or-v1-test-key-7744';
    await form.find('input[type="password"]').setValue(secret);
    await form.trigger('submit');
    await flushPromises();

    expect(wrapper.text()).toContain('••••7744');
    expect(wrapper.text()).not.toContain(secret);
    expect(useToast().toasts.value.some((t) => t.title === 'API key saved')).toBe(true);

    // Verify and delete key through card events.
    const byokCard = wrapper.findComponent(ByokApiKeysCard);
    byokCard.vm.$emit('verifyKey', 'openrouter');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Connection verified')).toBe(true);

    byokCard.vm.$emit('deleteKey', 'openrouter');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'API key removed')).toBe(true);
    wrapper.unmount();
  });

  it('should save preferences, profile, sync settings, timezone, toggles, and sign out', async () => {
    const api = createMockAuthApi();
    const { wrapper, router } = await mountSettings(api);

    const appearance = wrapper.findComponent(AppearanceCard);
    appearance.vm.$emit('saveSettings', { theme_preference: 'dark' });
    await flushPromises();
    appearance.vm.$emit('saveProfile', { units: 'imperial' });
    await flushPromises();

    const syncCard = wrapper.findComponent(SyncCadenceCard);
    syncCard.vm.$emit('saveSettings', { auto_sync_enabled: false });
    await flushPromises();
    syncCard.vm.$emit('saveProfile', { timezone: 'America/New_York' });
    await flushPromises();

    const togglesCard = wrapper.findComponent(VisibilityTogglesCard);
    const currentToggles = useAuthStore().toggles;
    if (!currentToggles) throw new Error('Expected toggles');
    togglesCard.vm.$emit('save', {
      sports: { ...currentToggles.sports, other: false },
      metrics: { ...currentToggles.metrics, steps: true },
    });
    await flushPromises();

    expect(useToast().toasts.value.some((t) => t.title === 'Visibility settings updated')).toBe(
      true,
    );

    const accountCard = wrapper.findComponent(AccountDataCard);
    accountCard.vm.$emit('signOut');
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/login');
    wrapper.unmount();
  });

  it('should surface error toasts for failed settings, profile, toggles, and API key actions', async () => {
    const api = createMockAuthApi();
    vi.spyOn(api, 'updateSettings').mockRejectedValue(
      new ApiProblemError({
        status: 500,
        problemType: 'urn:switchback:problem:internal',
        title: 'Internal',
        detail: 'Settings DB offline',
        instance: '/api/v1/auth/settings',
        correlationId: 'corr-1',
      }),
    );
    vi.spyOn(api, 'updateProfile').mockRejectedValue(new Error('Profile error'));
    vi.spyOn(api, 'updateToggles').mockRejectedValue('raw failure');
    vi.spyOn(api, 'upsertApiKey').mockRejectedValue(new Error('Bad key'));
    vi.spyOn(api, 'deleteApiKey').mockRejectedValue(new Error('Delete error'));
    vi.spyOn(api, 'verifyApiKey').mockRejectedValue(new Error('Verify error'));

    const { wrapper } = await mountSettings(api);
    const currentToggles = useAuthStore().toggles;
    if (!currentToggles) throw new Error('Expected toggles');

    wrapper.findComponent(AppearanceCard).vm.$emit('saveSettings', {});
    wrapper.findComponent(AppearanceCard).vm.$emit('saveProfile', {});
    wrapper.findComponent(SyncCadenceCard).vm.$emit('saveSettings', {});
    wrapper.findComponent(SyncCadenceCard).vm.$emit('saveProfile', {});
    wrapper.findComponent(VisibilityTogglesCard).vm.$emit('save', currentToggles);
    wrapper
      .findComponent(ByokApiKeysCard)
      .vm.$emit('saveKey', 'gemini', { api_key: '1234567890123' });
    wrapper.findComponent(ByokApiKeysCard).vm.$emit('deleteKey', 'gemini');
    wrapper.findComponent(ByokApiKeysCard).vm.$emit('verifyKey', 'gemini');
    await flushPromises();

    expect(useToast().toasts.value.some((t) => t.title === 'Verification failed')).toBe(true);
    expect(useToast().toasts.value.some((t) => t.title === 'Failed to remove API key')).toBe(true);
    wrapper.unmount();
  });

  it('should render error alert when initial auth bootstrap fails without user', async () => {
    const api = createMockAuthApi();
    vi.spyOn(api, 'getAuthConfig').mockRejectedValue(new Error('Auth down'));
    const { wrapper } = await mountSettings(api, false);
    await flushPromises();

    expect(wrapper.text()).toContain('Unable to load settings');
    expect(wrapper.text()).toContain('Auth down');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry'))
      ?.trigger('click');
    await flushPromises();
    wrapper.unmount();
  });

  it('should place Data & Sync as 2nd section, load coverage, and focus heading on #data-sync arrival', async () => {
    const { DASHBOARD_API_KEY } = await import('@/features/dashboard');
    const { createMockDashboardApi } = await import('@/features/dashboard/api/mock');
    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;

    const pinia = createPinia();
    setActivePinia(pinia);
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/settings', component: SettingsView },
        { path: '/readiness', component: { template: '<div />' } },
        { path: '/coach', component: { template: '<div />' } },
        { path: '/login', component: { template: '<div />' } },
      ],
    });
    await router.push('/settings#data-sync');
    await router.isReady();

    const wrapper = mount(SettingsView, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: {
          [AUTH_API_KEY as symbol]: createMockAuthApi(),
          [DASHBOARD_API_KEY as symbol]: createMockDashboardApi(),
        },
        stubs: {
          AppShell: AppShellStub,
          Teleport: true,
        },
      },
    });
    await useAuthStore().signInDev();
    await flushPromises();

    const navItems = wrapper.findAll('.sb-settings-nav__item').map((el) => el.text().trim());
    expect(navItems[0]).toBe('Appearance');
    expect(navItems[1]).toBe('Data & Sync');
    expect(navItems[2]).toBe('Sync Schedule');
    expect(scrollIntoView).toHaveBeenCalled();
    expect(wrapper.find('#data-sync').classes()).toContain('sb-data-sync--highlighted');
    expect(document.activeElement).toBe(wrapper.find('#data-sync h2').element);
    wrapper.unmount();
  });
});
