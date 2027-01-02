<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue';
import { BaseButton, BaseInput, BaseModal, BaseSelect } from '@/components/ui';
import type { SelectOption } from '@/components/ui';
import { todayIsoDate } from '@/lib/format';
import { CreatePlanRequestSchema, UpdatePlanRequestSchema } from '../types';
import type {
  CreatePlanRequest,
  PlanKind,
  PlanPriority,
  PlanSportId,
  PlanSummary,
  UpdatePlanRequest,
} from '../types';

interface Props {
  plan?: PlanSummary | null | undefined;
  saving?: boolean | undefined;
  serverError?: string | null | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  plan: null,
  saving: false,
  serverError: null,
});

const emit = defineEmits<{
  saveCreate: [payload: CreatePlanRequest];
  saveEdit: [planId: string, payload: UpdatePlanRequest];
  cancel: [];
}>();

const open = defineModel<boolean>({ required: true });

const SPORT_OPTIONS: readonly { readonly value: PlanSportId; readonly label: string }[] = [
  { value: 'running', label: 'Running' },
  { value: 'cycling', label: 'Cycling' },
  { value: 'swimming', label: 'Swimming' },
  { value: 'triathlon', label: 'Triathlon' },
  { value: 'strength', label: 'Strength' },
  { value: 'other', label: 'Other' },
];

const KIND_OPTIONS: readonly SelectOption[] = [
  { value: 'date_bound', label: 'Date-bound (Race / Event)' },
  { value: 'ongoing', label: 'Ongoing (Indefinite Base)' },
];

const PRIORITY_OPTIONS: readonly SelectOption[] = [
  { value: 'primary', label: 'Primary (Protected first)' },
  { value: 'supporting', label: 'Supporting (Adapts first)' },
];

interface PlanFormState {
  title: string;
  kind: PlanKind;
  priority: PlanPriority;
  sports: PlanSportId[];
  start_date: string;
  target_date: string;
  weekly_target_hours: string;
  weekly_target_load: string;
  goal_label: string;
  notes: string;
}

const form = reactive<PlanFormState>({
  title: '',
  kind: 'date_bound',
  priority: 'primary',
  sports: ['running'],
  start_date: todayIsoDate(),
  target_date: todayIsoDate(84),
  weekly_target_hours: '6',
  weekly_target_load: '300',
  goal_label: '',
  notes: '',
});

const fieldErrors = ref<Map<string, string>>(new Map());

const isEditing = computed(() => props.plan !== null);
const modalTitle = computed(() => (isEditing.value ? 'Edit Training Plan' : 'New Training Plan'));

function hydrateForm(target: PlanSummary | null): void {
  fieldErrors.value = new Map();
  if (!target) {
    form.title = '';
    form.kind = 'date_bound';
    form.priority = 'supporting';
    form.sports = ['running'];
    form.start_date = todayIsoDate();
    form.target_date = todayIsoDate(84);
    form.weekly_target_hours = '5.0';
    form.weekly_target_load = '240';
    form.goal_label = '';
    form.notes = '';
    return;
  }

  form.title = target.title;
  form.kind = target.kind;
  form.priority = target.priority;
  form.sports = [...target.sports];
  form.start_date = target.start_date;
  form.target_date = target.target_date ?? '';
  form.weekly_target_hours = String(target.weekly_target_hours);
  form.weekly_target_load = String(target.weekly_target_load);
  form.goal_label = target.goal_metric?.distance_label ?? '';
  form.notes = target.notes ?? '';
}

watch(
  () => [open.value, props.plan] as const,
  ([isOpen, planValue]) => {
    if (isOpen) {
      hydrateForm(planValue);
    }
  },
  { immediate: true },
);

function toggleSport(sport: PlanSportId): void {
  if (isEditing.value) return;
  const exists = form.sports.includes(sport);
  if (exists) {
    form.sports = form.sports.filter((s) => s !== sport);
  } else {
    form.sports = [...form.sports, sport];
  }
}

function getFieldError(field: string): string | undefined {
  return fieldErrors.value.get(field);
}

function handleKindChange(nextKind: string): void {
  if (nextKind === 'date_bound' || nextKind === 'ongoing') {
    form.kind = nextKind;
    if (nextKind === 'ongoing') {
      form.target_date = '';
      const next = new Map(fieldErrors.value);
      next.delete('target_date');
      fieldErrors.value = next;
    }
  }
}

function collectIssueErrors(
  issues: readonly { readonly path: PropertyKey[]; readonly message: string }[],
): Map<string, string> {
  const nextErrors = new Map<string, string>();
  for (const issue of issues) {
    const key = String(issue.path[0] ?? 'form');
    if (!nextErrors.has(key)) {
      nextErrors.set(key, issue.message);
    }
  }
  return nextErrors;
}

function parseFormNumbers(): {
  hours: number;
  load: number;
  notes: string | null;
  targetDate: string | null;
} {
  const rawHours = Number.parseFloat(form.weekly_target_hours);
  const rawLoad = Number.parseFloat(form.weekly_target_load);
  const trimmedNotes = form.notes.trim();
  const targetDate = form.kind === 'date_bound' ? form.target_date.trim() || null : null;
  return {
    hours: Number.isFinite(rawHours) ? rawHours : -1,
    load: Number.isFinite(rawLoad) ? rawLoad : -1,
    notes: trimmedNotes ? trimmedNotes : null,
    targetDate,
  };
}

function resolveDateBoundError(targetDate: string | null): string | null {
  if (form.kind !== 'date_bound') return null;
  if (!targetDate) return 'Target date is required for date-bound plans.';
  if (targetDate < form.start_date) return 'Target date must be on or after the start date.';
  return null;
}

function submitEditPlan(planId: string): void {
  const { hours, load, notes, targetDate } = parseFormNumbers();
  const candidate: UpdatePlanRequest = {
    title: form.title.trim(),
    priority: form.priority,
    target_date: targetDate,
    weekly_target_hours: hours,
    weekly_target_load: load,
    notes,
  };
  const parsed = UpdatePlanRequestSchema.safeParse(candidate);
  if (!parsed.success) {
    fieldErrors.value = collectIssueErrors(parsed.error.issues);
    return;
  }
  const dateError = resolveDateBoundError(targetDate);
  if (dateError) {
    fieldErrors.value = new Map([['target_date', dateError]]);
    return;
  }
  fieldErrors.value = new Map();
  emit('saveEdit', planId, parsed.data);
}

function buildGoalMetric(trimmedGoal: string, load: number): CreatePlanRequest['goal_metric'] {
  if (!trimmedGoal) return undefined;
  return {
    metric_type: form.kind === 'date_bound' ? 'race_goal' : 'weekly_volume',
    distance_label: trimmedGoal,
    target_value: load >= 0 ? load : 200,
    unit: form.kind === 'date_bound' ? 'target' : 'TSS',
  };
}

function submitCreatePlan(): void {
  const { hours, load, notes, targetDate } = parseFormNumbers();
  const goalMetric = buildGoalMetric(form.goal_label.trim(), load);
  const candidate: CreatePlanRequest = {
    title: form.title.trim(),
    kind: form.kind,
    priority: form.priority,
    sports: [...form.sports],
    start_date: form.start_date.trim(),
    target_date: targetDate,
    ...(goalMetric ? { goal_metric: goalMetric } : {}),
    weekly_target_hours: hours,
    weekly_target_load: load,
    notes,
    generate_with_ai: false,
  };
  const parsed = CreatePlanRequestSchema.safeParse(candidate);
  if (!parsed.success) {
    fieldErrors.value = collectIssueErrors(parsed.error.issues);
    return;
  }
  fieldErrors.value = new Map();
  emit('saveCreate', parsed.data);
}

function handleSubmit(): void {
  if (isEditing.value && props.plan) {
    submitEditPlan(props.plan.plan_id);
    return;
  }
  submitCreatePlan();
}

function handleClose(): void {
  open.value = false;
  emit('cancel');
}
</script>

<template>
  <BaseModal v-model="open" :title="modalTitle" size="md" @close="emit('cancel')">
    <form id="plan-form" class="sb-plan-form" novalidate @submit.prevent="handleSubmit">
      <div v-if="serverError" class="sb-plan-form__banner" role="alert">
        {{ serverError }}
      </div>

      <BaseInput
        v-model="form.title"
        label="Plan Title"
        placeholder="e.g., Sub-1:45 Half Marathon"
        required
        :error="getFieldError('title')"
      />

      <div class="sb-plan-form__row">
        <BaseSelect
          :model-value="form.kind"
          label="Plan Type"
          :options="KIND_OPTIONS"
          :disabled="isEditing"
          required
          @update:model-value="handleKindChange"
        />

        <BaseSelect
          v-model="form.priority"
          label="Conflict Priority"
          :options="PRIORITY_OPTIONS"
          required
        />
      </div>

      <fieldset class="sb-plan-form__fieldset" :disabled="isEditing">
        <legend class="sb-plan-form__legend">
          Sports <span class="sb-plan-form__req" aria-hidden="true">*</span>
        </legend>
        <div class="sb-sport-chips">
          <button
            v-for="sport in SPORT_OPTIONS"
            :key="sport.value"
            type="button"
            :aria-pressed="form.sports.includes(sport.value)"
            :disabled="isEditing"
            :class="[
              'sb-sport-chip',
              { 'sb-sport-chip--active': form.sports.includes(sport.value) },
            ]"
            @click="toggleSport(sport.value)"
          >
            {{ sport.label }}
          </button>
        </div>
        <p v-if="getFieldError('sports')" class="sb-plan-form__err" role="alert">
          {{ getFieldError('sports') }}
        </p>
      </fieldset>

      <div class="sb-plan-form__row">
        <BaseInput
          v-model="form.start_date"
          type="date"
          label="Start Date"
          :disabled="isEditing"
          required
          mono
          :error="getFieldError('start_date')"
        />

        <BaseInput
          v-if="form.kind === 'date_bound'"
          v-model="form.target_date"
          type="date"
          label="Target Race / Goal Date"
          required
          mono
          :error="getFieldError('target_date')"
        />
      </div>

      <div class="sb-plan-form__row">
        <BaseInput
          v-model="form.weekly_target_hours"
          type="number"
          step="0.5"
          min="0.5"
          max="40"
          label="Weekly Target Hours"
          required
          mono
          :error="getFieldError('weekly_target_hours')"
        />

        <BaseInput
          v-model="form.weekly_target_load"
          type="number"
          step="10"
          min="10"
          max="3000"
          label="Weekly Target Load (TSS)"
          required
          mono
          :error="getFieldError('weekly_target_load')"
        />
      </div>

      <BaseInput
        v-if="!isEditing"
        v-model="form.goal_label"
        label="Goal Landmark (Optional)"
        placeholder="e.g., Half Marathon Sub 1:45 or 180 min/wk Z2"
      />

      <div class="sb-plan-form__notes">
        <label for="plan-notes-input" class="sb-plan-form__label">Coaching Notes</label>
        <textarea
          id="plan-notes-input"
          v-model="form.notes"
          rows="3"
          class="sb-plan-form__textarea"
          placeholder="Guardrails, key race terrain, or recovery priorities..."
        />
        <p v-if="getFieldError('notes')" class="sb-plan-form__err" role="alert">
          {{ getFieldError('notes') }}
        </p>
      </div>
    </form>

    <template #footer>
      <BaseButton variant="secondary" :disabled="saving" @click="handleClose">Cancel</BaseButton>
      <BaseButton type="submit" form="plan-form" variant="primary" :loading="saving">
        {{ isEditing ? 'Save Changes' : 'Create Plan' }}
      </BaseButton>
    </template>
  </BaseModal>
</template>

<style scoped>
.sb-plan-form {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-plan-form__banner {
  padding: var(--space-3);
  border-radius: var(--radius-sm);
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
  border: 1px solid var(--signal-rest);
  font-size: var(--text-body-sm);
}

.sb-plan-form__row {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-3);
}

@media (min-width: 640px) {
  .sb-plan-form__row {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

.sb-plan-form__fieldset {
  border: 0;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-plan-form__legend,
.sb-plan-form__label {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-plan-form__req {
  color: var(--signal-rest-text);
}

.sb-sport-chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
}

.sb-sport-chip {
  min-height: 36px;
  padding: 0 var(--space-3);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-control);
  background-color: var(--bg-surface);
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 500;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-sport-chip:hover:not(:disabled) {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-sport-chip--active {
  background-color: var(--brand-soft);
  border-color: var(--brand-primary);
  color: var(--brand-text);
  font-weight: 600;
}

.sb-sport-chip:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

@media (pointer: coarse) {
  .sb-sport-chip {
    min-height: var(--space-11);
  }
}

.sb-plan-form__notes {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-plan-form__textarea {
  width: 100%;
  padding: var(--space-3);
  border: 1px solid var(--border-control);
  border-radius: var(--radius-sm);
  background-color: var(--bg-surface);
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: 0.9375rem;
  resize: vertical;
}

.sb-plan-form__textarea:focus-visible {
  border-color: var(--border-focus);
  box-shadow: 0 0 0 3px var(--focus-ring-soft);
  outline: none;
}

.sb-plan-form__err {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--signal-rest-text);
}
</style>
