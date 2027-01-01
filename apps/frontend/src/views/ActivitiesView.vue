<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { storeToRefs } from 'pinia';
import { AlertCircle, RefreshCw, Upload } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseBadge, BaseButton, BaseCard, BaseEmptyState, SkeletonLoader } from '@/components/ui';
import { useAuth } from '@/composables/useAuth';
import { useToast } from '@/composables/useToast';
import {
  ActivityFeedList,
  ActivityFilterBar,
  FitUploadModal,
  useActivitiesStore,
} from '@/features/activities';
import type {
  ActivityDateRangePreset,
  ActivitySortField,
  ActivitySport,
  UploadFitParams,
} from '@/features/activities';

const { user } = useAuth();
const toast = useToast();
const activitiesStore = useActivitiesStore();

const {
  sortedItems,
  totalCount,
  hasMore,
  filters,
  sortBy,
  sortDir,
  loadingList,
  loadingMore,
  listError,
  uploadingFit,
  uploadError,
  hasActiveFilters,
} = storeToRefs(activitiesStore);

const uploadModalOpen = ref(false);

const units = computed(() => user.value?.units ?? 'metric');
const timeZone = computed(() => user.value?.timezone);

const countSummary = computed(() => {
  const shown = sortedItems.value.length;
  if (totalCount.value !== null) {
    return `Showing 1–${shown} of ${totalCount.value}`;
  }
  return `Showing ${shown}`;
});

async function handleSportChange(sport: ActivitySport | 'all'): Promise<void> {
  await activitiesStore.setFilters({ sport });
}

async function handleQueryChange(q: string): Promise<void> {
  await activitiesStore.setFilters({ q });
}

async function handleDateRangeChange(dateRange: ActivityDateRangePreset): Promise<void> {
  await activitiesStore.setFilters({ dateRange });
}

async function handleClearFilters(): Promise<void> {
  await activitiesStore.clearFilters();
}

function handleSort(field: ActivitySortField): void {
  activitiesStore.setSort(field);
}

async function handleUploadFit(payload: UploadFitParams): Promise<void> {
  try {
    const created = await activitiesStore.uploadFitFile(payload);
    uploadModalOpen.value = false;
    toast.success('FIT activity imported', created.name);
  } catch {
    // Error is surfaced inside FitUploadModal via uploadError.
  }
}

onMounted(async () => {
  if (sortedItems.value.length === 0) {
    await activitiesStore.fetchActivities(true);
  }
});
</script>

<template>
  <AppShell title="Activities">
    <div class="sb-activities-page">
      <header class="sb-activities-hdr">
        <div class="sb-activities-hdr__title-wrap">
          <h1 class="sb-activities-hdr__title">Activities</h1>
          <BaseBadge
            v-if="!loadingList && sortedItems.length > 0"
            tone="neutral"
            class="font-telemetry"
          >
            {{ countSummary }}
          </BaseBadge>
        </div>

        <BaseButton variant="primary" size="md" @click="uploadModalOpen = true">
          <template #leading>
            <Upload :size="16" aria-hidden="true" />
          </template>
          Upload FIT
        </BaseButton>
      </header>

      <ActivityFilterBar
        :sport="filters.sport"
        :query="filters.q"
        :date-range="filters.dateRange"
        :has-active-filters="hasActiveFilters"
        :disabled="loadingList"
        @update:sport="handleSportChange"
        @update:query="handleQueryChange"
        @update:date-range="handleDateRangeChange"
        @clear="handleClearFilters"
      />

      <BaseCard v-if="loadingList" padding="none">
        <div class="sb-activities-skel">
          <SkeletonLoader v-for="idx in 6" :key="idx" variant="table-row" />
        </div>
      </BaseCard>

      <BaseCard v-else-if="listError" accent="rest">
        <div class="sb-activities-err" role="alert">
          <AlertCircle :size="18" class="sb-activities-err__icon" aria-hidden="true" />
          <div class="sb-activities-err__body">
            <h2 class="sb-activities-err__title">Unable to load activities</h2>
            <p class="sb-activities-err__desc">{{ listError }}</p>
          </div>
          <BaseButton variant="secondary" size="sm" @click="activitiesStore.fetchActivities(true)">
            <template #leading>
              <RefreshCw :size="14" aria-hidden="true" />
            </template>
            Retry
          </BaseButton>
        </div>
      </BaseCard>

      <BaseCard v-else-if="sortedItems.length === 0">
        <BaseEmptyState
          :title="hasActiveFilters ? 'No matching activities' : 'No activities recorded yet'"
          :description="
            hasActiveFilters
              ? 'Try widening your date range, clearing the search query, or switching sport filters.'
              : 'Sync your Garmin Personal API in Settings or upload a .fit activity file to inspect splits and zones.'
          "
        >
          <template #action>
            <BaseButton v-if="hasActiveFilters" variant="secondary" @click="handleClearFilters">
              Clear filters
            </BaseButton>
            <BaseButton v-else variant="primary" @click="uploadModalOpen = true">
              <template #leading>
                <Upload :size="16" aria-hidden="true" />
              </template>
              Upload .fit File
            </BaseButton>
          </template>
        </BaseEmptyState>
      </BaseCard>

      <template v-else>
        <ActivityFeedList
          :activities="sortedItems"
          :sort-by="sortBy"
          :sort-dir="sortDir"
          :units="units"
          :time-zone="timeZone"
          @sort="handleSort"
        />

        <div class="sb-activities-footer">
          <span class="sb-activities-footer__count font-telemetry">{{ countSummary }}</span>
          <BaseButton
            v-if="hasMore"
            variant="secondary"
            size="sm"
            :loading="loadingMore"
            @click="activitiesStore.loadMore()"
          >
            {{ loadingMore ? 'Loading…' : 'Load more activities' }}
          </BaseButton>
        </div>
      </template>
    </div>

    <FitUploadModal
      v-model="uploadModalOpen"
      :uploading="uploadingFit"
      :server-error="uploadError"
      @upload="handleUploadFit"
      @clear-error="activitiesStore.clearUploadError()"
    />
  </AppShell>
</template>

<style scoped>
.sb-activities-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-activities-hdr {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.sb-activities-hdr__title-wrap {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.sb-activities-hdr__title {
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.sb-activities-skel {
  display: flex;
  flex-direction: column;
  padding: var(--space-2) 0;
}

.sb-activities-err {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.sb-activities-err__icon {
  color: var(--signal-rest);
  flex-shrink: 0;
}

.sb-activities-err__body {
  flex: 1;
  min-width: 200px;
}

.sb-activities-err__title {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-activities-err__desc {
  margin: 2px 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-activities-footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  padding: var(--space-2) 0;
}

.sb-activities-footer__count {
  font-size: var(--text-caption);
  color: var(--text-muted);
}
</style>
