import type {
  PlanBenchmarksResponse,
  PlanDetailResponse,
  PlannedSession,
  TelemetryBenchmarksResponse,
} from '../types';

export const MOCK_NOW = '2026-12-31T08:10:03Z';

export const WEEK_DATES = [
  '2026-12-28',
  '2026-12-29',
  '2026-12-30',
  '2026-12-31',
  '2027-01-01',
  '2027-01-02',
  '2027-01-03',
] as const;

export const DAILY_READINESS: ReadonlyMap<string, { score: number; budget: number }> = new Map([
  ['2026-12-28', { score: 81, budget: 85 }],
  ['2026-12-29', { score: 78, budget: 80 }],
  ['2026-12-30', { score: 72, budget: 75 }],
  ['2026-12-31', { score: 52, budget: 60 }],
  ['2027-01-01', { score: 61, budget: 65 }],
  ['2027-01-02', { score: 74, budget: 80 }],
  ['2027-01-03', { score: 79, budget: 110 }],
]);

function makeSession(
  input: Omit<PlannedSession, 'matched_activity_id'> & { matched_activity_id?: string | null },
): PlannedSession {
  return { matched_activity_id: null, ...input };
}

function createHalfMarathonSessions(): PlannedSession[] {
  return [
    makeSession({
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
    }),
    makeSession({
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
    }),
    makeSession({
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
    }),
    makeSession({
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
    }),
    makeSession({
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
    }),
    makeSession({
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
    }),
  ];
}

function createStrengthAndBaseSessions(): PlannedSession[] {
  return [
    makeSession({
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
    }),
    makeSession({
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
    }),
    makeSession({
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
    }),
    makeSession({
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
    }),
  ];
}

export function createInitialPlans(): PlanDetailResponse[] {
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
      sessions: createHalfMarathonSessions(),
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
      sessions: createStrengthAndBaseSessions(),
    },
  ];
}

export function createInitialTelemetryBenchmarks(): TelemetryBenchmarksResponse {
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

export function createMockPlanBenchmarks(plan: PlanDetailResponse): PlanBenchmarksResponse {
  if (plan.plan_id === 'plan-hm-2027') {
    return {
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
    };
  }
  return {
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
  };
}
