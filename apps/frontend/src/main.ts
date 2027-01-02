import './styles/main.css';
import { createApp } from 'vue';
import { createPinia } from 'pinia';
import { createApiClient } from '@/lib/apiClient';
import { API_CLIENT_KEY } from '@/lib/di';
import { env } from '@/lib/env';
import { useTheme } from '@/composables/useTheme';
import { ACTIVITIES_API_KEY, createActivitiesApi } from '@/features/activities';
import { AUTH_API_KEY, createAuthApi, useAuthStore } from '@/features/auth';
import { COACH_API_KEY, createCoachApi } from '@/features/coach';
import { DASHBOARD_API_KEY, createDashboardApi } from '@/features/dashboard';
import { PLANS_API_KEY, createPlansApi } from '@/features/plans';
import { PROPOSALS_API_KEY, createProposalsApi } from '@/features/proposals';
import { READINESS_API_KEY, createReadinessApi } from '@/features/readiness';
import App from './App.vue';
import { router } from './router';
import { recoverFromStaleChunkError } from './router/chunkRecovery';

const app = createApp(App);
const pinia = createPinia();
app.use(pinia);

// Ensure prefers-color-scheme listener is attached before initial route renders.
useTheme();

if (typeof window !== 'undefined') {
  window.addEventListener('vite:preloadError', (event) => {
    const preloadEvent = event as CustomEvent<unknown> & { payload?: unknown };
    const reason = preloadEvent.payload ?? new Error('Failed to fetch dynamically imported module');
    if (
      recoverFromStaleChunkError(
        reason,
        `${window.location.pathname}${window.location.search}${window.location.hash}`,
      )
    ) {
      event.preventDefault();
    }
  });
}

let getToken = (): string | null => null;
let refreshToken = (): Promise<string | null> => Promise.resolve(null);

const apiClient = createApiClient({
  baseUrl: env.VITE_API_BASE_URL,
  streamBaseUrl: env.VITE_STREAM_API_BASE_URL || env.VITE_API_BASE_URL,
  getAccessToken: () => getToken(),
  onUnauthorized: () => refreshToken(),
});

app.provide(API_CLIENT_KEY, apiClient);
app.provide(AUTH_API_KEY, createAuthApi(env.VITE_API_MODE, apiClient));
app.provide(READINESS_API_KEY, createReadinessApi(env.VITE_API_MODE, apiClient));
app.provide(DASHBOARD_API_KEY, createDashboardApi(env.VITE_API_MODE, apiClient));
app.provide(PLANS_API_KEY, createPlansApi(env.VITE_API_MODE, apiClient));
app.provide(PROPOSALS_API_KEY, createProposalsApi(env.VITE_API_MODE, apiClient));
app.provide(ACTIVITIES_API_KEY, createActivitiesApi(env.VITE_API_MODE, apiClient));
app.provide(COACH_API_KEY, createCoachApi(env.VITE_API_MODE, apiClient));

// Instantiate once inside app context so inject(AUTH_API_KEY) resolves before router guards run.
const authStore = app.runWithContext(() => useAuthStore(pinia));
getToken = () => authStore.accessToken;
refreshToken = () => authStore.refreshAccessToken(true);

app.config.errorHandler = (err, _instance, info) => {
  console.error('[Switchback] Unhandled Vue error', {
    info,
    error: err instanceof Error ? err.message : String(err),
    stack: err instanceof Error ? err.stack : undefined,
  });
};

app.use(router);
app.mount('#app');
