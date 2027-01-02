import { ApiProblemError } from '@/lib/apiClient';
import { createMockReadinessApi } from '@/features/readiness/api/mock';
import type { WellnessQueryParams } from '@/features/readiness';
import type {
  AcceptProposalResponse,
  ActivitiesListResponse,
  EscalateProposalResponse,
  PlanBenchmarksResponse,
  PlansListResponse,
  Proposal,
  ProposalsListResponse,
  ScheduleDay,
  SyncJobResponse,
  SyncStatusResponse,
  TriggerSyncRequest,
  UnifiedScheduleResponse,
} from '../types';
import type { DashboardApi } from './index';
import {
  createInitialActivities,
  createInitialPlans,
  createInitialProposals,
  createInitialScheduleDays,
  createInitialSyncStatus,
  createMockPlanBenchmarks,
} from './mockFixtures';

function proposalNotFoundError(
  proposalId: string,
  action: 'accept' | 'dismiss' | 'escalate',
  correlationId: string,
): ApiProblemError {
  return new ApiProblemError({
    status: 404,
    problemType: 'urn:switchback:problem:not-found',
    title: 'Not Found',
    detail: `Proposal ${proposalId} not found.`,
    instance: `/api/v1/proposals/${proposalId}/${action}`,
    correlationId,
  });
}

function applyProposalToDay(day: ScheduleDay, target: Proposal): ScheduleDay {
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
  const plannedLoad = updatedSessions.reduce((sum, s) => sum + s.planned_load, 0);
  return {
    ...day,
    planned_load: plannedLoad,
    has_conflict: false,
    conflict_reason: null,
    sessions: updatedSessions,
  };
}

class MockDashboardApi implements DashboardApi {
  private readonly readinessMock = createMockReadinessApi();
  private readonly plans = createInitialPlans();
  private readonly activities = createInitialActivities();
  private scheduleDays = createInitialScheduleDays();
  private proposals = createInitialProposals();
  private syncStatus: SyncStatusResponse = createInitialSyncStatus();

  private replaceProposal(updated: Proposal): void {
    this.proposals = this.proposals.map((p) =>
      p.proposal_id === updated.proposal_id ? updated : p,
    );
  }

  private findProposalOrError(
    proposalId: string,
    action: 'accept' | 'dismiss' | 'escalate',
    correlationId: string,
  ): Proposal | ApiProblemError {
    return (
      this.proposals.find((p) => p.proposal_id === proposalId) ??
      proposalNotFoundError(proposalId, action, correlationId)
    );
  }

  getReadinessOverview(date?: string) {
    return this.readinessMock.getOverview(date);
  }

  getReadinessTrends(days = 42) {
    return this.readinessMock.getTrends(days);
  }

  getWellness(params?: WellnessQueryParams) {
    return this.readinessMock.getWellness(params);
  }

  getSchedule(): Promise<UnifiedScheduleResponse> {
    return Promise.resolve({
      start_date: '2026-12-28',
      end_date: '2027-01-03',
      weekly_budget_load: 420.0,
      weekly_planned_load: 395.0,
      weekly_completed_load: 212.5,
      days: this.scheduleDays.map((day) => ({
        ...day,
        sessions: day.sessions.map((s) => ({ ...s })),
        completed_activities: [...day.completed_activities],
      })),
    });
  }

  listActivePlans(): Promise<PlansListResponse> {
    return Promise.resolve({
      items: this.plans.map((p) => ({ ...p, sports: [...p.sports] })),
    });
  }

  getPlanBenchmarks(planId: string): Promise<PlanBenchmarksResponse> {
    return Promise.resolve(createMockPlanBenchmarks(planId));
  }

  listPendingProposals(): Promise<ProposalsListResponse> {
    const pending = this.proposals.filter(
      (p) => p.status === 'pending' || p.status === 'escalated',
    );
    return Promise.resolve({
      items: pending.map((p) => ({ ...p, diffs: [...p.diffs] })),
      next_cursor: null,
      has_more: false,
      total_count: pending.length,
    });
  }

  acceptProposal(proposalId: string, note?: string): Promise<AcceptProposalResponse> {
    const target = this.findProposalOrError(proposalId, 'accept', 'mock-proposal-404');
    if (target instanceof ApiProblemError) return Promise.reject(target);

    const now = new Date().toISOString();
    const accepted: Proposal = {
      ...target,
      status: 'accepted',
      decision_note: note ?? null,
      decided_at: now,
      updated_at: now,
    };
    this.replaceProposal(accepted);
    this.scheduleDays = this.scheduleDays.map((day) => applyProposalToDay(day, target));

    const updatedSessionIds = target.diffs
      .map((d) => d.session_id)
      .filter((id): id is string => typeof id === 'string' && id.length > 0);

    return Promise.resolve({
      proposal: accepted,
      updated_plan_ids: [...target.affected_plan_ids],
      updated_session_ids: updatedSessionIds,
    });
  }

  dismissProposal(proposalId: string, reason?: string): Promise<Proposal> {
    const target = this.findProposalOrError(proposalId, 'dismiss', 'mock-proposal-dismiss-404');
    if (target instanceof ApiProblemError) return Promise.reject(target);

    const now = new Date().toISOString();
    const dismissed: Proposal = {
      ...target,
      status: 'dismissed',
      decision_note: reason ?? null,
      decided_at: now,
      updated_at: now,
    };
    this.replaceProposal(dismissed);
    return Promise.resolve(dismissed);
  }

  escalateProposal(proposalId: string): Promise<EscalateProposalResponse> {
    const target = this.findProposalOrError(proposalId, 'escalate', 'mock-proposal-escalate-404');
    if (target instanceof ApiProblemError) return Promise.reject(target);

    const now = new Date().toISOString();
    const conversationId = target.escalated_conversation_id ?? 'conv-8821';
    const escalated: Proposal = {
      ...target,
      status: 'escalated',
      escalated_conversation_id: conversationId,
      updated_at: now,
    };
    this.replaceProposal(escalated);
    return Promise.resolve({
      proposal: escalated,
      conversation_id: conversationId,
    });
  }

  listRecentActivities(limit = 5): Promise<ActivitiesListResponse> {
    return Promise.resolve({
      ...this.activities,
      items: this.activities.items.slice(0, limit).map((a) => ({ ...a })),
    });
  }

  getSyncStatus(): Promise<SyncStatusResponse> {
    return Promise.resolve({
      ...this.syncStatus,
      last_job: this.syncStatus.last_job ? { ...this.syncStatus.last_job } : null,
    });
  }

  triggerSync(payload?: TriggerSyncRequest): Promise<SyncJobResponse> {
    const now = new Date().toISOString();
    const jobId = `sync-${Date.now()}`;
    this.syncStatus = {
      ...this.syncStatus,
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
      provider: this.syncStatus.provider,
      status: 'completed',
      started_at: now,
      completed_at: now,
      duration_ms: 1420,
      date_range: { start_date: '2026-12-24', end_date: '2026-12-31' },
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
  }
}

/**
 * Creates a deterministic seeded `DashboardApi` double for `VITE_API_MODE=mock` and Vitest specs.
 */
export function createMockDashboardApi(): DashboardApi {
  return new MockDashboardApi();
}
