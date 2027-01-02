import { ApiProblemError } from '@/lib/apiClient';
import {
  CreatePlanRequestSchema,
  UpdatePlanPriorityRequestSchema,
  UpdatePlanRequestSchema,
  UpdateSessionRequestSchema,
} from '../types';
import type {
  CreatePlanRequest,
  ListPlansFilters,
  PlanBenchmarksResponse,
  PlanDetailResponse,
  PlannedSession,
  PlanPriority,
  PlansListResponse,
  PlanSummary,
  ScheduleDay,
  ScheduleQueryParams,
  ScheduleSession,
  TelemetryBenchmarksResponse,
  UnifiedScheduleResponse,
  UpdatePlanRequest,
  UpdateSessionRequest,
} from '../types';
import type { PlansApi } from './index';
import {
  createInitialPlans,
  createInitialTelemetryBenchmarks,
  createMockPlanBenchmarks,
  DAILY_READINESS,
  WEEK_DATES,
} from './mockFixtures';

function toSummary(plan: PlanDetailResponse): PlanSummary {
  const { sessions: _sessions, ...summary } = plan;
  return { ...summary, sports: [...summary.sports] };
}

function cloneDetail(plan: PlanDetailResponse): PlanDetailResponse {
  return {
    ...plan,
    sports: [...plan.sports],
    goal_metric: plan.goal_metric ? { ...plan.goal_metric } : null,
    sessions: plan.sessions.map((session) => ({ ...session })),
  };
}

function notFound(path: string, message: string): ApiProblemError {
  return new ApiProblemError({
    status: 404,
    problemType: 'urn:switchback:problem:not-found',
    title: 'Not Found',
    detail: message,
    instance: path,
    correlationId: 'mock-plans-not-found',
  });
}

function compareByPriorityAndStart(a: PlanDetailResponse, b: PlanDetailResponse): number {
  if (a.priority !== b.priority) {
    return a.priority === 'primary' ? -1 : 1;
  }
  return a.start_date.localeCompare(b.start_date);
}

function matchesPlanFilters(plan: PlanDetailResponse, filters?: ListPlansFilters): boolean {
  if (filters?.status && plan.status !== filters.status) return false;
  if (filters?.kind && plan.kind !== filters.kind) return false;
  return true;
}

function compareScheduleSessions(a: ScheduleSession, b: ScheduleSession): number {
  if (a.plan_priority !== b.plan_priority) {
    return a.plan_priority === 'primary' ? -1 : 1;
  }
  return a.session_id.localeCompare(b.session_id);
}

function collectSessionsForDate(
  activePlans: readonly PlanDetailResponse[],
  date: string,
): ScheduleSession[] {
  const sessions: ScheduleSession[] = activePlans.flatMap((plan) =>
    plan.sessions
      .filter((session) => session.date === date)
      .map((session) => ({
        session_id: session.session_id,
        plan_id: plan.plan_id,
        plan_title: plan.title,
        plan_priority: plan.priority,
        sport: session.sport,
        title: session.title,
        intensity: session.intensity,
        planned_duration_min: session.planned_duration_min,
        planned_load: session.planned_load,
        status: session.status,
        description: session.description ?? null,
        matched_activity_id: session.matched_activity_id ?? null,
      })),
  );
  return sessions.sort(compareScheduleSessions);
}

function resolveConflictReason(
  sessionCount: number,
  plannedLoad: number,
  meta: { score: number; budget: number },
): string | null {
  const hasHighIntensityStack = sessionCount >= 2 && plannedLoad > meta.budget && meta.score < 65;
  if (hasHighIntensityStack) {
    return `Stacked Primary & Supporting load (${Math.round(plannedLoad)} TSS) exceeds caution recovery budget (${meta.budget} TSS) at readiness ${meta.score}.`;
  }
  if (plannedLoad > meta.budget * 1.15) {
    return `Combined planned load (${Math.round(plannedLoad)} TSS) exceeds daily budget (${meta.budget} TSS).`;
  }
  return null;
}

function buildScheduleDay(activePlans: readonly PlanDetailResponse[], date: string): ScheduleDay {
  const meta = DAILY_READINESS.get(date) ?? { score: 75, budget: 75 };
  const sessions = collectSessionsForDate(activePlans, date);
  const plannedLoad = sessions
    .filter((s) => s.status !== 'skipped' && s.status !== 'rest')
    .reduce((sum, s) => sum + s.planned_load, 0);
  const completedLoad = sessions
    .filter((s) => s.status === 'completed')
    .reduce((sum, s) => sum + s.planned_load, 0);
  const conflictReason = resolveConflictReason(sessions.length, plannedLoad, meta);

  return {
    date,
    readiness_score: meta.score,
    daily_budget_load: meta.budget,
    planned_load: Number(plannedLoad.toFixed(1)),
    completed_load: Number(completedLoad.toFixed(1)),
    has_conflict: conflictReason !== null,
    conflict_reason: conflictReason,
    sessions,
    completed_activities: [],
  };
}

function buildSchedule(
  plans: readonly PlanDetailResponse[],
  params?: ScheduleQueryParams,
): UnifiedScheduleResponse {
  const activePlans = plans.filter((p) => p.status === 'active');
  const days = WEEK_DATES.map((date) => buildScheduleDay(activePlans, date));
  const sum = (pick: (day: ScheduleDay) => number): number =>
    Number(days.reduce((acc, day) => acc + pick(day), 0).toFixed(1));

  return {
    start_date: params?.start_date ?? WEEK_DATES[0],
    end_date: params?.end_date ?? WEEK_DATES[6],
    weekly_budget_load: sum((d) => d.daily_budget_load),
    weekly_planned_load: sum((d) => d.planned_load),
    weekly_completed_load: sum((d) => d.completed_load),
    days,
  };
}

function demoteCompetingPrimaries(
  plans: readonly PlanDetailResponse[],
  exceptPlanId: string | null,
  now: string,
): PlanDetailResponse[] {
  return plans.map((plan) =>
    plan.plan_id !== exceptPlanId && plan.priority === 'primary'
      ? { ...plan, priority: 'supporting', updated_at: now }
      : plan,
  );
}

function applyPlanPatch(
  existing: PlanDetailResponse,
  validated: UpdatePlanRequest,
  now: string,
): PlanDetailResponse {
  const next: PlanDetailResponse = { ...existing, updated_at: now };
  if (validated.title !== undefined) next.title = validated.title;
  if (validated.priority !== undefined) next.priority = validated.priority;
  if (validated.status !== undefined) next.status = validated.status;
  if (validated.target_date !== undefined) next.target_date = validated.target_date;
  if (validated.goal_metric !== undefined) next.goal_metric = validated.goal_metric;
  if (validated.weekly_target_hours !== undefined) {
    next.weekly_target_hours = validated.weekly_target_hours;
  }
  if (validated.weekly_target_load !== undefined) {
    next.weekly_target_load = validated.weekly_target_load;
  }
  if (validated.notes !== undefined) next.notes = validated.notes;
  return next;
}

function applySessionPatch(
  existing: PlannedSession,
  validated: UpdateSessionRequest,
): PlannedSession {
  const next: PlannedSession = { ...existing };
  if (validated.date !== undefined) next.date = validated.date;
  if (validated.title !== undefined) next.title = validated.title;
  if (validated.intensity !== undefined) next.intensity = validated.intensity;
  if (validated.planned_duration_min !== undefined) {
    next.planned_duration_min = validated.planned_duration_min;
  }
  if (validated.planned_load !== undefined) next.planned_load = validated.planned_load;
  if (validated.status !== undefined) next.status = validated.status;
  if (validated.description !== undefined) next.description = validated.description;
  return next;
}

class MockPlansApi implements PlansApi {
  private plans: PlanDetailResponse[] = createInitialPlans();
  private readonly telemetryBenchmarks = createInitialTelemetryBenchmarks();
  private nextSeq = 100;

  listPlans(filters?: ListPlansFilters): Promise<PlansListResponse> {
    const items = this.plans
      .filter((plan) => matchesPlanFilters(plan, filters))
      .sort(compareByPriorityAndStart)
      .map(toSummary);
    return Promise.resolve({ items });
  }

  getSchedule(params?: ScheduleQueryParams): Promise<UnifiedScheduleResponse> {
    return Promise.resolve(buildSchedule(this.plans, params));
  }

  getPlan(planId: string): Promise<PlanDetailResponse> {
    const found = this.plans.find((p) => p.plan_id === planId);
    if (!found) {
      return Promise.reject(notFound(`/api/v1/plans/${planId}`, `Plan ${planId} not found.`));
    }
    return Promise.resolve(cloneDetail(found));
  }

  createPlan(payload: CreatePlanRequest): Promise<PlanDetailResponse> {
    const validated = CreatePlanRequestSchema.parse(payload);
    this.nextSeq += 1;
    const now = new Date().toISOString();
    const newPlanId = `plan-custom-${this.nextSeq}`;

    if (validated.priority === 'primary') {
      this.plans = demoteCompetingPrimaries(this.plans, null, now);
    }

    const created: PlanDetailResponse = {
      plan_id: newPlanId,
      title: validated.title,
      kind: validated.kind,
      priority: validated.priority,
      status: 'active',
      sports: [...validated.sports],
      start_date: validated.start_date,
      target_date: validated.target_date,
      goal_metric: validated.goal_metric ? { ...validated.goal_metric } : null,
      weekly_target_hours: validated.weekly_target_hours,
      weekly_target_load: validated.weekly_target_load,
      progress_pct: 0,
      adherence_pct: 100,
      current_phase: validated.kind === 'ongoing' ? 'Ongoing Baseline' : 'Base Build · Week 1',
      notes: validated.notes ?? null,
      sessions: [
        {
          session_id: `sess-new-${this.nextSeq}`,
          plan_id: newPlanId,
          date: WEEK_DATES[4],
          sport: validated.sports[0] ?? 'running',
          title: `${validated.title} · Foundation Session`,
          intensity: 'easy',
          planned_duration_min: 45,
          planned_load: Math.round(validated.weekly_target_load / 5),
          status: 'scheduled',
          description: 'Initial aerobic calibration session.',
          matched_activity_id: null,
        },
      ],
      created_at: now,
      updated_at: now,
    };

    this.plans = [...this.plans, created];
    return Promise.resolve(cloneDetail(created));
  }

  updatePlan(planId: string, payload: UpdatePlanRequest): Promise<PlanDetailResponse> {
    const validated = UpdatePlanRequestSchema.parse(payload);
    const existing = this.plans.find((p) => p.plan_id === planId);
    if (!existing) {
      return Promise.reject(notFound(`/api/v1/plans/${planId}`, `Plan ${planId} not found.`));
    }
    const now = new Date().toISOString();
    if (validated.priority === 'primary') {
      this.plans = demoteCompetingPrimaries(this.plans, planId, now);
    }
    const updated = applyPlanPatch(existing, validated, now);
    this.plans = this.plans.map((p) => (p.plan_id === planId ? updated : p));
    return Promise.resolve(cloneDetail(updated));
  }

  updatePlanPriority(planId: string, priority: PlanPriority): Promise<PlanDetailResponse> {
    const validated = UpdatePlanPriorityRequestSchema.parse({ priority });
    const target = this.plans.find((p) => p.plan_id === planId);
    if (!target) {
      return Promise.reject(
        notFound(`/api/v1/plans/${planId}/priority`, `Plan ${planId} not found.`),
      );
    }
    const now = new Date().toISOString();
    const base =
      validated.priority === 'primary'
        ? demoteCompetingPrimaries(this.plans, planId, now)
        : this.plans;
    const updated: PlanDetailResponse = {
      ...target,
      priority: validated.priority,
      updated_at: now,
    };
    this.plans = base.map((p) => (p.plan_id === planId ? updated : p));
    return Promise.resolve(cloneDetail(updated));
  }

  deletePlan(planId: string): Promise<void> {
    if (!this.plans.some((p) => p.plan_id === planId)) {
      return Promise.reject(notFound(`/api/v1/plans/${planId}`, `Plan ${planId} not found.`));
    }
    this.plans = this.plans.filter((p) => p.plan_id !== planId);
    return Promise.resolve();
  }

  getPlanBenchmarks(planId: string): Promise<PlanBenchmarksResponse> {
    const plan = this.plans.find((p) => p.plan_id === planId);
    if (!plan) {
      return Promise.reject(
        notFound(`/api/v1/plans/${planId}/benchmarks`, `Plan ${planId} not found.`),
      );
    }
    return Promise.resolve(createMockPlanBenchmarks(plan));
  }

  updateSession(
    planId: string,
    sessionId: string,
    payload: UpdateSessionRequest,
  ): Promise<PlannedSession> {
    const validated = UpdateSessionRequestSchema.parse(payload);
    const path = `/api/v1/plans/${planId}/sessions/${sessionId}`;
    const plan = this.plans.find((p) => p.plan_id === planId);
    if (!plan) return Promise.reject(notFound(path, `Plan ${planId} not found.`));

    const existingSession = plan.sessions.find((s) => s.session_id === sessionId);
    if (!existingSession) return Promise.reject(notFound(path, `Session ${sessionId} not found.`));

    const nextSession = applySessionPatch(existingSession, validated);
    const now = new Date().toISOString();
    this.plans = this.plans.map((p) =>
      p.plan_id === planId
        ? {
            ...p,
            updated_at: now,
            sessions: p.sessions.map((s) => (s.session_id === sessionId ? nextSession : s)),
          }
        : p,
    );
    return Promise.resolve({ ...nextSession });
  }

  getTelemetryBenchmarks(): Promise<TelemetryBenchmarksResponse> {
    return Promise.resolve(structuredClone(this.telemetryBenchmarks));
  }
}

/**
 * Creates a deterministic seeded `PlansApi` double for `VITE_API_MODE=mock` and Vitest tests.
 * Seeds parallel Primary ("Sub-1:45 Half Marathon") and Supporting ("Zone 2 Aerobic Base & Strength") plans.
 */
export function createMockPlansApi(): PlansApi {
  return new MockPlansApi();
}
