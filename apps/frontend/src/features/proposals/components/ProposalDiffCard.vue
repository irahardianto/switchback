<script setup lang="ts">
import { computed } from 'vue';
import { ArrowDown, ArrowRight, Check, CheckCircle2, MessageSquare, X } from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard } from '@/components/ui';
import type { BadgeTone, CardAccent } from '@/components/ui';
import { formatMinutesCompact, formatShortDate, formatTimestampShort } from '@/lib/format';
import type {
  ProposalDiff,
  ProposalDiffOp,
  ProposalResponse,
  ProposalSessionSnapshot,
} from '../types';

interface Props {
  proposal: ProposalResponse;
  busy?: boolean | undefined;
  busyAction?: 'accept' | 'dismiss' | 'escalate' | null | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  busy: false,
  busyAction: null,
});

const emit = defineEmits<{
  accept: [proposal: ProposalResponse];
  dismiss: [proposal: ProposalResponse];
  discuss: [proposal: ProposalResponse];
}>();

const DIFF_OP_LABELS: Readonly<Record<ProposalDiffOp, string>> = {
  modify_session: 'Swap',
  move_session: 'Shift',
  scale_load: 'Trim',
  skip_session: 'Skip',
  add_session: 'Add',
};

const DIFF_OP_TONES: Readonly<Record<ProposalDiffOp, BadgeTone>> = {
  modify_session: 'caution',
  move_session: 'info',
  scale_load: 'brand',
  skip_session: 'rest',
  add_session: 'ready',
};

const isDecidable = computed(
  () => props.proposal.status === 'pending' || props.proposal.status === 'escalated',
);

const cardAccent = computed<CardAccent>(() => {
  if (!isDecidable.value && props.proposal.status === 'accepted') return 'ready';
  if (props.proposal.severity === 'rest') return 'rest';
  if (props.proposal.severity === 'caution') return 'caution';
  return 'brand';
});

const severityTone = computed<BadgeTone>(() => {
  if (props.proposal.severity === 'rest') return 'rest';
  if (props.proposal.severity === 'caution') return 'caution';
  return 'info';
});

const severityLabel = computed(() => {
  if (props.proposal.severity === 'rest') return 'Rest · High Strain';
  if (props.proposal.severity === 'caution') return 'Caution · Elevated Strain';
  return 'Advisory · Optimization';
});

const eyebrowText = computed(() => {
  const layer =
    props.proposal.decision_layer === 'jev'
      ? 'JEV TRIAGE'
      : props.proposal.decision_layer === 'llm_fallback'
        ? 'COACH TRIAGE'
        : props.proposal.decision_layer === 'mock'
          ? 'JEV TRIAGE'
          : 'ENGINE RULES';
  return `PROPOSED ADAPTATION · ${layer}`;
});

const supportingRipples = computed(() =>
  props.proposal.diffs.filter((diff) => diff.plan_priority === 'supporting'),
);

function hasSnapshotMeta(snapshot: ProposalSessionSnapshot): boolean {
  return (
    Boolean(snapshot.date) ||
    typeof snapshot.planned_duration_min === 'number' ||
    typeof snapshot.planned_load === 'number'
  );
}

const INTENSITY_LABELS: Readonly<Record<string, string>> = {
  recovery: 'Recovery session',
  easy: 'Easy Zone 2 session',
  moderate: 'Moderate aerobic session',
  tempo: 'Tempo session',
  threshold: 'Threshold session',
  vo2_max: 'VO2 max session',
  strength: 'Strength session',
};

const AFTER_FALLBACK_LABELS: Readonly<Record<ProposalDiffOp, (tier: string) => string>> = {
  move_session: (tier) => `${tier} rescheduled session`,
  scale_load: (tier) => `${tier} trimmed session`,
  add_session: (tier) => `${tier} added session`,
  skip_session: () => 'Skipped for recovery',
  modify_session: (tier) => `${tier} adapted session`,
};

function formatSnapshotFallback(diff: ProposalDiff, side: 'before' | 'after'): string {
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
  return AFTER_FALLBACK_LABELS[diff.operation](tier);
}

function formatNullSnapshotLabel(diff: ProposalDiff, side: 'before' | 'after'): string {
  if (side === 'before') {
    return diff.operation === 'add_session' ? 'New session added' : 'No prior session recorded';
  }
  return diff.operation === 'skip_session'
    ? 'Session skipped for recovery'
    : 'Removed from schedule';
}

function formatRippleSummary(diff: ProposalDiff): string {
  const beforeTitle = diff.before ? formatSnapshotFallback(diff, 'before') : 'New session';
  const beforeMin =
    typeof diff.before?.planned_duration_min === 'number'
      ? formatMinutesCompact(diff.before.planned_duration_min)
      : '';
  const afterMin = diff.after
    ? typeof diff.after.planned_duration_min === 'number'
      ? formatMinutesCompact(diff.after.planned_duration_min)
      : ''
    : 'Skipped';
  if (beforeMin && afterMin) {
    return `${beforeTitle} trimmed ${beforeMin} → ${afterMin}`;
  }
  return `${beforeTitle} · ${DIFF_OP_LABELS[diff.operation]}`;
}

function formatTssDelta(diff: ProposalDiff): string | null {
  const beforeLoad =
    typeof diff.before?.planned_load === 'number' ? diff.before.planned_load : null;
  const afterLoad = typeof diff.after?.planned_load === 'number' ? diff.after.planned_load : null;
  if (beforeLoad === null && afterLoad === null) return null;
  const delta = Math.round((afterLoad ?? 0) - (beforeLoad ?? 0));
  if (delta === 0) return '0 TSS';
  return delta > 0 ? `+${delta} TSS` : `−${Math.abs(delta)} TSS`;
}

function formatDateShift(diff: ProposalDiff): string | null {
  if (!diff.before?.date || !diff.after?.date) return null;
  if (diff.before.date === diff.after.date) return null;
  return `Moved ${formatShortDate(diff.after.date)}`;
}
</script>

<template>
  <BaseCard
    as="article"
    :accent="cardAccent"
    :class="['sb-diff-card', { 'sb-diff-card--dismissed': proposal.status === 'dismissed' }]"
  >
    <template #header>
      <div class="sb-diff-card__header">
        <div class="sb-diff-card__header-left">
          <span class="sb-diff-card__eyebrow">{{ eyebrowText }}</span>
          <div class="sb-diff-card__badges">
            <BaseBadge :tone="severityTone" dot :pulse="isDecidable">
              {{ severityLabel }}
            </BaseBadge>
            <BaseBadge v-if="proposal.status === 'escalated'" tone="info" dot>
              In Coach Discussion
            </BaseBadge>
          </div>
        </div>

        <time class="font-telemetry sb-diff-card__time" :datetime="proposal.created_at">
          {{ formatTimestampShort(proposal.created_at) }}
        </time>
      </div>
    </template>

    <div class="sb-diff-card__body">
      <div class="sb-diff-card__headline-block">
        <h3 class="sb-diff-card__title">{{ proposal.title }}</h3>
        <p class="prose-measure sb-diff-card__brief">{{ proposal.situational_brief }}</p>
        <p class="prose-measure sb-diff-card__rationale">{{ proposal.rationale }}</p>
      </div>

      <!-- Tabular Before / After Diffs -->
      <div class="sb-diff-list" role="list" aria-label="Proposed schedule changes">
        <div
          v-for="diff in proposal.diffs"
          :key="diff.diff_id"
          class="sb-diff-item"
          role="listitem"
        >
          <div class="sb-diff-item__meta">
            <BaseBadge
              :tone="diff.plan_priority === 'primary' ? 'primary-plan' : 'supporting-plan'"
              dot
            >
              {{ diff.plan_priority === 'primary' ? 'Primary' : 'Supporting' }}
            </BaseBadge>
            <BaseBadge :tone="DIFF_OP_TONES[diff.operation]">
              {{ DIFF_OP_LABELS[diff.operation] }}
            </BaseBadge>
            <span v-if="formatTssDelta(diff)" class="font-telemetry sb-diff-item__tss-delta">
              {{ formatTssDelta(diff) }}
            </span>
            <span v-if="formatDateShift(diff)" class="font-telemetry sb-diff-item__shift-tag">
              {{ formatDateShift(diff) }}
            </span>
          </div>

          <div class="sb-diff-grid">
            <!-- Before Cell -->
            <div class="sb-diff-cell sb-diff-cell--before">
              <span class="sb-diff-cell__label">Before</span>
              <template v-if="diff.before">
                <p class="sb-diff-cell__title sb-diff-cell__title--strike">
                  {{ formatSnapshotFallback(diff, 'before') }}
                </p>
                <div
                  v-if="hasSnapshotMeta(diff.before)"
                  class="font-telemetry sb-diff-cell__metrics"
                >
                  <span v-if="diff.before.date">{{ formatShortDate(diff.before.date) }}</span>
                  <span v-if="typeof diff.before.planned_duration_min === 'number'">{{
                    formatMinutesCompact(diff.before.planned_duration_min)
                  }}</span>
                  <span v-if="typeof diff.before.planned_load === 'number'"
                    >{{ Math.round(diff.before.planned_load) }} TSS</span
                  >
                </div>
              </template>
              <p v-else class="sb-diff-cell__empty">
                {{ formatNullSnapshotLabel(diff, 'before') }}
              </p>
            </div>

            <!-- Arrow Bridge -->
            <div class="sb-diff-arrow" aria-hidden="true">
              <ArrowRight :size="16" class="sb-diff-arrow--desktop" />
              <ArrowDown :size="16" class="sb-diff-arrow--mobile" />
            </div>

            <!-- After Cell -->
            <div class="sb-diff-cell sb-diff-cell--after">
              <span class="sb-diff-cell__label">After</span>
              <template v-if="diff.after">
                <p class="sb-diff-cell__title">{{ formatSnapshotFallback(diff, 'after') }}</p>
                <div
                  v-if="hasSnapshotMeta(diff.after)"
                  class="font-telemetry sb-diff-cell__metrics"
                >
                  <span v-if="diff.after.date">{{ formatShortDate(diff.after.date) }}</span>
                  <span v-if="typeof diff.after.planned_duration_min === 'number'">{{
                    formatMinutesCompact(diff.after.planned_duration_min)
                  }}</span>
                  <span v-if="typeof diff.after.planned_load === 'number'"
                    >{{ Math.round(diff.after.planned_load) }} TSS</span
                  >
                </div>
              </template>
              <p v-else class="sb-diff-cell__empty">{{ formatNullSnapshotLabel(diff, 'after') }}</p>
            </div>
          </div>
        </div>
      </div>

      <!-- Secondary Ripple Strip -->
      <div v-if="supportingRipples.length > 0" class="sb-diff-ripple">
        <BaseBadge tone="supporting-plan" dot>Supporting</BaseBadge>
        <span class="sb-diff-ripple__text">
          {{ supportingRipples.map(formatRippleSummary).join(' · ') }}
        </span>
      </div>

      <!-- Settled Banner (Accepted / Dismissed) -->
      <div
        v-if="!isDecidable"
        :class="[
          'sb-diff-settled',
          proposal.status === 'accepted'
            ? 'sb-diff-settled--accepted'
            : 'sb-diff-settled--dismissed',
        ]"
      >
        <div class="sb-diff-settled__left">
          <BaseBadge :tone="proposal.status === 'accepted' ? 'ready' : 'neutral'" dot>
            <CheckCircle2 v-if="proposal.status === 'accepted'" :size="11" aria-hidden="true" />
            {{ proposal.status === 'accepted' ? 'Applied' : 'Dismissed' }}
          </BaseBadge>
          <span v-if="proposal.decision_note" class="sb-diff-settled__note">
            {{ proposal.decision_note }}
          </span>
        </div>

        <time
          v-if="proposal.decided_at"
          class="font-telemetry sb-diff-settled__time"
          :datetime="proposal.decided_at"
        >
          {{ formatTimestampShort(proposal.decided_at) }}
        </time>
      </div>
    </div>

    <template #footer>
      <div class="sb-diff-card__footer">
        <BaseButton
          variant="ghost"
          size="sm"
          :loading="busy && busyAction === 'escalate'"
          :disabled="busy"
          @click="emit('discuss', proposal)"
        >
          <template #leading>
            <MessageSquare :size="15" aria-hidden="true" />
          </template>
          Discuss with AI Coach
        </BaseButton>

        <div v-if="isDecidable" class="sb-diff-card__cta-group">
          <BaseButton
            variant="secondary"
            size="sm"
            :loading="busy && busyAction === 'dismiss'"
            :disabled="busy"
            @click="emit('dismiss', proposal)"
          >
            <template #leading>
              <X :size="14" aria-hidden="true" />
            </template>
            Dismiss
          </BaseButton>

          <BaseButton
            variant="ready"
            size="sm"
            :loading="busy && busyAction === 'accept'"
            :disabled="busy"
            @click="emit('accept', proposal)"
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
.sb-diff-card--dismissed {
  opacity: 0.78;
}

.sb-diff-card__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.sb-diff-card__header-left {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-diff-card__eyebrow {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-diff-card__badges {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1-5);
}

.sb-diff-card__time {
  font-size: var(--text-mono-table);
  color: var(--text-muted);
}

.sb-diff-card__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-diff-card__headline-block {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-diff-card__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-diff-card__brief {
  margin: 0;
  font-size: var(--text-body);
  line-height: 1.55;
  color: var(--text-primary);
}

.sb-diff-card__rationale {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-diff-list {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-diff-item {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-diff-item__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1-5);
}

.sb-diff-item__tss-delta,
.sb-diff-item__shift-tag {
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  background-color: var(--bg-muted);
  font-size: var(--text-caption);
  font-weight: 600;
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
  border: 1px solid var(--border-hairline);
}

.sb-diff-cell--before {
  background-color: var(--bg-subtle);
}

.sb-diff-cell--after {
  background-color: var(--signal-ready-soft);
  border-color: var(--signal-ready);
}

.sb-diff-cell__label {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-diff-cell--after .sb-diff-cell__label {
  color: var(--signal-ready-text);
}

.sb-diff-cell__title {
  margin: 0;
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-diff-cell__title--strike {
  text-decoration: line-through;
  color: var(--text-secondary);
  font-weight: 500;
}

.sb-diff-cell__metrics {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2-5);
  font-size: var(--text-mono-table);
  color: var(--text-secondary);
}

.sb-diff-cell--after .sb-diff-cell__metrics {
  color: var(--signal-ready-text);
}

.sb-diff-cell__empty {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-muted);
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

.sb-diff-arrow--mobile {
  display: block;
}

@media (min-width: 640px) {
  .sb-diff-arrow--desktop {
    display: block;
  }

  .sb-diff-arrow--mobile {
    display: none;
  }
}

.sb-diff-ripple {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-diff-ripple__text {
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-diff-settled {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-md);
}

.sb-diff-settled--accepted {
  background-color: var(--signal-ready-soft);
}

.sb-diff-settled--dismissed {
  background-color: var(--bg-subtle);
}

.sb-diff-settled__left {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-diff-settled__note {
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-diff-settled__time {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-diff-card__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.sb-diff-card__cta-group {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}
</style>
