import { computed, inject, onScopeDispose, ref } from 'vue';
import { defineStore } from 'pinia';
import { ApiProblemError } from '@/lib/apiClient';
import type {
  DailyWellnessItem,
  ReadinessOverview,
  ReadinessTrendPoint,
} from '@/features/readiness';
import { DASHBOARD_API_KEY } from '../api';
import type {
  ActivitySummary,
  PlanBenchmarksResponse,
  PlanSummary,
  Proposal,
  ScheduleDay,
  SyncJobResponse,
  SyncStatusResponse,
  UnifiedScheduleResponse,
} from '../types';

function formatDashboardError(err: unknown, fallback: string): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return fallback;
}

/** Pinia Setup Store coordinating Today's Dashboard executive brief, unified schedule, proposals, plans, and sync. */
export const useDashboardStore = defineStore('dashboard', () => {
  const api = inject(DASHBOARD_API_KEY);
  if (!api) {
    throw new Error(
      '[DashboardStore] DASHBOARD_API_KEY not provided — call app.provide(DASHBOARD_API_KEY, ...) before accessing store.',
    );
  }
  const dashboardApi = api;

  const readiness = ref<ReadinessOverview | null>(null);
  const trendPoints = ref<ReadinessTrendPoint[]>([]);
  const wellnessItems = ref<DailyWellnessItem[]>([]);
  const schedule = ref<UnifiedScheduleResponse | null>(null);
  const plans = ref<PlanSummary[]>([]);
  const primaryBenchmarks = ref<PlanBenchmarksResponse | null>(null);
  const proposals = ref<Proposal[]>([]);
  const recentActivities = ref<ActivitySummary[]>([]);
  const syncStatus = ref<SyncStatusResponse | null>(null);
  const lastSyncJob = ref<SyncJobResponse | null>(null);

  const pmcDays = ref<42 | 90>(42);

  const loadingReadiness = ref(false);
  const loadingTrends = ref(false);
  const loadingSchedule = ref(false);
  const loadingPlans = ref(false);
  const loadingProposals = ref(false);
  const loadingActivities = ref(false);
  const loadingSync = ref(false);

  const syncing = ref(false);
  const syncCooldownSecs = ref(0);
  const mutatingProposalId = ref<string | null>(null);

  const errorReadiness = ref<string | null>(null);
  const errorTrends = ref<string | null>(null);
  const errorSchedule = ref<string | null>(null);
  const errorPlans = ref<string | null>(null);
  const errorProposals = ref<string | null>(null);
  const errorActivities = ref<string | null>(null);
  const syncError = ref<string | null>(null);

  let cooldownTimer: ReturnType<typeof setInterval> | null = null;

  function clearCooldownTimer(): void {
    if (cooldownTimer !== null) {
      clearInterval(cooldownTimer);
      cooldownTimer = null;
    }
  }

  function startCooldown(seconds: number): void {
    clearCooldownTimer();
    const bounded = Math.max(1, Math.round(seconds));
    syncCooldownSecs.value = bounded;
    cooldownTimer = setInterval(() => {
      if (syncCooldownSecs.value <= 1) {
        syncCooldownSecs.value = 0;
        clearCooldownTimer();
      } else {
        syncCooldownSecs.value -= 1;
      }
    }, 1000);
  }

  onScopeDispose(() => {
    clearCooldownTimer();
  });

  const isInitialLoading = computed(
    () =>
      loadingReadiness.value &&
      loadingSchedule.value &&
      loadingProposals.value &&
      readiness.value === null &&
      schedule.value === null,
  );

  const sortedPlans = computed<PlanSummary[]>(() =>
    [...plans.value].sort((a, b) => {
      if (a.priority === b.priority) {
        return a.title.localeCompare(b.title);
      }
      return a.priority === 'primary' ? -1 : 1;
    }),
  );

  const activeProposal = computed<Proposal | null>(
    () => proposals.value.find((p) => p.status === 'pending' || p.status === 'escalated') ?? null,
  );

  const pendingProposalsCount = computed<number>(
    () => proposals.value.filter((p) => p.status === 'pending' || p.status === 'escalated').length,
  );

  const todayScheduleDay = computed<ScheduleDay | null>(() => {
    const days = schedule.value?.days ?? [];
    if (days.length === 0) return null;
    const targetDate = readiness.value?.date;
    if (targetDate) {
      const match = days.find((d) => d.date === targetDate);
      if (match) return match;
    }
    return days[0] ?? null;
  });

  const tomorrowScheduleDay = computed<ScheduleDay | null>(() => {
    const days = schedule.value?.days ?? [];
    if (days.length < 2) return null;
    const today = todayScheduleDay.value;
    if (!today) return days[1] ?? null;
    const todayIdx = days.findIndex((d) => d.date === today.date);
    if (todayIdx >= 0 && todayIdx + 1 < days.length) {
      return days[todayIdx + 1] ?? null;
    }
    return null;
  });

  const hasAnyData = computed<boolean>(
    () =>
      readiness.value !== null ||
      trendPoints.value.length > 0 ||
      plans.value.length > 0 ||
      recentActivities.value.length > 0,
  );

  async function loadReadiness(): Promise<void> {
    loadingReadiness.value = true;
    errorReadiness.value = null;
    try {
      readiness.value = await dashboardApi.getReadinessOverview();
    } catch (err: unknown) {
      errorReadiness.value = formatDashboardError(err, 'Unable to load daily readiness.');
    } finally {
      loadingReadiness.value = false;
    }
  }

  async function loadTrendsAndWellness(days: 42 | 90 = pmcDays.value): Promise<void> {
    loadingTrends.value = true;
    errorTrends.value = null;
    try {
      const [trendsRes, wellnessRes] = await Promise.all([
        dashboardApi.getReadinessTrends(days),
        dashboardApi.getWellness(),
      ]);
      trendPoints.value = trendsRes.points;
      wellnessItems.value = wellnessRes.items;
    } catch (err: unknown) {
      errorTrends.value = formatDashboardError(err, 'Unable to load telemetry & PMC trends.');
    } finally {
      loadingTrends.value = false;
    }
  }

  async function loadSchedule(): Promise<void> {
    loadingSchedule.value = true;
    errorSchedule.value = null;
    try {
      schedule.value = await dashboardApi.getSchedule();
    } catch (err: unknown) {
      errorSchedule.value = formatDashboardError(err, 'Unable to load today’s schedule.');
    } finally {
      loadingSchedule.value = false;
    }
  }

  async function loadPlans(): Promise<void> {
    loadingPlans.value = true;
    errorPlans.value = null;
    try {
      const response = await dashboardApi.listActivePlans();
      plans.value = response.items;
      const primary =
        response.items.find((p) => p.priority === 'primary') ?? response.items[0] ?? null;
      if (primary) {
        try {
          primaryBenchmarks.value = await dashboardApi.getPlanBenchmarks(primary.plan_id);
        } catch {
          primaryBenchmarks.value = null;
        }
      } else {
        primaryBenchmarks.value = null;
      }
    } catch (err: unknown) {
      errorPlans.value = formatDashboardError(err, 'Unable to load active training plans.');
    } finally {
      loadingPlans.value = false;
    }
  }

  async function loadProposals(): Promise<void> {
    loadingProposals.value = true;
    errorProposals.value = null;
    try {
      const response = await dashboardApi.listPendingProposals();
      proposals.value = response.items;
    } catch (err: unknown) {
      errorProposals.value = formatDashboardError(err, 'Unable to load adaptive proposals.');
    } finally {
      loadingProposals.value = false;
    }
  }

  async function loadActivities(): Promise<void> {
    loadingActivities.value = true;
    errorActivities.value = null;
    try {
      const response = await dashboardApi.listRecentActivities(5);
      recentActivities.value = response.items;
    } catch (err: unknown) {
      errorActivities.value = formatDashboardError(err, 'Unable to load recent activities.');
    } finally {
      loadingActivities.value = false;
    }
  }

  async function loadSyncStatus(): Promise<void> {
    loadingSync.value = true;
    try {
      syncStatus.value = await dashboardApi.getSyncStatus();
    } catch (err: unknown) {
      syncError.value = formatDashboardError(err, 'Unable to check sync status.');
    } finally {
      loadingSync.value = false;
    }
  }

  async function loadDashboard(): Promise<void> {
    await Promise.all([
      loadReadiness(),
      loadTrendsAndWellness(pmcDays.value),
      loadSchedule(),
      loadPlans(),
      loadProposals(),
      loadActivities(),
      loadSyncStatus(),
    ]);
  }

  async function setPmcDays(days: 42 | 90): Promise<void> {
    if (pmcDays.value === days && trendPoints.value.length > 0) {
      return;
    }
    pmcDays.value = days;
    await loadTrendsAndWellness(days);
  }

  async function triggerSync(): Promise<SyncJobResponse | null> {
    if (syncing.value || syncCooldownSecs.value > 0) {
      return null;
    }
    syncing.value = true;
    syncError.value = null;
    try {
      const job = await dashboardApi.triggerSync({ include_fit_streams: true });
      lastSyncJob.value = job;
      await loadDashboard();
      return job;
    } catch (err: unknown) {
      if (err instanceof ApiProblemError && err.status === 429) {
        const waitSecs = err.retryAfterSecs ?? 60;
        startCooldown(waitSecs);
        syncError.value = `Sync rate limit reached. Try again in ${waitSecs}s.`;
      } else if (err instanceof ApiProblemError && err.status === 409) {
        syncError.value = 'A sync job is already running. Refreshing status shortly.';
        await loadSyncStatus();
      } else {
        syncError.value = formatDashboardError(err, 'Sync failed. Please try again.');
      }
      throw err;
    } finally {
      syncing.value = false;
    }
  }

  async function acceptProposal(proposalId: string, note?: string): Promise<void> {
    mutatingProposalId.value = proposalId;
    errorProposals.value = null;
    try {
      const result = await dashboardApi.acceptProposal(proposalId, note);
      proposals.value = proposals.value.map((p) =>
        p.proposal_id === proposalId ? result.proposal : p,
      );
      await Promise.all([loadSchedule(), loadReadiness()]);
    } catch (err: unknown) {
      errorProposals.value = formatDashboardError(err, 'Unable to apply proposal.');
      throw err;
    } finally {
      mutatingProposalId.value = null;
    }
  }

  async function dismissProposal(proposalId: string, reason?: string): Promise<void> {
    mutatingProposalId.value = proposalId;
    errorProposals.value = null;
    try {
      const updated = await dashboardApi.dismissProposal(proposalId, reason);
      proposals.value = proposals.value.map((p) => (p.proposal_id === proposalId ? updated : p));
    } catch (err: unknown) {
      errorProposals.value = formatDashboardError(err, 'Unable to dismiss proposal.');
      throw err;
    } finally {
      mutatingProposalId.value = null;
    }
  }

  async function escalateProposal(proposalId: string, message?: string): Promise<string> {
    mutatingProposalId.value = proposalId;
    errorProposals.value = null;
    try {
      const result = await dashboardApi.escalateProposal(proposalId, message);
      proposals.value = proposals.value.map((p) =>
        p.proposal_id === proposalId ? result.proposal : p,
      );
      return result.conversation_id;
    } catch (err: unknown) {
      errorProposals.value = formatDashboardError(err, 'Unable to open Coach discussion.');
      throw err;
    } finally {
      mutatingProposalId.value = null;
    }
  }

  return {
    readiness,
    trendPoints,
    wellnessItems,
    schedule,
    plans,
    primaryBenchmarks,
    proposals,
    recentActivities,
    syncStatus,
    lastSyncJob,
    pmcDays,
    loadingReadiness,
    loadingTrends,
    loadingSchedule,
    loadingPlans,
    loadingProposals,
    loadingActivities,
    loadingSync,
    syncing,
    syncCooldownSecs,
    mutatingProposalId,
    errorReadiness,
    errorTrends,
    errorSchedule,
    errorPlans,
    errorProposals,
    errorActivities,
    syncError,
    isInitialLoading,
    sortedPlans,
    activeProposal,
    pendingProposalsCount,
    todayScheduleDay,
    tomorrowScheduleDay,
    hasAnyData,
    loadDashboard,
    loadReadiness,
    loadTrendsAndWellness,
    loadSchedule,
    loadPlans,
    loadProposals,
    loadActivities,
    loadSyncStatus,
    setPmcDays,
    triggerSync,
    acceptProposal,
    dismissProposal,
    escalateProposal,
  };
});
