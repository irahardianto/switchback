<script setup lang="ts">
import { computed, onMounted } from 'vue';
import { useRouter } from 'vue-router';
import { storeToRefs } from 'pinia';
import { AlertCircle, RefreshCw } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseBadge, BaseButton, BaseCard, BaseEmptyState, SkeletonLoader } from '@/components/ui';
import { useToast } from '@/composables/useToast';
import {
  ProposalDiffCard,
  ProposalStatusTabs,
  SituationalBriefCard,
  useProposalsStore,
} from '@/features/proposals';
import type { ProposalResponse } from '@/features/proposals';

const router = useRouter();
const toast = useToast();
const proposalsStore = useProposalsStore();
const {
  activeFilter,
  loading,
  error,
  actionError,
  pendingCount,
  acceptedCount,
  dismissedCount,
  totalCount,
  filteredProposals,
  activeBriefProposal,
} = storeToRefs(proposalsStore);

const emptyTitle = computed(() => {
  if (activeFilter.value === 'pending') {
    return 'All clear — your recovery signals support your current plan';
  }
  if (activeFilter.value === 'accepted') {
    return 'No accepted adaptations yet';
  }
  if (activeFilter.value === 'dismissed') {
    return 'No dismissed proposals';
  }
  return 'No adaptive proposals recorded yet';
});

const emptyDescription = computed(() => {
  if (activeFilter.value === 'pending') {
    return 'When overnight HRV, sleep debt, or ACWR shifts warrant a schedule adjustment, Switchback will stage a before/after diff here.';
  }
  return 'Adaptation history populates as morning syncs and life events trigger plan reviews.';
});

async function handleAccept(proposal: ProposalResponse): Promise<void> {
  try {
    const result = await proposalsStore.acceptProposal(proposal.proposal_id);
    if (!result) return;
    toast.success(
      'Adaptation applied',
      `${result.updated_session_ids.length} session(s) updated across your unified schedule.`,
    );
  } catch {
    toast.error('Could not apply adaptation', actionError.value ?? 'Please try again.');
  }
}

async function handleDismiss(proposal: ProposalResponse): Promise<void> {
  try {
    const updated = await proposalsStore.dismissProposal(proposal.proposal_id);
    if (!updated) return;
    toast.info('Proposal dismissed', 'Original sessions remain unchanged on your schedule.');
  } catch {
    toast.error('Could not dismiss proposal', actionError.value ?? 'Please try again.');
  }
}

async function handleDiscuss(proposal: ProposalResponse): Promise<void> {
  const isDecidable = proposal.status === 'pending' || proposal.status === 'escalated';
  if (!isDecidable) {
    await router.push({
      path: '/coach',
      query: {
        proposal_id: proposal.proposal_id,
        ...(proposal.escalated_conversation_id
          ? { conversation_id: proposal.escalated_conversation_id }
          : {}),
      },
    });
    return;
  }

  try {
    const escalated = await proposalsStore.escalateProposal(proposal.proposal_id);
    if (!escalated) return;
    await router.push({
      path: '/coach',
      query: {
        conversation_id: escalated.conversation_id,
        proposal_id: proposal.proposal_id,
      },
    });
  } catch {
    toast.error('Could not open AI Coach thread', actionError.value ?? 'Please try again.');
  }
}

onMounted(async () => {
  await proposalsStore.fetchProposals();
});
</script>

<template>
  <AppShell title="Proposals" :pending-proposals-count="pendingCount">
    <div class="sb-proposals-view">
      <header class="sb-proposals-view__header">
        <div>
          <h1 class="sb-proposals-view__title">Proposals</h1>
          <p class="sb-proposals-view__subtitle">
            Adaptive training triage inbox &amp; decision audit trail across your parallel plans.
          </p>
        </div>
      </header>

      <ProposalStatusTabs
        :active="activeFilter"
        :pending-count="pendingCount"
        :accepted-count="acceptedCount"
        :dismissed-count="dismissedCount"
        :total-count="totalCount"
        @update:active="proposalsStore.setFilter($event)"
      />

      <div class="sb-proposals-layout">
        <div class="sb-proposals-main" role="tabpanel">
          <!-- Loading State -->
          <template v-if="loading && totalCount === 0">
            <SkeletonLoader variant="card" label="Loading adaptive proposals" />
            <SkeletonLoader variant="card" label="Loading proposal details" />
          </template>

          <!-- Error State -->
          <BaseCard v-else-if="error && totalCount === 0" accent="rest">
            <div class="sb-proposals-error" role="alert">
              <div class="sb-proposals-error__copy">
                <AlertCircle :size="18" class="sb-proposals-error__icon" aria-hidden="true" />
                <div>
                  <h2 class="sb-proposals-error__heading">Unable to load proposals</h2>
                  <p class="sb-proposals-error__detail">{{ error }}</p>
                </div>
              </div>
              <BaseButton variant="secondary" size="sm" @click="proposalsStore.fetchProposals()">
                <template #leading>
                  <RefreshCw :size="14" aria-hidden="true" />
                </template>
                Retry
              </BaseButton>
            </div>
          </BaseCard>

          <!-- Empty State -->
          <BaseCard v-else-if="filteredProposals.length === 0">
            <BaseEmptyState :title="emptyTitle" :description="emptyDescription" />
          </BaseCard>

          <!-- Proposals Stack -->
          <template v-else>
            <SituationalBriefCard
              v-if="activeFilter === 'pending' && activeBriefProposal"
              :proposal="activeBriefProposal"
            />

            <div class="sb-proposals-stack">
              <ProposalDiffCard
                v-for="proposal in filteredProposals"
                :key="proposal.proposal_id"
                :proposal="proposal"
                :busy="proposalsStore.isProposalBusy(proposal.proposal_id)"
                :busy-action="proposalsStore.getBusyAction(proposal.proposal_id)"
                @accept="handleAccept"
                @dismiss="handleDismiss"
                @discuss="handleDiscuss"
              />
            </div>
          </template>
        </div>

        <!-- Decision Summary Rail -->
        <aside class="sb-proposals-rail" aria-label="Adaptation decision summary">
          <BaseCard padding="sm">
            <template #header>
              <h2 class="sb-rail__title">Triage Summary</h2>
            </template>

            <dl class="sb-rail__stats">
              <div class="sb-rail__row">
                <dt class="sb-rail__label">Pending Review</dt>
                <dd class="font-telemetry sb-rail__val">
                  <BaseBadge :tone="pendingCount > 0 ? 'caution' : 'ready'" dot>
                    {{ pendingCount }}
                  </BaseBadge>
                </dd>
              </div>
              <div class="sb-rail__row">
                <dt class="sb-rail__label">Applied (30d)</dt>
                <dd class="font-telemetry sb-rail__val">{{ acceptedCount }}</dd>
              </div>
              <div class="sb-rail__row">
                <dt class="sb-rail__label">Dismissed (30d)</dt>
                <dd class="font-telemetry sb-rail__val">{{ dismissedCount }}</dd>
              </div>
            </dl>

            <p class="sb-rail__note">
              Primary race goals are protected first. Supporting plans absorb volume trims before
              threshold or long-run quality is shifted.
            </p>
          </BaseCard>
        </aside>
      </div>
    </div>
  </AppShell>
</template>

<style scoped>
.sb-proposals-view {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
  min-width: 0;
}

.sb-proposals-view__header {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--space-3);
}

.sb-proposals-view__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  line-height: 1.2;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.sb-proposals-view__subtitle {
  margin: var(--space-1) 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-proposals-layout {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-6);
  align-items: start;
}

@media (min-width: 1280px) {
  .sb-proposals-layout {
    grid-template-columns: minmax(0, 860px) minmax(240px, 1fr);
  }
}

.sb-proposals-main {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
  min-width: 0;
}

.sb-proposals-stack {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-proposals-error {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.sb-proposals-error__copy {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2-5);
}

.sb-proposals-error__icon {
  color: var(--signal-rest);
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-proposals-error__heading {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-proposals-error__detail {
  margin: var(--space-1) 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-rail__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-rail__stats {
  display: flex;
  flex-direction: column;
  gap: var(--space-2-5);
  margin: 0;
}

.sb-rail__row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-rail__label {
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-rail__val {
  margin: 0;
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-rail__note {
  margin: var(--space-4) 0 0;
  padding-top: var(--space-3);
  border-top: 1px solid var(--border-hairline);
  font-size: var(--text-caption);
  line-height: 1.5;
  color: var(--text-muted);
}
</style>
