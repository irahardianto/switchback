<script setup lang="ts">
import { computed, watch } from 'vue';
import { useRoute } from 'vue-router';
import { AlertCircle, ArrowLeft, Info, RefreshCw } from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { AppShell } from '@/components/layout';
import { BaseButton, BaseCard, BaseEmptyState, SkeletonLoader } from '@/components/ui';
import { useAuth } from '@/composables/useAuth';
import {
  ActivityDetailHeader,
  ActivityLapsCard,
  TelemetryStreamChart,
  ZoneDistributionBars,
  useActivitiesStore,
} from '@/features/activities';

const route = useRoute();
const { user } = useAuth();
const activitiesStore = useActivitiesStore();

const {
  currentDetail,
  currentStreams,
  loadingDetail,
  loadingStreams,
  detailError,
  detailNotFound,
  streamsError,
} = storeToRefs(activitiesStore);

const activityId = computed(() => {
  const raw = route.params['id'];
  if (typeof raw === 'string') return raw;
  if (Array.isArray(raw) && typeof raw[0] === 'string') return raw[0];
  return '';
});

const units = computed(() => user.value?.units ?? 'metric');
const timeZone = computed(() => user.value?.timezone);

const pageTitle = computed(() => currentDetail.value?.name ?? 'Activity Detail');

watch(
  activityId,
  async (id) => {
    if (id) {
      await activitiesStore.fetchActivityDetail(id);
    }
  },
  { immediate: true },
);
</script>

<template>
  <AppShell :title="pageTitle">
    <div class="sb-act-detail-page">
      <template v-if="loadingDetail">
        <div class="sb-act-detail-skel">
          <SkeletonLoader variant="card" />
          <div class="sb-act-detail-skel__kpis">
            <BaseCard v-for="idx in 6" :key="idx" padding="sm">
              <SkeletonLoader variant="metric" />
            </BaseCard>
          </div>
          <BaseCard>
            <SkeletonLoader variant="chart" height="220px" />
          </BaseCard>
        </div>
      </template>

      <BaseCard v-else-if="detailNotFound">
        <BaseEmptyState
          title="Activity not found"
          description="This workout may have been deleted or belongs to another account."
        >
          <template #action>
            <RouterLink to="/activities" class="sb-back-btn-link">
              <BaseButton variant="primary">
                <template #leading>
                  <ArrowLeft :size="16" aria-hidden="true" />
                </template>
                Back to Activities
              </BaseButton>
            </RouterLink>
          </template>
        </BaseEmptyState>
      </BaseCard>

      <BaseCard v-else-if="detailError" accent="rest">
        <div class="sb-act-detail-err" role="alert">
          <AlertCircle :size="18" class="sb-act-detail-err__icon" aria-hidden="true" />
          <div class="sb-act-detail-err__body">
            <h1 class="sb-act-detail-err__title">Unable to load activity</h1>
            <p class="sb-act-detail-err__desc">{{ detailError }}</p>
          </div>
          <div class="sb-act-detail-err__actions">
            <RouterLink to="/activities" class="sb-back-btn-link">
              <BaseButton variant="ghost" size="sm">Back</BaseButton>
            </RouterLink>
            <BaseButton
              variant="secondary"
              size="sm"
              @click="activitiesStore.fetchActivityDetail(activityId)"
            >
              <template #leading>
                <RefreshCw :size="14" aria-hidden="true" />
              </template>
              Retry
            </BaseButton>
          </div>
        </div>
      </BaseCard>

      <template v-else-if="currentDetail">
        <ActivityDetailHeader :activity="currentDetail" :units="units" :time-zone="timeZone" />

        <BaseCard v-if="loadingStreams">
          <SkeletonLoader variant="chart" height="240px" label="Loading telemetry streams" />
        </BaseCard>

        <TelemetryStreamChart
          v-else-if="currentDetail.has_streams && currentStreams"
          :streams="currentStreams"
          :sport="currentDetail.sport"
          :units="units"
        />

        <BaseCard v-else-if="streamsError" accent="caution">
          <div class="sb-act-detail-err" role="alert">
            <AlertCircle :size="18" class="sb-act-detail-err__icon" aria-hidden="true" />
            <div class="sb-act-detail-err__body">
              <h2 class="sb-act-detail-err__title">Stream telemetry unavailable</h2>
              <p class="sb-act-detail-err__desc">{{ streamsError }}</p>
            </div>
            <BaseButton variant="secondary" size="sm" @click="activitiesStore.retryStreams()">
              <template #leading>
                <RefreshCw :size="14" aria-hidden="true" />
              </template>
              Retry stream
            </BaseButton>
          </div>
        </BaseCard>

        <BaseCard v-else variant="subtle" padding="sm">
          <div class="sb-stream-notice">
            <Info :size="16" class="sb-stream-notice__icon" aria-hidden="true" />
            <p class="sb-stream-notice__text">
              Summary imported. High-resolution stream data isn&apos;t available for this activity.
            </p>
          </div>
        </BaseCard>

        <div class="sb-act-detail-split">
          <ZoneDistributionBars
            :hr-zone-seconds="currentDetail.hr_zone_seconds"
            :power-zone-seconds="currentDetail.power_zone_seconds"
          />

          <ActivityLapsCard
            :laps="currentDetail.laps"
            :sport="currentDetail.sport"
            :units="units"
          />
        </div>
      </template>
    </div>
  </AppShell>
</template>

<style scoped>
.sb-act-detail-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-act-detail-skel {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-act-detail-skel__kpis {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-3);
}

.sb-act-detail-err {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.sb-act-detail-err__icon {
  color: var(--signal-rest);
  flex-shrink: 0;
}

.sb-act-detail-err__body {
  flex: 1;
  min-width: 200px;
}

.sb-act-detail-err__title {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-act-detail-err__desc {
  margin: 2px 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-act-detail-err__actions {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-back-btn-link {
  text-decoration: none;
}

.sb-stream-notice {
  display: flex;
  align-items: center;
  gap: var(--space-2-5);
  color: var(--text-secondary);
}

.sb-stream-notice__icon {
  color: var(--signal-info);
  flex-shrink: 0;
}

.sb-stream-notice__text {
  margin: 0;
  font-size: var(--text-body-sm);
}

.sb-act-detail-split {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-5);
}

@media (min-width: 768px) {
  .sb-act-detail-skel__kpis {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
}

@media (min-width: 1024px) {
  .sb-act-detail-split {
    grid-template-columns: minmax(0, 7fr) minmax(0, 5fr);
    align-items: start;
  }
}
</style>
