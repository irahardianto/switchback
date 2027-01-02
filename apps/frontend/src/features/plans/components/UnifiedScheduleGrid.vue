<script setup lang="ts">
import { computed } from 'vue';
import { AlertTriangle, CheckCircle2, Clock, ShieldAlert } from 'lucide-vue-next';
import { BaseBadge, BaseCard } from '@/components/ui';
import type { BadgeTone } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import { formatMinutesCompact, formatShortDate } from '@/lib/format';
import type {
  ScheduleDay,
  ScheduleSession,
  SessionIntensity,
  UnifiedScheduleResponse,
} from '../types';

interface Props {
  schedule: UnifiedScheduleResponse;
}

const props = defineProps<Props>();

const INTENSITY_LABELS: Readonly<Record<SessionIntensity, string>> = {
  recovery: 'Recovery',
  easy: 'Easy Z2',
  moderate: 'Moderate',
  tempo: 'Tempo',
  threshold: 'Threshold',
  vo2_max: 'VO2 Max',
  strength: 'Strength',
};

const loadBreakdown = computed(() => {
  let primaryLoad = 0;
  let supportingLoad = 0;
  for (const day of props.schedule.days) {
    for (const session of day.sessions) {
      if (session.status === 'skipped' || session.status === 'rest') {
        continue;
      }
      if (session.plan_priority === 'primary') {
        primaryLoad += session.planned_load;
      } else {
        supportingLoad += session.planned_load;
      }
    }
  }
  const budget = Math.max(1, props.schedule.weekly_budget_load);
  const primaryPct = Math.min(100, (primaryLoad / budget) * 100);
  const supportingPct = Math.min(100 - primaryPct, (supportingLoad / budget) * 100);
  const overBudget = props.schedule.weekly_planned_load > props.schedule.weekly_budget_load;
  return {
    primaryLoad: Math.round(primaryLoad),
    supportingLoad: Math.round(supportingLoad),
    primaryPct,
    supportingPct,
    overBudget,
  };
});

const conflictCount = computed(() => props.schedule.days.filter((d) => d.has_conflict).length);

function weekdayLabel(isoDate: string): string {
  const date = new Date(`${isoDate}T12:00:00Z`);
  if (Number.isNaN(date.getTime())) {
    return isoDate;
  }
  return new Intl.DateTimeFormat('en-US', { weekday: 'short', timeZone: 'UTC' }).format(date);
}

function readinessTone(score: number | null): BadgeTone {
  if (score === null) return 'neutral';
  if (score < 45) return 'rest';
  if (score < 65) return 'caution';
  return 'ready';
}

function readinessLabel(score: number | null): string {
  if (score === null) return 'No data';
  if (score < 45) return `${score} Rest`;
  if (score < 65) return `${score} Caution`;
  return `${score} Ready`;
}

function dayLoadRatioText(day: ScheduleDay): string {
  return `${Math.round(day.planned_load)} / ${Math.round(day.daily_budget_load)} TSS`;
}

function sessionStatusLabel(session: ScheduleSession): string {
  if (session.status === 'completed') return 'Done';
  if (session.status === 'modified') return 'Modified';
  if (session.status === 'skipped') return 'Skipped';
  if (session.status === 'rest') return 'Rest';
  return 'Planned';
}
</script>

<template>
  <BaseCard as="section" aria-labelledby="unified-schedule-heading">
    <template #header>
      <div class="sb-sched__header">
        <div>
          <p class="sb-sched__eyebrow">
            Unified Recovery Budget · {{ formatShortDate(schedule.start_date) }} –
            {{ formatShortDate(schedule.end_date) }}
          </p>
          <h2 id="unified-schedule-heading" class="sb-sched__title">Unified Weekly Schedule</h2>
        </div>

        <div class="sb-sched__summary-pills">
          <BaseBadge v-if="conflictCount > 0" tone="caution" dot>
            <AlertTriangle :size="12" aria-hidden="true" />
            {{ conflictCount }} {{ conflictCount === 1 ? 'conflict day' : 'conflict days' }}
          </BaseBadge>
          <BaseBadge v-else tone="ready" dot>Recovery Envelope Balanced</BaseBadge>
        </div>
      </div>
    </template>

    <div class="sb-sched__body">
      <!-- Weekly Load Budget Strip -->
      <div class="sb-budget">
        <div class="sb-budget__top">
          <div class="sb-budget__metrics">
            <span class="sb-budget__metric">
              <span class="sb-budget__dot sb-budget__dot--primary" aria-hidden="true" />
              Primary
              <strong class="font-telemetry">{{ loadBreakdown.primaryLoad }} TSS</strong>
            </span>
            <span class="sb-budget__metric">
              <span class="sb-budget__dot sb-budget__dot--supporting" aria-hidden="true" />
              Supporting
              <strong class="font-telemetry">{{ loadBreakdown.supportingLoad }} TSS</strong>
            </span>
          </div>

          <span class="font-telemetry sb-budget__totals">
            <span>
              Planned {{ Math.round(schedule.weekly_planned_load) }} / Budget
              {{ Math.round(schedule.weekly_budget_load) }} TSS · Completed
              {{ Math.round(schedule.weekly_completed_load) }} TSS
            </span>
            <TermInfoPopover term-id="tss" />
          </span>
        </div>

        <div
          class="sb-budget__track"
          role="img"
          :aria-label="`Weekly planned load ${Math.round(schedule.weekly_planned_load)} of ${Math.round(schedule.weekly_budget_load)} TSS budget`"
        >
          <div
            class="sb-budget__seg sb-budget__seg--primary"
            :style="{ width: `${loadBreakdown.primaryPct}%` }"
          />
          <div
            class="sb-budget__seg sb-budget__seg--supporting"
            :class="{ 'sb-budget__seg--over': loadBreakdown.overBudget }"
            :style="{ width: `${loadBreakdown.supportingPct}%` }"
          />
        </div>
      </div>

      <!-- 7-Day Unified Schedule Grid -->
      <div class="sb-week-grid" tabindex="0" role="region" aria-label="Weekly unified schedule">
        <article
          v-for="day in schedule.days"
          :key="day.date"
          :class="['sb-day', { 'sb-day--conflict': day.has_conflict }]"
        >
          <header class="sb-day__header">
            <div class="sb-day__date-group">
              <span class="sb-day__weekday">{{ weekdayLabel(day.date) }}</span>
              <span class="font-telemetry sb-day__date">{{ formatShortDate(day.date) }}</span>
            </div>

            <BaseBadge :tone="readinessTone(day.readiness_score)" dot>
              {{ readinessLabel(day.readiness_score) }}
            </BaseBadge>
          </header>

          <div class="sb-day__load-row">
            <span class="sb-day__load-label">Daily Load</span>
            <span
              :class="[
                'font-telemetry',
                'sb-day__load-val',
                { 'sb-day__load-val--over': day.planned_load > day.daily_budget_load },
              ]"
            >
              {{ dayLoadRatioText(day) }}
            </span>
          </div>

          <div v-if="day.has_conflict" class="sb-day__conflict" role="status">
            <ShieldAlert :size="14" class="sb-day__conflict-icon" aria-hidden="true" />
            <p class="sb-day__conflict-text">
              {{ day.conflict_reason ?? 'Load exceeds daily recovery budget.' }}
            </p>
          </div>

          <div v-if="day.sessions.length === 0" class="sb-day__rest">
            <span>Recovery / Unscheduled</span>
          </div>

          <ul v-else class="sb-day__sessions">
            <li
              v-for="session in day.sessions"
              :key="session.session_id"
              :class="[
                'sb-session',
                `sb-session--${session.plan_priority}`,
                { 'sb-session--done': session.status === 'completed' },
              ]"
            >
              <div class="sb-session__top">
                <span class="sb-session__plan-tag">
                  <span
                    :class="[
                      'sb-session__priority-dot',
                      `sb-session__priority-dot--${session.plan_priority}`,
                    ]"
                    aria-hidden="true"
                  />
                  {{ session.plan_priority === 'primary' ? 'Primary' : 'Supporting' }}
                </span>

                <span class="sb-session__status">
                  <CheckCircle2
                    v-if="session.status === 'completed'"
                    :size="12"
                    class="sb-session__done-icon"
                    aria-hidden="true"
                  />
                  <Clock v-else :size="12" aria-hidden="true" />
                  {{ sessionStatusLabel(session) }}
                </span>
              </div>

              <p class="sb-session__title">{{ session.title }}</p>
              <p class="sb-session__plan-name">{{ session.plan_title }}</p>

              <div class="font-telemetry sb-session__meta">
                <span>{{ INTENSITY_LABELS[session.intensity] }}</span>
                <span>{{ formatMinutesCompact(session.planned_duration_min) }}</span>
                <span>{{ Math.round(session.planned_load) }} TSS</span>
              </div>
            </li>
          </ul>
        </article>
      </div>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-sched__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  width: 100%;
}

.sb-sched__eyebrow {
  margin: 0 0 var(--space-0-5);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-sched__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h2);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-sched__summary-pills {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-sched__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-budget {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding: var(--space-3-5) var(--space-4);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
}

.sb-budget__top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-budget__metrics {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-4);
}

.sb-budget__metric {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-budget__metric strong {
  color: var(--text-primary);
}

.sb-budget__dot {
  width: 8px;
  height: 8px;
  border-radius: var(--radius-pill);
}

.sb-budget__dot--primary {
  background-color: var(--brand-primary);
}

.sb-budget__dot--supporting {
  background-color: var(--series-bike);
}

.sb-budget__totals {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-size: var(--text-mono-table);
  color: var(--text-secondary);
}

.sb-budget__track {
  display: flex;
  height: 10px;
  width: 100%;
  border-radius: var(--radius-pill);
  background-color: var(--bg-muted);
  overflow: hidden;
  gap: 2px;
}

.sb-budget__seg {
  height: 100%;
}

.sb-budget__seg--primary {
  background-color: var(--brand-primary);
}

.sb-budget__seg--supporting {
  background-color: var(--series-bike);
}

.sb-budget__seg--over {
  background-color: var(--signal-caution);
}

.sb-week-grid {
  display: flex;
  gap: var(--space-3);
  overflow-x: auto;
  scroll-snap-type: x proximity;
  padding-bottom: var(--space-1);
}

.sb-day {
  flex: 0 0 236px;
  scroll-snap-align: start;
  display: flex;
  flex-direction: column;
  gap: var(--space-2-5);
  padding: var(--space-3);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
}

.sb-day--conflict {
  border-color: var(--signal-caution);
  background-color: var(--bg-surface);
}

@media (min-width: 1024px) {
  .sb-week-grid {
    display: grid;
    grid-template-columns: repeat(7, minmax(140px, 1fr));
    gap: var(--space-2-5);
    overflow-x: auto;
  }

  .sb-day {
    flex: initial;
    min-width: 0;
  }
}

.sb-day__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-1-5);
  padding-bottom: var(--space-2);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-day__date-group {
  display: flex;
  align-items: baseline;
  gap: var(--space-1-5);
}

.sb-day__weekday {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-day__date {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-day__load-row {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--space-1);
}

.sb-day__load-label {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-day__load-val {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-day__load-val--over {
  color: var(--signal-caution-text);
}

.sb-day__conflict {
  display: flex;
  align-items: flex-start;
  gap: var(--space-1-5);
  padding: var(--space-2);
  border-radius: var(--radius-sm);
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
}

.sb-day__conflict-icon {
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-day__conflict-text {
  margin: 0;
  font-size: var(--text-caption);
  line-height: 1.4;
  overflow-wrap: anywhere;
}

.sb-day__rest {
  padding: var(--space-4) var(--space-2);
  border: 1px dashed var(--border-strong);
  border-radius: var(--radius-sm);
  text-align: center;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-day__sessions {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  margin: 0;
  padding: 0;
  list-style: none;
}

.sb-session {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  min-width: 0;
  overflow: hidden;
  padding: var(--space-2-5);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-hairline);
  border-left-width: 3px;
  border-radius: var(--radius-sm);
}

.sb-session--primary {
  border-left-color: var(--brand-primary);
}

.sb-session--supporting {
  border-left-color: var(--series-bike);
}

.sb-session--done {
  opacity: 0.85;
}

.sb-session__top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-0-5) var(--space-1-5);
  min-width: 0;
}

.sb-session__plan-tag {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--text-secondary);
}

.sb-session__priority-dot {
  width: 6px;
  height: 6px;
  border-radius: var(--radius-pill);
  flex-shrink: 0;
}

.sb-session__priority-dot--primary {
  background-color: var(--brand-primary);
}

.sb-session__priority-dot--supporting {
  border: 1.5px solid var(--series-bike);
}

.sb-session__status {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  flex-shrink: 0;
  white-space: nowrap;
  font-size: 0.6875rem;
  font-weight: 500;
  color: var(--text-muted);
}

.sb-session__done-icon {
  color: var(--signal-ready);
  flex-shrink: 0;
}

.sb-session__title {
  margin: 0;
  font-size: var(--text-body-sm);
  font-weight: 600;
  line-height: 1.35;
  color: var(--text-primary);
  overflow-wrap: anywhere;
}

.sb-session__plan-name {
  margin: 0;
  font-size: 0.6875rem;
  color: var(--text-muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-session__meta {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
  padding-top: var(--space-1);
  border-top: 1px solid var(--border-hairline);
  font-size: 0.6875rem;
  color: var(--text-secondary);
}
</style>
