<script setup lang="ts">
import { computed } from 'vue';
import { ArrowUpRight, Calendar, CheckCircle2, Pause, Pencil, Play, Trash2 } from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard } from '@/components/ui';
import type { BadgeTone } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import type { GlossaryTermId } from '@/features/glossary';
import { formatDuration, formatShortDate, formatSwimPace, todayIsoDate } from '@/lib/format';
import type { PlanBenchmarkItem, PlanBenchmarksResponse, PlanSportId, PlanSummary } from '../types';

interface Props {
  plan: PlanSummary;
  benchmarks?: PlanBenchmarksResponse | undefined;
  busy?: boolean | undefined;
  referenceDate?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  benchmarks: undefined,
  busy: false,
  referenceDate: () => todayIsoDate(),
});

const emit = defineEmits<{
  edit: [plan: PlanSummary];
  delete: [plan: PlanSummary];
  promote: [plan: PlanSummary];
  togglePause: [plan: PlanSummary];
}>();

const SPORT_LABELS: Readonly<Record<PlanSportId, string>> = {
  running: 'Running',
  cycling: 'Cycling',
  swimming: 'Swimming',
  triathlon: 'Triathlon',
  strength: 'Strength',
  other: 'Other',
};

const statusTone = computed<BadgeTone>(() => {
  if (props.plan.status === 'active') return 'ready';
  if (props.plan.status === 'paused') return 'caution';
  if (props.plan.status === 'completed') return 'brand';
  return 'neutral';
});

const statusLabel = computed(() => {
  if (props.plan.status === 'active') return 'Active';
  if (props.plan.status === 'paused') return 'Paused';
  if (props.plan.status === 'completed') return 'Completed';
  return 'Archived';
});

const deadlineCountdown = computed(() => {
  if (props.plan.kind === 'ongoing' || !props.plan.target_date) {
    return 'Ongoing';
  }
  const refMs = Date.parse(`${props.referenceDate}T12:00:00Z`);
  const targetMs = Date.parse(`${props.plan.target_date}T12:00:00Z`);
  if (Number.isNaN(refMs) || Number.isNaN(targetMs)) {
    return formatShortDate(props.plan.target_date);
  }
  const diffDays = Math.round((targetMs - refMs) / 86_400_000);
  if (diffDays < 0) {
    return `${Math.abs(diffDays)}d past`;
  }
  if (diffDays === 0) {
    return 'Race day';
  }
  return `${diffDays}d left`;
});

const formattedGoal = computed(() => {
  const goal = props.plan.goal_metric;
  if (!goal) return null;
  if (goal.unit === 'sec') {
    const label = goal.distance_label ? `${goal.distance_label} ` : '';
    return `${label}${formatDuration(goal.target_value)}`;
  }
  if (goal.unit === 'sec/100m') {
    const label = goal.distance_label ? `${goal.distance_label} ` : '';
    return `${label}${formatSwimPace(goal.target_value)}`;
  }
  const label = goal.distance_label ? `${goal.distance_label}: ` : '';
  return `${label}${Math.round(goal.target_value)} ${goal.unit}`;
});

function isBenchmarkRelevantForPlan(item: PlanBenchmarkItem, plan: PlanSummary): boolean {
  const sports = new Set(plan.sports);
  const label = item.label.toLowerCase();
  const unit = item.unit.toLowerCase();

  const isSwimBenchmark = unit === 'sec/100m' || /\b(?:swim|css|400m|1500m|1900m)\b/.test(label);
  if (isSwimBenchmark) {
    return sports.has('swimming') || sports.has('triathlon');
  }

  const isCyclingBenchmark =
    unit === 'w' || unit === 'w/kg' || /\b(?:ftp|power|watt|cycling)\b/.test(label);
  if (isCyclingBenchmark) {
    return sports.has('cycling') || sports.has('triathlon');
  }

  const isRunningBenchmark =
    unit === 'vdot' || /\b(?:vdot|5k|10k|hm|half marathon|marathon|running)\b/.test(label);
  if (isRunningBenchmark) {
    return sports.has('running') || sports.has('triathlon');
  }

  // General health / ongoing metrics (VO2 max, Weekly Zone 2, HRV stability) apply across plans.
  return true;
}

const visibleBenchmarks = computed<
  readonly { readonly item: PlanBenchmarkItem; readonly termId: GlossaryTermId | null }[]
>(() => {
  if (!props.benchmarks) return [];
  return props.benchmarks.benchmarks
    .filter((item) => isBenchmarkRelevantForPlan(item, props.plan))
    .map((item) => ({ item, termId: resolveBenchmarkTermId(item) }));
});

const BENCHMARK_VALUE_FORMATTERS: Readonly<Record<string, (value: number) => string>> = {
  'sec/100m': formatSwimPace,
  sec: formatDuration,
  vdot: (value) => value.toFixed(1),
  idx: (value) => value.toFixed(2),
  'W/kg': (value) => `${value.toFixed(2)} W/kg`,
};

function formatBenchmarkValue(value: number, unit: string): string {
  const formatter = BENCHMARK_VALUE_FORMATTERS[unit];
  return formatter ? formatter(value) : `${Math.round(value)} ${unit}`;
}

function formatTrend(trend: number | null, unit: string): string | null {
  if (trend === null) return null;
  const sign = trend > 0 ? '+' : '';
  if (unit === 'sec' || unit === 'sec/100m') {
    const abs = Math.abs(Math.round(trend));
    const prefix = trend < 0 ? '−' : '+';
    return `${prefix}${abs}s`;
  }
  if (unit === 'vdot' || unit === 'idx' || unit === 'W/kg') {
    return `${sign}${trend.toFixed(2)}`;
  }
  return `${sign}${Math.round(trend)} ${unit}`;
}

interface BenchmarkTermRule {
  readonly termId: GlossaryTermId;
  readonly unit?: string;
  readonly pattern: RegExp;
}

const BENCHMARK_TERM_RULES: readonly BenchmarkTermRule[] = [
  { termId: 'vdot', unit: 'vdot', pattern: /\bvdot\b/ },
  { termId: 'ftp', pattern: /\bftp\b/ },
  { termId: 'css', unit: 'sec/100m', pattern: /\bcss\b/ },
  { termId: 'vo2-max', pattern: /\bvo2\b/ },
  { termId: 'hrv', pattern: /\bhrv\b/ },
  { termId: 'hr-zones', pattern: /\bzone\s*2\b/ },
];

function resolveBenchmarkTermId(item: PlanBenchmarkItem): GlossaryTermId | null {
  const label = item.label.toLowerCase();
  const unit = item.unit.toLowerCase();
  const match = BENCHMARK_TERM_RULES.find(
    (rule) => (rule.unit !== undefined && rule.unit === unit) || rule.pattern.test(label),
  );
  return match?.termId ?? null;
}
</script>

<template>
  <BaseCard
    as="article"
    :accent="plan.priority === 'primary' ? 'brand' : undefined"
    class="sb-plan-card"
  >
    <template #header>
      <div class="sb-plan-card__header">
        <div class="sb-plan-card__badges">
          <BaseBadge :tone="plan.priority === 'primary' ? 'primary-plan' : 'supporting-plan'" dot>
            {{ plan.priority === 'primary' ? 'Primary' : 'Supporting' }}
          </BaseBadge>
          <BaseBadge :tone="plan.kind === 'date_bound' ? 'info' : 'neutral'">
            {{ plan.kind === 'date_bound' ? 'Date-bound' : 'Ongoing' }}
          </BaseBadge>
          <BaseBadge v-if="plan.status !== 'active'" :tone="statusTone" dot>
            {{ statusLabel }}
          </BaseBadge>
        </div>

        <span class="font-telemetry sb-plan-card__countdown">
          <Calendar :size="13" aria-hidden="true" />
          <span>{{ deadlineCountdown }}</span>
          <template v-if="plan.target_date">
            <span class="sb-plan-card__date-sep">·</span>
            <span>{{ formatShortDate(plan.target_date) }}</span>
          </template>
        </span>
      </div>
    </template>

    <div class="sb-plan-card__body">
      <div class="sb-plan-card__title-row">
        <div>
          <p v-if="plan.current_phase" class="sb-plan-card__phase">
            {{ plan.current_phase }}
          </p>
          <h3 class="sb-plan-card__title">{{ plan.title }}</h3>
        </div>

        <div class="sb-plan-card__sports">
          <BaseBadge v-for="sport in plan.sports" :key="sport" tone="neutral">
            {{ SPORT_LABELS[sport] }}
          </BaseBadge>
        </div>
      </div>

      <p v-if="plan.notes" class="sb-plan-card__notes">{{ plan.notes }}</p>

      <!-- Progress & Weekly Target Strip -->
      <div class="sb-plan-card__progress-block">
        <div class="sb-plan-card__progress-meta">
          <span class="sb-plan-card__progress-label">
            Plan Progress
            <strong class="font-telemetry sb-plan-card__mono-strong">
              {{ Math.round(plan.progress_pct) }}%
            </strong>
          </span>
          <span class="font-telemetry sb-plan-card__telemetry-line">
            <span>{{ plan.weekly_target_hours.toFixed(1) }} h/wk ·</span>
            <span class="sb-plan-card__tss-inline">
              <span>{{ Math.round(plan.weekly_target_load) }} TSS/wk</span>
              <TermInfoPopover term-id="tss" />
            </span>
            <span>· {{ Math.round(plan.adherence_pct) }}% adherence</span>
          </span>
        </div>

        <div
          class="sb-plan-card__track"
          role="progressbar"
          :aria-valuenow="Math.round(plan.progress_pct)"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-label="`${plan.title} progress`"
        >
          <div
            class="sb-plan-card__fill"
            :class="{ 'sb-plan-card__fill--supporting': plan.priority === 'supporting' }"
            :style="{ width: `${Math.min(100, Math.max(0, plan.progress_pct))}%` }"
          />
        </div>
      </div>

      <!-- Goal & Plan Benchmark Mini-Strip -->
      <div v-if="formattedGoal || visibleBenchmarks.length > 0" class="sb-plan-card__benchmarks">
        <div v-if="formattedGoal" class="sb-plan-card__bench-goal">
          <span class="sb-plan-card__bench-eyebrow">Goal Target</span>
          <span class="font-telemetry sb-plan-card__bench-value">{{ formattedGoal }}</span>
          <BaseBadge v-if="benchmarks" :tone="benchmarks.on_track ? 'ready' : 'caution'" dot>
            <CheckCircle2 v-if="benchmarks.on_track" :size="11" aria-hidden="true" />
            {{ benchmarks.on_track ? 'On track' : 'Behind pace' }}
          </BaseBadge>
        </div>

        <div v-if="visibleBenchmarks.length > 0" class="sb-plan-card__bench-grid">
          <div
            v-for="entry in visibleBenchmarks"
            :key="entry.item.label"
            class="sb-plan-card__bench-cell"
          >
            <span class="sb-plan-card__bench-eyebrow">
              <span>{{ entry.item.label }}</span>
              <TermInfoPopover v-if="entry.termId" :term-id="entry.termId" />
            </span>
            <div class="sb-plan-card__bench-row">
              <span class="font-telemetry sb-plan-card__bench-val">
                {{ formatBenchmarkValue(entry.item.value, entry.item.unit) }}
              </span>
              <span
                v-if="formatTrend(entry.item.trend_30d, entry.item.unit)"
                class="font-telemetry sb-plan-card__bench-delta"
              >
                {{ formatTrend(entry.item.trend_30d, entry.item.unit) }}
              </span>
            </div>
          </div>
        </div>
      </div>
    </div>

    <template #footer>
      <div class="sb-plan-card__actions">
        <div class="sb-plan-card__actions-left">
          <BaseButton
            v-if="plan.priority === 'supporting' && plan.status === 'active'"
            variant="secondary"
            size="sm"
            :disabled="busy"
            @click="emit('promote', plan)"
          >
            <template #leading>
              <ArrowUpRight :size="14" aria-hidden="true" />
            </template>
            Promote to Primary
          </BaseButton>

          <BaseButton
            v-if="plan.status === 'active' || plan.status === 'paused'"
            variant="ghost"
            size="sm"
            :disabled="busy"
            @click="emit('togglePause', plan)"
          >
            <template #leading>
              <Play v-if="plan.status === 'paused'" :size="14" aria-hidden="true" />
              <Pause v-else :size="14" aria-hidden="true" />
            </template>
            {{ plan.status === 'paused' ? 'Resume' : 'Pause' }}
          </BaseButton>
        </div>

        <div class="sb-plan-card__actions-right">
          <BaseButton
            variant="ghost"
            size="sm"
            :disabled="busy"
            :aria-label="`Edit ${plan.title}`"
            @click="emit('edit', plan)"
          >
            <template #leading>
              <Pencil :size="14" aria-hidden="true" />
            </template>
            Edit
          </BaseButton>

          <BaseButton
            variant="ghost"
            size="sm"
            :disabled="busy"
            :aria-label="`Delete ${plan.title}`"
            @click="emit('delete', plan)"
          >
            <template #leading>
              <Trash2 :size="14" aria-hidden="true" />
            </template>
            Delete
          </BaseButton>
        </div>
      </div>
    </template>
  </BaseCard>
</template>

<style scoped>
.sb-plan-card__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.sb-plan-card__badges {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1-5);
}

.sb-plan-card__countdown {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-mono-table);
  font-weight: 500;
  color: var(--text-secondary);
}

.sb-plan-card__date-sep {
  color: var(--text-muted);
}

.sb-plan-card__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-plan-card__title-row {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-plan-card__phase {
  margin: 0 0 var(--space-1);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-plan-card__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-plan-card__sports {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1);
}

.sb-plan-card__notes {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-plan-card__progress-block {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-plan-card__progress-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-plan-card__progress-label {
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-plan-card__mono-strong {
  margin-left: var(--space-1-5);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-plan-card__telemetry-line {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-plan-card__tss-inline {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
}

.sb-plan-card__track {
  height: 8px;
  width: 100%;
  border-radius: var(--radius-pill);
  background-color: var(--bg-muted);
  overflow: hidden;
}

.sb-plan-card__fill {
  height: 100%;
  border-radius: var(--radius-pill);
  background-color: var(--brand-primary);
  transition: transform var(--duration-normal) var(--ease-out-expo);
}

.sb-plan-card__fill--supporting {
  background-color: var(--series-bike);
}

.sb-plan-card__benchmarks {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-3);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
}

.sb-plan-card__bench-goal {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-plan-card__bench-eyebrow {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-plan-card__bench-value {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-plan-card__bench-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(112px, 1fr));
  gap: var(--space-2-5);
  padding-top: var(--space-2-5);
  border-top: 1px solid var(--border-hairline);
}

.sb-plan-card__bench-cell {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
}

.sb-plan-card__bench-row {
  display: flex;
  align-items: baseline;
  gap: var(--space-1-5);
}

.sb-plan-card__bench-val {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-plan-card__bench-delta {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-plan-card__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.sb-plan-card__actions-left,
.sb-plan-card__actions-right {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1);
}
</style>
