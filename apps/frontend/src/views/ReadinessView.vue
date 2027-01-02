<script setup lang="ts">
import { computed, onMounted, ref, useTemplateRef, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { AlertCircle, CalendarPlus, ChevronLeft, ChevronRight } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseButton, BaseCard, BaseEmptyState, SkeletonLoader } from '@/components/ui';
import { useAuth } from '@/composables/useAuth';
import { useToast } from '@/composables/useToast';
import { todayIsoDate } from '@/lib/format';
import {
  AcwrRiskChart,
  ComparisonsSection,
  HrvRhrBaselineChart,
  LifeEventModal,
  LifeEventsLogCard,
  PhysiologyTrendsGrid,
  PmcFormChart,
  ReadinessHeroCard,
  formatMonthYearLabel,
  isAtOrAfterMonth,
  shiftMonthIso,
  useReadinessStore,
} from '@/features/readiness';
import type {
  CreateLifeEventRequest,
  LifeEvent,
  ReadinessWindowDays,
  UpdateLifeEventRequest,
  YearSpanOption,
} from '@/features/readiness';

type ReadinessSubView = 'recovery' | 'comparisons';

const route = useRoute();
const router = useRouter();
const toast = useToast();
const { toggles, user } = useAuth();
const readinessStore = useReadinessStore();

const windowChoices: readonly ReadinessWindowDays[] = [7, 30, 90];
const yearSpanChoices: readonly YearSpanOption[] = [2, 3, 5];

const modalOpen = ref(false);
const editingEvent = ref<LifeEvent | null>(null);
const modalError = ref<string | null>(null);
const comparisonsCeilingDate = ref<string>('');
const tabRecoveryEl = useTemplateRef<HTMLButtonElement>('tabRecoveryEl');
const tabComparisonsEl = useTemplateRef<HTMLButtonElement>('tabComparisonsEl');

const activeView = computed<ReadinessSubView>(() =>
  route.query['view'] === 'comparisons' ? 'comparisons' : 'recovery',
);

const units = computed(() => user.value?.units ?? 'metric');

const subtitleText = computed(() =>
  activeView.value === 'comparisons'
    ? 'Month-over-month momentum, year-over-year volume, and benchmark progression.'
    : 'Physiological baselines, overtraining guardrails, workload ramp, and life-event context.',
);

const activeAsOfDate = computed(
  () => readinessStore.comparisonsAsOfDate || readinessStore.comparisons?.as_of_date || '',
);

const monthStepperLabel = computed(() =>
  activeAsOfDate.value ? formatMonthYearLabel(activeAsOfDate.value) : '—',
);

const disableNextMonth = computed(() => {
  if (!activeAsOfDate.value) return true;
  const ceiling = comparisonsCeilingDate.value || todayIsoDate();
  return isAtOrAfterMonth(activeAsOfDate.value, ceiling);
});

const showYearSpanSelector = computed(
  () => (readinessStore.comparisons?.coverage.years_covered.length ?? 0) >= 2,
);

const visiblePhysiology = computed(() => {
  const m = toggles.value?.metrics;
  if (!m) return undefined;
  return {
    hrv: m.hrv,
    resting_hr: m.resting_hr,
    sleep: m.sleep,
    body_battery: m.body_battery,
    stress: m.stress,
    spo2: m.spo2,
  };
});

const isInitialLoading = computed<boolean>(
  () => readinessStore.loadingOverview || readinessStore.loadingTrends,
);
const hasAnyError = computed<boolean>(
  () => Boolean(readinessStore.errorOverview) || Boolean(readinessStore.errorTrends),
);
const hasNoReadinessData = computed<boolean>(
  () => !readinessStore.overview && readinessStore.trendPoints.length === 0,
);
const showEmptyState = computed<boolean>(
  () => !isInitialLoading.value && !hasAnyError.value && hasNoReadinessData.value,
);

async function ensureComparisonsLoaded(): Promise<void> {
  if (readinessStore.comparisons || readinessStore.loadingComparisons) {
    return;
  }
  const loaded = await readinessStore.loadComparisons();
  if (!comparisonsCeilingDate.value && loaded) {
    comparisonsCeilingDate.value = loaded.as_of_date;
  }
}

async function selectSubView(view: ReadinessSubView): Promise<void> {
  if (activeView.value === view) return;
  await router.replace({
    query:
      view === 'comparisons'
        ? { ...route.query, view: 'comparisons' }
        : { ...route.query, view: undefined },
  });
}

function focusTab(view: ReadinessSubView): void {
  const target = view === 'comparisons' ? tabComparisonsEl.value : tabRecoveryEl.value;
  target?.focus();
}

function handleTabKeydown(event: KeyboardEvent): void {
  let next: ReadinessSubView | null = null;
  if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
    next = activeView.value === 'recovery' ? 'comparisons' : 'recovery';
  } else if (event.key === 'Home') {
    next = 'recovery';
  } else if (event.key === 'End') {
    next = 'comparisons';
  }
  if (!next) return;
  event.preventDefault();
  focusTab(next);
  void selectSubView(next);
}

async function stepMonth(deltaMonths: number): Promise<void> {
  if (!activeAsOfDate.value) return;
  const nextDate = shiftMonthIso(activeAsOfDate.value, deltaMonths);
  await readinessStore.setComparisonsAsOfDate(nextDate);
}

function openCreateModal(): void {
  editingEvent.value = null;
  modalError.value = null;
  modalOpen.value = true;
}

function openEditModal(event: LifeEvent): void {
  editingEvent.value = event;
  modalError.value = null;
  modalOpen.value = true;
}

async function handleCreateEvent(payload: CreateLifeEventRequest): Promise<void> {
  modalError.value = null;
  try {
    const result = await readinessStore.createLifeEvent(payload);
    modalOpen.value = false;
    toast.success(
      'Life event logged',
      result.proposal_id
        ? 'An adaptive schedule proposal was generated.'
        : `Readiness score updated (${Math.round(result.readiness_score)}).`,
    );
  } catch (err: unknown) {
    modalError.value = err instanceof Error ? err.message : 'Unable to save life event.';
  }
}

async function handleUpdateEvent(eventId: string, payload: UpdateLifeEventRequest): Promise<void> {
  modalError.value = null;
  try {
    await readinessStore.updateLifeEvent(eventId, payload);
    modalOpen.value = false;
    editingEvent.value = null;
    toast.success('Life event updated');
  } catch (err: unknown) {
    modalError.value = err instanceof Error ? err.message : 'Unable to update life event.';
  }
}

async function handleDeleteEvent(eventId: string): Promise<void> {
  try {
    await readinessStore.deleteLifeEvent(eventId);
    toast.info('Life event removed', 'Readiness context refreshed.');
  } catch {
    toast.error('Failed to remove life event', readinessStore.errorLifeEvents ?? undefined);
  }
}

watch(
  activeView,
  (view) => {
    if (view === 'comparisons') {
      void ensureComparisonsLoaded();
    }
  },
  { immediate: true },
);

onMounted(() => {
  void readinessStore.loadAll(readinessStore.selectedDays);
});
</script>

<template>
  <AppShell title="Readiness & Recovery">
    <div class="sb-readiness">
      <header class="sb-readiness__header">
        <div>
          <h1 class="sb-readiness__h1">Readiness &amp; Recovery</h1>
          <p class="sb-readiness__subtitle">{{ subtitleText }}</p>
        </div>

        <div class="sb-readiness__header-right">
          <div
            class="sb-window-switch"
            role="tablist"
            aria-label="Readiness view mode"
            @keydown="handleTabKeydown"
          >
            <button
              id="tab-recovery"
              ref="tabRecoveryEl"
              type="button"
              role="tab"
              :aria-selected="activeView === 'recovery'"
              aria-controls="panel-recovery"
              :tabindex="activeView === 'recovery' ? 0 : -1"
              :class="[
                'sb-window-switch__btn',
                'sb-view-tab',
                { 'sb-window-switch__btn--active': activeView === 'recovery' },
              ]"
              @click="selectSubView('recovery')"
            >
              Recovery &amp; Baselines
            </button>
            <button
              id="tab-comparisons"
              ref="tabComparisonsEl"
              type="button"
              role="tab"
              :aria-selected="activeView === 'comparisons'"
              aria-controls="panel-comparisons"
              :tabindex="activeView === 'comparisons' ? 0 : -1"
              :class="[
                'sb-window-switch__btn',
                'sb-view-tab',
                { 'sb-window-switch__btn--active': activeView === 'comparisons' },
              ]"
              @click="selectSubView('comparisons')"
            >
              MoM &amp; YoY
            </button>
          </div>

          <div v-if="activeView === 'recovery'" class="sb-readiness__controls">
            <div class="sb-window-switch" role="radiogroup" aria-label="Trend time window">
              <button
                v-for="days in windowChoices"
                :key="days"
                type="button"
                role="radio"
                :aria-checked="readinessStore.selectedDays === days"
                :class="[
                  'sb-window-switch__btn',
                  { 'sb-window-switch__btn--active': readinessStore.selectedDays === days },
                ]"
                @click="readinessStore.setWindowDays(days)"
              >
                {{ days }}d
              </button>
            </div>

            <BaseButton variant="primary" size="md" @click="openCreateModal">
              <template #leading>
                <CalendarPlus :size="16" aria-hidden="true" />
              </template>
              Log Life Event
            </BaseButton>
          </div>

          <div v-else class="sb-readiness__controls">
            <div class="sb-month-stepper" role="group" aria-label="Reference month">
              <button
                type="button"
                class="sb-month-stepper__btn"
                aria-label="Previous month"
                :disabled="!activeAsOfDate || readinessStore.loadingComparisons"
                @click="stepMonth(-1)"
              >
                <ChevronLeft :size="16" aria-hidden="true" />
              </button>
              <span class="sb-month-stepper__label font-telemetry">{{ monthStepperLabel }}</span>
              <button
                type="button"
                class="sb-month-stepper__btn"
                aria-label="Next month"
                :disabled="disableNextMonth || readinessStore.loadingComparisons"
                @click="stepMonth(1)"
              >
                <ChevronRight :size="16" aria-hidden="true" />
              </button>
            </div>

            <div
              v-if="showYearSpanSelector"
              class="sb-window-switch"
              role="radiogroup"
              aria-label="Comparison year span"
            >
              <button
                v-for="span in yearSpanChoices"
                :key="span"
                type="button"
                role="radio"
                :aria-checked="readinessStore.comparisonsYears === span"
                :class="[
                  'sb-window-switch__btn',
                  { 'sb-window-switch__btn--active': readinessStore.comparisonsYears === span },
                ]"
                @click="readinessStore.setComparisonsYears(span)"
              >
                {{ span }}y
              </button>
            </div>
          </div>
        </div>
      </header>

      <div
        v-if="activeView === 'comparisons'"
        id="panel-comparisons"
        role="tabpanel"
        aria-labelledby="tab-comparisons"
      >
        <ComparisonsSection
          :report="readinessStore.comparisons"
          :loading="readinessStore.loadingComparisons"
          :error="readinessStore.errorComparisons"
          :units="units"
          @retry="readinessStore.loadComparisons()"
        />
      </div>

      <div
        v-else
        id="panel-recovery"
        role="tabpanel"
        aria-labelledby="tab-recovery"
        class="sb-readiness__panel"
      >
        <BaseCard v-if="showEmptyState">
          <BaseEmptyState
            title="No readiness telemetry yet"
            description="Sync your wearable wellness data or log a life event to start tracking recovery baselines."
          >
            <template #action>
              <BaseButton variant="primary" @click="openCreateModal">
                Log First Life Event
              </BaseButton>
            </template>
          </BaseEmptyState>
        </BaseCard>

        <template v-else>
          <!-- Recovery Status Banner / Hero Card -->
          <section aria-label="Recovery status and guardrails">
            <SkeletonLoader
              v-if="readinessStore.loadingOverview && !readinessStore.overview"
              variant="card"
              label="Loading readiness status"
            />
            <BaseCard
              v-else-if="readinessStore.errorOverview && !readinessStore.overview"
              accent="rest"
            >
              <div class="sb-inline-err" role="alert">
                <AlertCircle :size="16" aria-hidden="true" />
                <div class="sb-inline-err__body">
                  <p class="sb-inline-err__msg">{{ readinessStore.errorOverview }}</p>
                  <BaseButton variant="secondary" size="sm" @click="readinessStore.loadOverview()">
                    Retry readiness
                  </BaseButton>
                </div>
              </div>
            </BaseCard>
            <ReadinessHeroCard
              v-else-if="readinessStore.overview"
              :overview="readinessStore.overview"
              @log-life-event="openCreateModal"
            />
          </section>

          <!-- 6 Physiology KPI & Sparkline Cards -->
          <section aria-label="Physiological trend cards">
            <div
              v-if="readinessStore.loadingWellness && readinessStore.wellnessItems.length === 0"
              class="sb-readiness__kpi-skel"
            >
              <BaseCard v-for="idx in 6" :key="idx" padding="sm">
                <SkeletonLoader variant="metric" label="Loading metric trend" />
              </BaseCard>
            </div>
            <PhysiologyTrendsGrid
              v-else
              :overview="readinessStore.overview"
              :trend-points="readinessStore.trendPoints"
              :wellness-items="readinessStore.wellnessItems"
              :visible-metrics="visiblePhysiology"
            />
          </section>

          <!-- Charts Row: HRV/RHR Baseline Band + ACWR Risk Zone -->
          <section class="sb-readiness__charts" aria-label="Physiological and ACWR charts">
            <BaseCard
              v-if="readinessStore.loadingTrends && readinessStore.trendPoints.length === 0"
            >
              <SkeletonLoader variant="chart" height="260px" label="Loading HRV baseline chart" />
            </BaseCard>
            <BaseCard
              v-else-if="readinessStore.errorTrends && readinessStore.trendPoints.length === 0"
              accent="rest"
            >
              <div class="sb-inline-err" role="alert">
                <AlertCircle :size="16" aria-hidden="true" />
                <div class="sb-inline-err__body">
                  <p class="sb-inline-err__msg">{{ readinessStore.errorTrends }}</p>
                  <BaseButton variant="secondary" size="sm" @click="readinessStore.loadTrends()">
                    Retry charts
                  </BaseButton>
                </div>
              </div>
            </BaseCard>
            <template v-else-if="readinessStore.trendPoints.length > 0">
              <HrvRhrBaselineChart :points="readinessStore.trendPoints" :height="260" />
              <AcwrRiskChart :points="readinessStore.trendPoints" :height="260" />
            </template>
          </section>

          <!-- CTL / ATL / TSB Form Chart -->
          <section aria-label="Fitness, fatigue, and form chart">
            <BaseCard
              v-if="readinessStore.loadingTrends && readinessStore.trendPoints.length === 0"
            >
              <SkeletonLoader variant="chart" height="280px" label="Loading CTL ATL TSB chart" />
            </BaseCard>
            <PmcFormChart
              v-else-if="readinessStore.trendPoints.length > 0"
              :points="readinessStore.trendPoints"
              :height="280"
            />
          </section>

          <!-- Life Events CRUD Log -->
          <section aria-label="Life events log">
            <SkeletonLoader
              v-if="readinessStore.loadingLifeEvents && readinessStore.lifeEvents.length === 0"
              variant="card"
              label="Loading life events"
            />
            <BaseCard
              v-else-if="readinessStore.errorLifeEvents && readinessStore.lifeEvents.length === 0"
              accent="rest"
            >
              <div class="sb-inline-err" role="alert">
                <AlertCircle :size="16" aria-hidden="true" />
                <div class="sb-inline-err__body">
                  <p class="sb-inline-err__msg">{{ readinessStore.errorLifeEvents }}</p>
                  <BaseButton
                    variant="secondary"
                    size="sm"
                    @click="readinessStore.loadLifeEvents()"
                  >
                    Retry life events
                  </BaseButton>
                </div>
              </div>
            </BaseCard>
            <LifeEventsLogCard
              v-else
              :events="readinessStore.lifeEvents"
              :mutating="readinessStore.mutatingLifeEvent"
              @add="openCreateModal"
              @edit="openEditModal"
              @delete="handleDeleteEvent"
            />
          </section>
        </template>
      </div>
    </div>

    <LifeEventModal
      v-model="modalOpen"
      :editing-event="editingEvent"
      :default-date="readinessStore.overview?.date ?? todayIsoDate()"
      :submitting="readinessStore.mutatingLifeEvent"
      :server-error="modalError"
      @create="handleCreateEvent"
      @update="handleUpdateEvent"
    />
  </AppShell>
</template>

<style scoped>
.sb-readiness,
.sb-readiness__panel {
  display: flex;
  flex-direction: column;
  gap: var(--space-6);
}

@media (min-width: 1024px) {
  .sb-readiness,
  .sb-readiness__panel {
    gap: var(--space-8);
  }
}

.sb-readiness__header {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  justify-content: space-between;
  gap: var(--space-4);
}

.sb-readiness__header-right {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: var(--space-3);
}

@media (max-width: 767px) {
  .sb-readiness__header-right {
    align-items: flex-start;
    width: 100%;
  }
}

.sb-readiness__h1 {
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.sb-readiness__subtitle {
  margin: var(--space-1) 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-readiness__controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.sb-window-switch {
  display: inline-flex;
  padding: 3px;
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-window-switch__btn {
  min-width: 44px;
  min-height: 36px;
  padding: 0 var(--space-3);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: var(--text-body-sm);
  font-weight: 600;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-view-tab {
  font-family: var(--font-body);
  white-space: nowrap;
}

.sb-window-switch__btn--active {
  background-color: var(--bg-surface);
  color: var(--brand-primary);
  box-shadow: var(--shadow-xs);
}

.sb-month-stepper {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  padding: 3px;
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-month-stepper__btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-month-stepper__btn:hover:not(:disabled) {
  background-color: var(--bg-surface);
  color: var(--brand-primary);
}

.sb-month-stepper__btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.sb-month-stepper__label {
  min-width: 82px;
  text-align: center;
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

@media (pointer: coarse) {
  .sb-window-switch__btn,
  .sb-month-stepper__btn {
    min-height: var(--space-11);
    min-width: var(--space-11);
  }
}

.sb-readiness__kpi-skel {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

@media (min-width: 640px) {
  .sb-readiness__kpi-skel {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (min-width: 1024px) {
  .sb-readiness__kpi-skel {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-5);
  }
}

.sb-readiness__charts {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-5);
}

@media (min-width: 1024px) {
  .sb-readiness__charts {
    grid-template-columns: repeat(2, minmax(0, 1fr));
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
