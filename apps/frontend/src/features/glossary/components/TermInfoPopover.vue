<script setup lang="ts">
import {
  computed,
  getCurrentInstance,
  nextTick,
  onUnmounted,
  ref,
  useTemplateRef,
  watch,
} from 'vue';
import { ArrowUpRight, BookOpen, Info, X } from 'lucide-vue-next';
import { findGlossaryTerm } from '../search';
import { activeTermPopoverId, createTermPopoverId } from '../popoverState';
import type { GlossaryTermId } from '../types';

interface Props {
  termId: GlossaryTermId;
  /** Optional custom accessible label override for the info icon button. */
  ariaLabel?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  ariaLabel: undefined,
});

const instanceId = createTermPopoverId();
const appRouter = getCurrentInstance()?.appContext.config.globalProperties.$router ?? null;

const triggerEl = useTemplateRef<HTMLButtonElement>('triggerBtn');
const popoverEl = useTemplateRef<HTMLElement>('popoverPanel');

const entry = computed(() => findGlossaryTerm(props.termId));
const isOpen = computed(() => Boolean(entry.value) && activeTermPopoverId.value === instanceId);
const buttonLabel = computed(() => {
  if (props.ariaLabel) return props.ariaLabel;
  if (!entry.value) return 'Learn more';
  return `Learn about ${entry.value.shortLabel} — ${entry.value.fullName}`;
});
const glossaryLocation = computed(() =>
  entry.value ? { path: '/glossary', hash: `#${entry.value.id}` } : { path: '/glossary' },
);
const glossaryHref = computed(() => (entry.value ? `/glossary#${entry.value.id}` : '/glossary'));

const pinned = ref(false);
const popoverStyle = ref<Record<string, string>>({});
const placement = ref<'bottom' | 'top'>('bottom');

const HOVER_CLOSE_DELAY_MS = 180;
const VIEWPORT_MARGIN = 12;
const POPOVER_GAP = 8;
const MOBILE_BREAKPOINT_PX = 768;
const MOBILE_BOTTOM_NAV_PX = 64;

let closeTimer: ReturnType<typeof setTimeout> | null = null;
let rafId: number | null = null;
let listenersAttached = false;

function clearCloseTimer(): void {
  if (closeTimer !== null) {
    clearTimeout(closeTimer);
    closeTimer = null;
  }
}

function cancelScheduledPosition(): void {
  if (
    rafId !== null &&
    typeof window !== 'undefined' &&
    typeof window.cancelAnimationFrame === 'function'
  ) {
    window.cancelAnimationFrame(rafId);
    rafId = null;
  }
}

function supportsFineHover(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return true;
  }
  const hoverQuery = window.matchMedia('(hover: hover) and (pointer: fine)');
  // In jsdom or minimal browsers where matchMedia is stubbed to false for all queries,
  // allow pointerType === 'mouse' events unless coarse pointer is explicitly reported.
  const coarseQuery = window.matchMedia('(pointer: coarse)');
  return hoverQuery.matches || !coarseQuery.matches;
}

function isMousePointer(event: PointerEvent): boolean {
  if (event.pointerType === 'touch' || event.pointerType === 'pen') {
    return false;
  }
  return supportsFineHover();
}

function clampValue(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(value, max));
}

function getViewportBounds(): { vw: number; usableBottom: number } {
  const vv = window.visualViewport;
  const vw = vv?.width ?? window.innerWidth;
  const vh = vv?.height ?? window.innerHeight;
  const bottomReserve = vw < MOBILE_BREAKPOINT_PX ? MOBILE_BOTTOM_NAV_PX : 0;
  const usableBottom = Math.max(VIEWPORT_MARGIN + 120, vh - bottomReserve - VIEWPORT_MARGIN);
  return { vw, usableBottom };
}

function computePopoverCoords(
  rect: DOMRect,
  panelRect: DOMRect | undefined,
  vw: number,
  usableBottom: number,
): { placement: 'top' | 'bottom'; top: number; left: number } {
  const width = Math.min(panelRect?.width || 312, vw - VIEWPORT_MARGIN * 2);
  const height = panelRect?.height || 240;
  const spaceBelow = usableBottom - rect.bottom;
  const spaceAbove = rect.top - VIEWPORT_MARGIN;
  const shouldPlaceAbove = spaceBelow < height + POPOVER_GAP && spaceAbove > spaceBelow;
  const rawTop = shouldPlaceAbove ? rect.top - height - POPOVER_GAP : rect.bottom + POPOVER_GAP;
  const idealLeft = rect.left + rect.width / 2 - width / 2;

  return {
    placement: shouldPlaceAbove ? 'top' : 'bottom',
    top: Math.round(
      clampValue(rawTop, VIEWPORT_MARGIN, Math.max(VIEWPORT_MARGIN, usableBottom - height)),
    ),
    left: Math.round(
      clampValue(
        idealLeft,
        VIEWPORT_MARGIN,
        Math.max(VIEWPORT_MARGIN, vw - width - VIEWPORT_MARGIN),
      ),
    ),
  };
}

function updatePosition(closeIfOffscreen = false): void {
  const trigger = triggerEl.value;
  if (!trigger || typeof window === 'undefined') return;

  const rect = trigger.getBoundingClientRect();
  const { vw, usableBottom } = getViewportBounds();

  // If the trigger scrolled completely out of the visible viewport, dismiss rather than floating detached.
  if (closeIfOffscreen && (rect.bottom < 0 || rect.top > usableBottom)) {
    closePopover(false);
    return;
  }

  const coords = computePopoverCoords(
    rect,
    popoverEl.value?.getBoundingClientRect(),
    vw,
    usableBottom,
  );
  placement.value = coords.placement;
  popoverStyle.value = { top: `${coords.top}px`, left: `${coords.left}px` };
}

function openPopover(asPinned: boolean): void {
  if (!entry.value) return;
  clearCloseTimer();
  pinned.value = asPinned;
  activeTermPopoverId.value = instanceId;
}

function closePopover(restoreFocus = false): void {
  clearCloseTimer();
  cancelScheduledPosition();
  pinned.value = false;
  if (activeTermPopoverId.value === instanceId) {
    activeTermPopoverId.value = null;
  }
  if (restoreFocus) {
    triggerEl.value?.focus({ preventScroll: true });
  }
}

function scheduleHoverClose(): void {
  if (pinned.value) return;
  clearCloseTimer();
  closeTimer = setTimeout(() => {
    if (!pinned.value && activeTermPopoverId.value === instanceId) {
      activeTermPopoverId.value = null;
    }
  }, HOVER_CLOSE_DELAY_MS);
}

function handleTriggerPointerEnter(event: PointerEvent): void {
  if (!isMousePointer(event)) return;
  if (!isOpen.value) {
    openPopover(false);
  } else {
    clearCloseTimer();
  }
}

function handleTriggerPointerLeave(event: PointerEvent): void {
  if (!isMousePointer(event)) return;
  scheduleHoverClose();
}

function handlePanelPointerEnter(event: PointerEvent): void {
  if (!isMousePointer(event)) return;
  clearCloseTimer();
}

function handlePanelPointerLeave(event: PointerEvent): void {
  if (!isMousePointer(event)) return;
  scheduleHoverClose();
}

function handleTriggerClick(): void {
  if (isOpen.value && pinned.value) {
    closePopover(false);
    return;
  }
  openPopover(true);
}

function handlePanelKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Tab' || !popoverEl.value) return;
  const focusables = Array.from(
    popoverEl.value.querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), [tabindex]:not([tabindex="-1"])',
    ),
  );
  if (focusables.length === 0) return;
  const first = focusables[0];
  const last = focusables[focusables.length - 1];
  const active = document.activeElement;

  if (event.shiftKey && (active === first || active === popoverEl.value)) {
    event.preventDefault();
    closePopover(true);
  } else if (!event.shiftKey && active === last) {
    event.preventDefault();
    closePopover(true);
  }
}

function handleDocumentPointerDown(event: Event): void {
  if (!isOpen.value) return;
  const target = event.target as Node | null;
  if (!target) return;
  if (triggerEl.value?.contains(target) || popoverEl.value?.contains(target)) {
    return;
  }
  closePopover(false);
}

function handleDocumentKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && isOpen.value) {
    event.preventDefault();
    event.stopPropagation();
    closePopover(true);
  }
}

function handleViewportChange(): void {
  if (!isOpen.value) return;
  if (typeof window === 'undefined' || typeof window.requestAnimationFrame !== 'function') {
    updatePosition(true);
    return;
  }
  if (rafId !== null) return;
  rafId = window.requestAnimationFrame(() => {
    rafId = null;
    if (isOpen.value) {
      updatePosition(true);
    }
  });
}

function attachGlobalListeners(): void {
  if (listenersAttached || typeof document === 'undefined' || typeof window === 'undefined') {
    return;
  }
  listenersAttached = true;
  document.addEventListener('pointerdown', handleDocumentPointerDown, true);
  document.addEventListener('keydown', handleDocumentKeydown, true);
  window.addEventListener('resize', handleViewportChange);
  window.addEventListener('scroll', handleViewportChange, true);
}

function detachGlobalListeners(): void {
  if (!listenersAttached || typeof document === 'undefined' || typeof window === 'undefined') {
    return;
  }
  listenersAttached = false;
  document.removeEventListener('pointerdown', handleDocumentPointerDown, true);
  document.removeEventListener('keydown', handleDocumentKeydown, true);
  window.removeEventListener('resize', handleViewportChange);
  window.removeEventListener('scroll', handleViewportChange, true);
}

function isPlainPrimaryClick(event: MouseEvent): boolean {
  if (event.button !== 0) return false;
  if (event.metaKey || event.ctrlKey) return false;
  return !event.shiftKey && !event.altKey;
}

function handleGlossaryLinkClick(event: MouseEvent): void {
  closePopover(false);
  if (!appRouter || !isPlainPrimaryClick(event)) {
    return;
  }
  event.preventDefault();
  appRouter.push(glossaryLocation.value).catch((err: unknown) => {
    // Allow fallback full navigation only if SPA push fails unexpectedly.
    if (err instanceof Error && typeof window !== 'undefined') {
      window.location.assign(glossaryHref.value);
    }
  });
}

watch(isOpen, async (open) => {
  if (open) {
    attachGlobalListeners();
    await nextTick();
    if (!isOpen.value) return;
    updatePosition(false);
    // On explicit click / keyboard activation, move focus into the teleported dialog so Tab reaches its link.
    if (pinned.value) {
      popoverEl.value?.focus({ preventScroll: true });
    }
  } else {
    pinned.value = false;
    clearCloseTimer();
    cancelScheduledPosition();
    detachGlobalListeners();
  }
});

onUnmounted(() => {
  clearCloseTimer();
  cancelScheduledPosition();
  detachGlobalListeners();
  if (activeTermPopoverId.value === instanceId) {
    activeTermPopoverId.value = null;
  }
});
</script>

<template>
  <span v-if="entry" class="sb-term-info">
    <button
      ref="triggerBtn"
      type="button"
      class="sb-term-info__trigger"
      :aria-label="buttonLabel"
      :aria-expanded="isOpen"
      :aria-controls="isOpen ? instanceId : undefined"
      aria-haspopup="dialog"
      @click.stop="handleTriggerClick"
      @pointerenter="handleTriggerPointerEnter"
      @pointerleave="handleTriggerPointerLeave"
    >
      <Info :size="13" aria-hidden="true" />
    </button>

    <Teleport v-if="isOpen" to="body">
      <div
        :id="instanceId"
        ref="popoverPanel"
        tabindex="-1"
        :class="['sb-term-popover', `sb-term-popover--${placement}`]"
        :style="popoverStyle"
        role="dialog"
        :aria-label="`${entry.shortLabel} — ${entry.fullName}`"
        @keydown="handlePanelKeydown"
        @pointerenter="handlePanelPointerEnter"
        @pointerleave="handlePanelPointerLeave"
      >
        <div class="sb-term-popover__header">
          <div class="sb-term-popover__title-group">
            <span class="font-telemetry sb-term-popover__code">{{ entry.shortLabel }}</span>
            <span class="sb-term-popover__name">{{ entry.fullName }}</span>
          </div>
          <button
            type="button"
            class="sb-term-popover__close"
            aria-label="Close term explanation"
            @click.stop="closePopover(true)"
          >
            <X :size="14" aria-hidden="true" />
          </button>
        </div>

        <p class="sb-term-popover__summary">{{ entry.briefSummary }}</p>

        <dl class="sb-term-popover__facts">
          <div class="sb-term-popover__fact">
            <dt class="sb-term-popover__fact-label">Impacted by</dt>
            <dd class="sb-term-popover__fact-val">{{ entry.briefImpacts }}</dd>
          </div>
          <div class="sb-term-popover__fact">
            <dt class="sb-term-popover__fact-label">Why it matters</dt>
            <dd class="sb-term-popover__fact-val">{{ entry.briefRelevance }}</dd>
          </div>
        </dl>

        <div class="sb-term-popover__footer">
          <a :href="glossaryHref" class="sb-term-popover__link" @click="handleGlossaryLinkClick">
            <BookOpen :size="13" aria-hidden="true" />
            <span>Learn more in Glossary</span>
            <ArrowUpRight :size="13" aria-hidden="true" />
          </a>
        </div>
      </div>
    </Teleport>
  </span>
</template>

<style scoped>
.sb-term-info {
  display: inline-flex;
  align-items: center;
  vertical-align: middle;
}

.sb-term-info__trigger {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition: var(--transition-colors);
  flex-shrink: 0;
}

/* Expanded invisible touch hit-target on coarse pointers without altering visual alignment */
@media (pointer: coarse) {
  .sb-term-info__trigger::after {
    content: '';
    position: absolute;
    inset: -8px;
  }
}

.sb-term-info__trigger:hover,
.sb-term-info__trigger[aria-expanded='true'] {
  background-color: var(--brand-soft);
  color: var(--brand-text);
}
</style>

<style>
.sb-term-popover {
  position: fixed;
  z-index: var(--z-popover);
  width: min(320px, calc(100vw - 24px));
  max-height: calc(100dvh - 24px);
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--space-2-5);
  padding: var(--space-3-5);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-strong);
  background-color: var(--bg-elevated);
  color: var(--text-primary);
  box-shadow: var(--shadow-lg);
  text-transform: none;
  letter-spacing: normal;
  font-weight: 400;
  outline: none;
  animation: fade-rise var(--duration-fast) var(--ease-out-expo) both;
}

.sb-term-popover:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
}

.sb-term-popover__header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-term-popover__title-group {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-1-5);
  min-width: 0;
}

.sb-term-popover__code {
  display: inline-flex;
  align-items: center;
  padding: 1px 6px;
  border-radius: var(--radius-xs);
  background-color: var(--brand-soft);
  color: var(--brand-text);
  font-size: var(--text-caption);
  font-weight: 700;
}

.sb-term-popover__name {
  font-family: var(--font-display);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
  line-height: 1.3;
}

.sb-term-popover__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  flex-shrink: 0;
  transition: var(--transition-colors);
}

.sb-term-popover__close:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-term-popover__summary {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.45;
  color: var(--text-primary);
}

.sb-term-popover__facts {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  margin: 0;
  padding: var(--space-2-5);
  border-radius: var(--radius-sm);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-term-popover__fact {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.sb-term-popover__fact-label {
  font-size: 0.6875rem;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-term-popover__fact-val {
  margin: 0;
  font-size: var(--text-caption);
  line-height: 1.45;
  color: var(--text-secondary);
}

.sb-term-popover__footer {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  padding-top: var(--space-1);
  border-top: 1px solid var(--border-hairline);
}

.sb-term-popover__link {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--brand-text);
  text-decoration: none;
  padding: var(--space-1-5) var(--space-2);
  border-radius: var(--radius-xs);
  transition: var(--transition-colors);
}

.sb-term-popover__link:hover {
  background-color: var(--brand-soft);
  color: var(--brand-hover);
  text-decoration: underline;
}

@media (pointer: coarse) {
  .sb-term-popover__close {
    min-width: var(--space-11);
    min-height: var(--space-11);
    margin: -8px -8px -8px 0;
  }

  .sb-term-popover__link {
    min-height: var(--space-11);
    padding: 0 var(--space-2-5);
  }
}
</style>
