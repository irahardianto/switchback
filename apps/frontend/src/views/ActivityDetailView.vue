<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { AlertCircle, ArrowLeft, RefreshCw } from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { AppShell } from '@/components/layout';
import { BaseButton, BaseCard, BaseEmptyState, SkeletonLoader } from '@/components/ui';
import { useAuth } from '@/composables/useAuth';
import { useToast } from '@/composables/useToast';
import {
  ActivityDetailHeader,
  ActivityLapsCard,
  FitTelemetryStatusBanner,
  FitUploadModal,
  TelemetryStreamChart,
  ZoneDistributionBars,
  isActivityFitParsed,
  useActivitiesStore,
} from '@/features/activities';
import type { UploadFitParams } from '@/features/activities';

const route = useRoute();
const router = useRouter();
const toast = useToast();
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
  fitFetchState,
  fitFetchError,
  fitRetryAfterSecs,
  uploadingFit,
  uploadError,
} = storeToRefs(activitiesStore);

const uploadModalOpen = ref(false);

const activityId = computed(() => {
  const raw = route.params['id'];
  if (typeof raw === 'string') return raw;
  if (Array.isArray(raw) && typeof raw[0] === 'string') return raw[0];
  return '';
});

const units = computed(() => user.value?.units ?? 'metric');
const timeZone = computed(() => user.value?.timezone);
const pageTitle = computed(() => currentDetail.value?.name ?? 'Activity Detail');

const canFetchFromProvider = computed(() => {
  const detail = currentDetail.value;
  if (!detail) return false;
  return detail.source !== 'manual' && detail.source !== 'fit_upload';
});

const hasParsedStreams = computed(() => {
  const detail = currentDetail.value;
  return Boolean(detail && isActivityFitParsed(detail) && detail.has_streams);
});

const isParsedWithoutStreams = computed(() => {
  const detail = currentDetail.value;
  return Boolean(detail && isActivityFitParsed(detail) && !detail.has_streams);
});

const showStreamChart = computed(() => hasParsedStreams.value && currentStreams.value !== null);

function openUploadModal(): void {
  activitiesStore.clearUploadError();
  uploadModalOpen.value = true;
}

async function handleFitUpload(payload: UploadFitParams): Promise<void> {
  try {
    const uploaded = await activitiesStore.uploadFitFile(payload);
    uploadModalOpen.value = false;
    toast.success('FIT file parsed', 'Streams and zones updated.');
    if (uploaded.activity_id !== activityId.value) {
      await router.push(`/activities/${encodeURIComponent(uploaded.activity_id)}`);
    }
  } catch {
    // Error message is surfaced reactively via `uploadError` inside FitUploadModal.
  }
}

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
        <ActivityDetailHeader
          :activity="currentDetail"
          :units="units"
          :time-zone="timeZone"
          :fit-fetch-state="fitFetchState"
        />

        <BaseCard v-if="loadingStreams">
          <SkeletonLoader variant="chart" height="240px" label="Loading telemetry streams" />
        </BaseCard>

        <div v-else-if="showStreamChart && currentStreams" class="sb-stream-fade">
          <TelemetryStreamChart
            :streams="currentStreams"
            :sport="currentDetail.sport"
            :units="units"
            allow-upload
            @upload-fit="openUploadModal"
          />
        </div>

        <BaseCard v-else-if="streamsError" accent="caution">
          <div class="sb-act-detail-err" role="alert">
            <AlertCircle :size="18" class="sb-act-detail-err__caution-icon" aria-hidden="true" />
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

        <FitTelemetryStatusBanner
          v-else
          :fit-fetch-state="fitFetchState"
          :error-message="fitFetchError"
          :retry-after-secs="fitRetryAfterSecs"
          :can-fetch-from-provider="canFetchFromProvider && !isParsedWithoutStreams"
          :parsed-no-channels="isParsedWithoutStreams"
          @fetch-fit="activitiesStore.parseCurrentFit()"
          @upload-fit="openUploadModal"
        />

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

    <FitUploadModal
      v-model="uploadModalOpen"
      :uploading="uploadingFit"
      :server-error="uploadError"
      @upload="handleFitUpload"
      @clear-error="activitiesStore.clearUploadError()"
    />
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

.sb-act-detail-err__caution-icon {
  color: var(--signal-caution);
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

.sb-stream-fade {
  animation: fade-rise var(--duration-moderate) var(--ease-out-expo);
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
