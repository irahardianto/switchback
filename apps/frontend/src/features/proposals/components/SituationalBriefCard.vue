<script setup lang="ts">
import { computed } from 'vue';
import { Activity, AlertTriangle, ShieldCheck } from 'lucide-vue-next';
import { BaseBadge, BaseCard } from '@/components/ui';
import type { BadgeTone, CardAccent } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import type { GlossaryTermId } from '@/features/glossary';
import type { ProposalResponse, RecommendedAction } from '../types';

interface Props {
  proposal: ProposalResponse;
}

const props = defineProps<Props>();

const ACTION_LABELS: Readonly<Record<RecommendedAction, string>> = {
  keep_plan: 'Keep Plan',
  downgrade_today: 'Downgrade Today',
  swap_rest: 'Swap to Rest',
  restructure_week: 'Restructure Week',
};

const cardAccent = computed<CardAccent>(() => {
  if (props.proposal.severity === 'rest') return 'rest';
  if (props.proposal.severity === 'caution') return 'caution';
  return 'brand';
});

const severityTone = computed<BadgeTone>(() => {
  if (props.proposal.severity === 'rest') return 'rest';
  if (props.proposal.severity === 'caution') return 'caution';
  return 'info';
});

const layerLabel = computed(() => {
  if (props.proposal.decision_layer === 'jev') return 'Jev System One';
  if (props.proposal.decision_layer === 'llm_fallback') return 'Coach Fallback';
  if (props.proposal.decision_layer === 'mock') return 'Jev Triage (Mock)';
  return 'Engine Rules';
});

const overtrainingPct = computed(() =>
  Math.round(props.proposal.risk_scores.overtraining_risk * 100),
);
const conflictPct = computed(() => Math.round(props.proposal.risk_scores.schedule_conflict * 100));
const confidencePct = computed(() => Math.round(props.proposal.risk_scores.confidence * 100));

interface TelemetryChip {
  readonly label: string;
  readonly value: string;
  readonly tone: BadgeTone;
  readonly glossaryTermId: GlossaryTermId;
}

const telemetryDeltas = computed<readonly TelemetryChip[]>(() => {
  const text = props.proposal.situational_brief;
  const chips: TelemetryChip[] = [];

  const hrvMatch = /HRV[^0-9+-]*([+-]?\d+(?:\.\d+)?%)/i.exec(text);
  if (hrvMatch?.[1]) {
    chips.push({ label: 'HRV vs 30d', value: hrvMatch[1], tone: 'rest', glossaryTermId: 'hrv' });
  }

  const sleepMatch = /(\d+(?:\.\d+)?h)\s*sleep|sleep[^0-9]*(\d+(?:\.\d+)?h)/i.exec(text);
  const sleepVal = sleepMatch?.[1] ?? sleepMatch?.[2];
  if (sleepVal) {
    chips.push({ label: 'Sleep', value: sleepVal, tone: 'caution', glossaryTermId: 'sleep-debt' });
  }

  const acwrMatch = /ACWR[^0-9]*(\d+(?:\.\d+)?)/i.exec(text);
  if (acwrMatch?.[1]) {
    const val = Number.parseFloat(acwrMatch[1]);
    chips.push({
      label: 'ACWR',
      value: acwrMatch[1],
      tone: val >= 1.3 ? 'caution' : 'ready',
      glossaryTermId: 'acwr',
    });
  }

  return chips;
});
</script>

<template>
  <BaseCard as="section" :accent="cardAccent" aria-labelledby="situational-brief-heading">
    <template #header>
      <div class="sb-brief__header">
        <div class="sb-brief__title-group">
          <p class="sb-brief__eyebrow">Situational Brief · {{ layerLabel }}</p>
          <h2 id="situational-brief-heading" class="sb-brief__title">
            Active Recovery &amp; Plan Triage
          </h2>
        </div>

        <div class="sb-brief__badges">
          <BaseBadge :tone="severityTone" dot>
            <AlertTriangle v-if="proposal.severity !== 'info'" :size="11" aria-hidden="true" />
            <ShieldCheck v-else :size="11" aria-hidden="true" />
            {{ ACTION_LABELS[proposal.recommended_action] }}
          </BaseBadge>
          <BaseBadge tone="neutral">
            <Activity :size="11" aria-hidden="true" />
            <span class="font-telemetry">{{ confidencePct }}% confidence</span>
          </BaseBadge>
        </div>
      </div>
    </template>

    <div class="sb-brief__body">
      <p class="prose-measure sb-brief__summary">{{ proposal.situational_brief }}</p>

      <div v-if="telemetryDeltas.length > 0" class="sb-brief__chips">
        <div v-for="chip in telemetryDeltas" :key="chip.label" class="sb-brief__chip">
          <span class="sb-brief__chip-label">
            <span>{{ chip.label }}</span>
            <TermInfoPopover :term-id="chip.glossaryTermId" />
          </span>
          <BaseBadge :tone="chip.tone" dot>
            <span class="font-telemetry">{{ chip.value }}</span>
          </BaseBadge>
        </div>
      </div>

      <dl class="sb-brief__triage-grid">
        <div class="sb-brief__stat">
          <dt class="sb-brief__stat-label">Overtraining Risk</dt>
          <dd class="font-telemetry sb-brief__stat-val">{{ overtrainingPct }}%</dd>
        </div>
        <div class="sb-brief__stat">
          <dt class="sb-brief__stat-label">Schedule Conflict</dt>
          <dd class="font-telemetry sb-brief__stat-val">{{ conflictPct }}%</dd>
        </div>
        <div class="sb-brief__stat">
          <dt class="sb-brief__stat-label">Affected Plans</dt>
          <dd class="font-telemetry sb-brief__stat-val">{{ proposal.affected_plan_ids.length }}</dd>
        </div>
        <div class="sb-brief__stat">
          <dt class="sb-brief__stat-label">Diff Operations</dt>
          <dd class="font-telemetry sb-brief__stat-val">{{ proposal.diffs.length }}</dd>
        </div>
      </dl>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-brief__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  width: 100%;
}

.sb-brief__title-group {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
}

.sb-brief__eyebrow {
  margin: 0;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-brief__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h2);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-brief__badges {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-brief__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-brief__summary {
  margin: 0;
  font-size: var(--text-body);
  line-height: 1.55;
  color: var(--text-primary);
}

.sb-brief__chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
}

.sb-brief__chip {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-1-5) var(--space-2-5);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-brief__chip-label {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-caption);
  font-weight: 500;
  color: var(--text-secondary);
}

.sb-brief__triage-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-3);
  margin: 0;
  padding-top: var(--space-3);
  border-top: 1px solid var(--border-hairline);
}

@media (min-width: 640px) {
  .sb-brief__triage-grid {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
}

.sb-brief__stat {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.sb-brief__stat-label {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-brief__stat-val {
  margin: 0;
  font-size: var(--text-mono-metric);
  font-weight: 600;
  color: var(--text-primary);
}
</style>
