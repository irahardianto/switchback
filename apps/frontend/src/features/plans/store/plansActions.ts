import type { Ref } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import type { PlansApi } from '../api';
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

export interface PlansStoreState {
  readonly plans: Ref<PlanSummary[]>;
  readonly selectedPlan: Ref<PlanDetailResponse | null>;
  readonly schedule: Ref<UnifiedScheduleResponse | null>;
  readonly planBenchmarks: Ref<Map<string, PlanBenchmarksResponse>>;
  readonly telemetryBenchmarks: Ref<TelemetryBenchmarksResponse | null>;
  readonly loading: Ref<boolean>;
  readonly mutating: Ref<boolean>;
  readonly error: Ref<string | null>;
  readonly mutationError: Ref<string | null>;
}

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

function replaceSummaryPromotingPrimary(
  plans: readonly PlanSummary[],
  summary: PlanSummary,
): PlanSummary[] {
  return plans.map((plan) => {
    if (plan.plan_id === summary.plan_id) return summary;
    if (summary.priority === 'primary' && plan.priority === 'primary') {
      return { ...plan, priority: 'supporting' };
    }
    return plan;
  });
}

async function runMutation<TResult>(
  state: PlansStoreState,
  mutate: () => Promise<TResult>,
): Promise<TResult> {
  state.mutating.value = true;
  state.mutationError.value = null;
  try {
    return await mutate();
  } catch (err: unknown) {
    state.mutationError.value = formatPlanError(err);
    throw err;
  } finally {
    state.mutating.value = false;
  }
}

/** Coordinates async training plan queries, benchmark refreshes, and mutations. */
export class PlansActionsController {
  constructor(
    private readonly plansApi: PlansApi,
    private readonly state: PlansStoreState,
  ) {}

  private async refreshPlanBenchmarks(targetPlans: readonly PlanSummary[]): Promise<void> {
    const active = targetPlans.filter((p) => p.status === 'active');
    if (active.length === 0) return;
    const results = await Promise.allSettled(
      active.map(async (plan) => ({
        planId: plan.plan_id,
        data: await this.plansApi.getPlanBenchmarks(plan.plan_id),
      })),
    );
    const nextMap = new Map(this.state.planBenchmarks.value);
    for (const res of results) {
      if (res.status === 'fulfilled') {
        nextMap.set(res.value.planId, res.value.data);
      }
    }
    this.state.planBenchmarks.value = nextMap;
  }

  async fetchAll(filters?: ListPlansFilters): Promise<void> {
    this.state.loading.value = true;
    this.state.error.value = null;
    try {
      const [plansRes, scheduleRes, telemetryOutcome] = await Promise.all([
        this.plansApi.listPlans(filters),
        this.plansApi.getSchedule(),
        this.plansApi.getTelemetryBenchmarks().catch(() => null),
      ]);
      this.state.plans.value = plansRes.items;
      this.state.schedule.value = scheduleRes;
      this.state.telemetryBenchmarks.value = telemetryOutcome;
      await this.refreshPlanBenchmarks(plansRes.items);
    } catch (err: unknown) {
      this.state.error.value = formatPlanError(err);
    } finally {
      this.state.loading.value = false;
    }
  }

  async fetchPlans(filters?: ListPlansFilters): Promise<void> {
    this.state.loading.value = true;
    this.state.error.value = null;
    try {
      const res = await this.plansApi.listPlans(filters);
      this.state.plans.value = res.items;
      await this.refreshPlanBenchmarks(res.items);
    } catch (err: unknown) {
      this.state.error.value = formatPlanError(err);
    } finally {
      this.state.loading.value = false;
    }
  }

  async fetchSchedule(params?: ScheduleQueryParams): Promise<void> {
    try {
      this.state.schedule.value = await this.plansApi.getSchedule(params);
    } catch (err: unknown) {
      this.state.error.value = formatPlanError(err);
    }
  }

  async fetchPlanDetail(planId: string): Promise<PlanDetailResponse> {
    const detail = await this.plansApi.getPlan(planId);
    this.state.selectedPlan.value = detail;
    return detail;
  }

  createPlan(payload: CreatePlanRequest): Promise<PlanDetailResponse> {
    return runMutation(this.state, async () => {
      const created = await this.plansApi.createPlan(payload);
      const summary = detailToSummary(created);
      const nextPlans =
        created.priority === 'primary'
          ? this.state.plans.value.map((p) =>
              p.priority === 'primary' ? { ...p, priority: 'supporting' as const } : p,
            )
          : [...this.state.plans.value];
      this.state.plans.value = [...nextPlans, summary];
      this.state.selectedPlan.value = created;
      await Promise.all([this.fetchSchedule(), this.refreshPlanBenchmarks([summary])]);
      return created;
    });
  }

  updatePlan(planId: string, payload: UpdatePlanRequest): Promise<PlanDetailResponse> {
    return runMutation(this.state, async () => {
      const updated = await this.plansApi.updatePlan(planId, payload);
      const summary = detailToSummary(updated);
      this.state.plans.value = replaceSummaryPromotingPrimary(this.state.plans.value, summary);
      if (this.state.selectedPlan.value?.plan_id === planId) {
        this.state.selectedPlan.value = updated;
      }
      await Promise.all([this.fetchSchedule(), this.refreshPlanBenchmarks([summary])]);
      return updated;
    });
  }

  setPlanPriority(planId: string, priority: PlanPriority): Promise<PlanDetailResponse> {
    return runMutation(this.state, async () => {
      const updated = await this.plansApi.updatePlanPriority(planId, priority);
      this.state.plans.value = replaceSummaryPromotingPrimary(
        this.state.plans.value,
        detailToSummary(updated),
      );
      await this.fetchSchedule();
      return updated;
    });
  }

  togglePausePlan(plan: PlanSummary): Promise<PlanDetailResponse> {
    return this.updatePlan(plan.plan_id, {
      status: plan.status === 'paused' ? 'active' : 'paused',
    });
  }

  deletePlan(planId: string): Promise<void> {
    return runMutation(this.state, async () => {
      await this.plansApi.deletePlan(planId);
      this.state.plans.value = this.state.plans.value.filter((p) => p.plan_id !== planId);
      if (this.state.selectedPlan.value?.plan_id === planId) {
        this.state.selectedPlan.value = null;
      }
      const nextBenchmarks = new Map(this.state.planBenchmarks.value);
      nextBenchmarks.delete(planId);
      this.state.planBenchmarks.value = nextBenchmarks;
      await this.fetchSchedule();
    });
  }

  updateSession(
    planId: string,
    sessionId: string,
    payload: UpdateSessionRequest,
  ): Promise<PlannedSession> {
    return runMutation(this.state, async () => {
      const updated = await this.plansApi.updateSession(planId, sessionId, payload);
      await this.fetchSchedule();
      return updated;
    });
  }
}
