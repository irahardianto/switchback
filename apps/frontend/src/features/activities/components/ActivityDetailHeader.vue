<script setup lang="ts">
import { computed } from 'vue';
import { ArrowLeft, CheckCircle2, FileCheck2, FileClock } from 'lucide-vue-next';
import { BaseBadge, BaseCard, MetricValue } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import {
  formatBpm,
  formatDuration,
  formatPace,
  formatSwimPace,
  formatTimestampShort,
  formatWatts,
} from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import { isActivityFitParsed } from '../types';
import type { ActivityDetailResponse, FitFetchState } from '../types';
import { formatActivityVolumeOrDistance, formatSubSport, getSportMeta } from './sportMeta';

interface Props {
  activity: ActivityDetailResponse;
  units?: UnitSystem | undefined;
  timeZone?: string | undefined;
  fitFetchState?: FitFetchState | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
  timeZone: undefined,
  fitFetchState: 'idle',
});

const sportMeta = computed(() => getSportMeta(props.activity.sport));
const subSportLabel = computed(() => formatSubSport(props.activity.sub_sport));

interface PrimaryMetricDisplay {
  readonly label: string;
  readonly value: string;
  readonly note: string | undefined;
  readonly hasNp: boolean;
}

function buildPowerMetric(act: ActivityDetailResponse): PrimaryMetricDisplay {
  const hasNp = act.normalized_power_watts !== null;
  return {
    label: 'Avg Power',
    value: formatWatts(act.avg_power_watts),
    note: hasNp ? `NP ${formatWatts(act.normalized_power_watts)}` : undefined,
    hasNp,
  };
}

function buildPaceMetric(act: ActivityDetailResponse, units: UnitSystem): PrimaryMetricDisplay {
  const hasNp = act.normalized_power_watts !== null;
  let note: string | undefined;
  if (hasNp) {
    note = `NP ${formatWatts(act.normalized_power_watts)}`;
  } else if (act.avg_power_watts !== null) {
    note = `Power ${formatWatts(act.avg_power_watts)}`;
  }
  return {
    label: 'Avg Pace',
    value: formatPace(act.avg_pace_sec_per_km, units),
    note,
    hasNp,
  };
}

function resolvePrimaryMetric(
  act: ActivityDetailResponse,
  units: UnitSystem,
): PrimaryMetricDisplay {
  if (act.sport === 'cycling' && act.avg_power_watts !== null) {
    return buildPowerMetric(act);
  }
  if (act.sport === 'swimming' && act.avg_pace_sec_per_km !== null) {
    return {
      label: 'Avg Pace',
      value: formatSwimPace(act.avg_pace_sec_per_km / 10),
      note: undefined,
      hasNp: false,
    };
  }
  if (act.avg_pace_sec_per_km !== null) {
    return buildPaceMetric(act, units);
  }
  if (act.avg_power_watts !== null) {
    return buildPowerMetric(act);
  }
  return {
    label: 'Calories',
    value: act.calories !== null ? `${Math.round(act.calories)}` : '—',
    note: act.calories !== null ? 'kcal' : undefined,
    hasNp: false,
  };
}

const primaryPaceOrPower = computed<PrimaryMetricDisplay>(() =>
  resolvePrimaryMetric(props.activity, props.units),
);

const elevationNote = computed(() => {
  const gain = props.activity.elevation_gain_m;
  if (gain === null || gain <= 0) {
    return undefined;
  }
  if (props.units === 'imperial') {
    return `+${Math.round(gain * 3.28084)} ft elev`;
  }
  return `+${Math.round(gain)} m elev`;
});

const hrNote = computed(() => {
  const max = props.activity.max_hr_bpm;
  return max !== null ? `Max ${formatBpm(max)}` : undefined;
});

const loadValue = computed(() =>
  props.activity.training_load !== null ? props.activity.training_load.toFixed(1) : '—',
);

const loadNote = computed(() => {
  const parts: string[] = [];
  if (props.activity.aerobic_te !== null) {
    parts.push(`TE ${props.activity.aerobic_te.toFixed(1)}`);
  }
  if (props.activity.training_load_method) {
    parts.push(props.activity.training_load_method.replace(/_/g, ' '));
  }
  return parts.length > 0 ? parts.join(' · ') : undefined;
});

const cadenceMetric = computed(() => {
  const act = props.activity;
  if (act.sport === 'strength' && act.strength_volume_kg !== null) {
    return {
      label: 'Strength Volume',
      value: formatActivityVolumeOrDistance(act, props.units),
      note: act.calories !== null ? `${Math.round(act.calories)} kcal` : undefined,
    };
  }
  if (act.avg_cadence !== null) {
    const unit = act.sport === 'cycling' ? 'rpm' : act.sport === 'swimming' ? 'spm' : 'spm';
    return {
      label: 'Avg Cadence',
      value: `${Math.round(act.avg_cadence)} ${unit}`,
      note: act.calories !== null ? `${Math.round(act.calories)} kcal` : undefined,
    };
  }
  return {
    label: 'Moving Time',
    value: formatDuration(act.moving_time_sec ?? act.duration_sec),
    note: act.calories !== null ? `${Math.round(act.calories)} kcal` : undefined,
  };
});

const sourceLabel = computed(() =>
  props.activity.source === 'fit_upload' ? 'FIT Upload' : 'Garmin Personal API',
);

const fitBadge = computed<{
  tone: 'info' | 'neutral';
  label: string;
  kind: 'parsed' | 'loading' | 'summary';
}>(() => {
  if (isActivityFitParsed(props.activity)) {
    return { tone: 'info', label: 'FIT Parsed', kind: 'parsed' };
  }
  if (props.fitFetchState === 'fetching') {
    return { tone: 'info', label: 'Loading FIT…', kind: 'loading' };
  }
  return { tone: 'neutral', label: 'Summary Only', kind: 'summary' };
});
</script>

<template>
  <header class="sb-act-detail-hdr">
    <nav class="sb-act-detail-hdr__crumb" aria-label="Breadcrumb">
      <RouterLink to="/activities" class="sb-act-detail-hdr__back">
        <ArrowLeft :size="15" aria-hidden="true" />
        <span>Activities</span>
      </RouterLink>
    </nav>

    <div class="sb-act-detail-hdr__title-row">
      <div class="sb-act-detail-hdr__heading-group">
        <div class="sb-act-detail-hdr__badges">
          <BaseBadge :tone="sportMeta.badgeTone" dot>
            {{ subSportLabel || sportMeta.label }}
          </BaseBadge>

          <BaseBadge v-if="activity.matched_plan_id" tone="ready">
            <CheckCircle2 :size="11" aria-hidden="true" />
            <span>Matched to Plan</span>
          </BaseBadge>

          <BaseBadge :tone="fitBadge.tone">
            <FileCheck2 v-if="fitBadge.kind === 'parsed'" :size="11" aria-hidden="true" />
            <span
              v-else-if="fitBadge.kind === 'loading'"
              class="spinner sb-act-detail-hdr__badge-spinner"
              aria-hidden="true"
            />
            <FileClock v-else :size="11" aria-hidden="true" />
            <span>{{ fitBadge.label }}</span>
          </BaseBadge>

          <BaseBadge tone="neutral">{{ sourceLabel }}</BaseBadge>
        </div>

        <h1 class="sb-act-detail-hdr__title">{{ activity.name }}</h1>

        <p class="sb-act-detail-hdr__meta font-telemetry">
          {{ formatTimestampShort(activity.start_time, timeZone) }}
        </p>

        <p v-if="activity.description" class="sb-act-detail-hdr__desc">
          {{ activity.description }}
        </p>
      </div>
    </div>

    <div class="sb-act-detail-hdr__grid">
      <BaseCard padding="sm">
        <MetricValue
          label="Duration"
          :value="formatDuration(activity.duration_sec)"
          size="metric"
          :baseline-note="
            activity.moving_time_sec !== null
              ? `Moving ${formatDuration(activity.moving_time_sec)}`
              : undefined
          "
        />
      </BaseCard>

      <BaseCard padding="sm">
        <MetricValue
          :label="activity.sport === 'strength' ? 'Volume' : 'Distance'"
          :value="formatActivityVolumeOrDistance(activity, units)"
          size="metric"
          :baseline-note="elevationNote"
        />
      </BaseCard>

      <BaseCard padding="sm">
        <MetricValue
          :label="primaryPaceOrPower.label"
          :value="primaryPaceOrPower.value"
          size="metric"
          :baseline-note="primaryPaceOrPower.note"
        >
          <template v-if="primaryPaceOrPower.hasNp" #note-info>
            <TermInfoPopover term-id="np" />
          </template>
        </MetricValue>
      </BaseCard>

      <BaseCard padding="sm">
        <MetricValue
          label="Avg Heart Rate"
          :value="formatBpm(activity.avg_hr_bpm)"
          size="metric"
          :baseline-note="hrNote"
        />
      </BaseCard>

      <BaseCard padding="sm">
        <MetricValue
          label="Training Load"
          :value="loadValue"
          unit="TSS"
          size="metric"
          :baseline-note="loadNote"
        >
          <template #label-info>
            <TermInfoPopover term-id="tss" />
          </template>
          <template v-if="activity.aerobic_te !== null" #note-info>
            <TermInfoPopover term-id="aerobic-te" />
          </template>
        </MetricValue>
      </BaseCard>

      <BaseCard padding="sm">
        <MetricValue
          :label="cadenceMetric.label"
          :value="cadenceMetric.value"
          size="metric"
          :baseline-note="cadenceMetric.note"
        />
      </BaseCard>
    </div>
  </header>
</template>

<style scoped>
.sb-act-detail-hdr {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-act-detail-hdr__crumb {
  display: flex;
  align-items: center;
}

.sb-act-detail-hdr__back {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  min-height: 36px;
  padding: 0 var(--space-2-5);
  margin-left: calc(var(--space-2-5) * -1);
  border-radius: var(--radius-sm);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-secondary);
  text-decoration: none;
  transition: var(--transition-colors);
}

.sb-act-detail-hdr__back:hover {
  background-color: var(--bg-hover);
  color: var(--brand-primary);
}

.sb-act-detail-hdr__heading-group {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-act-detail-hdr__badges {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-act-detail-hdr__badge-spinner {
  width: 10px;
  height: 10px;
  border-width: 1.5px;
}

.sb-act-detail-hdr__title {
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  line-height: 1.2;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.sb-act-detail-hdr__meta {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.sb-act-detail-hdr__desc {
  margin: 0;
  max-width: var(--measure-prose);
  font-size: var(--text-body-sm);
  line-height: 1.55;
  color: var(--text-secondary);
}

.sb-act-detail-hdr__grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-3);
}

@media (min-width: 768px) {
  .sb-act-detail-hdr__grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-4);
  }
}

@media (min-width: 1280px) {
  .sb-act-detail-hdr__grid {
    grid-template-columns: repeat(6, minmax(0, 1fr));
  }
}
</style>
