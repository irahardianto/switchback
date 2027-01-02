<script setup lang="ts">
import { computed } from 'vue';
import {
  AlertOctagon,
  AlertTriangle,
  CalendarPlus,
  CheckCircle2,
  ChevronRight,
  HelpCircle,
} from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard, MetricValue } from '@/components/ui';
import type { BadgeTone, CardAccent } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import type { GlossaryTermId } from '@/features/glossary';
import { formatDelta, formatHrv, formatMinutesCompact, formatShortDate } from '@/lib/format';
import type { ReadinessOverview, RecommendedAction } from '../types';

interface Props {
  overview: ReadinessOverview;
  compact?: boolean | undefined;
  todaySessionSummary?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  compact: false,
  todaySessionSummary: undefined,
});

const emit = defineEmits<{
  logLifeEvent: [];
  inspectReadiness: [];
}>();

interface GuardrailCheck {
  readonly id: string;
  readonly label: string;
  readonly detail: string;
  readonly state: 'ok' | 'caution' | 'rest';
  readonly glossaryTermId: GlossaryTermId;
}

const statusTone = computed<BadgeTone>(() => {
  switch (props.overview.status) {
    case 'balanced':
      return 'ready';
    case 'caution':
      return 'caution';
    case 'overreaching':
      return 'rest';
    case 'insufficient_data':
      return 'neutral';
  }
});

const cardAccent = computed<CardAccent>(() => {
  switch (props.overview.status) {
    case 'balanced':
      return 'ready';
    case 'caution':
      return 'caution';
    case 'overreaching':
      return 'rest';
    case 'insufficient_data':
      return 'brand';
  }
});

const statusLabel = computed<string>(() => {
  switch (props.overview.status) {
    case 'balanced':
      return 'Ready';
    case 'caution':
      return 'Caution';
    case 'overreaching':
      return 'Rest';
    case 'insufficient_data':
      return 'Insufficient Data';
  }
});

const recommendationCopy = computed<string>(() => {
  const actionMap: Record<RecommendedAction, string> = {
    keep_plan: 'Recovery signals support today’s planned training load.',
    downgrade_today: 'Recovery strain detected — swap intensity for aerobic Z2 or reduce duration.',
    swap_rest: 'High fatigue load — replace today’s workout with full rest and sleep focus.',
    restructure_week: 'Cumulative strain across plans — rebalance this week’s key sessions.',
  };
  return actionMap[props.overview.triage.recommended_action];
});

const layerLabel = computed<string>(() => {
  const layer = props.overview.triage.decision_layer;
  if (layer === 'jev') return 'Jev Triage';
  if (layer === 'llm_fallback') return 'Coach Fallback';
  if (layer === 'mock') return 'Simulated Triage';
  return 'Deterministic';
});

function stateBelow(
  value: number | null,
  restMax: number,
  cautionMax: number,
): GuardrailCheck['state'] {
  if (value === null) return 'ok';
  if (value <= restMax) return 'rest';
  return value <= cautionMax ? 'caution' : 'ok';
}

function stateAbove(
  value: number | null,
  restMin: number,
  cautionMin: number,
): GuardrailCheck['state'] {
  if (value === null) return 'ok';
  if (value >= restMin) return 'rest';
  return value >= cautionMin ? 'caution' : 'ok';
}

function buildHrvGuardrail(signals: ReadinessOverview['signals']): GuardrailCheck {
  const delta = signals.hrv_delta_pct;
  return {
    id: 'hrv',
    label: 'HRV Balance',
    detail:
      signals.hrv_ms !== null
        ? `${formatHrv(signals.hrv_ms)} (${formatDelta(delta, 1, '%')} vs 30d)`
        : 'No overnight HRV',
    state: stateBelow(delta, -15, -8),
    glossaryTermId: 'hrv',
  };
}

function buildRhrGuardrail(signals: ReadinessOverview['signals']): GuardrailCheck {
  const delta = signals.resting_hr_delta_bpm;
  return {
    id: 'rhr',
    label: 'Resting HR',
    detail:
      signals.resting_hr_bpm !== null
        ? `${Math.round(signals.resting_hr_bpm)} bpm (${formatDelta(delta, 1, ' bpm')})`
        : 'No RHR reading',
    state: stateAbove(delta, 5, 3),
    glossaryTermId: 'rhr',
  };
}

function buildSleepGuardrail(signals: ReadinessOverview['signals']): GuardrailCheck {
  const debt = signals.sleep_debt_hours_7d;
  const debtNote = debt !== null ? `${debt.toFixed(1)}h debt` : 'on target';
  return {
    id: 'sleep',
    label: 'Sleep Debt (7d)',
    detail:
      signals.sleep_duration_min !== null
        ? `${formatMinutesCompact(signals.sleep_duration_min)} last night · ${debtNote}`
        : 'No sleep logged',
    state: stateAbove(debt, 5, 2.5),
    glossaryTermId: 'sleep-debt',
  };
}

function classifyAcwrGuardrail(acwr: number | null): GuardrailCheck['state'] {
  if (acwr === null) return 'ok';
  if (acwr > 1.5) return 'rest';
  return acwr > 1.3 || acwr < 0.8 ? 'caution' : 'ok';
}

function buildAcwrGuardrail(load: ReadinessOverview['training_load']): GuardrailCheck {
  const zoneSuffix = load.acwr_zone !== null ? ` (${load.acwr_zone.replace('_', ' ')})` : '';
  return {
    id: 'acwr',
    label: 'ACWR Load Ratio',
    detail:
      load.acwr !== null ? `${load.acwr.toFixed(2)}${zoneSuffix}` : '— (building 28d baseline)',
    state: classifyAcwrGuardrail(load.acwr),
    glossaryTermId: 'acwr',
  };
}

const guardrailChecks = computed<readonly GuardrailCheck[]>(() => [
  buildHrvGuardrail(props.overview.signals),
  buildRhrGuardrail(props.overview.signals),
  buildSleepGuardrail(props.overview.signals),
  buildAcwrGuardrail(props.overview.training_load),
]);

const scoreDeltaNote = computed<string>(() => {
  const confidencePct = Math.round(props.overview.triage.confidence * 100);
  return `${layerLabel.value} · ${confidencePct}% conf`;
});
</script>

<template>
  <BaseCard :accent="cardAccent" class="sb-hero-card">
    <template #header>
      <div class="sb-hero-card__header">
        <div class="sb-hero-card__title-group">
          <span class="sb-hero-card__eyebrow">Daily Readiness</span>
          <span class="font-telemetry sb-hero-card__date">{{
            formatShortDate(overview.date)
          }}</span>
        </div>

        <BaseBadge :tone="statusTone" dot>
          <CheckCircle2 v-if="overview.status === 'balanced'" :size="12" aria-hidden="true" />
          <AlertTriangle v-else-if="overview.status === 'caution'" :size="12" aria-hidden="true" />
          <AlertOctagon
            v-else-if="overview.status === 'overreaching'"
            :size="12"
            aria-hidden="true"
          />
          <HelpCircle v-else :size="12" aria-hidden="true" />
          <span>{{ statusLabel }}</span>
        </BaseBadge>
      </div>
    </template>

    <div class="sb-hero-card__body">
      <div class="sb-hero-card__score-row">
        <MetricValue
          label="Readiness Score"
          :value="Math.round(overview.score)"
          unit="/ 100"
          size="hero"
          :baseline-note="scoreDeltaNote"
        >
          <template #label-info>
            <TermInfoPopover term-id="readiness-score" />
          </template>
        </MetricValue>

        <div class="sb-hero-card__load-pills">
          <div class="sb-hero-card__mini-stat">
            <span class="sb-hero-card__mini-label">
              <span>CTL</span>
              <TermInfoPopover term-id="ctl" />
            </span>
            <span class="font-telemetry sb-hero-card__mini-val">{{
              overview.training_load.ctl.toFixed(1)
            }}</span>
          </div>
          <div class="sb-hero-card__mini-stat">
            <span class="sb-hero-card__mini-label">
              <span>ATL</span>
              <TermInfoPopover term-id="atl" />
            </span>
            <span class="font-telemetry sb-hero-card__mini-val">{{
              overview.training_load.atl.toFixed(1)
            }}</span>
          </div>
          <div class="sb-hero-card__mini-stat">
            <span class="sb-hero-card__mini-label">
              <span>TSB</span>
              <TermInfoPopover term-id="tsb" />
            </span>
            <span class="font-telemetry sb-hero-card__mini-val">{{
              formatDelta(overview.training_load.tsb, 1)
            }}</span>
          </div>
        </div>
      </div>

      <p class="sb-hero-card__rec prose-measure">{{ recommendationCopy }}</p>

      <div v-if="todaySessionSummary" class="sb-hero-card__session">
        <span class="sb-hero-card__session-label">Today’s Primary Prescription</span>
        <span class="sb-hero-card__session-value">{{ todaySessionSummary }}</span>
      </div>

      <ul v-if="!compact" class="sb-hero-card__guardrails" aria-label="Overtraining guardrails">
        <li
          v-for="check in guardrailChecks"
          :key="check.id"
          :class="['sb-guardrail', `sb-guardrail--${check.state}`]"
        >
          <span class="sb-guardrail__icon" aria-hidden="true">
            <CheckCircle2 v-if="check.state === 'ok'" :size="15" />
            <AlertTriangle v-else-if="check.state === 'caution'" :size="15" />
            <AlertOctagon v-else :size="15" />
          </span>
          <div class="sb-guardrail__content">
            <span class="sb-guardrail__label">
              <span>{{ check.label }}</span>
              <TermInfoPopover :term-id="check.glossaryTermId" />
            </span>
            <span class="font-telemetry sb-guardrail__detail">{{ check.detail }}</span>
          </div>
        </li>
      </ul>

      <div
        v-if="overview.active_life_events.length > 0"
        class="sb-hero-card__events"
        aria-label="Active life events"
      >
        <span class="sb-hero-card__events-label">Active context:</span>
        <BaseBadge
          v-for="evt in overview.active_life_events"
          :key="evt.event_id"
          :tone="
            evt.severity === 'high' ? 'rest' : evt.severity === 'moderate' ? 'caution' : 'info'
          "
        >
          {{ evt.title }}
        </BaseBadge>
      </div>
    </div>

    <template #footer>
      <div class="sb-hero-card__footer">
        <BaseButton variant="ghost" size="sm" @click="emit('logLifeEvent')">
          <template #leading>
            <CalendarPlus :size="15" aria-hidden="true" />
          </template>
          Log Life Event
        </BaseButton>

        <BaseButton v-if="compact" variant="ghost" size="sm" @click="emit('inspectReadiness')">
          Readiness Breakdown
          <template #trailing>
            <ChevronRight :size="15" aria-hidden="true" />
          </template>
        </BaseButton>
      </div>
    </template>
  </BaseCard>
</template>

<style scoped>
.sb-hero-card__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-3);
}

.sb-hero-card__title-group {
  display: flex;
  align-items: baseline;
  gap: var(--space-2);
}

.sb-hero-card__eyebrow {
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-hero-card__date {
  font-size: var(--text-mono-table);
  color: var(--text-secondary);
}

.sb-hero-card__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-hero-card__score-row {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  justify-content: space-between;
  gap: var(--space-4);
}

.sb-hero-card__load-pills {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-hero-card__mini-stat {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.sb-hero-card__mini-label {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  color: var(--text-muted);
}

.sb-hero-card__mini-val {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-hero-card__rec {
  margin: 0;
  font-size: var(--text-body);
  line-height: 1.5;
  color: var(--text-primary);
}

.sb-hero-card__session {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  padding: var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-hero-card__session-label {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-hero-card__session-value {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-hero-card__guardrails {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-2);
  margin: 0;
  padding: 0;
  list-style: none;
}

@media (min-width: 640px) {
  .sb-hero-card__guardrails {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

.sb-guardrail {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
}

.sb-guardrail--ok .sb-guardrail__icon {
  color: var(--signal-ready-text);
}

.sb-guardrail--caution {
  background-color: var(--signal-caution-soft);
}

.sb-guardrail--caution .sb-guardrail__icon {
  color: var(--signal-caution-text);
}

.sb-guardrail--rest {
  background-color: var(--signal-rest-soft);
}

.sb-guardrail--rest .sb-guardrail__icon {
  color: var(--signal-rest-text);
}

.sb-guardrail__icon {
  display: inline-flex;
  margin-top: 2px;
  flex-shrink: 0;
}

.sb-guardrail__content {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.sb-guardrail__label {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-guardrail__detail {
  font-size: var(--text-mono-table);
  color: var(--text-secondary);
}

.sb-hero-card__events {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-hero-card__events-label {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-hero-card__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-2);
}
</style>
