<script setup lang="ts">
import { LogOut, ShieldCheck } from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard } from '@/components/ui';
import type { AuthMeResponse } from '../types';

interface Props {
  user: AuthMeResponse | null;
  signingOut?: boolean | undefined;
}

withDefaults(defineProps<Props>(), {
  signingOut: false,
});

const emit = defineEmits<{
  signOut: [];
}>();
</script>

<template>
  <BaseCard id="account">
    <template #header>
      <div class="sb-set-hdr">
        <div>
          <h2 class="sb-set-hdr__title">Account &amp; Access</h2>
          <p class="sb-set-hdr__sub">Allowlisted athlete session and authentication mode.</p>
        </div>
        <BaseBadge tone="ready">
          <ShieldCheck :size="12" aria-hidden="true" />
          <span>Allowlisted</span>
        </BaseBadge>
      </div>
    </template>

    <div v-if="user" class="sb-acct">
      <div class="sb-acct__row">
        <span class="sb-acct__label">Athlete</span>
        <span class="sb-acct__val">{{ user.display_name }}</span>
      </div>
      <div class="sb-acct__row">
        <span class="sb-acct__label">Email</span>
        <span class="sb-acct__val font-telemetry">{{ user.email }}</span>
      </div>
      <div class="sb-acct__row">
        <span class="sb-acct__label">Auth Mode</span>
        <BaseBadge tone="neutral">{{ user.auth_mode }}</BaseBadge>
      </div>
    </div>

    <template #footer>
      <span class="sb-set-foot-note">AGPL-3.0 · Data scoped strictly to your athlete UID.</span>
      <BaseButton variant="secondary" size="sm" :loading="signingOut" @click="emit('signOut')">
        <template #leading>
          <LogOut :size="14" aria-hidden="true" />
        </template>
        Sign Out
      </BaseButton>
    </template>
  </BaseCard>
</template>

<style scoped>
.sb-set-hdr {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  width: 100%;
}

.sb-set-hdr__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-set-hdr__sub {
  margin: 2px 0 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-acct {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-acct__row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  padding-bottom: var(--space-2-5);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-acct__row:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}

.sb-acct__label {
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-acct__val {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-set-foot-note {
  font-size: var(--text-caption);
  color: var(--text-muted);
}
</style>
