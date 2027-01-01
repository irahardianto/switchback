<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  AlertCircle,
  CheckCircle2,
  KeyRound,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard, BaseInput, BaseModal, BaseSelect } from '@/components/ui';
import type { SelectOption } from '@/components/ui';
import { formatTimestampShort } from '@/lib/format';
import {
  PROVIDER_SLOT_META,
  PROVIDER_SLOT_ORDER,
  formatMaskedKeyPreview,
  validateApiKeyValue,
} from '../types';
import type {
  ApiKeyStatus,
  GarminRegion,
  ProviderId,
  UpsertApiKeyRequest,
  VerifyApiKeyResponse,
} from '../types';

interface Props {
  apiKeys: readonly ApiKeyStatus[];
  timeZone?: string | undefined;
  defaultRegion?: GarminRegion | undefined;
  busyProvider?: ProviderId | null | undefined;
  verifyingProvider?: ProviderId | null | undefined;
  verificationResults?: Readonly<Partial<Record<ProviderId, VerifyApiKeyResponse>>> | undefined;
  verificationErrors?: Readonly<Partial<Record<ProviderId, string>>> | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  timeZone: undefined,
  defaultRegion: 'global',
  busyProvider: null,
  verifyingProvider: null,
  verificationResults: () => ({}),
  verificationErrors: () => ({}),
});

const emit = defineEmits<{
  saveKey: [provider: ProviderId, payload: UpsertApiKeyRequest];
  deleteKey: [provider: ProviderId];
  verifyKey: [provider: ProviderId];
}>();

const editingProvider = ref<ProviderId | null>(null);
const keyDraft = ref('');
const labelDraft = ref('');
const regionDraft = ref<GarminRegion>(props.defaultRegion);
const formError = ref<string | null>(null);

const deleteConfirmProvider = ref<ProviderId | null>(null);

const regionOptions: readonly SelectOption[] = [
  { value: 'global', label: 'Global (garmin.com)' },
  { value: 'china', label: 'China (garmin.cn)' },
];

const slotMap = computed(() => {
  const map = new Map<ProviderId, ApiKeyStatus>();
  for (const entry of props.apiKeys) {
    map.set(entry.provider, entry);
  }
  return map;
});

const orderedSlots = computed(() =>
  PROVIDER_SLOT_ORDER.map((provider) => {
    const existing = slotMap.value.get(provider);
    const status: ApiKeyStatus = existing ?? {
      provider,
      configured: false,
      masked_suffix: null,
      label: null,
      region: null,
      updated_at: null,
    };
    return {
      meta: PROVIDER_SLOT_META[provider],
      status,
      verification: props.verificationResults[provider] ?? null,
      verifyError: props.verificationErrors[provider] ?? null,
    };
  }),
);

const deleteModalOpen = computed({
  get: () => deleteConfirmProvider.value !== null,
  set: (value: boolean) => {
    if (!value) {
      deleteConfirmProvider.value = null;
    }
  },
});

const deleteTargetTitle = computed(() =>
  deleteConfirmProvider.value ? PROVIDER_SLOT_META[deleteConfirmProvider.value].title : '',
);

function openEditor(provider: ProviderId, currentSlot: ApiKeyStatus): void {
  editingProvider.value = provider;
  // Write-only invariant: NEVER pre-populate secret input with existing or masked values.
  keyDraft.value = '';
  labelDraft.value = currentSlot.label ?? '';
  regionDraft.value = currentSlot.region ?? props.defaultRegion;
  formError.value = null;
}

function closeEditor(): void {
  editingProvider.value = null;
  keyDraft.value = '';
  labelDraft.value = '';
  formError.value = null;
}

function submitKey(provider: ProviderId, event?: Event): void {
  const validationError = validateApiKeyValue(keyDraft.value);
  if (validationError) {
    formError.value = validationError;
    return;
  }

  const trimmedKey = keyDraft.value.trim();
  const trimmedLabel = labelDraft.value.trim();
  const payload: UpsertApiKeyRequest = {
    api_key: trimmedKey,
    ...(trimmedLabel ? { label: trimmedLabel } : { label: null }),
    ...(PROVIDER_SLOT_META[provider].supportsRegion ? { region: regionDraft.value } : {}),
  };

  // Clear write-only secret buffers and native DOM input immediately upon submit.
  keyDraft.value = '';
  labelDraft.value = '';
  formError.value = null;
  if (event?.target instanceof HTMLFormElement) {
    event.target.reset();
  }
  editingProvider.value = null;

  emit('saveKey', provider, payload);
}

function requestDelete(provider: ProviderId): void {
  deleteConfirmProvider.value = provider;
}

function confirmDelete(): void {
  const target = deleteConfirmProvider.value;
  if (!target) return;
  deleteConfirmProvider.value = null;
  if (editingProvider.value === target) {
    closeEditor();
  }
  emit('deleteKey', target);
}
</script>

<template>
  <BaseCard id="api-keys">
    <template #header>
      <div class="sb-set-hdr">
        <div>
          <h2 class="sb-set-hdr__title">Integrations &amp; API Keys (BYOK)</h2>
          <p class="sb-set-hdr__sub">
            Write-only credential vault for Garmin telemetry and AI reasoning providers.
          </p>
        </div>
        <BaseBadge tone="brand">
          <ShieldCheck :size="12" aria-hidden="true" />
          <span>AES-256-GCM</span>
        </BaseBadge>
      </div>
    </template>

    <div class="sb-byok">
      <div class="sb-byok__notice">
        <ShieldCheck :size="16" class="sb-byok__notice-icon" aria-hidden="true" />
        <p class="sb-byok__notice-text">
          Encrypted at rest with AES-256-GCM envelope keys. Plaintext keys are cleared immediately
          after saving and are never returned by the server.
        </p>
      </div>

      <div class="sb-byok__list">
        <article
          v-for="item in orderedSlots"
          :key="item.meta.provider"
          :data-testid="`byok-slot-${item.meta.provider}`"
          class="sb-key-slot"
        >
          <div class="sb-key-slot__top">
            <div class="sb-key-slot__info">
              <div class="sb-key-slot__title-row">
                <h3 class="sb-key-slot__title">{{ item.meta.title }}</h3>
                <BaseBadge :tone="item.status.configured ? 'ready' : 'neutral'" dot>
                  {{ item.status.configured ? 'Configured' : 'Not configured' }}
                </BaseBadge>
                <BaseBadge v-if="item.status.configured && item.status.region" tone="info">
                  {{ item.status.region }}
                </BaseBadge>
              </div>
              <p class="sb-key-slot__desc">{{ item.meta.description }}</p>
            </div>

            <div class="sb-key-slot__actions">
              <BaseButton
                variant="secondary"
                size="sm"
                :disabled="busyProvider === item.meta.provider"
                @click="
                  editingProvider === item.meta.provider
                    ? closeEditor()
                    : openEditor(item.meta.provider, item.status)
                "
              >
                <template #leading>
                  <KeyRound :size="14" aria-hidden="true" />
                </template>
                {{
                  editingProvider === item.meta.provider
                    ? 'Cancel'
                    : item.status.configured
                      ? 'Rotate Key'
                      : 'Add Key'
                }}
              </BaseButton>

              <BaseButton
                v-if="item.status.configured"
                variant="ghost"
                size="sm"
                :loading="verifyingProvider === item.meta.provider"
                :disabled="busyProvider === item.meta.provider"
                @click="emit('verifyKey', item.meta.provider)"
              >
                <template #leading>
                  <RefreshCw :size="14" aria-hidden="true" />
                </template>
                Verify
              </BaseButton>

              <BaseButton
                v-if="item.status.configured"
                variant="ghost"
                size="sm"
                :disabled="busyProvider === item.meta.provider"
                :aria-label="`Delete ${item.meta.title} key`"
                @click="requestDelete(item.meta.provider)"
              >
                <template #leading>
                  <Trash2 :size="14" aria-hidden="true" />
                </template>
                Delete
              </BaseButton>
            </div>
          </div>

          <div v-if="item.status.configured" class="sb-key-slot__meta">
            <code class="sb-key-slot__mask font-telemetry">
              {{ formatMaskedKeyPreview(item.status.masked_suffix) }}
            </code>
            <span v-if="item.status.label" class="sb-key-slot__label">
              {{ item.status.label }}
            </span>
            <span v-if="item.status.updated_at" class="sb-key-slot__updated font-telemetry">
              Updated {{ formatTimestampShort(item.status.updated_at, timeZone) }}
            </span>
          </div>
          <p v-else class="sb-key-slot__fallback">
            {{ item.meta.fallbackNote }}
          </p>

          <div
            v-if="item.verification"
            :class="[
              'sb-key-slot__verify',
              item.verification.valid ? 'sb-key-slot__verify--ok' : 'sb-key-slot__verify--err',
            ]"
            role="status"
          >
            <CheckCircle2 v-if="item.verification.valid" :size="14" aria-hidden="true" />
            <AlertCircle v-else :size="14" aria-hidden="true" />
            <span>
              {{ item.verification.message }}
              <span class="font-telemetry">
                ({{ item.verification.mode }} ·
                {{ formatTimestampShort(item.verification.checked_at, timeZone) }})
              </span>
            </span>
          </div>

          <div
            v-else-if="item.verifyError"
            class="sb-key-slot__verify sb-key-slot__verify--err"
            role="alert"
          >
            <AlertCircle :size="14" aria-hidden="true" />
            <span>{{ item.verifyError }}</span>
          </div>

          <form
            v-if="editingProvider === item.meta.provider"
            :data-testid="`byok-form-${item.meta.provider}`"
            class="sb-key-form"
            @submit.prevent="submitKey(item.meta.provider, $event)"
          >
            <input
              type="text"
              name="username"
              autocomplete="username"
              :value="item.meta.provider"
              class="sr-only"
              tabindex="-1"
              aria-hidden="true"
              readonly
            />
            <BaseInput
              v-model="keyDraft"
              type="password"
              :label="item.status.configured ? 'New API Key (write-only)' : 'API Key (write-only)'"
              :placeholder="item.meta.placeholder"
              autocomplete="new-password"
              data-1p-ignore
              data-lpignore="true"
              mono
              revealable
              required
              :error="formError ?? undefined"
              helper="Minimum 12 characters. Input clears immediately on save."
              :disabled="busyProvider === item.meta.provider"
            />

            <div class="sb-key-form__row">
              <BaseInput
                v-model="labelDraft"
                label="Label (optional)"
                placeholder="e.g., Fenix 8 Personal Token"
                :disabled="busyProvider === item.meta.provider"
              />

              <BaseSelect
                v-if="item.meta.supportsRegion"
                v-model="regionDraft"
                label="Garmin Region"
                :options="regionOptions"
                :disabled="busyProvider === item.meta.provider"
              />
            </div>

            <div class="sb-key-form__actions">
              <BaseButton
                type="button"
                variant="ghost"
                size="sm"
                :disabled="busyProvider === item.meta.provider"
                @click="closeEditor"
              >
                Cancel
              </BaseButton>
              <BaseButton
                type="submit"
                variant="primary"
                size="sm"
                :loading="busyProvider === item.meta.provider"
              >
                {{ item.status.configured ? 'Rotate & Save Key' : 'Save Key' }}
              </BaseButton>
            </div>
          </form>
        </article>
      </div>
    </div>

    <BaseModal v-model="deleteModalOpen" title="Remove API Key" size="sm">
      <p class="sb-delete-copy">
        Remove the stored credential for <strong>{{ deleteTargetTitle }}</strong>? Automated sync or
        AI synthesis relying on this slot will stop until a replacement key is added.
      </p>

      <template #footer>
        <BaseButton variant="ghost" @click="deleteModalOpen = false">Keep Key</BaseButton>
        <BaseButton variant="danger" @click="confirmDelete">Remove Key</BaseButton>
      </template>
    </BaseModal>
  </BaseCard>
</template>

<style scoped>
.sb-set-hdr {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  width: 100%;
}

.sb-set-hdr__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-set-hdr__sub {
  margin: 2px 0 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-byok {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-byok__notice {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2-5);
  padding: var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--brand-soft);
  color: var(--brand-text);
}

.sb-byok__notice-icon {
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-byok__notice-text {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.45;
}

.sb-byok__list {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-key-slot {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
  background-color: var(--bg-surface);
}

.sb-key-slot__top {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-key-slot__info {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.sb-key-slot__title-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-key-slot__title {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-key-slot__desc {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-key-slot__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-key-slot__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-sm);
  background-color: var(--bg-subtle);
}

.sb-key-slot__mask {
  font-size: var(--text-code);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-key-slot__label {
  font-size: var(--text-caption);
  font-weight: 500;
  color: var(--text-secondary);
}

.sb-key-slot__updated {
  margin-left: auto;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-key-slot__fallback {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-key-slot__verify {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-sm);
  font-size: var(--text-caption);
}

.sb-key-slot__verify--ok {
  background-color: var(--signal-ready-soft);
  color: var(--signal-ready-text);
}

.sb-key-slot__verify--err {
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
}

.sb-key-form {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-key-form__row {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-3);
}

.sb-key-form__actions {
  display: flex;
  justify-content: flex-end;
  gap: var(--space-2);
}

.sb-delete-copy {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.55;
  color: var(--text-secondary);
}

@media (min-width: 640px) {
  .sb-key-slot__top {
    flex-direction: row;
    align-items: flex-start;
    justify-content: space-between;
  }

  .sb-key-slot__actions {
    flex-shrink: 0;
  }

  .sb-key-form__row {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
