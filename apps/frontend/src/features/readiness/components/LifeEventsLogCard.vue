<script setup lang="ts">
import { CalendarPlus, Pencil, Trash2 } from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard, BaseEmptyState } from '@/components/ui';
import type { BadgeTone } from '@/components/ui';
import { formatShortDate } from '@/lib/format';
import type { LifeEvent, LifeEventKind, LifeEventSeverity } from '../types';

interface Props {
  events: readonly LifeEvent[];
  mutating?: boolean | undefined;
}

withDefaults(defineProps<Props>(), {
  mutating: false,
});

const emit = defineEmits<{
  add: [];
  edit: [event: LifeEvent];
  delete: [eventId: string];
}>();

function kindLabel(kind: LifeEventKind): string {
  const labels: Record<LifeEventKind, string> = {
    travel: 'Travel',
    illness: 'Illness',
    injury: 'Injury',
    late_night: 'Late Night',
    high_work_stress: 'Work Stress',
    poor_sleep: 'Poor Sleep',
    altitude: 'Altitude',
    other: 'Note',
  };
  return labels[kind];
}

function severityTone(severity: LifeEventSeverity): BadgeTone {
  switch (severity) {
    case 'high':
      return 'rest';
    case 'moderate':
      return 'caution';
    case 'low':
      return 'info';
  }
}

function severityLabel(severity: LifeEventSeverity): string {
  switch (severity) {
    case 'high':
      return 'High impact';
    case 'moderate':
      return 'Moderate';
    case 'low':
      return 'Low';
  }
}

function formatDateSpan(start: string, end: string | null): string {
  if (!end || end === start) {
    return formatShortDate(start);
  }
  return `${formatShortDate(start)} – ${formatShortDate(end)}`;
}
</script>

<template>
  <BaseCard class="sb-events-card">
    <template #header>
      <div class="sb-events-card__header">
        <div>
          <span class="sb-events-card__eyebrow">Athlete Context</span>
          <h2 class="sb-events-card__title">Life Events Log</h2>
        </div>

        <BaseButton variant="secondary" size="sm" @click="emit('add')">
          <template #leading>
            <CalendarPlus :size="15" aria-hidden="true" />
          </template>
          Log Event
        </BaseButton>
      </div>
    </template>

    <BaseEmptyState
      v-if="events.length === 0"
      title="No life events logged"
      description="Record travel, illness, poor sleep, or soreness so Switchback can adapt your upcoming training proactively."
    >
      <template #action>
        <BaseButton variant="primary" size="sm" @click="emit('add')"> Log First Event </BaseButton>
      </template>
    </BaseEmptyState>

    <ul v-else class="sb-events-list">
      <li v-for="evt in events" :key="evt.event_id" class="sb-event-row">
        <div class="sb-event-row__main">
          <div class="sb-event-row__top">
            <span class="font-telemetry sb-event-row__date">
              {{ formatDateSpan(evt.start_date, evt.end_date) }}
            </span>
            <BaseBadge tone="neutral">{{ kindLabel(evt.kind) }}</BaseBadge>
            <BaseBadge :tone="severityTone(evt.severity)" dot>
              {{ severityLabel(evt.severity) }}
            </BaseBadge>
          </div>

          <h3 class="sb-event-row__title">{{ evt.title }}</h3>
          <p v-if="evt.notes" class="sb-event-row__notes">{{ evt.notes }}</p>
        </div>

        <div class="sb-event-row__actions">
          <BaseButton
            variant="ghost"
            size="sm"
            :disabled="mutating"
            :aria-label="`Edit ${evt.title}`"
            @click="emit('edit', evt)"
          >
            <template #leading>
              <Pencil :size="14" aria-hidden="true" />
            </template>
            Edit
          </BaseButton>
          <BaseButton
            variant="ghost"
            size="sm"
            :disabled="mutating"
            :aria-label="`Delete ${evt.title}`"
            @click="emit('delete', evt.event_id)"
          >
            <template #leading>
              <Trash2 :size="14" aria-hidden="true" />
            </template>
            Delete
          </BaseButton>
        </div>
      </li>
    </ul>
  </BaseCard>
</template>

<style scoped>
.sb-events-card__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-3);
}

.sb-events-card__eyebrow {
  display: block;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-events-card__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  margin-top: 2px;
}

.sb-events-list {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
}

.sb-event-row {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-3-5) 0;
  border-bottom: 1px solid var(--border-hairline);
}

.sb-event-row:first-child {
  padding-top: 0;
}

.sb-event-row:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}

@media (min-width: 640px) {
  .sb-event-row {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }
}

.sb-event-row__main {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
  min-width: 0;
}

.sb-event-row__top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-event-row__date {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-secondary);
}

.sb-event-row__title {
  font-family: var(--font-display);
  font-size: var(--text-body);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-event-row__notes {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
  line-height: 1.45;
}

.sb-event-row__actions {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  flex-shrink: 0;
}
</style>
