<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import { ArrowDown, ArrowRight, Check, CheckCircle2, MessageSquare, X } from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard } from '@/components/ui';
import type { BadgeTone, CardAccent } from '@/components/ui';
import {
  formatDelta,
  formatMinutesCompact,
  formatShortDate,
  formatTimestampShort,
} from '@/lib/format';
import type { Proposal, ProposalDiff, ProposalSessionSnapshot, ScheduleDay } from '../types';

interface Props {
  proposal: Proposal | null;
  busy?: boolean | undefined;
  primaryAdherencePct?: number | undefined;
  tomorrowDay?: ScheduleDay | null | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  busy: false,
  primaryAdherencePct: undefined,
  tomorrowDay: null,
});

const emit = defineEmits<{
  accept: [proposalId: string];
  dismiss: [proposalId: string];
  discuss: [proposalId: string];
}>();

const accentTone = computed<CardAccent>(() => {
  if (!props.proposal) return 'ready';
  if (props.proposal.severity === 'rest') return 'rest';
  if (props.proposal.severity === 'caution') return 'caution';
  return 'brand';
});

const severityBadgeTone = computed<BadgeTone>(() => {
  if (!props.proposal) return 'ready';
  if (props.proposal.severity === 'rest') return 'rest';
  if (props.proposal.severity === 'caution') return 'caution';
  return 'info';
});

const severityLabel = computed<string>(() => {
  if (!props.proposal) return 'On Track';
  if (props.proposal.severity === 'rest') return 'Rest Recommended';
  if (props.proposal.severity === 'caution') return 'Caution · Elevated Strain';
  return 'Schedule Advisory';
});

const primaryDiff = computed<ProposalDiff | null>(() => {
  if (!props.proposal || props.proposal.diffs.length === 0) return null;
  return (
    props.proposal.diffs.find((d) => d.plan_priority === 'primary') ??
    props.proposal.diffs[0] ??
    null
  );
});

const supportingDiffs = computed<readonly ProposalDiff[]>(() => {
  if (!props.proposal) return [];
  const main = primaryDiff.value;
  return props.proposal.diffs.filter((d) => d.diff_id !== main?.diff_id);
});

const loadDeltaLabel = computed<string | null>(() => {
  const diff = primaryDiff.value;
  if (
    typeof diff?.before?.planned_load !== 'number' ||
    typeof diff.after?.planned_load !== 'number'
  ) {
    return null;
  }
  const delta = Math.round(diff.after.planned_load - diff.before.planned_load);
  return `${formatDelta(delta, 0)} TSS`;
});

function formatSnapshotMeta(snapshot: ProposalSessionSnapshot): string {
  const parts: string[] = [];
  if (snapshot.date) {
    parts.push(formatShortDate(snapshot.date));
  }
  if (typeof snapshot.planned_duration_min === 'number') {
    parts.push(formatMinutesCompact(snapshot.planned_duration_min));
  }
  if (typeof snapshot.planned_load === 'number') {
    parts.push(`${Math.round(snapshot.planned_load)} TSS`);
  }
  return parts.join(' · ');
}

const tomorrowSummary = computed<string>(() => {
  const day = props.tomorrowDay;
  if (!day || day.sessions.length === 0) {
    return 'Tomorrow is currently open for recovery.';
  }
  const first = day.sessions[0];
  if (!first) return 'Tomorrow is currently open for recovery.';
  return `${first.title} · ${formatMinutesCompact(first.planned_duration_min)}`;
});
</script>

<template>
  <BaseCard :accent="accentTone" class="sb-proposal-banner">
    <template v-if="proposal" #header>
      <div class="sb-proposal-banner__header">
        <div class="sb-proposal-banner__meta">
          <span class="sb-proposal-banner__eyebrow">
            Proposed Adaptation · {{ proposal.decision_layer.toUpperCase() }} Triage
          </span>
          <BaseBadge :tone="severityBadgeTone" dot pulse>
            {{ severityLabel }}
          </BaseBadge>
        </div>
        <span class="font-telemetry sb-proposal-banner__ts">
          {{ formatTimestampShort(proposal.created_at) }}
        </span>
      </div>
    </template>

    <template v-else #header>
      <div class="sb-proposal-banner__header">
        <div class="sb-proposal-banner__meta">
          <span class="sb-proposal-banner__eyebrow">Plan Status</span>
          <BaseBadge tone="ready" dot>
            <CheckCircle2 :size="12" aria-hidden="true" />
            All Clear · On Track
          </BaseBadge>
        </div>
      </div>
    </template>

    <div v-if="proposal" class="sb-proposal-banner__body">
      <div class="sb-proposal-banner__title-row">
        <h2 class="sb-proposal-banner__title">{{ proposal.title }}</h2>
        <RouterLink to="/proposals" class="sb-proposal-banner__inbox-link"> View inbox </RouterLink>
      </div>

      <p class="sb-proposal-banner__brief prose-measure">
        {{ proposal.situational_brief }}
      </p>

      <div v-if="primaryDiff" class="sb-diff-grid">
        <div class="sb-diff-cell sb-diff-cell--before">
          <span class="sb-diff-cell__label">Before</span>
          <template v-if="primaryDiff.before">
            <span class="sb-diff-cell__title sb-diff-cell__title--strike">
              {{ primaryDiff.before.title ?? 'Original session' }}
            </span>
            <span
              v-if="formatSnapshotMeta(primaryDiff.before)"
              class="font-telemetry sb-diff-cell__meta"
            >
              {{ formatSnapshotMeta(primaryDiff.before) }}
            </span>
          </template>
          <span v-else class="sb-diff-cell__meta">No prior session</span>
        </div>

        <div class="sb-diff-arrow" aria-hidden="true">
          <ArrowRight :size="16" class="sb-diff-arrow--desktop" />
          <ArrowDown :size="16" class="sb-diff-arrow--mobile" />
        </div>

        <div class="sb-diff-cell sb-diff-cell--after">
          <div class="sb-diff-cell__top">
            <span class="sb-diff-cell__label">After</span>
            <BaseBadge v-if="loadDeltaLabel" tone="ready">{{ loadDeltaLabel }}</BaseBadge>
          </div>
          <template v-if="primaryDiff.after">
            <span class="sb-diff-cell__title">
              {{ primaryDiff.after.title ?? 'Adjusted session' }}
            </span>
            <span
              v-if="formatSnapshotMeta(primaryDiff.after)"
              class="font-telemetry sb-diff-cell__meta"
            >
              {{ formatSnapshotMeta(primaryDiff.after) }}
            </span>
          </template>
          <span v-else class="sb-diff-cell__meta">Session removed for recovery</span>
        </div>
      </div>

      <div v-if="supportingDiffs.length > 0" class="sb-ripple-strip">
        <BaseBadge tone="supporting-plan" dot>Ripple adjustments</BaseBadge>
        <ul class="sb-ripple-strip__list">
          <li v-for="diff in supportingDiffs" :key="diff.diff_id" class="sb-ripple-strip__item">
            <span v-if="diff.before && diff.after">
              {{ diff.before.title ?? 'Original session' }} ({{
                formatMinutesCompact(diff.before.planned_duration_min)
              }}) → {{ diff.after.title ?? 'Adjusted session' }} ({{
                formatMinutesCompact(diff.after.planned_duration_min)
              }}<template v-if="diff.after.date"
                >,
                <span class="font-telemetry">{{ formatShortDate(diff.after.date) }}</span></template
              >)
            </span>
            <span v-else-if="diff.after">
              Added {{ diff.after.title ?? 'session' }}
              <template v-if="diff.after.date">
                on <span class="font-telemetry">{{ formatShortDate(diff.after.date) }}</span>
              </template>
            </span>
            <span v-else-if="diff.before"> Skipped {{ diff.before.title ?? 'session' }} </span>
          </li>
        </ul>
      </div>
    </div>

    <div v-else class="sb-clear-body">
      <h2 class="sb-proposal-banner__title">Your recovery signals support today’s plan.</h2>
      <p class="sb-proposal-banner__brief prose-measure">
        No overtraining guardrails or multi-plan conflicts require adjustment right now.
      </p>
      <div class="sb-clear-body__stats">
        <div v-if="primaryAdherencePct !== undefined" class="sb-clear-stat">
          <span class="sb-clear-stat__label">Primary Plan Adherence</span>
          <span class="font-telemetry sb-clear-stat__val"
            >{{ Math.round(primaryAdherencePct) }}%</span
          >
        </div>
        <div class="sb-clear-stat">
          <span class="sb-clear-stat__label">Tomorrow Preview</span>
          <span class="sb-clear-stat__val">{{ tomorrowSummary }}</span>
        </div>
      </div>
    </div>

    <template v-if="proposal" #footer>
      <div class="sb-proposal-banner__footer">
        <BaseButton
          variant="ghost"
          size="sm"
          :disabled="busy"
          @click="emit('discuss', proposal.proposal_id)"
        >
          <template #leading>
            <MessageSquare :size="15" aria-hidden="true" />
          </template>
          Discuss with Coach
        </BaseButton>

        <div class="sb-proposal-banner__cta-group">
          <BaseButton
            variant="secondary"
            size="sm"
            :disabled="busy"
            @click="emit('dismiss', proposal.proposal_id)"
          >
            <template #leading>
              <X :size="15" aria-hidden="true" />
            </template>
            Dismiss
          </BaseButton>

          <BaseButton
            variant="primary"
            size="sm"
            :loading="busy"
            @click="emit('accept', proposal.proposal_id)"
          >
            <template #leading>
              <Check :size="15" aria-hidden="true" />
            </template>
            Accept Adaptation
          </BaseButton>
        </div>
      </div>
    </template>
  </BaseCard>
</template>

<style scoped>
.sb-proposal-banner__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-2);
}

.sb-proposal-banner__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-proposal-banner__eyebrow {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-proposal-banner__ts {
  font-size: var(--text-mono-table);
  color: var(--text-muted);
}

.sb-proposal-banner__body,
.sb-clear-body {
  display: flex;
  flex-direction: column;
  gap: var(--space-3-5);
}

.sb-proposal-banner__title-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--space-3);
}

.sb-proposal-banner__title {
  font-family: var(--font-display);
  font-size: var(--text-h2);
  font-weight: 600;
  color: var(--text-primary);
  line-height: 1.28;
}

.sb-proposal-banner__inbox-link {
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--brand-primary);
  text-decoration: none;
  white-space: nowrap;
}

.sb-proposal-banner__inbox-link:hover {
  text-decoration: underline;
}

.sb-proposal-banner__brief {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.55;
  color: var(--text-secondary);
}

.sb-diff-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-2);
  align-items: center;
}

@media (min-width: 640px) {
  .sb-diff-grid {
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    gap: var(--space-3);
  }
}

.sb-diff-cell {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  padding: var(--space-3);
  border-radius: var(--radius-md);
}

.sb-diff-cell--before {
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-diff-cell--after {
  background-color: var(--signal-ready-soft);
  border: 1px solid var(--signal-ready);
}

.sb-diff-cell__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-diff-cell__label {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-diff-cell__title {
  font-family: var(--font-display);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-diff-cell__title--strike {
  text-decoration: line-through;
  color: var(--text-secondary);
}

.sb-diff-cell__meta {
  font-size: var(--text-mono-table);
  color: var(--text-secondary);
}

.sb-diff-arrow {
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.sb-diff-arrow--desktop {
  display: none;
}

@media (min-width: 640px) {
  .sb-diff-arrow--desktop {
    display: block;
  }
  .sb-diff-arrow--mobile {
    display: none;
  }
}

.sb-ripple-strip {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-ripple-strip__list {
  margin: 0;
  padding-left: var(--space-4);
  font-size: var(--text-caption);
  color: var(--text-secondary);
  line-height: 1.45;
}

.sb-ripple-strip__item + .sb-ripple-strip__item {
  margin-top: 2px;
}

.sb-clear-body__stats {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-3);
}

@media (min-width: 640px) {
  .sb-clear-body__stats {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

.sb-clear-stat {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-clear-stat__label {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-clear-stat__val {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-proposal-banner__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-2);
}

.sb-proposal-banner__cta-group {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}
</style>
