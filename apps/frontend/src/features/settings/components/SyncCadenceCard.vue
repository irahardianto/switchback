<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { Clock } from 'lucide-vue-next';
import {
  BaseBadge,
  BaseButton,
  BaseCard,
  BaseInput,
  BaseSelect,
  BaseToggle,
} from '@/components/ui';
import type { SelectOption } from '@/components/ui';
import { buildTimezoneOptions, isValidTimeHHMM } from '../types';
import type {
  GarminRegion,
  UpdateProfileRequest,
  UpdateSettingsRequest,
  UserSettings,
} from '../types';

interface Props {
  settings: UserSettings | null;
  timezone: string;
  saving?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  saving: false,
});

const emit = defineEmits<{
  saveSettings: [payload: UpdateSettingsRequest];
  saveProfile: [payload: UpdateProfileRequest];
}>();

const autoSync = ref(props.settings?.auto_sync_enabled ?? true);
const morningTime = ref(props.settings?.morning_sync_time ?? '04:00');
const eveningTime = ref(props.settings?.evening_sync_time ?? '20:00');
const garminRegion = ref<GarminRegion>(props.settings?.garmin_region ?? 'global');
const timezoneDraft = ref(props.timezone || 'UTC');

const morningError = ref<string | undefined>(undefined);
const eveningError = ref<string | undefined>(undefined);

watch(
  () => props.settings,
  (next) => {
    if (!next) return;
    autoSync.value = next.auto_sync_enabled;
    morningTime.value = next.morning_sync_time;
    eveningTime.value = next.evening_sync_time;
    garminRegion.value = next.garmin_region;
  },
);

watch(
  () => props.timezone,
  (next) => {
    if (next) {
      timezoneDraft.value = next;
    }
  },
);

const timezoneOptions = computed(() => buildTimezoneOptions(timezoneDraft.value));

const regionOptions: readonly SelectOption[] = [
  { value: 'global', label: 'Global (garmin.com)' },
  { value: 'china', label: 'China (garmin.cn)' },
];

const isDirty = computed(() => {
  if (!props.settings) {
    return timezoneDraft.value !== props.timezone;
  }
  return (
    autoSync.value !== props.settings.auto_sync_enabled ||
    morningTime.value !== props.settings.morning_sync_time ||
    eveningTime.value !== props.settings.evening_sync_time ||
    garminRegion.value !== props.settings.garmin_region ||
    timezoneDraft.value !== props.timezone
  );
});

function handleSave(): void {
  morningError.value = isValidTimeHHMM(morningTime.value)
    ? undefined
    : 'Enter a valid 24-hour time (HH:MM).';
  eveningError.value = isValidTimeHHMM(eveningTime.value)
    ? undefined
    : 'Enter a valid 24-hour time (HH:MM).';

  if (morningError.value || eveningError.value) {
    return;
  }

  if (timezoneDraft.value !== props.timezone) {
    emit('saveProfile', { timezone: timezoneDraft.value });
  }

  if (
    props.settings &&
    (autoSync.value !== props.settings.auto_sync_enabled ||
      morningTime.value !== props.settings.morning_sync_time ||
      eveningTime.value !== props.settings.evening_sync_time ||
      garminRegion.value !== props.settings.garmin_region)
  ) {
    emit('saveSettings', {
      auto_sync_enabled: autoSync.value,
      morning_sync_time: morningTime.value,
      evening_sync_time: eveningTime.value,
      garmin_region: garminRegion.value,
    });
  }
}
</script>

<template>
  <BaseCard id="sync">
    <template #header>
      <div class="sb-set-hdr">
        <div>
          <h2 class="sb-set-hdr__title">Sync Cadence &amp; Garmin Region</h2>
          <p class="sb-set-hdr__sub">Twice-daily automated pulls in your local IANA timezone.</p>
        </div>
        <BaseBadge :tone="autoSync ? 'ready' : 'neutral'" dot>
          {{ autoSync ? 'Auto-sync on' : 'Manual only' }}
        </BaseBadge>
      </div>
    </template>

    <form id="sync-cadence-form" class="sb-sync-form" @submit.prevent="handleSave">
      <BaseToggle
        v-model="autoSync"
        label="Enable scheduled morning & evening sync"
        description="Triggers Cloud Scheduler telemetry pulls and Layer 2 readiness triage."
        :disabled="saving || !settings"
      />

      <div class="sb-sync-form__grid">
        <BaseInput
          v-model="morningTime"
          type="time"
          label="Morning Readiness Sync"
          helper="Default 04:00 local time"
          mono
          :error="morningError"
          :disabled="saving || !settings"
        >
          <template #prefix>
            <Clock :size="15" aria-hidden="true" />
          </template>
        </BaseInput>

        <BaseInput
          v-model="eveningTime"
          type="time"
          label="Evening Review Sync"
          helper="Default 20:00 local time"
          mono
          :error="eveningError"
          :disabled="saving || !settings"
        >
          <template #prefix>
            <Clock :size="15" aria-hidden="true" />
          </template>
        </BaseInput>

        <BaseSelect
          v-model="timezoneDraft"
          label="Athlete Timezone (IANA)"
          :options="timezoneOptions"
          helper="Used for daily wellness dates and plan schedules."
          :disabled="saving"
        />

        <BaseSelect
          v-model="garminRegion"
          label="Garmin API Region"
          :options="regionOptions"
          helper="Select China only for garmin.cn accounts."
          :disabled="saving || !settings"
        />
      </div>
    </form>

    <template #footer>
      <span class="sb-set-foot-note">
        Schedule changes take effect on the next hourly cron window.
      </span>
      <BaseButton
        type="submit"
        form="sync-cadence-form"
        variant="primary"
        size="sm"
        :loading="saving"
        :disabled="!isDirty || saving"
      >
        Save Schedule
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

.sb-sync-form {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-sync-form__grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

.sb-set-foot-note {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

@media (min-width: 640px) {
  .sb-sync-form__grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
