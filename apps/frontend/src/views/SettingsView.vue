<script setup lang="ts">
import {
  computed,
  inject,
  nextTick,
  onMounted,
  onUnmounted,
  ref,
  useTemplateRef,
  watch,
} from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { storeToRefs } from 'pinia';
import { AlertCircle, RefreshCw } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseButton, BaseCard, SkeletonLoader } from '@/components/ui';
import { ApiProblemError } from '@/lib/apiClient';
import { useToast } from '@/composables/useToast';
import { useAuthStore } from '@/features/auth';
import { DASHBOARD_API_KEY, useDashboardStore } from '@/features/dashboard';
import type { BackfillHorizon, BackfillRunSnapshot } from '@/features/dashboard';
import {
  AccountDataCard,
  AppearanceCard,
  ByokApiKeysCard,
  DataSyncCard,
  SyncCadenceCard,
  VisibilityTogglesCard,
} from '@/features/settings';
import type {
  ProviderId,
  UpdateProfileRequest,
  UpdateSettingsRequest,
  UpdateTogglesRequest,
  UpsertApiKeyRequest,
  VerifyApiKeyResponse,
} from '@/features/settings';

const route = useRoute();
const router = useRouter();
const toast = useToast();
const authStore = useAuthStore();
const hasDashboardApi = inject(DASHBOARD_API_KEY, null) !== null;
const dashboardStore = hasDashboardApi ? useDashboardStore() : null;

const { user, settings, toggles, apiKeys, loading, error } = storeToRefs(authStore);

const dataSyncRef = useTemplateRef<InstanceType<typeof DataSyncCard>>('dataSyncCard');
const activeSection = ref('appearance');
const dataSyncHighlighted = ref(false);
const savingPreferences = ref(false);
const savingSync = ref(false);
const savingToggles = ref(false);
const busyProvider = ref<ProviderId | null>(null);
const verifyingProvider = ref<ProviderId | null>(null);
const verificationResults = ref<Partial<Record<ProviderId, VerifyApiKeyResponse>>>({});
const verificationErrors = ref<Partial<Record<ProviderId, string>>>({});
let highlightTimer: ReturnType<typeof setTimeout> | null = null;

const EMPTY_RUN_STATE: BackfillRunSnapshot = {
  phase: 'idle',
  currentChunkLabel: '',
  retryAfterSecs: 0,
  retryReason: null,
  errorMessage: null,
  failedChunkLabel: null,
  failedChunkNumber: null,
  completionDismissed: false,
};

const sections = [
  { id: 'appearance', label: 'Appearance' },
  { id: 'data-sync', label: 'Data & Sync' },
  { id: 'sync', label: 'Sync Schedule' },
  { id: 'api-keys', label: 'API Keys' },
  { id: 'toggles', label: 'Visibility' },
  { id: 'account', label: 'Account' },
] as const;

const units = computed(() => user.value?.units ?? 'metric');
const timezone = computed(() => user.value?.timezone ?? 'UTC');
const defaultRegion = computed(() => settings.value?.garmin_region ?? 'global');
const isInitialLoading = computed(
  () => loading.value && (!settings.value || !toggles.value || !user.value),
);

function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

function formatErrorMessage(err: unknown, fallback: string): string {
  if (err instanceof ApiProblemError) return err.detail || err.title;
  return err instanceof Error ? err.message : fallback;
}

function jumpToSection(sectionId: string): void {
  activeSection.value = sectionId;
  if (typeof document !== 'undefined') {
    const behavior: ScrollBehavior = prefersReducedMotion() ? 'auto' : 'smooth';
    document.getElementById(sectionId)?.scrollIntoView({ behavior, block: 'start' });
  }
}

function triggerDataSyncHighlight(): void {
  dataSyncHighlighted.value = true;
  if (highlightTimer !== null) clearTimeout(highlightTimer);
  highlightTimer = setTimeout(() => {
    dataSyncHighlighted.value = false;
    highlightTimer = null;
  }, 1200);
}

async function applyHashArrival(hash: string): Promise<void> {
  const id = hash.replace(/^#/, '');
  if (!id || !sections.some((sec) => sec.id === id)) return;
  await nextTick();
  jumpToSection(id);
  if (id === 'data-sync') {
    dataSyncRef.value?.focusHeading();
    triggerDataSyncHighlight();
  }
}

async function handleSavePreferencesSettings(payload: UpdateSettingsRequest): Promise<void> {
  savingPreferences.value = true;
  try {
    await authStore.updateSettings(payload);
    toast.success('Preferences saved');
  } catch (err: unknown) {
    toast.error('Unable to save preferences', formatErrorMessage(err, 'Request failed.'));
  } finally {
    savingPreferences.value = false;
  }
}

async function handleSaveProfile(payload: UpdateProfileRequest): Promise<void> {
  savingPreferences.value = true;
  try {
    await authStore.updateProfile(payload);
    toast.success('Profile preferences updated');
  } catch (err: unknown) {
    toast.error('Unable to update profile', formatErrorMessage(err, 'Request failed.'));
  } finally {
    savingPreferences.value = false;
  }
}

async function handleSaveSyncSettings(payload: UpdateSettingsRequest): Promise<void> {
  savingSync.value = true;
  try {
    await authStore.updateSettings(payload);
    toast.success('Sync schedule updated');
  } catch (err: unknown) {
    toast.error('Unable to update schedule', formatErrorMessage(err, 'Request failed.'));
  } finally {
    savingSync.value = false;
  }
}

async function handleSaveSyncProfile(payload: UpdateProfileRequest): Promise<void> {
  savingSync.value = true;
  try {
    await authStore.updateProfile(payload);
    toast.success('Timezone updated');
  } catch (err: unknown) {
    toast.error('Unable to update timezone', formatErrorMessage(err, 'Request failed.'));
  } finally {
    savingSync.value = false;
  }
}

async function handleSaveToggles(payload: UpdateTogglesRequest): Promise<void> {
  savingToggles.value = true;
  try {
    await authStore.updateToggles(payload);
    toast.success('Visibility settings updated');
  } catch (err: unknown) {
    toast.error('Unable to save visibility toggles', formatErrorMessage(err, 'Request failed.'));
  } finally {
    savingToggles.value = false;
  }
}

function omitProvider<T>(
  record: Partial<Record<ProviderId, T>>,
  provider: ProviderId,
): Partial<Record<ProviderId, T>> {
  const entries = Object.entries(record).filter(([key]) => key !== provider);
  return Object.fromEntries(entries);
}

async function handleSaveApiKey(provider: ProviderId, payload: UpsertApiKeyRequest): Promise<void> {
  busyProvider.value = provider;
  verificationErrors.value = omitProvider(verificationErrors.value, provider);
  verificationResults.value = omitProvider(verificationResults.value, provider);

  try {
    const status = await authStore.upsertApiKey(provider, payload);
    toast.success(
      'API key saved',
      status.masked_suffix ? `Stored ending in ••••${status.masked_suffix}` : undefined,
    );
  } catch (err: unknown) {
    toast.error('Failed to save API key', formatErrorMessage(err, 'Validation or server error.'));
  } finally {
    busyProvider.value = null;
  }
}

async function handleDeleteApiKey(provider: ProviderId): Promise<void> {
  busyProvider.value = provider;
  try {
    await authStore.deleteApiKey(provider);
    verificationResults.value = omitProvider(verificationResults.value, provider);
    verificationErrors.value = omitProvider(verificationErrors.value, provider);
    toast.info('API key removed');
  } catch (err: unknown) {
    toast.error('Failed to remove API key', formatErrorMessage(err, 'Request failed.'));
  } finally {
    busyProvider.value = null;
  }
}

async function handleVerifyApiKey(provider: ProviderId): Promise<void> {
  verifyingProvider.value = provider;
  verificationErrors.value = omitProvider(verificationErrors.value, provider);

  try {
    const result = await authStore.verifyApiKey(provider);
    verificationResults.value = {
      ...verificationResults.value,
      [provider]: result,
    };
    toast.success('Connection verified', result.message);
  } catch (err: unknown) {
    const message = formatErrorMessage(err, 'Verification failed.');
    verificationErrors.value = {
      ...verificationErrors.value,
      [provider]: message,
    };
    toast.error('Verification failed', message);
  } finally {
    verifyingProvider.value = null;
  }
}

async function handleSignOut(): Promise<void> {
  await authStore.signOut();
  await router.push('/login');
}

async function handleRetryLoad(): Promise<void> {
  await authStore.bootstrap();
}

async function runSyncAction(action: () => Promise<void>, errorTitle: string): Promise<void> {
  try {
    await action();
  } catch (err: unknown) {
    toast.error(errorTitle, formatErrorMessage(err, 'Request failed.'));
  }
}

function handleSyncNow(): Promise<void> {
  if (!dashboardStore) return Promise.resolve();
  return runSyncAction(async () => {
    const job = await dashboardStore.triggerSync();
    if (job) {
      toast.success(
        'Garmin sync completed',
        `${job.counts.activities_upserted} activities · ${job.counts.wellness_days_upserted} wellness days`,
      );
    }
  }, 'Sync failed');
}

function handleStartBackfill(
  horizonDays: BackfillHorizon,
  backgroundAssist: boolean,
): Promise<void> {
  if (!dashboardStore) return Promise.resolve();
  return runSyncAction(
    () => dashboardStore.startBackfill(horizonDays, backgroundAssist),
    'Unable to start historical import',
  );
}

function handleUpdateBackgroundAssist(enabled: boolean): Promise<void> {
  if (!dashboardStore) return Promise.resolve();
  return runSyncAction(async () => {
    await dashboardStore.setBackfillBackgroundAssist(enabled);
    toast.success('Saved');
  }, 'Unable to save setting');
}

function handleBackfillAction(action: 'pause' | 'resume' | 'retry' | 'cancel'): Promise<void> {
  if (!dashboardStore) return Promise.resolve();
  const map = {
    pause: { fn: () => dashboardStore.pauseBackfill(), title: 'Unable to pause import' },
    resume: { fn: () => dashboardStore.resumeBackfill(), title: 'Unable to resume import' },
    retry: { fn: () => dashboardStore.retryFailedBackfillChunk(), title: 'Retry failed' },
    cancel: { fn: () => dashboardStore.cancelBackfill(), title: 'Unable to stop import' },
  };
  return runSyncAction(map[action].fn, map[action].title);
}

watch(
  () => route.hash,
  (hash) => {
    if (!isInitialLoading.value) void applyHashArrival(hash);
  },
);

watch(isInitialLoading, (loadingNow) => {
  if (!loadingNow && route.hash) {
    void applyHashArrival(route.hash);
  }
});

onMounted(async () => {
  if (!authStore.initialized) {
    await authStore.bootstrap();
  }
  if (dashboardStore) {
    await Promise.all([dashboardStore.loadSyncStatus(), dashboardStore.loadHistoryCoverage()]);
  }
  if (route.hash) {
    await applyHashArrival(route.hash);
  }
});

onUnmounted(() => {
  if (highlightTimer !== null) {
    clearTimeout(highlightTimer);
    highlightTimer = null;
  }
});
</script>

<template>
  <AppShell title="Settings">
    <div class="sb-settings-page">
      <header class="sb-settings-hdr">
        <h1 class="sb-settings-hdr__title">Settings</h1>
        <p class="sb-settings-hdr__sub">
          Configure appearance, Garmin sync cadence, BYOK credentials, and curated telemetry.
        </p>
      </header>

      <div v-if="isInitialLoading" class="sb-settings-layout">
        <div class="sb-settings-main">
          <SkeletonLoader v-for="idx in 3" :key="idx" variant="card" />
        </div>
      </div>

      <BaseCard v-else-if="error && !user" accent="rest">
        <div class="sb-settings-err" role="alert">
          <AlertCircle :size="18" class="sb-settings-err__icon" aria-hidden="true" />
          <div class="sb-settings-err__body">
            <h2 class="sb-settings-err__title">Unable to load settings</h2>
            <p class="sb-settings-err__desc">{{ error }}</p>
          </div>
          <BaseButton variant="secondary" size="sm" @click="handleRetryLoad">
            <template #leading>
              <RefreshCw :size="14" aria-hidden="true" />
            </template>
            Retry
          </BaseButton>
        </div>
      </BaseCard>

      <div v-else class="sb-settings-layout">
        <nav class="sb-settings-nav" aria-label="Settings sections">
          <button
            v-for="sec in sections"
            :key="sec.id"
            type="button"
            :aria-current="activeSection === sec.id ? 'location' : undefined"
            :class="[
              'sb-settings-nav__item',
              { 'sb-settings-nav__item--active': activeSection === sec.id },
            ]"
            @click="jumpToSection(sec.id)"
          >
            {{ sec.label }}
          </button>
        </nav>

        <div class="sb-settings-main">
          <AppearanceCard
            :settings="settings"
            :units="units"
            :saving="savingPreferences"
            @save-settings="handleSavePreferencesSettings"
            @save-profile="handleSaveProfile"
          />

          <DataSyncCard
            v-if="dashboardStore"
            ref="dataSyncCard"
            :sync-status="dashboardStore.syncStatus"
            :backfill="dashboardStore.backfillState"
            :coverage="dashboardStore.historyCoverage"
            :run-state="dashboardStore.backfillRunState"
            :loading-status="dashboardStore.loadingSync"
            :status-error="dashboardStore.syncError"
            :syncing="dashboardStore.syncing"
            :cooldown-secs="dashboardStore.syncCooldownSecs"
            :sync-error="dashboardStore.syncError"
            :backfill-error="dashboardStore.backfillError"
            :mutating-backfill="dashboardStore.mutatingBackfill"
            :highlighted="dataSyncHighlighted"
            @sync-now="handleSyncNow"
            @retry-status="dashboardStore.loadSyncStatus()"
            @start-backfill="handleStartBackfill"
            @pause-backfill="handleBackfillAction('pause')"
            @resume-backfill="handleBackfillAction('resume')"
            @retry-failed-chunk="handleBackfillAction('retry')"
            @cancel-backfill="handleBackfillAction('cancel')"
            @update-background-assist="handleUpdateBackgroundAssist"
            @dismiss-completion="dashboardStore.dismissBackfillCompletion()"
            @jump-to-api-keys="jumpToSection('api-keys')"
          />

          <DataSyncCard
            v-else
            ref="dataSyncCard"
            :sync-status="null"
            :backfill="null"
            :coverage="null"
            :run-state="EMPTY_RUN_STATE"
            :highlighted="dataSyncHighlighted"
            @jump-to-api-keys="jumpToSection('api-keys')"
          />

          <SyncCadenceCard
            :settings="settings"
            :timezone="timezone"
            :saving="savingSync"
            @save-settings="handleSaveSyncSettings"
            @save-profile="handleSaveSyncProfile"
          />

          <ByokApiKeysCard
            :api-keys="apiKeys"
            :time-zone="timezone"
            :default-region="defaultRegion"
            :busy-provider="busyProvider"
            :verifying-provider="verifyingProvider"
            :verification-results="verificationResults"
            :verification-errors="verificationErrors"
            @save-key="handleSaveApiKey"
            @delete-key="handleDeleteApiKey"
            @verify-key="handleVerifyApiKey"
          />

          <VisibilityTogglesCard
            :toggles="toggles"
            :saving="savingToggles"
            @save="handleSaveToggles"
          />

          <AccountDataCard :user="user" :signing-out="loading" @sign-out="handleSignOut" />
        </div>
      </div>
    </div>
  </AppShell>
</template>

<style scoped>
.sb-settings-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-settings-hdr {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.sb-settings-hdr__title {
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.sb-settings-hdr__sub {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-settings-layout {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-settings-nav {
  display: flex;
  gap: var(--space-1-5);
  overflow-x: auto;
  scrollbar-width: none;
  padding-bottom: var(--space-1);
}

.sb-settings-nav::-webkit-scrollbar {
  display: none;
}

.sb-settings-nav__item {
  flex-shrink: 0;
  min-height: 36px;
  padding: 0 var(--space-3);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-pill);
  background-color: var(--bg-surface);
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 500;
  cursor: pointer;
  transition: var(--transition-colors);
  text-align: left;
}

.sb-settings-nav__item:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-settings-nav__item--active {
  background-color: var(--brand-soft);
  border-color: var(--brand-primary);
  color: var(--brand-text);
  font-weight: 600;
}

.sb-settings-main {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
  width: 100%;
  max-width: 720px;
}

.sb-settings-err {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.sb-settings-err__icon {
  color: var(--signal-rest);
  flex-shrink: 0;
}

.sb-settings-err__body {
  flex: 1;
  min-width: 200px;
}

.sb-settings-err__title {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-settings-err__desc {
  margin: 2px 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

@media (pointer: coarse), (max-width: 767px) {
  .sb-settings-nav__item {
    min-width: var(--space-11);
    min-height: var(--space-11);
  }
}

@media (min-width: 1024px) {
  .sb-settings-layout {
    flex-direction: row;
    align-items: flex-start;
    gap: var(--space-8);
  }

  .sb-settings-nav {
    position: sticky;
    top: calc(var(--topbar-height) + var(--space-6));
    flex-direction: column;
    width: 200px;
    flex-shrink: 0;
    overflow-x: visible;
    padding-bottom: 0;
  }

  .sb-settings-nav__item {
    border-color: transparent;
    border-radius: var(--radius-md);
    background-color: transparent;
    padding: var(--space-2) var(--space-3);
  }

  .sb-settings-nav__item--active {
    background-color: var(--brand-soft);
    border-color: transparent;
  }
}
</style>
