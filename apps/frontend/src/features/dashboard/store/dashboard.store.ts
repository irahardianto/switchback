import { computed, inject, onScopeDispose, ref } from 'vue';
import { defineStore } from 'pinia';
import type {
  DailyWellnessItem,
  ReadinessOverview,
  ReadinessTrendPoint,
} from '@/features/readiness';
import { DASHBOARD_API_KEY } from '../api';
import type {
  ActivitySummary,
  BackfillHorizon,
  BackfillState,
  PlanBenchmarksResponse,
  PlanSummary,
  Proposal,
  ScheduleDay,
  SyncJobResponse,
  SyncStatusResponse,
  UnifiedScheduleResponse,
} from '../types';
import {
  createSyncCooldownController,
  DashboardActionsController,
  isActiveProposal,
} from './dashboardActions';
import type { DashboardStoreState } from './dashboardActions';
import { createDashboardBackfillState, DashboardBackfillController } from './dashboardBackfill';

function createDashboardState(): DashboardStoreState {
  return {
    readiness: ref<ReadinessOverview | null>(null),
    trendPoints: ref<ReadinessTrendPoint[]>([]),
    wellnessItems: ref<DailyWellnessItem[]>([]),
    schedule: ref<UnifiedScheduleResponse | null>(null),
    plans: ref<PlanSummary[]>([]),
    primaryBenchmarks: ref<PlanBenchmarksResponse | null>(null),
    proposals: ref<Proposal[]>([]),
    recentActivities: ref<ActivitySummary[]>([]),
    syncStatus: ref<SyncStatusResponse | null>(null),
    lastSyncJob: ref<SyncJobResponse | null>(null),
    pmcDays: ref<42 | 90>(42),
    loadingReadiness: ref(false),
    loadingTrends: ref(false),
    loadingSchedule: ref(false),
    loadingPlans: ref(false),
    loadingProposals: ref(false),
    loadingActivities: ref(false),
    loadingSync: ref(false),
    syncing: ref(false),
    syncCooldownSecs: ref(0),
    mutatingProposalId: ref<string | null>(null),
    errorReadiness: ref<string | null>(null),
    errorTrends: ref<string | null>(null),
    errorSchedule: ref<string | null>(null),
    errorPlans: ref<string | null>(null),
    errorProposals: ref<string | null>(null),
    errorActivities: ref<string | null>(null),
    syncError: ref<string | null>(null),
  };
}

function resolveTomorrowDay(
  days: readonly ScheduleDay[],
  today: ScheduleDay | null,
): ScheduleDay | null {
  if (days.length < 2) return null;
  if (!today) return days[1] ?? null;
  const idx = days.findIndex((d) => d.date === today.date);
  return idx >= 0 && idx + 1 < days.length ? (days[idx + 1] ?? null) : null;
}

/** Pinia Setup Store coordinating Today's Dashboard executive brief, unified schedule, proposals, plans, and sync. */
export const useDashboardStore = defineStore('dashboard', () => {
  const api = inject(DASHBOARD_API_KEY);
  if (!api) {
    throw new Error(
      '[DashboardStore] DASHBOARD_API_KEY not provided — call app.provide(DASHBOARD_API_KEY, ...) before accessing store.',
    );
  }

  const state = createDashboardState();
  const backfillRefs = createDashboardBackfillState();
  const cooldown = createSyncCooldownController(state.syncCooldownSecs);
  const actions = new DashboardActionsController(api, state, cooldown.start);
  const backfill = new DashboardBackfillController(api, backfillRefs, state.syncStatus);
  onScopeDispose(() => {
    cooldown.clear();
    backfill.stopLocalRunner();
  });

  const isCoreLoading = computed(
    () =>
      state.loadingReadiness.value && state.loadingSchedule.value && state.loadingProposals.value,
  );
  const isMissingCoreData = computed(
    () => state.readiness.value === null && state.schedule.value === null,
  );
  const isInitialLoading = computed(() => isCoreLoading.value && isMissingCoreData.value);

  const sortedPlans = computed<PlanSummary[]>(() =>
    [...state.plans.value].sort((a, b) =>
      a.priority === b.priority
        ? a.title.localeCompare(b.title)
        : a.priority === 'primary'
          ? -1
          : 1,
    ),
  );
  const activeProposal = computed<Proposal | null>(
    () => state.proposals.value.find(isActiveProposal) ?? null,
  );
  const pendingProposalsCount = computed<number>(
    () => state.proposals.value.filter(isActiveProposal).length,
  );
  const todayScheduleDay = computed<ScheduleDay | null>(() => {
    const days = state.schedule.value?.days ?? [];
    const targetDate = state.readiness.value?.date;
    return (targetDate ? days.find((d) => d.date === targetDate) : undefined) ?? days[0] ?? null;
  });
  const tomorrowScheduleDay = computed<ScheduleDay | null>(() =>
    resolveTomorrowDay(state.schedule.value?.days ?? [], todayScheduleDay.value),
  );
  const backfillState = computed<BackfillState | null>(
    () => state.syncStatus.value?.backfill ?? null,
  );
  const hasAnyData = computed<boolean>(
    () =>
      state.readiness.value !== null ||
      state.trendPoints.value.length > 0 ||
      state.plans.value.length > 0 ||
      state.recentActivities.value.length > 0,
  );

  return {
    ...state,
    ...backfillRefs,
    backfillState,
    isInitialLoading,
    sortedPlans,
    activeProposal,
    pendingProposalsCount,
    todayScheduleDay,
    tomorrowScheduleDay,
    hasAnyData,
    loadDashboard: () => actions.loadDashboard(),
    loadReadiness: () => actions.loadReadiness(),
    loadTrendsAndWellness: (days?: 42 | 90) => actions.loadTrendsAndWellness(days),
    loadSchedule: () => actions.loadSchedule(),
    loadPlans: () => actions.loadPlans(),
    loadProposals: () => actions.loadProposals(),
    loadActivities: () => actions.loadActivities(),
    loadSyncStatus: () => actions.loadSyncStatus(),
    loadHistoryCoverage: () => backfill.loadHistoryCoverage(),
    setPmcDays: (days: 42 | 90) => actions.setPmcDays(days),
    triggerSync: () => actions.triggerSync(),
    startBackfill: (horizonDays: BackfillHorizon, backgroundAssist?: boolean) =>
      backfill.startBackfill(horizonDays, backgroundAssist),
    pauseBackfill: () => backfill.pauseBackfill(),
    resumeBackfill: () => backfill.resumeBackfill(),
    retryFailedBackfillChunk: () => backfill.retryFailedChunk(),
    cancelBackfill: () => backfill.cancelBackfill(),
    setBackfillBackgroundAssist: (enabled: boolean) => backfill.setBackgroundAssist(enabled),
    dismissBackfillCompletion: () => {
      backfill.dismissCompletion();
    },
    acceptProposal: (proposalId: string, note?: string) => actions.acceptProposal(proposalId, note),
    dismissProposal: (proposalId: string, reason?: string) =>
      actions.dismissProposal(proposalId, reason),
    escalateProposal: (proposalId: string, message?: string) =>
      actions.escalateProposal(proposalId, message),
  };
});
