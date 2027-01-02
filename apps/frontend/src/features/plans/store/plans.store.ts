import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { ApiProblemError } from '@/lib/apiClient';
import { PLANS_API_KEY } from '../api';
import type {
  CreatePlanRequest,
  ListPlansFilters,
  PlanBenchmarksResponse,
  PlanDetailResponse,
  PlannedSession,
  PlanPriority,
  PlanSummary,
  ScheduleQueryParams,
  TelemetryBenchmarksResponse,
  UnifiedScheduleResponse,
  UpdatePlanRequest,
  UpdateSessionRequest,
} from '../types';

function formatPlanError(err: unknown): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return 'Unable to load training plans. Please try again.';
}

function detailToSummary(detail: PlanDetailResponse): PlanSummary {
  const { sessions: _sessions, ...summary } = detail;
  return summary;
}

/** Pinia Setup Store managing parallel training plans, unified weekly schedule, and benchmarks. */
export const usePlansStore = defineStore('plans', () => {
  const api = inject(PLANS_API_KEY);
  if (!api) {
    throw new Error(
      '[PlansStore] PLANS_API_KEY not provided — call app.provide(PLANS_API_KEY, ...) before accessing store.',
    );
  }
  const plansApi = api;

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
  const pausedPlans = computed(() => plans.value.filter((p) => p.status !== 'active'));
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

  async function refreshPlanBenchmarks(targetPlans: readonly PlanSummary[]): Promise<void> {
    const active = targetPlans.filter((p) => p.status === 'active');
    if (active.length === 0) {
      return;
    }
    const results = await Promise.allSettled(
      active.map(async (plan) => ({
        planId: plan.plan_id,
        data: await plansApi.getPlanBenchmarks(plan.plan_id),
      })),
    );
    const nextMap = new Map(planBenchmarks.value);
    for (const res of results) {
      if (res.status === 'fulfilled') {
        nextMap.set(res.value.planId, res.value.data);
      }
    }
    planBenchmarks.value = nextMap;
  }

  async function fetchAll(filters?: ListPlansFilters): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      const [plansRes, scheduleRes, telemetryOutcome] = await Promise.all([
        plansApi.listPlans(filters),
        plansApi.getSchedule(),
        plansApi.getTelemetryBenchmarks().catch(() => null),
      ]);
      plans.value = plansRes.items;
      schedule.value = scheduleRes;
      telemetryBenchmarks.value = telemetryOutcome;
      await refreshPlanBenchmarks(plansRes.items);
    } catch (err: unknown) {
      error.value = formatPlanError(err);
    } finally {
      loading.value = false;
    }
  }

  async function fetchPlans(filters?: ListPlansFilters): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      const res = await plansApi.listPlans(filters);
      plans.value = res.items;
      await refreshPlanBenchmarks(res.items);
    } catch (err: unknown) {
      error.value = formatPlanError(err);
    } finally {
      loading.value = false;
    }
  }

  async function fetchSchedule(params?: ScheduleQueryParams): Promise<void> {
    try {
      schedule.value = await plansApi.getSchedule(params);
    } catch (err: unknown) {
      error.value = formatPlanError(err);
    }
  }

  async function fetchPlanDetail(planId: string): Promise<PlanDetailResponse> {
    const detail = await plansApi.getPlan(planId);
    selectedPlan.value = detail;
    return detail;
  }

  async function createPlan(payload: CreatePlanRequest): Promise<PlanDetailResponse> {
    mutating.value = true;
    mutationError.value = null;
    try {
      const created = await plansApi.createPlan(payload);
      const summary = detailToSummary(created);
      const nextPlans =
        created.priority === 'primary'
          ? plans.value.map((p) =>
              p.priority === 'primary' ? { ...p, priority: 'supporting' as const } : p,
            )
          : [...plans.value];
      plans.value = [...nextPlans, summary];
      selectedPlan.value = created;
      await Promise.all([fetchSchedule(), refreshPlanBenchmarks([summary])]);
      return created;
    } catch (err: unknown) {
      mutationError.value = formatPlanError(err);
      throw err;
    } finally {
      mutating.value = false;
    }
  }

  async function updatePlan(
    planId: string,
    payload: UpdatePlanRequest,
  ): Promise<PlanDetailResponse> {
    mutating.value = true;
    mutationError.value = null;
    try {
      const updated = await plansApi.updatePlan(planId, payload);
      const summary = detailToSummary(updated);
      plans.value = plans.value.map((p) => {
        if (p.plan_id === planId) {
          return summary;
        }
        if (updated.priority === 'primary' && p.priority === 'primary') {
          return { ...p, priority: 'supporting' };
        }
        return p;
      });
      if (selectedPlan.value?.plan_id === planId) {
        selectedPlan.value = updated;
      }
      await Promise.all([fetchSchedule(), refreshPlanBenchmarks([summary])]);
      return updated;
    } catch (err: unknown) {
      mutationError.value = formatPlanError(err);
      throw err;
    } finally {
      mutating.value = false;
    }
  }

  async function setPlanPriority(
    planId: string,
    priority: PlanPriority,
  ): Promise<PlanDetailResponse> {
    mutating.value = true;
    mutationError.value = null;
    try {
      const updated = await plansApi.updatePlanPriority(planId, priority);
      const summary = detailToSummary(updated);
      plans.value = plans.value.map((p) => {
        if (p.plan_id === planId) {
          return summary;
        }
        if (priority === 'primary' && p.priority === 'primary') {
          return { ...p, priority: 'supporting' };
        }
        return p;
      });
      await fetchSchedule();
      return updated;
    } catch (err: unknown) {
      mutationError.value = formatPlanError(err);
      throw err;
    } finally {
      mutating.value = false;
    }
  }

  async function togglePausePlan(plan: PlanSummary): Promise<PlanDetailResponse> {
    const nextStatus = plan.status === 'paused' ? 'active' : 'paused';
    return updatePlan(plan.plan_id, { status: nextStatus });
  }

  async function deletePlan(planId: string): Promise<void> {
    mutating.value = true;
    mutationError.value = null;
    try {
      await plansApi.deletePlan(planId);
      plans.value = plans.value.filter((p) => p.plan_id !== planId);
      if (selectedPlan.value?.plan_id === planId) {
        selectedPlan.value = null;
      }
      const nextBenchmarks = new Map(planBenchmarks.value);
      nextBenchmarks.delete(planId);
      planBenchmarks.value = nextBenchmarks;
      await fetchSchedule();
    } catch (err: unknown) {
      mutationError.value = formatPlanError(err);
      throw err;
    } finally {
      mutating.value = false;
    }
  }

  async function updateSession(
    planId: string,
    sessionId: string,
    payload: UpdateSessionRequest,
  ): Promise<PlannedSession> {
    mutating.value = true;
    mutationError.value = null;
    try {
      const updated = await plansApi.updateSession(planId, sessionId, payload);
      await fetchSchedule();
      return updated;
    } catch (err: unknown) {
      mutationError.value = formatPlanError(err);
      throw err;
    } finally {
      mutating.value = false;
    }
  }

  function getBenchmarksForPlan(planId: string): PlanBenchmarksResponse | undefined {
    return planBenchmarks.value.get(planId);
  }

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
    fetchAll,
    fetchPlans,
    fetchSchedule,
    fetchPlanDetail,
    createPlan,
    updatePlan,
    setPlanPriority,
    togglePausePlan,
    deletePlan,
    updateSession,
    getBenchmarksForPlan,
  };
});
