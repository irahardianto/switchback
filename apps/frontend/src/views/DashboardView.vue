<script setup lang="ts">
import { computed, inject, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';
import { AlertCircle, RefreshCw } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseButton, BaseCard, BaseEmptyState, SkeletonLoader } from '@/components/ui';
import { useAuth } from '@/composables/useAuth';
import { useToast } from '@/composables/useToast';
import { formatMinutesCompact, formatShortDate, todayIsoDate } from '@/lib/format';
import {
  LifeEventModal,
  PmcFormChart,
  READINESS_API_KEY,
  ReadinessHeroCard,
  useReadinessStore,
} from '@/features/readiness';
import type { CreateLifeEventRequest } from '@/features/readiness';
import {
  ParallelPlanProgressCard,
  ProactiveProposalBanner,
  RecentActivitiesCard,
  SyncNowControl,
  TelemetryMetricsGrid,
  UnifiedScheduleCard,
  useDashboardStore,
} from '@/features/dashboard';

const router = useRouter();
const toast = useToast();
const { user, toggles } = useAuth();
const dashboardStore = useDashboardStore();
const hasReadinessApi = inject(READINESS_API_KEY, null) !== null;
const readinessStore = hasReadinessApi ? useReadinessStore() : null;

const lifeEventModalOpen = ref(false);
const lifeEventError = ref<string | null>(null);

const greeting = computed<string>(() => {
  const firstName = user.value?.display_name.split(' ')[0] ?? 'Athlete';
  const hour = new Date().getHours();
  if (hour < 12) return `Good morning, ${firstName}`;
  if (hour < 17) return `Good afternoon, ${firstName}`;
  return `Good evening, ${firstName}`;
});

const headerDateLabel = computed<string>(() => {
  const iso = dashboardStore.readiness?.date ?? todayIsoDate();
  return formatShortDate(iso);
});

const todaySessionSummary = computed<string | undefined>(() => {
  const sessions = dashboardStore.todayScheduleDay?.sessions ?? [];
  const primary = sessions.find((s) => s.plan_priority === 'primary') ?? sessions[0];
  if (!primary) return undefined;
  return `${primary.title} · ${formatMinutesCompact(primary.planned_duration_min)} · ${Math.round(primary.planned_load)} TSS`;
});

const primaryPlanAdherence = computed<number | undefined>(() => {
  const primary = dashboardStore.sortedPlans.find((p) => p.priority === 'primary');
  return primary?.adherence_pct;
});

const hasBlockingEmptyError = computed<boolean>(() =>
  Boolean(
    dashboardStore.errorReadiness || dashboardStore.errorPlans || dashboardStore.errorSchedule,
  ),
);

const showGlobalEmpty = computed<boolean>(
  () =>
    !dashboardStore.isInitialLoading && !dashboardStore.hasAnyData && !hasBlockingEmptyError.value,
);

async function handleSync(): Promise<void> {
  try {
    const job = await dashboardStore.triggerSync();
    if (job) {
      toast.success(
        'Garmin sync completed',
        `${job.counts.activities_upserted} activities · ${job.counts.wellness_days_upserted} wellness days`,
      );
    }
  } catch {
    if (dashboardStore.syncError) {
      toast.warning('Sync attention needed', dashboardStore.syncError);
    }
  }
}

async function handleAcceptProposal(proposalId: string): Promise<void> {
  try {
    await dashboardStore.acceptProposal(proposalId);
    toast.success('Adaptation applied', 'Today’s unified schedule has been updated.');
  } catch {
    toast.error('Failed to apply adaptation', dashboardStore.errorProposals ?? undefined);
  }
}

async function handleDismissProposal(proposalId: string): Promise<void> {
  try {
    await dashboardStore.dismissProposal(proposalId);
    toast.info('Proposal dismissed', 'Original sessions remain scheduled.');
  } catch {
    toast.error('Failed to dismiss proposal', dashboardStore.errorProposals ?? undefined);
  }
}

async function handleDiscussProposal(proposalId: string): Promise<void> {
  try {
    const conversationId = await dashboardStore.escalateProposal(proposalId);
    await router.push({
      path: '/coach',
      query: { conversation_id: conversationId, proposal_id: proposalId },
    });
  } catch {
    toast.error('Unable to open Coach', dashboardStore.errorProposals ?? undefined);
  }
}

function handleOpenLifeEvent(): void {
  if (!readinessStore) {
    void router.push('/readiness');
    return;
  }
  lifeEventError.value = null;
  lifeEventModalOpen.value = true;
}

async function handleCreateLifeEvent(payload: CreateLifeEventRequest): Promise<void> {
  if (!readinessStore) return;
  lifeEventError.value = null;
  try {
    const res = await readinessStore.createLifeEvent(payload);
    lifeEventModalOpen.value = false;
    toast.success(
      'Life event logged',
      `Readiness score updated (${Math.round(res.readiness_score)}).`,
    );
    await dashboardStore.loadDashboard();
  } catch (err: unknown) {
    lifeEventError.value = err instanceof Error ? err.message : 'Unable to save life event.';
  }
}

onMounted(() => {
  void dashboardStore.loadDashboard();
});
</script>

<template>
  <AppShell title="Today" :pending-proposals-count="dashboardStore.pendingProposalsCount">
    <template #sync>
      <SyncNowControl
        compact
        :sync-status="dashboardStore.syncStatus"
        :syncing="dashboardStore.syncing"
        :cooldown-secs="dashboardStore.syncCooldownSecs"
        @sync="handleSync"
      />
    </template>

    <div class="sb-dash">
      <header class="sb-dash__header">
        <div class="sb-dash__title-group">
          <h1 class="sb-dash__h1">{{ greeting }}</h1>
          <span class="font-telemetry sb-dash__date">{{ headerDateLabel }}</span>
        </div>

        <SyncNowControl
          :sync-status="dashboardStore.syncStatus"
          :backfill="dashboardStore.backfillState"
          :syncing="dashboardStore.syncing"
          :cooldown-secs="dashboardStore.syncCooldownSecs"
          :error="dashboardStore.syncError"
          @sync="handleSync"
        />
      </header>

      <BaseCard v-if="showGlobalEmpty">
        <BaseEmptyState
          title="No telemetry synced yet"
          description="Connect Garmin in Settings to start with a 42-day sync (expandable up to 5 years anytime), or run your first Sync Now."
        >
          <template #action>
            <BaseButton variant="primary" :loading="dashboardStore.syncing" @click="handleSync">
              <template #leading>
                <RefreshCw :size="15" aria-hidden="true" />
              </template>
              Sync Now
            </BaseButton>
            <BaseButton variant="secondary" @click="router.push('/settings#data-sync')">
              Configure Garmin in Settings
            </BaseButton>
          </template>
        </BaseEmptyState>
      </BaseCard>

      <template v-else>
        <!-- Hero Recovery Row: 5 / 7 split -->
        <section class="sb-dash__hero-grid" aria-label="Daily readiness and adaptive proposal">
          <div class="sb-dash__col-5">
            <SkeletonLoader
              v-if="dashboardStore.loadingReadiness && !dashboardStore.readiness"
              variant="card"
              label="Loading readiness overview"
            />
            <BaseCard
              v-else-if="dashboardStore.errorReadiness && !dashboardStore.readiness"
              accent="rest"
            >
              <div class="sb-inline-err" role="alert">
                <AlertCircle :size="16" aria-hidden="true" />
                <div class="sb-inline-err__body">
                  <p class="sb-inline-err__msg">{{ dashboardStore.errorReadiness }}</p>
                  <BaseButton variant="secondary" size="sm" @click="dashboardStore.loadReadiness()">
                    Retry readiness
                  </BaseButton>
                </div>
              </div>
            </BaseCard>
            <ReadinessHeroCard
              v-else-if="dashboardStore.readiness"
              :overview="dashboardStore.readiness"
              compact
              :today-session-summary="todaySessionSummary"
              @log-life-event="handleOpenLifeEvent"
              @inspect-readiness="router.push('/readiness')"
            />
          </div>

          <div class="sb-dash__col-7">
            <SkeletonLoader
              v-if="dashboardStore.loadingProposals && dashboardStore.proposals.length === 0"
              variant="card"
              label="Loading adaptive proposals"
            />
            <BaseCard v-else-if="dashboardStore.errorProposals" accent="rest">
              <div class="sb-inline-err" role="alert">
                <AlertCircle :size="16" aria-hidden="true" />
                <div class="sb-inline-err__body">
                  <p class="sb-inline-err__msg">{{ dashboardStore.errorProposals }}</p>
                  <BaseButton variant="secondary" size="sm" @click="dashboardStore.loadProposals()">
                    Retry proposals
                  </BaseButton>
                </div>
              </div>
            </BaseCard>
            <ProactiveProposalBanner
              v-else
              :proposal="dashboardStore.activeProposal"
              :busy="dashboardStore.mutatingProposalId !== null"
              :primary-adherence-pct="primaryPlanAdherence"
              :tomorrow-day="dashboardStore.tomorrowScheduleDay"
              @accept="handleAcceptProposal"
              @dismiss="handleDismissProposal"
              @discuss="handleDiscussProposal"
            />
          </div>
        </section>

        <!-- Key Telemetry Strip (respecting user metric toggles) -->
        <section aria-label="Key physiology and load telemetry">
          <div
            v-if="dashboardStore.loadingTrends && dashboardStore.trendPoints.length === 0"
            class="sb-dash__skel-strip"
          >
            <BaseCard v-for="idx in 4" :key="idx" padding="sm">
              <SkeletonLoader variant="metric" label="Loading telemetry card" />
            </BaseCard>
          </div>
          <BaseCard
            v-else-if="dashboardStore.errorTrends && dashboardStore.trendPoints.length === 0"
            accent="rest"
          >
            <div class="sb-inline-err" role="alert">
              <AlertCircle :size="16" aria-hidden="true" />
              <div class="sb-inline-err__body">
                <p class="sb-inline-err__msg">{{ dashboardStore.errorTrends }}</p>
                <BaseButton
                  variant="secondary"
                  size="sm"
                  @click="dashboardStore.loadTrendsAndWellness()"
                >
                  Retry telemetry
                </BaseButton>
              </div>
            </div>
          </BaseCard>
          <TelemetryMetricsGrid
            v-else
            :readiness="dashboardStore.readiness"
            :trend-points="dashboardStore.trendPoints"
            :wellness-items="dashboardStore.wellnessItems"
            :metric-toggles="toggles?.metrics"
            :units="user?.units ?? 'metric'"
          />
        </section>

        <!-- Today's Unified Schedule & Parallel Plan Progress -->
        <section class="sb-dash__split-grid" aria-label="Today's schedule and active plans">
          <div class="sb-dash__col-7">
            <SkeletonLoader
              v-if="dashboardStore.loadingSchedule && !dashboardStore.schedule"
              variant="card"
              label="Loading today's schedule"
            />
            <BaseCard
              v-else-if="dashboardStore.errorSchedule && !dashboardStore.schedule"
              accent="rest"
            >
              <div class="sb-inline-err" role="alert">
                <AlertCircle :size="16" aria-hidden="true" />
                <div class="sb-inline-err__body">
                  <p class="sb-inline-err__msg">{{ dashboardStore.errorSchedule }}</p>
                  <BaseButton variant="secondary" size="sm" @click="dashboardStore.loadSchedule()">
                    Retry schedule
                  </BaseButton>
                </div>
              </div>
            </BaseCard>
            <UnifiedScheduleCard
              v-else
              :day="dashboardStore.todayScheduleDay"
              :weekly-budget-load="dashboardStore.schedule?.weekly_budget_load"
              :weekly-planned-load="dashboardStore.schedule?.weekly_planned_load"
            />
          </div>

          <div class="sb-dash__col-5">
            <SkeletonLoader
              v-if="dashboardStore.loadingPlans && dashboardStore.plans.length === 0"
              variant="card"
              label="Loading active plans"
            />
            <BaseCard
              v-else-if="dashboardStore.errorPlans && dashboardStore.plans.length === 0"
              accent="rest"
            >
              <div class="sb-inline-err" role="alert">
                <AlertCircle :size="16" aria-hidden="true" />
                <div class="sb-inline-err__body">
                  <p class="sb-inline-err__msg">{{ dashboardStore.errorPlans }}</p>
                  <BaseButton variant="secondary" size="sm" @click="dashboardStore.loadPlans()">
                    Retry plans
                  </BaseButton>
                </div>
              </div>
            </BaseCard>
            <ParallelPlanProgressCard
              v-else
              :plans="dashboardStore.sortedPlans"
              :primary-benchmarks="dashboardStore.primaryBenchmarks"
              :anchor-date="dashboardStore.readiness?.date"
            />
          </div>
        </section>

        <!-- Performance Management Chart (42d / 90d) -->
        <section aria-label="Performance management load chart">
          <BaseCard v-if="dashboardStore.loadingTrends && dashboardStore.trendPoints.length === 0">
            <SkeletonLoader
              variant="chart"
              height="240px"
              label="Loading fitness and fatigue chart"
            />
          </BaseCard>
          <PmcFormChart
            v-else-if="dashboardStore.trendPoints.length > 0"
            :points="dashboardStore.trendPoints"
            :height="240"
            :selected-days="dashboardStore.pmcDays"
            show-window-toggle
            @update:days="dashboardStore.setPmcDays($event)"
          />
        </section>

        <!-- Recent Activities Strip -->
        <section aria-label="Recent activities">
          <BaseCard
            v-if="dashboardStore.loadingActivities && dashboardStore.recentActivities.length === 0"
          >
            <SkeletonLoader variant="table-row" />
            <SkeletonLoader variant="table-row" />
            <SkeletonLoader variant="table-row" />
          </BaseCard>
          <BaseCard
            v-else-if="
              dashboardStore.errorActivities && dashboardStore.recentActivities.length === 0
            "
            accent="rest"
          >
            <div class="sb-inline-err" role="alert">
              <AlertCircle :size="16" aria-hidden="true" />
              <div class="sb-inline-err__body">
                <p class="sb-inline-err__msg">{{ dashboardStore.errorActivities }}</p>
                <BaseButton variant="secondary" size="sm" @click="dashboardStore.loadActivities()">
                  Retry activities
                </BaseButton>
              </div>
            </div>
          </BaseCard>
          <RecentActivitiesCard
            v-else
            :activities="dashboardStore.recentActivities"
            :units="user?.units ?? 'metric'"
          />
        </section>
      </template>
    </div>

    <LifeEventModal
      v-if="hasReadinessApi"
      v-model="lifeEventModalOpen"
      :default-date="dashboardStore.readiness?.date ?? todayIsoDate()"
      :submitting="readinessStore?.mutatingLifeEvent ?? false"
      :server-error="lifeEventError"
      @create="handleCreateLifeEvent"
    />
  </AppShell>
</template>

<style scoped>
.sb-dash {
  display: flex;
  flex-direction: column;
  gap: var(--space-6);
}

@media (min-width: 1024px) {
  .sb-dash {
    gap: var(--space-8);
  }
}

.sb-dash__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-4);
}

.sb-dash__title-group {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-3);
}

.sb-dash__h1 {
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
  scroll-margin-top: var(--topbar-height);
}

.sb-dash__date {
  font-size: var(--text-mono-table);
  color: var(--text-muted);
}

.sb-dash__hero-grid,
.sb-dash__split-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-5);
}

@media (min-width: 1024px) {
  .sb-dash__hero-grid,
  .sb-dash__split-grid {
    grid-template-columns: repeat(12, minmax(0, 1fr));
    align-items: start;
  }

  .sb-dash__col-5 {
    grid-column: span 5 / span 5;
  }

  .sb-dash__col-7 {
    grid-column: span 7 / span 7;
  }
}

.sb-dash__skel-strip {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

@media (min-width: 640px) {
  .sb-dash__skel-strip {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (min-width: 1024px) {
  .sb-dash__skel-strip {
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-5);
  }
}

.sb-inline-err {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2-5);
  color: var(--signal-rest-text);
}

.sb-inline-err__body {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--space-2-5);
}

.sb-inline-err__msg {
  margin: 0;
  font-size: var(--text-body-sm);
}
</style>
