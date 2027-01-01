<script setup lang="ts">
import { computed } from 'vue';
import { ArrowRight, Check, X } from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard } from '@/components/ui';
import type { BadgeTone, CardAccent } from '@/components/ui';
import { formatMinutesCompact, formatShortDate, formatTimestampShort } from '@/lib/format';
import type { ProposalDiffItem, ProposalDiffSnapshot, ProposalResponse } from '../types';

interface Props {
  proposal: ProposalResponse;
  loading?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  loading: false,
});

const emit = defineEmits<{
  accept: [proposalId: string];
  dismiss: [proposalId: string];
}>();

const isActionable = computed(
  () => props.proposal.status === 'pending' || props.proposal.status === 'escalated',
);

const cardAccent = computed<CardAccent>(() => {
  if (props.proposal.status === 'accepted') return 'ready';
  if (props.proposal.recommended_action === 'swap_rest' || props.proposal.severity === 'rest') {
    return 'rest';
  }
  if (props.proposal.recommended_action === 'keep_plan') return 'brand';
  return 'caution';
});

const statusBadge = computed<{ tone: BadgeTone; label: string; pulse: boolean }>(() => {
  switch (props.proposal.status) {
    case 'accepted':
      return { tone: 'ready', label: 'Applied', pulse: false };
    case 'dismissed':
      return { tone: 'neutral', label: 'Dismissed', pulse: false };
    case 'expired':
      return { tone: 'neutral', label: 'Expired', pulse: false };
    case 'superseded':
      return { tone: 'neutral', label: 'Superseded', pulse: false };
    case 'escalated':
      return { tone: 'caution', label: 'In Discussion', pulse: true };
    case 'pending':
    default:
      return { tone: 'caution', label: 'Pending Review', pulse: true };
  }
});

const layerLabel = computed(() => {
  switch (props.proposal.decision_layer) {
    case 'jev':
      return 'JEV TRIAGE';
    case 'deterministic':
      return 'ENGINE GUARDRAIL';
    case 'llm_fallback':
      return 'COACH SYNTHESIS';
    case 'mock':
    default:
      return 'COACH PROPOSAL';
  }
});

const settledTimestamp = computed(() => {
  if (!props.proposal.decided_at) {
    return '';
  }
  return formatTimestampShort(props.proposal.decided_at);
});

const INTENSITY_LABELS: Readonly<Record<string, string>> = {
  recovery: 'Recovery session',
  easy: 'Easy Zone 2 session',
  moderate: 'Moderate aerobic session',
  tempo: 'Tempo session',
  threshold: 'Threshold session',
  vo2_max: 'VO2 max session',
  strength: 'Strength session',
};

function formatSnapshotLabel(diff: ProposalDiffItem, side: 'before' | 'after'): string {
  const snapshot = side === 'before' ? diff.before : diff.after;
  if (snapshot?.title) {
    return snapshot.title;
  }
  if (snapshot?.intensity) {
    return INTENSITY_LABELS[snapshot.intensity] ?? `${snapshot.intensity} session`;
  }
  const tier = diff.plan_priority === 'primary' ? 'Primary' : 'Supporting';
  if (side === 'before') {
    return `${tier} scheduled session`;
  }
  switch (diff.operation) {
    case 'move_session':
      return `${tier} rescheduled session`;
    case 'scale_load':
      return `${tier} trimmed session`;
    case 'add_session':
      return `${tier} added session`;
    case 'skip_session':
      return 'Skipped for recovery';
    case 'modify_session':
    default:
      return `${tier} adapted session`;
  }
}

function formatNullSnapshotLabel(diff: ProposalDiffItem, side: 'before' | 'after'): string {
  if (side === 'before') {
    return diff.operation === 'add_session' ? 'New session added' : 'No prior session recorded';
  }
  return diff.operation === 'skip_session'
    ? 'Session skipped for recovery'
    : 'Removed from schedule';
}

function formatSnapshotMetrics(snapshot: ProposalDiffSnapshot | null | undefined): string {
  if (!snapshot) {
    return '';
  }
  const parts: string[] = [];
  if (snapshot.planned_duration_min !== undefined && snapshot.planned_duration_min !== null) {
    parts.push(formatMinutesCompact(snapshot.planned_duration_min));
  }
  if (snapshot.planned_load !== undefined && snapshot.planned_load !== null) {
    parts.push(`${Math.round(snapshot.planned_load)} TSS`);
  }
  return parts.join(' · ');
}
</script>

<template>
  <BaseCard
    :accent="cardAccent"
    padding="sm"
    :class="['sb-inline-prop', { 'sb-inline-prop--dismissed': proposal.status === 'dismissed' }]"
  >
    <template #header>
      <div class="sb-inline-prop__head">
        <span class="sb-inline-prop__eyebrow">PROPOSED ADAPTATION · {{ layerLabel }}</span>
        <BaseBadge :tone="statusBadge.tone" dot :pulse="statusBadge.pulse">
          {{ statusBadge.label }}
        </BaseBadge>
      </div>
    </template>

    <div class="sb-inline-prop__body">
      <h4 class="sb-inline-prop__title">{{ proposal.title }}</h4>
      <p class="sb-inline-prop__brief">{{ proposal.situational_brief }}</p>

      <div v-if="proposal.diffs.length > 0" class="sb-inline-prop__diffs">
        <div v-for="diff in proposal.diffs" :key="diff.diff_id" class="sb-inline-prop__diff-row">
          <div class="sb-inline-prop__diff-meta">
            <BaseBadge
              :tone="diff.plan_priority === 'primary' ? 'primary-plan' : 'supporting-plan'"
            >
              {{ diff.plan_priority === 'primary' ? 'Primary' : 'Supporting' }}
            </BaseBadge>
            <span
              v-if="diff.after?.date || diff.before?.date"
              class="font-telemetry sb-inline-prop__date"
            >
              {{ formatShortDate(diff.after?.date ?? diff.before?.date) }}
            </span>
          </div>

          <div class="sb-inline-prop__diff-grid">
            <div class="sb-inline-prop__cell sb-inline-prop__cell--before">
              <span class="sb-inline-prop__cell-label">Before</span>
              <template v-if="diff.before">
                <span class="sb-inline-prop__cell-title sb-inline-prop__strike">
                  {{ formatSnapshotLabel(diff, 'before') }}
                </span>
                <span
                  v-if="formatSnapshotMetrics(diff.before)"
                  class="font-telemetry sb-inline-prop__cell-metrics"
                >
                  {{ formatSnapshotMetrics(diff.before) }}
                </span>
              </template>
              <span v-else class="sb-inline-prop__cell-empty">
                {{ formatNullSnapshotLabel(diff, 'before') }}
              </span>
            </div>

            <span class="sb-inline-prop__arrow" aria-hidden="true">
              <ArrowRight :size="15" />
            </span>

            <div class="sb-inline-prop__cell sb-inline-prop__cell--after">
              <span class="sb-inline-prop__cell-label">After</span>
              <template v-if="diff.after">
                <span class="sb-inline-prop__cell-title">
                  {{ formatSnapshotLabel(diff, 'after') }}
                </span>
                <span
                  v-if="formatSnapshotMetrics(diff.after)"
                  class="font-telemetry sb-inline-prop__cell-metrics"
                >
                  {{ formatSnapshotMetrics(diff.after) }}
                </span>
              </template>
              <span v-else class="sb-inline-prop__cell-empty">
                {{ formatNullSnapshotLabel(diff, 'after') }}
              </span>
            </div>
          </div>
        </div>
      </div>

      <p v-if="proposal.rationale" class="sb-inline-prop__rationale">{{ proposal.rationale }}</p>
    </div>

    <template #footer>
      <div class="sb-inline-prop__footer">
        <span
          v-if="!isActionable && settledTimestamp"
          class="font-telemetry sb-inline-prop__settled"
        >
          {{ statusBadge.label }} · {{ settledTimestamp }}
        </span>
        <span v-else class="font-telemetry sb-inline-prop__confidence">
          Confidence {{ Math.round(proposal.risk_scores.confidence * 100) }}%
        </span>

        <div v-if="isActionable" class="sb-inline-prop__actions">
          <BaseButton
            variant="secondary"
            size="sm"
            :disabled="loading"
            @click="emit('dismiss', proposal.proposal_id)"
          >
            <template #leading>
              <X :size="14" aria-hidden="true" />
            </template>
            Dismiss
          </BaseButton>
          <BaseButton
            variant="primary"
            size="sm"
            :loading="loading"
            @click="emit('accept', proposal.proposal_id)"
          >
            <template #leading>
              <Check :size="14" aria-hidden="true" />
            </template>
            Accept Adaptation
          </BaseButton>
        </div>
      </div>
    </template>
  </BaseCard>
</template>

<style scoped>
.sb-inline-prop--dismissed {
  opacity: 0.78;
}

.sb-inline-prop__head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.sb-inline-prop__eyebrow {
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-inline-prop__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-inline-prop__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-inline-prop__brief,
.sb-inline-prop__rationale {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-inline-prop__diffs {
  display: flex;
  flex-direction: column;
  gap: var(--space-2-5);
}

.sb-inline-prop__diff-row {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-inline-prop__diff-meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-inline-prop__date {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-inline-prop__diff-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-2);
  align-items: center;
}

@media (min-width: 640px) {
  .sb-inline-prop__diff-grid {
    grid-template-columns: 1fr auto 1fr;
  }
}

.sb-inline-prop__cell {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-hairline);
}

.sb-inline-prop__cell--before {
  background-color: var(--bg-subtle);
}

.sb-inline-prop__cell--after {
  background-color: var(--signal-ready-soft);
  border-color: var(--signal-ready);
}

.sb-inline-prop__cell-label {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-inline-prop__cell--after .sb-inline-prop__cell-label {
  color: var(--signal-ready-text);
}

.sb-inline-prop__cell-title {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-inline-prop__strike {
  text-decoration: line-through;
  color: var(--text-secondary);
  font-weight: 500;
}

.sb-inline-prop__cell-metrics {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-inline-prop__cell--after .sb-inline-prop__cell-metrics {
  color: var(--signal-ready-text);
}

.sb-inline-prop__cell-empty {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.sb-inline-prop__arrow {
  display: none;
  color: var(--text-muted);
  justify-content: center;
}

@media (min-width: 640px) {
  .sb-inline-prop__arrow {
    display: inline-flex;
  }
}

.sb-inline-prop__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.sb-inline-prop__settled,
.sb-inline-prop__confidence {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-inline-prop__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}
</style>
