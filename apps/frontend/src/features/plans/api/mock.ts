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

const MOCK_NOW = '2026-12-31T08:10:03Z';
const WEEK_DATES = [
  '2026-12-28',
  '2026-12-29',
  '2026-12-30',
  '2026-12-31',
  '2027-01-01',
  '2027-01-02',
  '2027-01-03',
] as const;

const DAILY_READINESS: ReadonlyMap<string, { score: number; budget: number }> = new Map([
  ['2026-12-28', { score: 81, budget: 85 }],
  ['2026-12-29', { score: 78, budget: 80 }],
  ['2026-12-30', { score: 72, budget: 75 }],
  ['2026-12-31', { score: 52, budget: 60 }],
  ['2027-01-01', { score: 61, budget: 65 }],
  ['2027-01-02', { score: 74, budget: 80 }],
  ['2027-01-03', { score: 79, budget: 110 }],
]);

function createInitialPlans(): PlanDetailResponse[] {
  return [
    {
      plan_id: 'plan-hm-2027',
      title: 'Sub-1:45 Half Marathon',
      kind: 'date_bound',
      priority: 'primary',
      status: 'active',
      sports: ['running'],
      start_date: '2026-12-01',
      target_date: '2027-04-18',
      goal_metric: {
        metric_type: 'race_time_sec',
        distance_label: 'Half Marathon',
        target_value: 6300,
        unit: 'sec',
      },
      weekly_target_hours: 6.0,
      weekly_target_load: 320.0,
      progress_pct: 28.0,
      adherence_pct: 88.0,
      current_phase: 'Base Build · Week 4',
      notes: 'Protect key threshold and Sunday long-run quality; cap ACWR below 1.30.',
      created_at: '2026-12-01T00:00:00Z',
      updated_at: MOCK_NOW,
      sessions: [
        {
          session_id: 'sess-041',
          plan_id: 'plan-hm-2027',
          date: '2026-12-28',
          sport: 'running',
          title: 'Easy Aerobic Run 45m',
          intensity: 'easy',
          planned_duration_min: 45,
          planned_load: 38.0,
          status: 'completed',
          description: 'Z2 aerobic cadence focus (172–176 spm), nasal breathing.',
          matched_activity_id: '17823400118',
        },
        {
          session_id: 'sess-042',
          plan_id: 'plan-hm-2027',
          date: '2026-12-29',
          sport: 'running',
          title: 'Table Mesa Threshold Cruise',
          intensity: 'threshold',
          planned_duration_min: 52,
          planned_load: 68.5,
          status: 'completed',
          description: '15m Z2 warmup, 20m continuous @ 4:45/km, 17m cooldown.',
          matched_activity_id: '17823400123',
        },
        {
          session_id: 'sess-043',
          plan_id: 'plan-hm-2027',
          date: '2026-12-30',
          sport: 'running',
          title: 'Recovery Shakeout 35m',
          intensity: 'recovery',
          planned_duration_min: 35,
          planned_load: 24.0,
          status: 'completed',
          description: 'Flat gravel path, keep HR < 134 bpm.',
          matched_activity_id: '17823400129',
        },
        {
          session_id: 'sess-045',
          plan_id: 'plan-hm-2027',
          date: '2026-12-31',
          sport: 'running',
          title: 'Threshold Intervals 3x10m',
          intensity: 'threshold',
          planned_duration_min: 55,
          planned_load: 62.0,
          status: 'scheduled',
          description: '15m Z2 warmup, 3x10m @ 4:40–4:48/km (2m jog), 10m cooldown.',
          matched_activity_id: null,
        },
        {
          session_id: 'sess-047',
          plan_id: 'plan-hm-2027',
          date: '2027-01-01',
          sport: 'running',
          title: 'Easy Shakeout 40m',
          intensity: 'easy',
          planned_duration_min: 40,
          planned_load: 28.0,
          status: 'scheduled',
          description: 'Steady Zone 2 aerobic flush.',
          matched_activity_id: null,
        },
        {
          session_id: 'sess-049',
          plan_id: 'plan-hm-2027',
          date: '2027-01-03',
          sport: 'running',
          title: 'Progressive Long Run 95m',
          intensity: 'moderate',
          planned_duration_min: 95,
          planned_load: 98.0,
          status: 'scheduled',
          description: '75m Z2 steady + final 20m at half-marathon effort.',
          matched_activity_id: null,
        },
      ],
    },
    {
      plan_id: 'plan-z2-strength',
      title: 'Zone 2 Aerobic Base & Strength',
      kind: 'ongoing',
      priority: 'supporting',
      status: 'active',
      sports: ['cycling', 'strength'],
      start_date: '2026-11-15',
      target_date: null,
      goal_metric: {
        metric_type: 'weekly_zone2_min',
        distance_label: 'Weekly Z2 Aerobic',
        target_value: 180,
        unit: 'min',
      },
      weekly_target_hours: 4.5,
      weekly_target_load: 150.0,
      progress_pct: 74.0,
      adherence_pct: 92.0,
      current_phase: 'Ongoing Maintenance',
      notes:
        'Low-impact cross-training and posterior-chain durability; trims automatically under fatigue.',
      created_at: '2026-11-15T00:00:00Z',
      updated_at: MOCK_NOW,
      sessions: [
        {
          session_id: 'sess-201',
          plan_id: 'plan-z2-strength',
          date: '2026-12-28',
          sport: 'strength',
          title: 'Single-Leg Strength & Hip Stability',
          intensity: 'strength',
          planned_duration_min: 40,
          planned_load: 24.0,
          status: 'completed',
          description: 'Bulgarian split squats, RDL hinge, calf raises (3x8 controlled).',
          matched_activity_id: '17823400119',
        },
        {
          session_id: 'sess-202',
          plan_id: 'plan-z2-strength',
          date: '2026-12-30',
          sport: 'cycling',
          title: 'Indoor Endurance Spin Z2',
          intensity: 'easy',
          planned_duration_min: 60,
          planned_load: 58.0,
          status: 'completed',
          description: 'Steady 185–200 W cadence 88–92 rpm.',
          matched_activity_id: '17823400131',
        },
        {
          session_id: 'sess-203',
          plan_id: 'plan-z2-strength',
          date: '2026-12-31',
          sport: 'strength',
          title: 'Core & Posterior Durability',
          intensity: 'strength',
          planned_duration_min: 45,
          planned_load: 22.0,
          status: 'scheduled',
          description: 'Copenhagen planks, glute bridges, thoracic mobility.',
          matched_activity_id: null,
        },
        {
          session_id: 'sess-204',
          plan_id: 'plan-z2-strength',
          date: '2027-01-02',
          sport: 'cycling',
          title: 'Aerobic Base Ride 75m',
          intensity: 'easy',
          planned_duration_min: 75,
          planned_load: 64.0,
          status: 'scheduled',
          description: 'Keep power inside 65–74% FTP; smooth pedal stroke.',
          matched_activity_id: null,
        },
      ],
    },
  ];
}

function createInitialTelemetryBenchmarks(): TelemetryBenchmarksResponse {
  return {
    computed_at: MOCK_NOW,
    running: {
      vdot: 48.6,
      source_method: 'recent_best_effort_plus_ctl',
      predictions: [
        {
          distance_label: '5K',
          distance_m: 5000,
          projected_time_sec: 1248,
          pace_sec_per_km: 249.6,
        },
        {
          distance_label: '10K',
          distance_m: 10000,
          projected_time_sec: 2592,
          pace_sec_per_km: 259.2,
        },
        {
          distance_label: 'Half Marathon',
          distance_m: 21097,
          projected_time_sec: 5740,
          pace_sec_per_km: 272.1,
        },
        {
          distance_label: 'Marathon',
          distance_m: 42195,
          projected_time_sec: 12010,
          pace_sec_per_km: 284.6,
        },
      ],
    },
    cycling: {
      estimated_ftp_watts: 268,
      w_per_kg: 3.7,
      power_curve: [
        { duration_sec: 5, label: '5s', watts: 910, w_per_kg: 12.57 },
        { duration_sec: 60, label: '1m', watts: 430, w_per_kg: 5.94 },
        { duration_sec: 300, label: '5m', watts: 322, w_per_kg: 4.45 },
        { duration_sec: 1200, label: '20m', watts: 282, w_per_kg: 3.9 },
        { duration_sec: 3600, label: '60m', watts: 254, w_per_kg: 3.51 },
      ],
    },
    swimming: {
      critical_swim_speed_sec_per_100m: 106,
      projected_400m_sec: 416,
      projected_1500m_sec: 1625,
      projected_1900m_sec: 2070,
    },
    general_health: {
      vo2_max_latest: 53.2,
      vo2_max_delta_30d: 0.9,
      zone2_weekly_minutes: 184,
      hrv_stability_index: 0.82,
    },
  };
}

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

function buildSchedule(
  plans: readonly PlanDetailResponse[],
  params?: ScheduleQueryParams,
): UnifiedScheduleResponse {
  const startDate = params?.start_date ?? WEEK_DATES[0];
  const endDate = params?.end_date ?? WEEK_DATES[6];

  const activePlans = plans.filter((p) => p.status === 'active');
  const days: ScheduleDay[] = WEEK_DATES.map((date) => {
    const meta = DAILY_READINESS.get(date) ?? { score: 75, budget: 75 };
    const sessions: ScheduleSession[] = [];

    for (const plan of activePlans) {
      for (const session of plan.sessions) {
        if (session.date === date) {
          sessions.push({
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
          });
        }
      }
    }

    sessions.sort((a, b) => {
      if (a.plan_priority !== b.plan_priority) {
        return a.plan_priority === 'primary' ? -1 : 1;
      }
      return a.session_id.localeCompare(b.session_id);
    });

    const plannedLoad = sessions
      .filter((s) => s.status !== 'skipped' && s.status !== 'rest')
      .reduce((sum, s) => sum + s.planned_load, 0);
    const completedLoad = sessions
      .filter((s) => s.status === 'completed')
      .reduce((sum, s) => sum + s.planned_load, 0);

    const hasHighIntensityStack =
      sessions.length >= 2 && plannedLoad > meta.budget && meta.score < 65;
    const exceedsBudget = plannedLoad > meta.budget * 1.15;
    const hasConflict = hasHighIntensityStack || exceedsBudget;

    let conflictReason: string | null = null;
    if (hasHighIntensityStack) {
      conflictReason = `Stacked Primary & Supporting load (${Math.round(plannedLoad)} TSS) exceeds caution recovery budget (${meta.budget} TSS) at readiness ${meta.score}.`;
    } else if (exceedsBudget) {
      conflictReason = `Combined planned load (${Math.round(plannedLoad)} TSS) exceeds daily budget (${meta.budget} TSS).`;
    }

    return {
      date,
      readiness_score: meta.score,
      daily_budget_load: meta.budget,
      planned_load: Number(plannedLoad.toFixed(1)),
      completed_load: Number(completedLoad.toFixed(1)),
      has_conflict: hasConflict,
      conflict_reason: conflictReason,
      sessions,
      completed_activities: [],
    };
  });

  const weeklyBudget = days.reduce((sum, d) => sum + d.daily_budget_load, 0);
  const weeklyPlanned = days.reduce((sum, d) => sum + d.planned_load, 0);
  const weeklyCompleted = days.reduce((sum, d) => sum + d.completed_load, 0);

  return {
    start_date: startDate,
    end_date: endDate,
    weekly_budget_load: Number(weeklyBudget.toFixed(1)),
    weekly_planned_load: Number(weeklyPlanned.toFixed(1)),
    weekly_completed_load: Number(weeklyCompleted.toFixed(1)),
    days,
  };
}

/**
 * Creates a deterministic seeded `PlansApi` double for `VITE_API_MODE=mock` and Vitest tests.
 * Seeds parallel Primary ("Sub-1:45 Half Marathon") and Supporting ("Zone 2 Aerobic Base & Strength") plans.
 */
export function createMockPlansApi(): PlansApi {
  let plans = createInitialPlans();
  const telemetryBenchmarks = createInitialTelemetryBenchmarks();
  let nextSeq = 100;

  return {
    listPlans(filters?: ListPlansFilters): Promise<PlansListResponse> {
      const items = plans
        .filter((plan) => {
          if (filters?.status && plan.status !== filters.status) return false;
          if (filters?.kind && plan.kind !== filters.kind) return false;
          return true;
        })
        .sort((a, b) => {
          if (a.priority !== b.priority) {
            return a.priority === 'primary' ? -1 : 1;
          }
          return a.start_date.localeCompare(b.start_date);
        })
        .map(toSummary);

      return Promise.resolve({ items });
    },

    getSchedule(params?: ScheduleQueryParams): Promise<UnifiedScheduleResponse> {
      return Promise.resolve(buildSchedule(plans, params));
    },

    getPlan(planId: string): Promise<PlanDetailResponse> {
      const found = plans.find((p) => p.plan_id === planId);
      if (!found) {
        return Promise.reject(notFound(`/api/v1/plans/${planId}`, `Plan ${planId} not found.`));
      }
      return Promise.resolve(cloneDetail(found));
    },

    createPlan(payload: CreatePlanRequest): Promise<PlanDetailResponse> {
      const validated = CreatePlanRequestSchema.parse(payload);
      nextSeq += 1;
      const now = new Date().toISOString();
      const newPlanId = `plan-custom-${nextSeq}`;

      if (validated.priority === 'primary') {
        plans = plans.map((p) =>
          p.priority === 'primary' ? { ...p, priority: 'supporting', updated_at: now } : p,
        );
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
            session_id: `sess-new-${nextSeq}`,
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

      plans = [...plans, created];
      return Promise.resolve(cloneDetail(created));
    },

    updatePlan(planId: string, payload: UpdatePlanRequest): Promise<PlanDetailResponse> {
      const validated = UpdatePlanRequestSchema.parse(payload);
      const index = plans.findIndex((p) => p.plan_id === planId);
      if (index === -1) {
        return Promise.reject(notFound(`/api/v1/plans/${planId}`, `Plan ${planId} not found.`));
      }
      const existing = plans[index];
      if (!existing) {
        return Promise.reject(notFound(`/api/v1/plans/${planId}`, `Plan ${planId} not found.`));
      }

      const now = new Date().toISOString();
      if (validated.priority === 'primary') {
        plans = plans.map((p) =>
          p.plan_id !== planId && p.priority === 'primary'
            ? { ...p, priority: 'supporting', updated_at: now }
            : p,
        );
      }

      const updated: PlanDetailResponse = {
        ...existing,
        ...(validated.title !== undefined ? { title: validated.title } : {}),
        ...(validated.priority !== undefined ? { priority: validated.priority } : {}),
        ...(validated.status !== undefined ? { status: validated.status } : {}),
        ...(validated.target_date !== undefined ? { target_date: validated.target_date } : {}),
        ...(validated.goal_metric !== undefined ? { goal_metric: validated.goal_metric } : {}),
        ...(validated.weekly_target_hours !== undefined
          ? { weekly_target_hours: validated.weekly_target_hours }
          : {}),
        ...(validated.weekly_target_load !== undefined
          ? { weekly_target_load: validated.weekly_target_load }
          : {}),
        ...(validated.notes !== undefined ? { notes: validated.notes } : {}),
        updated_at: now,
      };

      plans = plans.map((p) => (p.plan_id === planId ? updated : p));
      return Promise.resolve(cloneDetail(updated));
    },

    updatePlanPriority(planId: string, priority: PlanPriority): Promise<PlanDetailResponse> {
      const validated = UpdatePlanPriorityRequestSchema.parse({ priority });
      const target = plans.find((p) => p.plan_id === planId);
      if (!target) {
        return Promise.reject(
          notFound(`/api/v1/plans/${planId}/priority`, `Plan ${planId} not found.`),
        );
      }
      const now = new Date().toISOString();
      plans = plans.map((p) => {
        if (p.plan_id === planId) {
          return { ...p, priority: validated.priority, updated_at: now };
        }
        if (validated.priority === 'primary' && p.priority === 'primary') {
          return { ...p, priority: 'supporting', updated_at: now };
        }
        return p;
      });
      const updated = plans.find((p) => p.plan_id === planId);
      if (!updated) {
        return Promise.reject(notFound(`/api/v1/plans/${planId}`, `Plan ${planId} not found.`));
      }
      return Promise.resolve(cloneDetail(updated));
    },

    deletePlan(planId: string): Promise<void> {
      const exists = plans.some((p) => p.plan_id === planId);
      if (!exists) {
        return Promise.reject(notFound(`/api/v1/plans/${planId}`, `Plan ${planId} not found.`));
      }
      plans = plans.filter((p) => p.plan_id !== planId);
      return Promise.resolve();
    },

    getPlanBenchmarks(planId: string): Promise<PlanBenchmarksResponse> {
      const plan = plans.find((p) => p.plan_id === planId);
      if (!plan) {
        return Promise.reject(
          notFound(`/api/v1/plans/${planId}/benchmarks`, `Plan ${planId} not found.`),
        );
      }
      if (plan.plan_id === 'plan-hm-2027') {
        return Promise.resolve({
          plan_id: plan.plan_id,
          kind: plan.kind,
          computed_at: MOCK_NOW,
          goal_metric: plan.goal_metric,
          current_projection: 5740,
          delta_to_goal: -560,
          on_track: true,
          benchmarks: [
            { label: '5K Projection', value: 1248, unit: 'sec', trend_30d: -18 },
            { label: 'HM Projection', value: 5740, unit: 'sec', trend_30d: -85 },
            { label: 'Running VDOT', value: 48.6, unit: 'vdot', trend_30d: 1.2 },
          ],
        });
      }
      return Promise.resolve({
        plan_id: plan.plan_id,
        kind: plan.kind,
        computed_at: MOCK_NOW,
        goal_metric: plan.goal_metric,
        current_projection: 184,
        delta_to_goal: 4,
        on_track: true,
        benchmarks: [
          { label: 'Weekly Zone 2', value: 184, unit: 'min', trend_30d: 22 },
          { label: 'Est. Cycling FTP', value: 268, unit: 'W', trend_30d: 8 },
          { label: 'HRV Stability', value: 0.82, unit: 'idx', trend_30d: 0.04 },
        ],
      });
    },

    updateSession(
      planId: string,
      sessionId: string,
      payload: UpdateSessionRequest,
    ): Promise<PlannedSession> {
      const validated = UpdateSessionRequestSchema.parse(payload);
      const plan = plans.find((p) => p.plan_id === planId);
      if (!plan) {
        return Promise.reject(
          notFound(`/api/v1/plans/${planId}/sessions/${sessionId}`, `Plan ${planId} not found.`),
        );
      }
      const existingSession = plan.sessions.find((s) => s.session_id === sessionId);
      if (!existingSession) {
        return Promise.reject(
          notFound(
            `/api/v1/plans/${planId}/sessions/${sessionId}`,
            `Session ${sessionId} not found.`,
          ),
        );
      }

      const nextSession: PlannedSession = {
        ...existingSession,
        ...(validated.date !== undefined ? { date: validated.date } : {}),
        ...(validated.title !== undefined ? { title: validated.title } : {}),
        ...(validated.intensity !== undefined ? { intensity: validated.intensity } : {}),
        ...(validated.planned_duration_min !== undefined
          ? { planned_duration_min: validated.planned_duration_min }
          : {}),
        ...(validated.planned_load !== undefined ? { planned_load: validated.planned_load } : {}),
        ...(validated.status !== undefined ? { status: validated.status } : {}),
        ...(validated.description !== undefined ? { description: validated.description } : {}),
      };

      const now = new Date().toISOString();
      plans = plans.map((p) =>
        p.plan_id === planId
          ? {
              ...p,
              updated_at: now,
              sessions: p.sessions.map((s) => (s.session_id === sessionId ? nextSession : s)),
            }
          : p,
      );

      return Promise.resolve({ ...nextSession });
    },

    getTelemetryBenchmarks(): Promise<TelemetryBenchmarksResponse> {
      return Promise.resolve(structuredClone(telemetryBenchmarks));
    },
  };
}
