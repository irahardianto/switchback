import { ref } from 'vue';

let nextId = 0;

/** Allocates a globally unique DOM and registry ID for a TermInfoPopover instance. */
export function createTermPopoverId(): string {
  nextId += 1;
  return `sb-term-popover-${nextId}`;
}

/** Shared reactive ID of the currently open TermInfoPopover so only one displays at a time. */
export const activeTermPopoverId = ref<string | null>(null);

/** Closes whichever TermInfoPopover is currently open across the application. */
export function closeAllTermPopovers(): void {
  activeTermPopoverId.value = null;
}
