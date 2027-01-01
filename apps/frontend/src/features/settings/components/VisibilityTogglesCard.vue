<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { BaseBadge, BaseButton, BaseCard, BaseToggle } from '@/components/ui';
import { CURATED_METRIC_ITEMS, CURATED_SPORT_ITEMS } from '../types';
import type { MetricToggles, SportToggles, UpdateTogglesRequest, UserToggles } from '../types';

interface Props {
  toggles: UserToggles | null;
  saving?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  saving: false,
});

const emit = defineEmits<{
  save: [payload: UpdateTogglesRequest];
}>();

function cloneSports(sports?: SportToggles): SportToggles {
  return {
    running: sports?.running ?? true,
    cycling: sports?.cycling ?? true,
    swimming: sports?.swimming ?? true,
    triathlon: sports?.triathlon ?? true,
    strength: sports?.strength ?? true,
    other: sports?.other ?? true,
  };
}

function cloneMetrics(metrics?: MetricToggles): MetricToggles {
  return {
    sleep: metrics?.sleep ?? true,
    hrv: metrics?.hrv ?? true,
    resting_hr: metrics?.resting_hr ?? true,
    body_battery: metrics?.body_battery ?? true,
    stress: metrics?.stress ?? true,
    spo2: metrics?.spo2 ?? true,
    vo2_max: metrics?.vo2_max ?? true,
    hr_zones: metrics?.hr_zones ?? true,
    weight: metrics?.weight ?? true,
    strength_load: metrics?.strength_load ?? true,
    steps: metrics?.steps ?? false,
    hydration: metrics?.hydration ?? false,
  };
}

const sportsDraft = ref<SportToggles>(cloneSports(props.toggles?.sports));
const metricsDraft = ref<MetricToggles>(cloneMetrics(props.toggles?.metrics));

watch(
  () => props.toggles,
  (next) => {
    if (!next) return;
    sportsDraft.value = cloneSports(next.sports);
    metricsDraft.value = cloneMetrics(next.metrics);
  },
);

const enabledMetricCount = computed(() => Object.values(metricsDraft.value).filter(Boolean).length);

const isDirty = computed(() => {
  if (!props.toggles) return false;
  const sportChanged = CURATED_SPORT_ITEMS.some(
    (item) => sportsDraft.value[item.key] !== props.toggles?.sports[item.key],
  );
  const metricChanged = CURATED_METRIC_ITEMS.some(
    (item) => metricsDraft.value[item.key] !== props.toggles?.metrics[item.key],
  );
  return sportChanged || metricChanged;
});

function handleSave(): void {
  emit('save', {
    sports: { ...sportsDraft.value },
    metrics: { ...metricsDraft.value },
  });
}

function resetDraft(): void {
  if (!props.toggles) return;
  sportsDraft.value = cloneSports(props.toggles.sports);
  metricsDraft.value = cloneMetrics(props.toggles.metrics);
}
</script>

<template>
  <BaseCard id="toggles">
    <template #header>
      <div class="sb-set-hdr">
        <div>
          <h2 class="sb-set-hdr__title">Visible Sports &amp; Curated Metrics</h2>
          <p class="sb-set-hdr__sub">
            Keep dashboards calm by showing only the signals you actively train with.
          </p>
        </div>
        <BaseBadge tone="brand" class="font-telemetry">
          {{ enabledMetricCount }} / {{ CURATED_METRIC_ITEMS.length }} metrics
        </BaseBadge>
      </div>
    </template>

    <div class="sb-toggles-body">
      <section class="sb-toggles-section" aria-labelledby="toggles-sports-heading">
        <h3 id="toggles-sports-heading" class="sb-toggles-section__title">Sports</h3>
        <div class="sb-toggles-grid">
          <div v-for="item in CURATED_SPORT_ITEMS" :key="item.key" class="sb-toggles-cell">
            <BaseToggle
              v-model="sportsDraft[item.key]"
              :label="item.label"
              :description="item.description"
              :disabled="saving || !toggles"
            />
          </div>
        </div>
      </section>

      <div class="sb-toggles-divider" role="separator" />

      <section class="sb-toggles-section" aria-labelledby="toggles-metrics-heading">
        <h3 id="toggles-metrics-heading" class="sb-toggles-section__title">
          Health &amp; Load Metrics
        </h3>
        <div class="sb-toggles-grid">
          <div v-for="item in CURATED_METRIC_ITEMS" :key="item.key" class="sb-toggles-cell">
            <BaseToggle
              v-model="metricsDraft[item.key]"
              :label="item.label"
              :description="item.description"
              :disabled="saving || !toggles"
            />
          </div>
        </div>
      </section>
    </div>

    <template #footer>
      <BaseButton v-if="isDirty" variant="ghost" size="sm" :disabled="saving" @click="resetDraft">
        Reset
      </BaseButton>
      <span v-else class="sb-set-foot-note"
        >Underlying Garmin telemetry continues syncing even when hidden.</span
      >

      <BaseButton
        variant="primary"
        size="sm"
        :loading="saving"
        :disabled="!isDirty || saving"
        @click="handleSave"
      >
        Save Visibility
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

.sb-toggles-body {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-toggles-section {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-toggles-section__title {
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-toggles-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-3);
}

.sb-toggles-cell {
  padding: var(--space-2-5) var(--space-3);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
}

.sb-toggles-divider {
  height: 1px;
  background-color: var(--border-hairline);
}

.sb-set-foot-note {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

@media (min-width: 768px) {
  .sb-toggles-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
