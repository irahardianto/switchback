<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import { AlertTriangle, Calendar, CheckCircle2, ChevronRight } from 'lucide-vue-next';
import { BaseBadge, BaseCard, BaseEmptyState } from '@/components/ui';
import type { BadgeTone } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import { formatMinutesCompact, formatShortDate } from '@/lib/format';
import type { ScheduleDay, ScheduleSession, SessionIntensity } from '../types';

interface Props {
  day: ScheduleDay | null;
  weeklyBudgetLoad?: number | undefined;
  weeklyPlannedLoad?: number | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  weeklyBudgetLoad: undefined,
  weeklyPlannedLoad: undefined,
});

const sortedSessions = computed<readonly ScheduleSession[]>(() => {
  if (!props.day) return [];
  return [...props.day.sessions].sort((a, b) => {
    if (a.plan_priority === b.plan_priority) return 0;
    return a.plan_priority === 'primary' ? -1 : 1;
  });
});

function intensityLabel(intensity: SessionIntensity): string {
  const map: Record<SessionIntensity, string> = {
    recovery: 'Recovery',
    easy: 'Easy Z2',
    moderate: 'Moderate',
    tempo: 'Tempo',
    threshold: 'Threshold',
    vo2_max: 'VO2 Max',
    strength: 'Strength',
  };
  return map[intensity];
}

function intensityTone(intensity: SessionIntensity): BadgeTone {
  if (intensity === 'recovery' || intensity === 'easy') return 'ready';
  if (intensity === 'threshold' || intensity === 'vo2_max') return 'caution';
  return 'neutral';
}

function sportDotClass(sport: ScheduleSession['sport']): string {
  return `sb-sport-dot sb-sport-dot--${sport}`;
}

const displayLoadPct = computed<number>(() => {
  if (!props.day || props.day.daily_budget_load <= 0) return 0;
  return Math.round((props.day.planned_load / props.day.daily_budget_load) * 100);
});

const barWidthPct = computed<number>(() => Math.min(100, Math.max(0, displayLoadPct.value)));
</script>

<template>
  <BaseCard class="sb-schedule-card">
    <template #header>
      <div class="sb-schedule-card__header">
        <div>
          <span class="sb-schedule-card__eyebrow">Unified Training Day</span>
          <h2 class="sb-schedule-card__title">
            Today’s Schedule
            <span v-if="day" class="font-telemetry sb-schedule-card__date">
              · {{ formatShortDate(day.date) }}
            </span>
          </h2>
        </div>

        <RouterLink to="/plans" class="sb-schedule-card__link">
          <span>Full Week</span>
          <ChevronRight :size="14" aria-hidden="true" />
        </RouterLink>
      </div>
    </template>

    <BaseEmptyState
      v-if="!day || day.sessions.length === 0"
      title="Rest or unscheduled day"
      description="No sessions are scheduled across your active plans today. Enjoy recovery or add a workout in Plans."
    />

    <div v-else class="sb-schedule-card__body">
      <div class="sb-schedule-budget">
        <div class="sb-schedule-budget__row">
          <span class="sb-schedule-budget__label">
            <span>Daily Load Budget</span>
            <TermInfoPopover term-id="tss" />
          </span>
          <span class="font-telemetry sb-schedule-budget__nums">
            {{ Math.round(day.planned_load) }} / {{ Math.round(day.daily_budget_load) }} TSS
            <span class="sb-schedule-budget__pct">({{ displayLoadPct }}%)</span>
          </span>
        </div>
        <div
          class="sb-schedule-budget__track"
          role="progressbar"
          :aria-valuenow="Math.round(day.planned_load)"
          aria-valuemin="0"
          :aria-valuemax="Math.round(day.daily_budget_load)"
          aria-label="Daily planned load vs recovery budget"
        >
          <div
            :class="[
              'sb-schedule-budget__fill',
              { 'sb-schedule-budget__fill--over': day.planned_load > day.daily_budget_load },
            ]"
            :style="{ width: `${barWidthPct}%` }"
          />
        </div>
      </div>

      <div v-if="day.has_conflict && day.conflict_reason" class="sb-schedule-conflict" role="note">
        <AlertTriangle :size="15" class="sb-schedule-conflict__icon" aria-hidden="true" />
        <span>{{ day.conflict_reason }}</span>
      </div>

      <ul class="sb-session-list">
        <li v-for="session in sortedSessions" :key="session.session_id" class="sb-session-item">
          <div class="sb-session-item__head">
            <div class="sb-session-item__badges">
              <BaseBadge
                :tone="session.plan_priority === 'primary' ? 'primary-plan' : 'supporting-plan'"
                dot
              >
                {{ session.plan_priority === 'primary' ? 'Primary' : 'Supporting' }}
              </BaseBadge>

              <span class="sb-session-item__plan">
                <span :class="sportDotClass(session.sport)" aria-hidden="true" />
                {{ session.plan_title }}
              </span>
            </div>

            <div class="sb-session-item__metrics">
              <BaseBadge :tone="intensityTone(session.intensity)">
                {{ intensityLabel(session.intensity) }}
              </BaseBadge>
              <span class="font-telemetry sb-session-item__stat">
                {{ formatMinutesCompact(session.planned_duration_min) }}
              </span>
              <span class="font-telemetry sb-session-item__stat">
                {{ Math.round(session.planned_load) }} TSS
              </span>
            </div>
          </div>

          <div class="sb-session-item__title-row">
            <h3 class="sb-session-item__title">{{ session.title }}</h3>
            <BaseBadge v-if="session.status === 'modified'" tone="info" dot>Adapted</BaseBadge>
            <BaseBadge v-else-if="session.status === 'completed'" tone="ready" dot>
              <CheckCircle2 :size="11" aria-hidden="true" />
              Done
            </BaseBadge>
          </div>

          <p v-if="session.description" class="sb-session-item__desc">
            {{ session.description }}
          </p>
        </li>
      </ul>
    </div>

    <template v-if="weeklyBudgetLoad !== undefined && weeklyPlannedLoad !== undefined" #footer>
      <div class="sb-schedule-card__footer">
        <span class="sb-schedule-card__weekly">
          <Calendar :size="13" aria-hidden="true" />
          Weekly load:
        </span>
        <span class="font-telemetry sb-schedule-card__weekly-val">
          {{ Math.round(weeklyPlannedLoad) }} / {{ Math.round(weeklyBudgetLoad) }} TSS budgeted
        </span>
      </div>
    </template>
  </BaseCard>
</template>

<style scoped>
.sb-schedule-card__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-3);
}

.sb-schedule-card__eyebrow {
  display: block;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-schedule-card__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  margin-top: 2px;
}

.sb-schedule-card__date {
  font-size: var(--text-body-sm);
  font-weight: 500;
  color: var(--text-secondary);
}

.sb-schedule-card__link {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--brand-primary);
  text-decoration: none;
}

.sb-schedule-card__link:hover {
  color: var(--brand-hover);
  text-decoration: underline;
}

.sb-schedule-card__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-schedule-budget {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-schedule-budget__row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-schedule-budget__label {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--text-secondary);
}

.sb-schedule-budget__nums {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-schedule-budget__pct {
  color: var(--text-muted);
}

.sb-schedule-budget__track {
  height: 6px;
  border-radius: var(--radius-pill);
  background-color: var(--bg-muted);
  overflow: hidden;
}

.sb-schedule-budget__fill {
  height: 100%;
  border-radius: var(--radius-pill);
  background-color: var(--brand-primary);
  transition: transform var(--duration-normal) var(--ease-out-expo);
}

.sb-schedule-budget__fill--over {
  background-color: var(--signal-caution);
}

.sb-schedule-conflict {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
  font-size: var(--text-body-sm);
  line-height: 1.45;
}

.sb-schedule-conflict__icon {
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-session-list {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  margin: 0;
  padding: 0;
  list-style: none;
}

.sb-session-item {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
  padding: var(--space-3);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
}

.sb-session-item__head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-session-item__badges {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-session-item__plan {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--text-secondary);
}

.sb-sport-dot {
  width: 7px;
  height: 7px;
  border-radius: var(--radius-pill);
  flex-shrink: 0;
}

.sb-sport-dot--running {
  background-color: var(--series-run);
}
.sb-sport-dot--cycling {
  background-color: var(--series-bike);
}
.sb-sport-dot--swimming {
  background-color: var(--series-swim);
}
.sb-sport-dot--strength {
  background-color: var(--series-strength);
}
.sb-sport-dot--triathlon,
.sb-sport-dot--other {
  background-color: var(--series-other);
}

.sb-session-item__metrics {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-session-item__stat {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-session-item__title-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-session-item__title {
  font-family: var(--font-display);
  font-size: var(--text-body);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-session-item__desc {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
  line-height: 1.45;
}

.sb-schedule-card__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-2);
  font-size: var(--text-caption);
}

.sb-schedule-card__weekly {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  color: var(--text-muted);
}

.sb-schedule-card__weekly-val {
  font-weight: 600;
  color: var(--text-secondary);
}
</style>
