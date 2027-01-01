import { ApiProblemError } from '@/lib/apiClient';
import { createMockReadinessApi } from '@/features/readiness/api/mock';
import type {
  AcceptProposalResponse,
  ActivitiesListResponse,
  EscalateProposalResponse,
  PlanBenchmarksResponse,
  PlansListResponse,
  PlanSummary,
  Proposal,
  ProposalsListResponse,
  ScheduleDay,
  SyncJobResponse,
  SyncStatusResponse,
  TriggerSyncRequest,
  UnifiedScheduleResponse,
} from '../types';
import type { DashboardApi } from './index';

function createInitialPlans(): PlanSummary[] {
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

function createInitialScheduleDays(): ScheduleDay[] {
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

function createInitialProposals(): Proposal[] {
  return [
    {
      proposal_id: 'prop-001',
      status: 'pending',
      trigger: 'sync',
      severity: 'caution',
      title: "Swap today's threshold run for Easy Zone 2",
      situational_brief:
        'Overnight HRV dropped -19.2% below your 30-day baseline (47.2 vs 58.4 ms), sleep was 5.3h (4.6h 7-day debt), and ACWR reached 1.42 after yesterday’s red-eye flight.',
      rationale:
        'Moving Threshold Intervals to Saturday protects your Primary Half Marathon plan while trimming Supporting strength volume to recovery mobility.',
      recommended_action: 'downgrade_today',
      decision_layer: 'jev',
      risk_scores: {
        overtraining_risk: 0.78,
        missed_key_session: 0.12,
        schedule_conflict: 0.22,
        confidence: 0.86,
      },
      affected_plan_ids: ['plan-hm-2027', 'plan-strength-ongoing'],
      diffs: [
        {
          diff_id: 'diff-1',
          operation: 'modify_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: 'sess-045',
          before: {
            date: '2026-12-31',
            title: 'Threshold Intervals 3x10m',
            intensity: 'threshold',
            planned_duration_min: 55,
            planned_load: 62.0,
          },
          after: {
            date: '2026-12-31',
            title: 'Easy Aerobic Zone 2',
            intensity: 'easy',
            planned_duration_min: 35,
            planned_load: 26.0,
          },
        },
        {
          diff_id: 'diff-2',
          operation: 'move_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: 'sess-047',
          before: {
            date: '2027-01-01',
            title: 'Easy Shakeout 40m',
            intensity: 'easy',
            planned_duration_min: 40,
            planned_load: 28.0,
          },
          after: {
            date: '2027-01-02',
            title: 'Threshold Intervals 3x10m',
            intensity: 'threshold',
            planned_duration_min: 55,
            planned_load: 62.0,
          },
        },
        {
          diff_id: 'diff-3',
          operation: 'scale_load',
          plan_id: 'plan-strength-ongoing',
          plan_priority: 'supporting',
          session_id: 'sess-str-19',
          before: {
            date: '2026-12-31',
            title: 'Single-Leg Strength & Hip Mobility',
            intensity: 'strength',
            planned_duration_min: 35,
            planned_load: 16.0,
          },
          after: {
            date: '2026-12-31',
            title: 'Gentle Hip Mobility (Trimmed)',
            intensity: 'recovery',
            planned_duration_min: 20,
            planned_load: 6.0,
          },
        },
      ],
      escalated_conversation_id: null,
      decision_note: null,
      decided_at: null,
      expires_at: '2027-01-01T10:59:59Z',
      created_at: '2026-12-31T08:10:03Z',
      updated_at: '2026-12-31T08:10:03Z',
    },
  ];
}

function createInitialActivities(): ActivitiesListResponse {
  return {
    items: [
      {
        activity_id: '17823400123',
        source: 'garmin_personal_api',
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
        strength_volume_kg: null,
        matched_plan_id: 'plan-hm-2027',
        matched_session_id: 'sess-042',
        has_streams: true,
      },
      {
        activity_id: '17823400119',
        source: 'garmin_personal_api',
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
        avg_pace_sec_per_km: null,
        avg_cadence: 88,
        calories: 1210,
        training_load: 94.0,
        training_load_method: 'power_tss',
        strength_volume_kg: null,
        matched_plan_id: 'plan-gravel-2027',
        matched_session_id: 'sess-039',
        has_streams: true,
      },
      {
        activity_id: '17823400115',
        source: 'garmin_personal_api',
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
        avg_power_watts: null,
        normalized_power_watts: null,
        avg_pace_sec_per_km: 1060,
        avg_cadence: 31,
        calories: 510,
        training_load: 48.2,
        training_load_method: 'hr_trimp',
        strength_volume_kg: null,
        matched_plan_id: 'plan-tri-2027',
        matched_session_id: 'sess-037',
        has_streams: true,
      },
      {
        activity_id: '17823400110',
        source: 'garmin_personal_api',
        sport: 'strength',
        sub_sport: 'strength_training',
        name: 'Posterior Chain & Single-Leg Stability',
        start_time: '2026-12-25T17:30:00Z',
        local_date: '2026-12-25',
        duration_sec: 2880,
        moving_time_sec: 2400,
        distance_m: null,
        elevation_gain_m: null,
        avg_hr_bpm: 114,
        max_hr_bpm: 141,
        avg_power_watts: null,
        normalized_power_watts: null,
        avg_pace_sec_per_km: null,
        avg_cadence: null,
        calories: 320,
        training_load: 34.0,
        training_load_method: 'session_rpe',
        strength_volume_kg: 4860,
        matched_plan_id: 'plan-durability',
        matched_session_id: 'sess-035',
        has_streams: false,
      },
      {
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
        avg_pace_sec_per_km: null,
        avg_cadence: 92,
        calories: 960,
        training_load: 84.5,
        training_load_method: 'power_tss',
        strength_volume_kg: null,
        matched_plan_id: 'plan-gravel-2027',
        matched_session_id: 'sess-033',
        has_streams: true,
      },
    ],
    next_cursor: null,
    has_more: false,
    total_count: 10,
  };
}

/**
 * Creates a deterministic seeded `DashboardApi` double for `VITE_API_MODE=mock` and Vitest specs.
 */
export function createMockDashboardApi(): DashboardApi {
  const readinessMock = createMockReadinessApi();
  const plans = createInitialPlans();
  let scheduleDays = createInitialScheduleDays();
  let proposals = createInitialProposals();
  const activities = createInitialActivities();

  let syncStatus: SyncStatusResponse = {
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

  return {
    getReadinessOverview(date?: string) {
      return readinessMock.getOverview(date);
    },

    getReadinessTrends(days = 42) {
      return readinessMock.getTrends(days);
    },

    getWellness(params) {
      return readinessMock.getWellness(params);
    },

    getSchedule(): Promise<UnifiedScheduleResponse> {
      return Promise.resolve({
        start_date: '2026-12-28',
        end_date: '2027-01-03',
        weekly_budget_load: 420.0,
        weekly_planned_load: 395.0,
        weekly_completed_load: 212.5,
        days: scheduleDays.map((day) => ({
          ...day,
          sessions: day.sessions.map((s) => ({ ...s })),
          completed_activities: [...day.completed_activities],
        })),
      });
    },

    listActivePlans(): Promise<PlansListResponse> {
      return Promise.resolve({
        items: plans.map((p) => ({ ...p, sports: [...p.sports] })),
      });
    },

    getPlanBenchmarks(planId: string): Promise<PlanBenchmarksResponse> {
      if (planId === 'plan-bike-base') {
        return Promise.resolve({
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
        });
      }
      return Promise.resolve({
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
      });
    },

    listPendingProposals(): Promise<ProposalsListResponse> {
      const pending = proposals.filter((p) => p.status === 'pending' || p.status === 'escalated');
      return Promise.resolve({
        items: pending.map((p) => ({ ...p, diffs: [...p.diffs] })),
        next_cursor: null,
        has_more: false,
        total_count: pending.length,
      });
    },

    acceptProposal(proposalId: string, note?: string): Promise<AcceptProposalResponse> {
      const target = proposals.find((p) => p.proposal_id === proposalId);
      if (!target) {
        return Promise.reject(
          new ApiProblemError({
            status: 404,
            problemType: 'urn:switchback:problem:not-found',
            title: 'Not Found',
            detail: `Proposal ${proposalId} not found.`,
            instance: `/api/v1/proposals/${proposalId}/accept`,
            correlationId: 'mock-proposal-404',
          }),
        );
      }
      const now = new Date().toISOString();
      const accepted: Proposal = {
        ...target,
        status: 'accepted',
        decision_note: note ?? null,
        decided_at: now,
        updated_at: now,
      };
      proposals = proposals.map((p) => (p.proposal_id === proposalId ? accepted : p));

      // Apply proposal diffs to today's schedule so the UI reflects the adaptation immediately.
      scheduleDays = scheduleDays.map((day) => {
        if (day.date !== '2026-12-31') return day;
        const updatedSessions = day.sessions.map((sess) => {
          const diff = target.diffs.find((d) => d.session_id === sess.session_id);
          if (!diff?.after) return sess;
          return {
            ...sess,
            title: diff.after.title ?? sess.title,
            intensity: diff.after.intensity ?? sess.intensity,
            planned_duration_min: diff.after.planned_duration_min ?? sess.planned_duration_min,
            planned_load: diff.after.planned_load ?? sess.planned_load,
            status: 'modified' as const,
          };
        });
        const newLoad = updatedSessions.reduce((sum, s) => sum + s.planned_load, 0);
        return {
          ...day,
          planned_load: newLoad,
          has_conflict: false,
          conflict_reason: null,
          sessions: updatedSessions,
        };
      });

      return Promise.resolve({
        proposal: accepted,
        updated_plan_ids: [...target.affected_plan_ids],
        updated_session_ids: target.diffs
          .map((d) => d.session_id)
          .filter((id): id is string => typeof id === 'string' && id.length > 0),
      });
    },

    dismissProposal(proposalId: string, reason?: string): Promise<Proposal> {
      const target = proposals.find((p) => p.proposal_id === proposalId);
      if (!target) {
        return Promise.reject(
          new ApiProblemError({
            status: 404,
            problemType: 'urn:switchback:problem:not-found',
            title: 'Not Found',
            detail: `Proposal ${proposalId} not found.`,
            instance: `/api/v1/proposals/${proposalId}/dismiss`,
            correlationId: 'mock-proposal-dismiss-404',
          }),
        );
      }
      const now = new Date().toISOString();
      const dismissed: Proposal = {
        ...target,
        status: 'dismissed',
        decision_note: reason ?? null,
        decided_at: now,
        updated_at: now,
      };
      proposals = proposals.map((p) => (p.proposal_id === proposalId ? dismissed : p));
      return Promise.resolve(dismissed);
    },

    escalateProposal(proposalId: string): Promise<EscalateProposalResponse> {
      const target = proposals.find((p) => p.proposal_id === proposalId);
      if (!target) {
        return Promise.reject(
          new ApiProblemError({
            status: 404,
            problemType: 'urn:switchback:problem:not-found',
            title: 'Not Found',
            detail: `Proposal ${proposalId} not found.`,
            instance: `/api/v1/proposals/${proposalId}/escalate`,
            correlationId: 'mock-proposal-escalate-404',
          }),
        );
      }
      const now = new Date().toISOString();
      const conversationId = target.escalated_conversation_id ?? 'conv-8821';
      const escalated: Proposal = {
        ...target,
        status: 'escalated',
        escalated_conversation_id: conversationId,
        updated_at: now,
      };
      proposals = proposals.map((p) => (p.proposal_id === proposalId ? escalated : p));
      return Promise.resolve({
        proposal: escalated,
        conversation_id: conversationId,
      });
    },

    listRecentActivities(limit = 5): Promise<ActivitiesListResponse> {
      return Promise.resolve({
        ...activities,
        items: activities.items.slice(0, limit).map((a) => ({ ...a })),
      });
    },

    getSyncStatus(): Promise<SyncStatusResponse> {
      return Promise.resolve({
        ...syncStatus,
        last_job: syncStatus.last_job ? { ...syncStatus.last_job } : null,
      });
    },

    triggerSync(payload?: TriggerSyncRequest): Promise<SyncJobResponse> {
      const now = new Date().toISOString();
      const jobId = `sync-${Date.now()}`;
      syncStatus = {
        ...syncStatus,
        last_successful_sync_at: now,
        last_synced_date: '2026-12-31',
        last_job: {
          job_id: jobId,
          trigger: 'manual',
          status: 'completed',
          started_at: now,
          completed_at: now,
          duration_ms: 1420,
          activities_upserted: 1,
          wellness_days_upserted: payload?.backfill_days ?? 1,
          proposals_created: 0,
        },
      };
      return Promise.resolve({
        job_id: jobId,
        trigger: 'manual',
        provider: syncStatus.provider,
        status: 'completed',
        started_at: now,
        completed_at: now,
        duration_ms: 1420,
        date_range: {
          start_date: '2026-12-24',
          end_date: '2026-12-31',
        },
        counts: {
          wellness_days_upserted: payload?.backfill_days ?? 7,
          activities_upserted: 1,
          streams_parsed: 1,
          benchmarks_updated: 1,
          proposals_created: 0,
        },
        triage: {
          decision_layer: 'mock',
          recommended_action: 'downgrade_today',
          overtraining_risk: 0.78,
        },
        warnings: [],
        error_message: null,
      });
    },
  };
}
