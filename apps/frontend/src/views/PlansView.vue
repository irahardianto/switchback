<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { storeToRefs } from 'pinia';
import { AlertCircle, MessageSquare, Plus, RefreshCw } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseButton, BaseCard, BaseEmptyState, BaseModal, SkeletonLoader } from '@/components/ui';
import { useAuth } from '@/composables/useAuth';
import { useToast } from '@/composables/useToast';
import {
  BenchmarkProjectionStrip,
  PlanCard,
  PlanFormModal,
  UnifiedScheduleGrid,
  usePlansStore,
} from '@/features/plans';
import type { CreatePlanRequest, PlanSummary, UpdatePlanRequest } from '@/features/plans';

const router = useRouter();
const toast = useToast();
const { user } = useAuth();
const plansStore = usePlansStore();
const { plans, schedule, telemetryBenchmarks, loading, mutating, error, mutationError } =
  storeToRefs(plansStore);

const formModalOpen = ref(false);
const editingPlan = ref<PlanSummary | null>(null);
const deleteTarget = ref<PlanSummary | null>(null);

const deleteModalOpen = computed({
  get: () => deleteTarget.value !== null,
  set: (val: boolean) => {
    if (!val) {
      deleteTarget.value = null;
    }
  },
});

const orderedPlans = computed(() =>
  [...plans.value].sort((a, b) => {
    if (a.status !== b.status) {
      if (a.status === 'active') return -1;
      if (b.status === 'active') return 1;
    }
    if (a.priority !== b.priority) {
      return a.priority === 'primary' ? -1 : 1;
    }
    return a.start_date.localeCompare(b.start_date);
  }),
);

function openCreateModal(): void {
  editingPlan.value = null;
  formModalOpen.value = true;
}

function openEditModal(plan: PlanSummary): void {
  editingPlan.value = plan;
  formModalOpen.value = true;
}

function requestDeletePlan(plan: PlanSummary): void {
  deleteTarget.value = plan;
}

async function handleCreatePlan(payload: CreatePlanRequest): Promise<void> {
  try {
    const created = await plansStore.createPlan(payload);
    formModalOpen.value = false;
    toast.success('Training plan created', `${created.title} is now active on your schedule.`);
  } catch {
    toast.error('Failed to create plan', mutationError.value ?? 'Please check your inputs.');
  }
}

async function handleEditPlan(planId: string, payload: UpdatePlanRequest): Promise<void> {
  try {
    const updated = await plansStore.updatePlan(planId, payload);
    formModalOpen.value = false;
    editingPlan.value = null;
    toast.success('Plan updated', `${updated.title} changes saved.`);
  } catch {
    toast.error('Failed to update plan', mutationError.value ?? 'Please try again.');
  }
}

async function handlePromotePlan(plan: PlanSummary): Promise<void> {
  try {
    await plansStore.setPlanPriority(plan.plan_id, 'primary');
    toast.success('Primary plan updated', `${plan.title} is now protected first.`);
  } catch {
    toast.error('Failed to promote plan', mutationError.value ?? 'Please try again.');
  }
}

async function handleTogglePause(plan: PlanSummary): Promise<void> {
  const wasPaused = plan.status === 'paused';
  try {
    await plansStore.togglePausePlan(plan);
    toast.info(
      wasPaused ? 'Plan resumed' : 'Plan paused',
      `${plan.title} ${wasPaused ? 'returned to' : 'removed from'} the active schedule.`,
    );
  } catch {
    toast.error('Failed to update plan status', mutationError.value ?? 'Please try again.');
  }
}

async function confirmDeletePlan(): Promise<void> {
  const target = deleteTarget.value;
  if (!target) return;
  try {
    await plansStore.deletePlan(target.plan_id);
    deleteTarget.value = null;
    toast.info('Plan deleted', `${target.title} has been removed.`);
  } catch {
    toast.error('Failed to delete plan', mutationError.value ?? 'Please try again.');
  }
}

async function askCoachToBuildPlan(): Promise<void> {
  await router.push({
    path: '/coach',
    query: { context: 'plans', prompt: 'Help me build a new training plan' },
  });
}

onMounted(async () => {
  await plansStore.fetchAll();
});
</script>

<template>
  <AppShell title="Training Plans">
    <div class="sb-plans-view">
      <header class="sb-plans-view__header">
        <div>
          <h1 class="sb-plans-view__title">Training Plans</h1>
          <p class="sb-plans-view__subtitle">
            Parallel date-bound race goals and ongoing aerobic plans sharing one recovery budget.
          </p>
        </div>

        <div class="sb-plans-view__actions">
          <BaseButton variant="ghost" size="md" @click="askCoachToBuildPlan">
            <template #leading>
              <MessageSquare :size="16" aria-hidden="true" />
            </template>
            Ask Coach to Build Plan
          </BaseButton>

          <BaseButton variant="primary" size="md" @click="openCreateModal">
            <template #leading>
              <Plus :size="16" aria-hidden="true" />
            </template>
            New Plan
          </BaseButton>
        </div>
      </header>

      <!-- Loading State -->
      <template v-if="loading && plans.length === 0">
        <div class="sb-plans-grid" aria-label="Loading training plans">
          <SkeletonLoader variant="card" label="Loading primary plan" />
          <SkeletonLoader variant="card" label="Loading supporting plan" />
        </div>
        <SkeletonLoader variant="chart" height="260px" label="Loading weekly unified schedule" />
        <SkeletonLoader variant="card" label="Loading multi-sport benchmarks" />
      </template>

      <!-- Error State -->
      <BaseCard v-else-if="error && plans.length === 0" accent="rest">
        <div class="sb-plans-error" role="alert">
          <div class="sb-plans-error__copy">
            <AlertCircle :size="18" class="sb-plans-error__icon" aria-hidden="true" />
            <div>
              <h2 class="sb-plans-error__heading">Unable to load training plans</h2>
              <p class="sb-plans-error__detail">{{ error }}</p>
            </div>
          </div>
          <BaseButton variant="secondary" size="sm" @click="plansStore.fetchAll()">
            <template #leading>
              <RefreshCw :size="14" aria-hidden="true" />
            </template>
            Retry
          </BaseButton>
        </div>
      </BaseCard>

      <!-- Empty State -->
      <BaseCard v-else-if="plans.length === 0">
        <BaseEmptyState
          title="No training plans configured"
          description="Create a Primary date-bound goal plan or an Ongoing aerobic base plan so Switchback can balance your weekly recovery budget."
        >
          <template #action>
            <BaseButton variant="primary" size="md" @click="openCreateModal">
              Create First Plan
            </BaseButton>
            <BaseButton variant="secondary" size="md" @click="askCoachToBuildPlan">
              Design with AI Coach
            </BaseButton>
          </template>
        </BaseEmptyState>
      </BaseCard>

      <!-- Loaded Content -->
      <template v-else>
        <section aria-labelledby="active-plans-heading" class="sb-plans-section">
          <h2 id="active-plans-heading" class="sb-sr-only">Active and Paused Plans</h2>
          <div class="sb-plans-grid">
            <PlanCard
              v-for="plan in orderedPlans"
              :key="plan.plan_id"
              :plan="plan"
              :benchmarks="plansStore.getBenchmarksForPlan(plan.plan_id)"
              :busy="mutating"
              @edit="openEditModal"
              @delete="requestDeletePlan"
              @promote="handlePromotePlan"
              @toggle-pause="handleTogglePause"
            />
          </div>
        </section>

        <UnifiedScheduleGrid v-if="schedule" :schedule="schedule" />

        <BenchmarkProjectionStrip
          v-if="telemetryBenchmarks"
          :benchmarks="telemetryBenchmarks"
          :units="user?.units ?? 'metric'"
        />
      </template>

      <PlanFormModal
        v-model="formModalOpen"
        :plan="editingPlan"
        :saving="mutating"
        :server-error="mutationError"
        @save-create="handleCreatePlan"
        @save-edit="handleEditPlan"
        @cancel="editingPlan = null"
      />

      <BaseModal v-model="deleteModalOpen" title="Delete Training Plan" size="sm">
        <p class="sb-delete-copy">
          Are you sure you want to delete
          <strong>{{ deleteTarget?.title }}</strong>
          ? Scheduled sessions for this plan will be removed from the unified weekly budget.
        </p>

        <template #footer>
          <BaseButton variant="secondary" :disabled="mutating" @click="deleteTarget = null">
            Cancel
          </BaseButton>
          <BaseButton variant="danger" :loading="mutating" @click="confirmDeletePlan">
            Delete Plan
          </BaseButton>
        </template>
      </BaseModal>
    </div>
  </AppShell>
</template>

<style scoped>
.sb-plans-view {
  display: flex;
  flex-direction: column;
  gap: var(--space-6);
}

@media (min-width: 1024px) {
  .sb-plans-view {
    gap: var(--space-8);
  }
}

.sb-plans-view__header {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--space-4);
}

.sb-plans-view__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  line-height: 1.2;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.sb-plans-view__subtitle {
  margin: var(--space-1) 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-plans-view__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-plans-section {
  display: flex;
  flex-direction: column;
}

.sb-plans-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

@media (min-width: 1024px) {
  .sb-plans-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-5);
  }
}

.sb-plans-error {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.sb-plans-error__copy {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2-5);
}

.sb-plans-error__icon {
  color: var(--signal-rest);
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-plans-error__heading {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-plans-error__detail {
  margin: var(--space-1) 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-delete-copy {
  margin: 0;
  font-size: var(--text-body);
  line-height: 1.55;
  color: var(--text-secondary);
}

.sb-sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}
</style>
