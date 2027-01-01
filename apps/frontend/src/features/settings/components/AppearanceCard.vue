<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { Check, Monitor, Moon, Sun } from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard, BaseSelect } from '@/components/ui';
import type { SelectOption } from '@/components/ui';
import { useTheme } from '@/composables/useTheme';
import type { ThemeMode } from '@/composables/useTheme';
import type {
  CoachPersona,
  RecoverySensitivity,
  Units,
  UpdateProfileRequest,
  UpdateSettingsRequest,
  UserSettings,
} from '../types';

interface Props {
  settings: UserSettings | null;
  units: Units;
  saving?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  saving: false,
});

const emit = defineEmits<{
  saveSettings: [payload: UpdateSettingsRequest];
  saveProfile: [payload: UpdateProfileRequest];
}>();

const { themeMode, setTheme } = useTheme();

const unitsDraft = ref<Units>(props.units);
const personaDraft = ref<CoachPersona>(props.settings?.coach_persona ?? 'pragmatic_alpine');
const sensitivityDraft = ref<RecoverySensitivity>(
  props.settings?.recovery_sensitivity ?? 'balanced',
);

watch(
  () => props.units,
  (next) => {
    unitsDraft.value = next;
  },
);

watch(
  () => props.settings,
  (next) => {
    if (!next) return;
    personaDraft.value = next.coach_persona;
    sensitivityDraft.value = next.recovery_sensitivity;
  },
);

const themeOptions: readonly { readonly value: ThemeMode; readonly label: string }[] = [
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
  { value: 'system', label: 'System' },
];

const unitOptions: readonly SelectOption[] = [
  { value: 'metric', label: 'Metric (km, kg, °C)' },
  { value: 'imperial', label: 'Imperial (mi, lb, °F)' },
];

const personaOptions: readonly SelectOption[] = [
  { value: 'pragmatic_alpine', label: 'Pragmatic Alpine (concise, terrain-aware)' },
  { value: 'data_driven', label: 'Data-Driven (telemetry & baselines first)' },
  { value: 'encouraging', label: 'Encouraging (supportive coaching tone)' },
];

const sensitivityOptions: readonly SelectOption[] = [
  { value: 'conservative', label: 'Conservative (prioritize recovery)' },
  { value: 'balanced', label: 'Balanced (standard adaptation)' },
  { value: 'aggressive', label: 'Aggressive (favor load progression)' },
];

const hasDirtyPreferences = computed(() => {
  const unitsChanged = unitsDraft.value !== props.units;
  const settingsChanged =
    props.settings !== null &&
    (personaDraft.value !== props.settings.coach_persona ||
      sensitivityDraft.value !== props.settings.recovery_sensitivity);
  return unitsChanged || settingsChanged;
});

function selectTheme(mode: ThemeMode): void {
  setTheme(mode);
  if (props.settings && props.settings.theme_preference !== mode) {
    emit('saveSettings', { theme_preference: mode });
  }
}

function savePreferences(): void {
  if (unitsDraft.value !== props.units) {
    emit('saveProfile', { units: unitsDraft.value });
  }
  if (
    props.settings &&
    (personaDraft.value !== props.settings.coach_persona ||
      sensitivityDraft.value !== props.settings.recovery_sensitivity)
  ) {
    emit('saveSettings', {
      coach_persona: personaDraft.value,
      recovery_sensitivity: sensitivityDraft.value,
    });
  }
}
</script>

<template>
  <BaseCard id="appearance">
    <template #header>
      <div class="sb-set-hdr">
        <div>
          <h2 class="sb-set-hdr__title">Appearance &amp; Coaching Preferences</h2>
          <p class="sb-set-hdr__sub">
            Theme polarity, unit conversions, and AI Coach response style.
          </p>
        </div>
        <BaseBadge v-if="!hasDirtyPreferences" tone="ready">
          <Check :size="11" aria-hidden="true" />
          <span>Synced</span>
        </BaseBadge>
      </div>
    </template>

    <div class="sb-appear">
      <div class="sb-appear__group">
        <span id="theme-group-label" class="sb-appear__label">Theme</span>
        <div class="sb-theme-seg" role="radiogroup" aria-labelledby="theme-group-label">
          <button
            v-for="option in themeOptions"
            :key="option.value"
            type="button"
            role="radio"
            :aria-checked="themeMode === option.value"
            :class="[
              'sb-theme-seg__btn',
              { 'sb-theme-seg__btn--active': themeMode === option.value },
            ]"
            @click="selectTheme(option.value)"
          >
            <Sun v-if="option.value === 'light'" :size="15" aria-hidden="true" />
            <Moon v-else-if="option.value === 'dark'" :size="15" aria-hidden="true" />
            <Monitor v-else :size="15" aria-hidden="true" />
            <span>{{ option.label }}</span>
          </button>
        </div>
        <p class="sb-appear__hint">
          Light mode uses Switchback&apos;s mineral alabaster survey canvas; System follows your OS.
        </p>
      </div>

      <div class="sb-appear__grid">
        <BaseSelect
          v-model="unitsDraft"
          label="Display Units"
          :options="unitOptions"
          :disabled="saving"
        />

        <BaseSelect
          v-model="personaDraft"
          label="AI Coach Persona"
          :options="personaOptions"
          :disabled="saving || !settings"
        />

        <BaseSelect
          v-model="sensitivityDraft"
          label="Recovery Sensitivity"
          :options="sensitivityOptions"
          :disabled="saving || !settings"
        />
      </div>
    </div>

    <template #footer>
      <span class="sb-set-foot-note">Changes apply immediately across telemetry views.</span>
      <BaseButton
        variant="primary"
        size="sm"
        :loading="saving"
        :disabled="!hasDirtyPreferences || saving"
        @click="savePreferences"
      >
        Save Preferences
      </BaseButton>
    </template>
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

.sb-appear {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-appear__group {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-appear__label {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-appear__hint {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-theme-seg {
  display: inline-grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  padding: 3px;
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
  max-width: 360px;
}

.sb-theme-seg__btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--space-1-5);
  min-height: 36px;
  padding: 0 var(--space-3);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 500;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-theme-seg__btn:hover {
  color: var(--text-primary);
}

.sb-theme-seg__btn--active {
  background-color: var(--bg-surface);
  color: var(--brand-text);
  font-weight: 600;
  box-shadow: var(--shadow-xs);
}

.sb-appear__grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

.sb-set-foot-note {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

@media (pointer: coarse) {
  .sb-theme-seg__btn {
    min-height: var(--space-11);
  }
}

@media (min-width: 640px) {
  .sb-appear__grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
