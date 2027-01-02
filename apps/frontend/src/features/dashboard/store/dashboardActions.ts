import type { Ref } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import type {
  DailyWellnessItem,
  ReadinessOverview,
  ReadinessTrendPoint,
} from '@/features/readiness';
import type { DashboardApi } from '../api';
import type {
  ActivitySummary,
  PlanBenchmarksResponse,
  PlanSummary,
  Proposal,
  SyncJobResponse,
  SyncStatusResponse,
  UnifiedScheduleResponse,
} from '../types';

export interface DashboardStoreState {
  readonly readiness: Ref<ReadinessOverview | null>;
  readonly trendPoints: Ref<ReadinessTrendPoint[]>;
  readonly wellnessItems: Ref<DailyWellnessItem[]>;
  readonly schedule: Ref<UnifiedScheduleResponse | null>;
  readonly plans: Ref<PlanSummary[]>;
  readonly primaryBenchmarks: Ref<PlanBenchmarksResponse | null>;
  readonly proposals: Ref<Proposal[]>;
  readonly recentActivities: Ref<ActivitySummary[]>;
  readonly syncStatus: Ref<SyncStatusResponse | null>;
  readonly lastSyncJob: Ref<SyncJobResponse | null>;
  readonly pmcDays: Ref<42 | 90>;
  readonly loadingReadiness: Ref<boolean>;
  readonly loadingTrends: Ref<boolean>;
  readonly loadingSchedule: Ref<boolean>;
  readonly loadingPlans: Ref<boolean>;
  readonly loadingProposals: Ref<boolean>;
  readonly loadingActivities: Ref<boolean>;
  readonly loadingSync: Ref<boolean>;
  readonly syncing: Ref<boolean>;
  readonly syncCooldownSecs: Ref<number>;
  readonly mutatingProposalId: Ref<string | null>;
  readonly errorReadiness: Ref<string | null>;
  readonly errorTrends: Ref<string | null>;
  readonly errorSchedule: Ref<string | null>;
  readonly errorPlans: Ref<string | null>;
  readonly errorProposals: Ref<string | null>;
  readonly errorActivities: Ref<string | null>;
  readonly syncError: Ref<string | null>;
}

export function formatDashboardError(err: unknown, fallback: string): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return fallback;
}

export function isActiveProposal(proposal: Proposal): boolean {
  return proposal.status === 'pending' || proposal.status === 'escalated';
}

function replaceProposal(proposals: Ref<Proposal[]>, proposalId: string, updated: Proposal): void {
  proposals.value = proposals.value.map((p) => (p.proposal_id === proposalId ? updated : p));
}

async function runSectionLoad(
  loading: Ref<boolean>,
  error: Ref<string | null>,
  fallback: string,
  loader: () => Promise<void>,
): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    await loader();
  } catch (err: unknown) {
    error.value = formatDashboardError(err, fallback);
  } finally {
    loading.value = false;
  }
}

async function runProposalMutation<TResult>(
  state: DashboardStoreState,
  proposalId: string,
  fallbackError: string,
  mutate: () => Promise<TResult>,
): Promise<TResult> {
  state.mutatingProposalId.value = proposalId;
  state.errorProposals.value = null;
  try {
    return await mutate();
  } catch (err: unknown) {
    state.errorProposals.value = formatDashboardError(err, fallbackError);
    throw err;
  } finally {
    state.mutatingProposalId.value = null;
  }
}

/** Creates cooldown interval timer controller for rate-limited manual Garmin syncs. */
export function createSyncCooldownController(cooldownSecs: Ref<number>) {
  let timer: ReturnType<typeof setInterval> | null = null;

  function clear(): void {
    if (timer !== null) {
      clearInterval(timer);
      timer = null;
    }
  }

  function start(seconds: number): void {
    clear();
    cooldownSecs.value = Math.max(1, Math.round(seconds));
    timer = setInterval(() => {
      if (cooldownSecs.value <= 1) {
        cooldownSecs.value = 0;
        clear();
      } else {
        cooldownSecs.value -= 1;
      }
    }, 1000);
  }

  return { clear, start };
}

/** Coordinates dashboard data loading, manual sync rate-limit handling, and proposal triage actions. */
export class DashboardActionsController {
  constructor(
    private readonly dashboardApi: DashboardApi,
    private readonly state: DashboardStoreState,
    private readonly startCooldown: (seconds: number) => void,
  ) {}

  loadReadiness(): Promise<void> {
    return runSectionLoad(
      this.state.loadingReadiness,
      this.state.errorReadiness,
      'Unable to load daily readiness.',
      async () => {
        this.state.readiness.value = await this.dashboardApi.getReadinessOverview();
      },
    );
  }

  loadTrendsAndWellness(days: 42 | 90 = this.state.pmcDays.value): Promise<void> {
    return runSectionLoad(
      this.state.loadingTrends,
      this.state.errorTrends,
      'Unable to load telemetry & PMC trends.',
      async () => {
        const [trendsRes, wellnessRes] = await Promise.all([
          this.dashboardApi.getReadinessTrends(days),
          this.dashboardApi.getWellness(),
        ]);
        this.state.trendPoints.value = trendsRes.points;
        this.state.wellnessItems.value = wellnessRes.items;
      },
    );
  }

  loadSchedule(): Promise<void> {
    return runSectionLoad(
      this.state.loadingSchedule,
      this.state.errorSchedule,
      'Unable to load today’s schedule.',
      async () => {
        this.state.schedule.value = await this.dashboardApi.getSchedule();
      },
    );
  }

  loadPlans(): Promise<void> {
    return runSectionLoad(
      this.state.loadingPlans,
      this.state.errorPlans,
      'Unable to load active training plans.',
      async () => {
        const response = await this.dashboardApi.listActivePlans();
        this.state.plans.value = response.items;
        const primary =
          response.items.find((p) => p.priority === 'primary') ?? response.items[0] ?? null;
        this.state.primaryBenchmarks.value = primary
          ? await this.dashboardApi.getPlanBenchmarks(primary.plan_id).catch(() => null)
          : null;
      },
    );
  }

  loadProposals(): Promise<void> {
    return runSectionLoad(
      this.state.loadingProposals,
      this.state.errorProposals,
      'Unable to load adaptive proposals.',
      async () => {
        const response = await this.dashboardApi.listPendingProposals();
        this.state.proposals.value = response.items;
      },
    );
  }

  loadActivities(): Promise<void> {
    return runSectionLoad(
      this.state.loadingActivities,
      this.state.errorActivities,
      'Unable to load recent activities.',
      async () => {
        const response = await this.dashboardApi.listRecentActivities(5);
        this.state.recentActivities.value = response.items;
      },
    );
  }

  async loadSyncStatus(): Promise<void> {
    this.state.loadingSync.value = true;
    try {
      this.state.syncStatus.value = await this.dashboardApi.getSyncStatus();
    } catch (err: unknown) {
      this.state.syncError.value = formatDashboardError(err, 'Unable to check sync status.');
    } finally {
      this.state.loadingSync.value = false;
    }
  }

  async loadDashboard(): Promise<void> {
    await Promise.all([
      this.loadReadiness(),
      this.loadTrendsAndWellness(this.state.pmcDays.value),
      this.loadSchedule(),
      this.loadPlans(),
      this.loadProposals(),
      this.loadActivities(),
      this.loadSyncStatus(),
    ]);
  }

  async setPmcDays(days: 42 | 90): Promise<void> {
    if (this.state.pmcDays.value === days && this.state.trendPoints.value.length > 0) return;
    this.state.pmcDays.value = days;
    await this.loadTrendsAndWellness(days);
  }

  private async handleSyncError(err: unknown): Promise<void> {
    if (err instanceof ApiProblemError && err.status === 429) {
      const waitSecs = err.retryAfterSecs ?? 60;
      this.startCooldown(waitSecs);
      this.state.syncError.value = `Sync rate limit reached. Try again in ${waitSecs}s.`;
      return;
    }
    if (err instanceof ApiProblemError && err.status === 409) {
      this.state.syncError.value = 'A sync job is already running. Refreshing status shortly.';
      await this.loadSyncStatus();
      return;
    }
    this.state.syncError.value = formatDashboardError(err, 'Sync failed. Please try again.');
  }

  async triggerSync(): Promise<SyncJobResponse | null> {
    if (this.state.syncing.value || this.state.syncCooldownSecs.value > 0) return null;
    this.state.syncing.value = true;
    this.state.syncError.value = null;
    try {
      const job = await this.dashboardApi.triggerSync({ include_fit_streams: true });
      this.state.lastSyncJob.value = job;
      await this.loadDashboard();
      return job;
    } catch (err: unknown) {
      await this.handleSyncError(err);
      throw err;
    } finally {
      this.state.syncing.value = false;
    }
  }

  acceptProposal(proposalId: string, note?: string): Promise<void> {
    return runProposalMutation(this.state, proposalId, 'Unable to apply proposal.', async () => {
      const result = await this.dashboardApi.acceptProposal(proposalId, note);
      replaceProposal(this.state.proposals, proposalId, result.proposal);
      await Promise.all([this.loadSchedule(), this.loadReadiness()]);
    });
  }

  dismissProposal(proposalId: string, reason?: string): Promise<void> {
    return runProposalMutation(this.state, proposalId, 'Unable to dismiss proposal.', async () => {
      const updated = await this.dashboardApi.dismissProposal(proposalId, reason);
      replaceProposal(this.state.proposals, proposalId, updated);
    });
  }

  escalateProposal(proposalId: string, message?: string): Promise<string> {
    return runProposalMutation(
      this.state,
      proposalId,
      'Unable to open Coach discussion.',
      async () => {
        const result = await this.dashboardApi.escalateProposal(proposalId, message);
        replaceProposal(this.state.proposals, proposalId, result.proposal);
        return result.conversation_id;
      },
    );
  }
}
