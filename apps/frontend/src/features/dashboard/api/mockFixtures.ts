import {
  createPendingTriageProposal,
  createThresholdMoveDiff,
  createThresholdSwapDiff,
  makeProposalDiff,
  makeSessionSnapshot,
} from '@/features/proposals/api/mockFixtures';
import type {
  ActivitiesListResponse,
  ActivitySummary,
  PlanBenchmarksResponse,
  PlanSummary,
  Proposal,
  ScheduleDay,
  SyncStatusResponse,
} from '../types';

export function createInitialPlans(): PlanSummary[] {
  return [
    {
      plan_id: 'plan-hm-2027',
      title: 'Spring Half Marathon — Sub 1:45',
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
      weekly_target_load: 320,
      progress_pct: 28.0,
      adherence_pct: 88.0,
      current_phase: 'Base Build · Week 4',
      notes: 'Focus on threshold durability without spikes >1.3 ACWR',
    },
    {
      plan_id: 'plan-strength-ongoing',
      title: 'Core & Hip Durability',
      kind: 'ongoing',
      priority: 'supporting',
      status: 'active',
      sports: ['strength'],
      start_date: '2026-11-01',
      target_date: null,
      goal_metric: null,
      weekly_target_hours: 1.5,
      weekly_target_load: 60,
      progress_pct: 64.0,
      adherence_pct: 92.0,
      current_phase: 'Ongoing Maintenance',
      notes: 'Single-leg stability and posterior chain support.',
    },
    {
      plan_id: 'plan-bike-base',
      title: 'Aerobic Gravel Base',
      kind: 'ongoing',
      priority: 'supporting',
      status: 'active',
      sports: ['cycling'],
      start_date: '2026-11-15',
      target_date: null,
      goal_metric: {
        metric_type: 'ftp_watts',
        distance_label: 'FTP',
        target_value: 280,
        unit: 'W',
      },
      weekly_target_hours: 2.5,
      weekly_target_load: 95,
      progress_pct: 52.0,
      adherence_pct: 84.0,
      current_phase: 'Zone 2 Volume',
      notes: 'Low-impact cross-training endurance.',
    },
  ];
}

export function createInitialScheduleDays(): ScheduleDay[] {
  return [
    {
      date: '2026-12-31',
      readiness_score: 52,
      daily_budget_load: 60.0,
      planned_load: 78.0,
      completed_load: 0.0,
      has_conflict: true,
      conflict_reason:
        'Two hard sessions stacked across Primary and Supporting plans while readiness is caution (52).',
      sessions: [
        {
          session_id: 'sess-045',
          plan_id: 'plan-hm-2027',
          plan_title: 'Spring Half Marathon — Sub 1:45',
          plan_priority: 'primary',
          sport: 'running',
          title: 'Threshold Intervals 3x10m',
          intensity: 'threshold',
          planned_duration_min: 55,
          planned_load: 62.0,
          status: 'scheduled',
          description: '15m Z2 warmup, 3x10m @ 4:40–4:48/km (2m jog), 10m cooldown',
          matched_activity_id: null,
        },
        {
          session_id: 'sess-str-19',
          plan_id: 'plan-strength-ongoing',
          plan_title: 'Core & Hip Durability',
          plan_priority: 'supporting',
          sport: 'strength',
          title: 'Single-Leg Strength & Hip Mobility',
          intensity: 'strength',
          planned_duration_min: 35,
          planned_load: 16.0,
          status: 'scheduled',
          description: 'Split squats, RDL, banded hip abduction, calf raises',
          matched_activity_id: null,
        },
      ],
      completed_activities: [],
    },
    {
      date: '2027-01-01',
      readiness_score: null,
      daily_budget_load: 55.0,
      planned_load: 28.0,
      completed_load: 0.0,
      has_conflict: false,
      conflict_reason: null,
      sessions: [
        {
          session_id: 'sess-047',
          plan_id: 'plan-hm-2027',
          plan_title: 'Spring Half Marathon — Sub 1:45',
          plan_priority: 'primary',
          sport: 'running',
          title: 'Easy Shakeout 40m',
          intensity: 'easy',
          planned_duration_min: 40,
          planned_load: 28.0,
          status: 'scheduled',
          description: 'Conversational aerobic Zone 2 effort',
          matched_activity_id: null,
        },
      ],
      completed_activities: [],
    },
  ];
}

export function createInitialProposals(): Proposal[] {
  return [
    createPendingTriageProposal({
      title: "Swap today's threshold run for Easy Zone 2",
      rationale:
        'Moving Threshold Intervals to Saturday protects your Primary Half Marathon plan while trimming Supporting strength volume to recovery mobility.',
      affectedPlanIds: ['plan-hm-2027', 'plan-strength-ongoing'],
      diffs: [
        createThresholdSwapDiff(),
        createThresholdMoveDiff(),
        makeProposalDiff({
          id: 'diff-3',
          op: 'scale_load',
          planId: 'plan-strength-ongoing',
          priority: 'supporting',
          sessionId: 'sess-str-19',
          before: makeSessionSnapshot(
            '2026-12-31',
            'Single-Leg Strength & Hip Mobility',
            'strength',
            35,
            16.0,
          ),
          after: makeSessionSnapshot(
            '2026-12-31',
            'Gentle Hip Mobility (Trimmed)',
            'recovery',
            20,
            6.0,
          ),
        }),
      ],
    }),
  ];
}

function makeActivity(
  overrides: Partial<ActivitySummary> &
    Pick<
      ActivitySummary,
      | 'activity_id'
      | 'sport'
      | 'sub_sport'
      | 'name'
      | 'start_time'
      | 'local_date'
      | 'duration_sec'
      | 'moving_time_sec'
      | 'calories'
      | 'training_load'
      | 'training_load_method'
      | 'matched_plan_id'
      | 'matched_session_id'
    >,
): ActivitySummary {
  return {
    source: 'garmin_personal_api',
    distance_m: null,
    elevation_gain_m: null,
    avg_hr_bpm: null,
    max_hr_bpm: null,
    avg_power_watts: null,
    normalized_power_watts: null,
    avg_pace_sec_per_km: null,
    avg_cadence: null,
    strength_volume_kg: null,
    has_streams: true,
    ...overrides,
  };
}

const INITIAL_ACTIVITY_ITEMS: readonly ActivitySummary[] = [
  makeActivity({
    activity_id: '17823400123',
    sport: 'running',
    sub_sport: 'trail_running',
    name: 'Morning Table Mesa Threshold',
    start_time: '2026-12-29T13:30:00Z',
    local_date: '2026-12-29',
    duration_sec: 3120,
    moving_time_sec: 3085,
    distance_m: 10420.0,
    elevation_gain_m: 142.0,
    avg_hr_bpm: 158,
    max_hr_bpm: 177,
    avg_power_watts: 312,
    normalized_power_watts: 321,
    avg_pace_sec_per_km: 299.4,
    avg_cadence: 176,
    calories: 684,
    training_load: 68.5,
    training_load_method: 'hr_trimp',
    matched_plan_id: 'plan-hm-2027',
    matched_session_id: 'sess-042',
  }),
  makeActivity({
    activity_id: '17823400119',
    sport: 'cycling',
    sub_sport: 'gravel_cycling',
    name: 'Lefthand Canyon Gravel Tempo',
    start_time: '2026-12-27T15:10:00Z',
    local_date: '2026-12-27',
    duration_sec: 5400,
    moving_time_sec: 5310,
    distance_m: 44800.0,
    elevation_gain_m: 785.0,
    avg_hr_bpm: 147,
    max_hr_bpm: 171,
    avg_power_watts: 224,
    normalized_power_watts: 242,
    avg_cadence: 88,
    calories: 1210,
    training_load: 94.0,
    training_load_method: 'power_tss',
    matched_plan_id: 'plan-gravel-2027',
    matched_session_id: 'sess-039',
  }),
  makeActivity({
    activity_id: '17823400115',
    sport: 'swimming',
    sub_sport: 'lap_swimming',
    name: 'CSS 200m Repeats (25m Pool)',
    start_time: '2026-12-26T13:00:00Z',
    local_date: '2026-12-26',
    duration_sec: 2700,
    moving_time_sec: 2340,
    distance_m: 2600.0,
    elevation_gain_m: 0,
    avg_hr_bpm: 139,
    max_hr_bpm: 162,
    avg_pace_sec_per_km: 1060,
    avg_cadence: 31,
    calories: 510,
    training_load: 48.2,
    training_load_method: 'hr_trimp',
    matched_plan_id: 'plan-tri-2027',
    matched_session_id: 'sess-037',
  }),
  makeActivity({
    activity_id: '17823400110',
    sport: 'strength',
    sub_sport: 'strength_training',
    name: 'Posterior Chain & Single-Leg Stability',
    start_time: '2026-12-25T17:30:00Z',
    local_date: '2026-12-25',
    duration_sec: 2880,
    moving_time_sec: 2400,
    avg_hr_bpm: 114,
    max_hr_bpm: 141,
    calories: 320,
    training_load: 34.0,
    training_load_method: 'session_rpe',
    strength_volume_kg: 4860,
    matched_plan_id: 'plan-durability',
    matched_session_id: 'sess-035',
    has_streams: false,
  }),
  makeActivity({
    activity_id: '17823400105',
    source: 'fit_upload',
    sport: 'cycling',
    sub_sport: 'indoor_cycling',
    name: 'Over-Under Threshold Trainer 3x12',
    start_time: '2026-12-23T13:15:00Z',
    local_date: '2026-12-23',
    duration_sec: 3900,
    moving_time_sec: 3900,
    distance_m: 38400.0,
    elevation_gain_m: 0,
    avg_hr_bpm: 154,
    max_hr_bpm: 176,
    avg_power_watts: 248,
    normalized_power_watts: 262,
    avg_cadence: 92,
    calories: 960,
    training_load: 84.5,
    training_load_method: 'power_tss',
    matched_plan_id: 'plan-gravel-2027',
    matched_session_id: 'sess-033',
  }),
];

export function createInitialActivities(): ActivitiesListResponse {
  return {
    items: INITIAL_ACTIVITY_ITEMS.map((item) => ({ ...item })),
    next_cursor: null,
    has_more: false,
    total_count: 10,
  };
}

export function createInitialSyncStatus(): SyncStatusResponse {
  return {
    is_running: false,
    provider: 'garmin_personal_api',
    provider_mode: 'mock',
    provider_connected: true,
    last_job: {
      job_id: '5b07c8be-32a2-4be4-9d5f-710c2d96cb01',
      trigger: 'cron_morning',
      status: 'completed',
      started_at: '2026-12-31T11:00:00Z',
      completed_at: '2026-12-31T11:00:02Z',
      duration_ms: 2040,
      activities_upserted: 1,
      wellness_days_upserted: 1,
      proposals_created: 1,
    },
    last_successful_sync_at: '2026-12-31T11:00:02Z',
    last_synced_date: '2026-12-31',
    next_morning_sync_at: '2027-01-01T11:00:00Z',
    next_evening_sync_at: '2027-01-01T03:00:00Z',
    timezone: 'America/Denver',
  };
}

export function createMockPlanBenchmarks(planId: string): PlanBenchmarksResponse {
  if (planId === 'plan-bike-base') {
    return {
      plan_id: planId,
      kind: 'ongoing',
      computed_at: '2026-12-31T08:10:03Z',
      goal_metric: {
        metric_type: 'ftp_watts',
        distance_label: 'FTP',
        target_value: 280,
        unit: 'W',
      },
      current_projection: 268,
      delta_to_goal: -12,
      on_track: true,
      benchmarks: [
        { label: 'Est. FTP', value: 268, unit: 'W', trend_30d: 8 },
        { label: 'Power / Weight', value: 3.7, unit: 'W/kg', trend_30d: 0.14 },
      ],
    };
  }
  return {
    plan_id: planId,
    kind: 'date_bound',
    computed_at: '2026-12-31T08:10:03Z',
    goal_metric: {
      metric_type: 'race_time_sec',
      distance_label: 'Half Marathon',
      target_value: 6300,
      unit: 'sec',
    },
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
