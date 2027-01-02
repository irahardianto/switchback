<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue';
import { BaseButton, BaseInput, BaseModal, BaseSelect } from '@/components/ui';
import type { SelectOption } from '@/components/ui';
import { todayIsoDate } from '@/lib/format';
import { CreateLifeEventRequestSchema, UpdateLifeEventRequestSchema } from '../types';
import type {
  CreateLifeEventRequest,
  LifeEvent,
  LifeEventKind,
  LifeEventSeverity,
  UpdateLifeEventRequest,
} from '../types';

interface Props {
  editingEvent?: LifeEvent | null | undefined;
  defaultDate?: string | undefined;
  submitting?: boolean | undefined;
  serverError?: string | null | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  editingEvent: null,
  defaultDate: () => todayIsoDate(),
  submitting: false,
  serverError: null,
});

const emit = defineEmits<{
  create: [payload: CreateLifeEventRequest];
  update: [eventId: string, payload: UpdateLifeEventRequest];
  cancel: [];
}>();

const open = defineModel<boolean>({ required: true });

const kindOptions: readonly SelectOption[] = [
  { value: 'travel', label: 'Travel / Timezone Shift' },
  { value: 'illness', label: 'Illness / Symptoms' },
  { value: 'late_night', label: 'Late Night / Disrupted Routine' },
  { value: 'injury', label: 'Injury / Soreness' },
  { value: 'poor_sleep', label: 'Poor Sleep' },
  { value: 'high_work_stress', label: 'High Work Stress' },
  { value: 'altitude', label: 'Altitude Exposure' },
  { value: 'other', label: 'Note / Custom Event' },
];

const severityOptions: readonly SelectOption[] = [
  { value: 'low', label: 'Low — Mild context' },
  { value: 'moderate', label: 'Moderate — Meaningful recovery load' },
  { value: 'high', label: 'High — Prioritize rest / adaptation' },
];

const form = reactive<{
  kind: LifeEventKind;
  title: string;
  startDate: string;
  endDate: string;
  severity: LifeEventSeverity;
  notes: string;
  evaluateProposals: boolean;
}>({
  kind: 'travel',
  title: '',
  startDate: props.defaultDate,
  endDate: '',
  severity: 'moderate',
  notes: '',
  evaluateProposals: true,
});

const fieldErrors = ref<Record<string, string>>({});

const isEditing = computed(() => Boolean(props.editingEvent));
const modalTitle = computed(() => (isEditing.value ? 'Edit Life Event' : 'Log Life Event'));

function resetForm(): void {
  fieldErrors.value = {};
  if (props.editingEvent) {
    form.kind = props.editingEvent.kind;
    form.title = props.editingEvent.title;
    form.startDate = props.editingEvent.start_date;
    form.endDate = props.editingEvent.end_date ?? '';
    form.severity = props.editingEvent.severity;
    form.notes = props.editingEvent.notes ?? '';
    form.evaluateProposals = false;
  } else {
    form.kind = 'travel';
    form.title = '';
    form.startDate = props.defaultDate;
    form.endDate = '';
    form.severity = 'moderate';
    form.notes = '';
    form.evaluateProposals = true;
  }
}

watch(
  [open, () => props.editingEvent],
  ([isOpen]) => {
    if (isOpen) {
      resetForm();
    }
  },
  { immediate: true },
);

function handleClose(): void {
  open.value = false;
  emit('cancel');
}

function handleSubmit(): void {
  fieldErrors.value = {};
  const trimmedTitle = form.title.trim();
  const trimmedNotes = form.notes.trim();
  const endDateVal = form.endDate.trim();

  if (props.editingEvent) {
    const candidate: UpdateLifeEventRequest = {
      kind: form.kind,
      title: trimmedTitle,
      start_date: form.startDate,
      end_date: endDateVal ? endDateVal : null,
      severity: form.severity,
      notes: trimmedNotes ? trimmedNotes : null,
    };
    const parsed = UpdateLifeEventRequestSchema.safeParse(candidate);
    if (!parsed.success) {
      for (const issue of parsed.error.issues) {
        const key = String(issue.path[0] ?? 'title');
        fieldErrors.value[key] = issue.message;
      }
      return;
    }
    emit('update', props.editingEvent.event_id, parsed.data);
    return;
  }

  const candidate: CreateLifeEventRequest = {
    kind: form.kind,
    title: trimmedTitle,
    start_date: form.startDate,
    end_date: endDateVal ? endDateVal : null,
    severity: form.severity,
    notes: trimmedNotes ? trimmedNotes : null,
    evaluate_proposals: form.evaluateProposals,
  };
  const parsed = CreateLifeEventRequestSchema.safeParse(candidate);
  if (!parsed.success) {
    for (const issue of parsed.error.issues) {
      const key = String(issue.path[0] ?? 'title');
      fieldErrors.value[key] = issue.message;
    }
    return;
  }
  emit('create', parsed.data);
}
</script>

<template>
  <BaseModal v-model="open" :title="modalTitle" size="md" @close="emit('cancel')">
    <form id="life-event-form" class="sb-life-form" novalidate @submit.prevent="handleSubmit">
      <div v-if="serverError" class="sb-life-form__alert" role="alert">
        {{ serverError }}
      </div>

      <div class="sb-life-form__row">
        <BaseSelect
          v-model="form.kind"
          label="Category"
          :options="kindOptions"
          required
          :error="fieldErrors['kind']"
        />
        <BaseSelect
          v-model="form.severity"
          label="Impact Severity"
          :options="severityOptions"
          required
          :error="fieldErrors['severity']"
        />
      </div>

      <BaseInput
        v-model="form.title"
        label="Summary Title"
        placeholder="e.g., Red-eye flight to Denver or Left calf tightness"
        required
        :error="fieldErrors['title']"
      />

      <div class="sb-life-form__row">
        <BaseInput
          v-model="form.startDate"
          type="date"
          label="Start Date"
          mono
          required
          :error="fieldErrors['start_date']"
        />
        <BaseInput
          v-model="form.endDate"
          type="date"
          label="End Date (optional)"
          helper="Leave blank for single-day event"
          mono
          :error="fieldErrors['end_date']"
        />
      </div>

      <div class="sb-life-form__notes">
        <label for="life-event-notes" class="sb-life-form__label">Context Notes</label>
        <textarea
          id="life-event-notes"
          v-model="form.notes"
          rows="3"
          maxlength="500"
          class="sb-life-form__textarea"
          placeholder="Sleep hours, soreness location, travel timezone delta, or hydration notes..."
        />
        <p v-if="fieldErrors['notes']" class="sb-life-form__error" role="alert">
          {{ fieldErrors['notes'] }}
        </p>
      </div>

      <label v-if="!isEditing" class="sb-life-form__checkbox-row">
        <input v-model="form.evaluateProposals" type="checkbox" class="sb-life-form__checkbox" />
        <span>Re-evaluate today’s workout &amp; generate adaptive proposal if needed</span>
      </label>
    </form>

    <template #footer>
      <BaseButton variant="secondary" :disabled="submitting" @click="handleClose">
        Cancel
      </BaseButton>
      <BaseButton type="submit" form="life-event-form" variant="primary" :loading="submitting">
        {{ isEditing ? 'Save Changes' : 'Log Life Event' }}
      </BaseButton>
    </template>
  </BaseModal>
</template>

<style scoped>
.sb-life-form {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-life-form__alert {
  padding: var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
  border: 1px solid var(--signal-rest);
  font-size: var(--text-body-sm);
}

.sb-life-form__row {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-3);
}

@media (min-width: 640px) {
  .sb-life-form__row {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

.sb-life-form__notes {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-life-form__label {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-life-form__textarea {
  width: 100%;
  padding: var(--space-2-5) var(--space-3);
  border: 1px solid var(--border-control);
  border-radius: var(--radius-sm);
  background-color: var(--bg-surface);
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  line-height: 1.5;
  resize: vertical;
  transition:
    var(--transition-colors),
    box-shadow var(--duration-fast) var(--ease-standard);
}

.sb-life-form__textarea::placeholder {
  color: var(--text-muted);
}

.sb-life-form__textarea:focus-visible {
  outline: none;
  border-color: var(--border-focus);
  box-shadow: 0 0 0 3px var(--focus-ring-soft);
}

.sb-life-form__error {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--signal-rest-text);
}

.sb-life-form__checkbox-row {
  display: flex;
  align-items: center;
  gap: var(--space-2-5);
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
  cursor: pointer;
}

.sb-life-form__checkbox {
  width: 16px;
  height: 16px;
  accent-color: var(--brand-primary);
}
</style>
