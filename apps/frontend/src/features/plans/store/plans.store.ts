import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { PLANS_API_KEY } from '../api';
import type {
  CreatePlanRequest,
  ListPlansFilters,
  PlanBenchmarksResponse,
  PlanDetailResponse,
  PlanPriority,
  PlanSummary,
  ScheduleQueryParams,
  TelemetryBenchmarksResponse,
  UnifiedScheduleResponse,
  UpdatePlanRequest,
  UpdateSessionRequest,
} from '../types';
import { PlansActionsController } from './plansActions';

/** Pinia Setup Store managing parallel training plans, unified weekly schedule, and benchmarks. */
export const usePlansStore = defineStore('plans', () => {
  const api = inject(PLANS_API_KEY);
  if (!api) {
    throw new Error(
      '[PlansStore] PLANS_API_KEY not provided — call app.provide(PLANS_API_KEY, ...) before accessing store.',
    );
  }

  const plans = ref<PlanSummary[]>([]);
  const selectedPlan = ref<PlanDetailResponse | null>(null);
  const schedule = ref<UnifiedScheduleResponse | null>(null);
  const planBenchmarks = ref<Map<string, PlanBenchmarksResponse>>(new Map());
  const telemetryBenchmarks = ref<TelemetryBenchmarksResponse | null>(null);
  const loading = ref(false);
  const mutating = ref(false);
  const error = ref<string | null>(null);
  const mutationError = ref<string | null>(null);

  const activePlans = computed(() => plans.value.filter((p) => p.status === 'active'));
  const pausedPlans = computed(() => plans.value.filter((p) => p.status === 'paused'));
  const primaryPlan = computed(
    () => plans.value.find((p) => p.priority === 'primary' && p.status === 'active') ?? null,
  );
  const supportingPlans = computed(() =>
    plans.value.filter((p) => p.priority === 'supporting' && p.status === 'active'),
  );

  const weeklyBudgetLoad = computed(() => schedule.value?.weekly_budget_load ?? 0);
  const weeklyPlannedLoad = computed(() => schedule.value?.weekly_planned_load ?? 0);
  const weeklyCompletedLoad = computed(() => schedule.value?.weekly_completed_load ?? 0);
  const conflictDaysCount = computed(
    () => schedule.value?.days.filter((day) => day.has_conflict).length ?? 0,
  );

  const getBenchmarksForPlan = (planId: string): PlanBenchmarksResponse | undefined =>
    planBenchmarks.value.get(planId);

  const actions = new PlansActionsController(api, {
    plans,
    selectedPlan,
    schedule,
    planBenchmarks,
    telemetryBenchmarks,
    loading,
    mutating,
    error,
    mutationError,
  });

  return {
    plans,
    selectedPlan,
    schedule,
    planBenchmarks,
    telemetryBenchmarks,
    loading,
    mutating,
    error,
    mutationError,
    activePlans,
    pausedPlans,
    primaryPlan,
    supportingPlans,
    weeklyBudgetLoad,
    weeklyPlannedLoad,
    weeklyCompletedLoad,
    conflictDaysCount,
    fetchAll: (filters?: ListPlansFilters) => actions.fetchAll(filters),
    fetchPlans: (filters?: ListPlansFilters) => actions.fetchPlans(filters),
    fetchSchedule: (params?: ScheduleQueryParams) => actions.fetchSchedule(params),
    fetchPlanDetail: (planId: string) => actions.fetchPlanDetail(planId),
    createPlan: (payload: CreatePlanRequest) => actions.createPlan(payload),
    updatePlan: (planId: string, payload: UpdatePlanRequest) => actions.updatePlan(planId, payload),
    setPlanPriority: (planId: string, priority: PlanPriority) =>
      actions.setPlanPriority(planId, priority),
    togglePausePlan: (plan: PlanSummary) => actions.togglePausePlan(plan),
    deletePlan: (planId: string) => actions.deletePlan(planId),
    updateSession: (planId: string, sessionId: string, payload: UpdateSessionRequest) =>
      actions.updateSession(planId, sessionId, payload),
    getBenchmarksForPlan,
  };
});
