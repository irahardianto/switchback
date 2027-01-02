import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { nextTick } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import { closeAllTermPopovers } from '../popoverState';
import TermInfoPopover from './TermInfoPopover.vue';

function createGlossaryRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/glossary', name: 'glossary', component: { template: '<div />' } },
    ],
  });
}

function dispatchPointer(target: Element, type: string, pointerType: 'mouse' | 'touch' | 'pen') {
  const event = new Event(type, { bubbles: false, cancelable: true });
  Object.defineProperty(event, 'pointerType', { value: pointerType });
  target.dispatchEvent(event);
}

describe('TermInfoPopover', () => {
  afterEach(() => {
    closeAllTermPopovers();
    document.body.innerHTML = '';
    vi.useRealTimers();
  });

  it('should open on mouse pointerenter, show brief summary/impacts/relevance, and link to glossary', async () => {
    const router = createGlossaryRouter();
    await router.push('/');
    await router.isReady();

    const wrapper = mount(TermInfoPopover, {
      attachTo: document.body,
      props: { termId: 'atl' },
      global: { plugins: [router] },
    });

    const trigger = wrapper.get('button.sb-term-info__trigger');
    expect(trigger.attributes('aria-expanded')).toBe('false');
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();

    dispatchPointer(trigger.element, 'pointerenter', 'mouse');
    await nextTick();

    const popover = document.body.querySelector('.sb-term-popover');
    expect(popover).not.toBeNull();
    expect(trigger.attributes('aria-expanded')).toBe('true');
    expect(popover?.textContent).toContain('ATL');
    expect(popover?.textContent).toContain('Acute Training Load');
    expect(popover?.textContent).toContain('Impacted by');
    expect(popover?.textContent).toContain('Why it matters');

    const link = popover?.querySelector<HTMLAnchorElement>('a.sb-term-popover__link');
    expect(link?.getAttribute('href')).toBe('/glossary#atl');

    wrapper.unmount();
  });

  it('should ignore touch pointerenter so mobile taps open via click without accidental navigation', async () => {
    const wrapper = mount(TermInfoPopover, {
      attachTo: document.body,
      props: { termId: 'tsb' },
    });

    const trigger = wrapper.get('button.sb-term-info__trigger');
    dispatchPointer(trigger.element, 'pointerenter', 'touch');
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();

    // Tapping opens via click, and a second tap toggles it closed.
    await trigger.trigger('click');
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).not.toBeNull();

    await trigger.trigger('click');
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();

    wrapper.unmount();
  });

  it('should toggle open on click, allow only one popover open, and stop Escape propagation while restoring focus', async () => {
    const wrapperA = mount(TermInfoPopover, {
      attachTo: document.body,
      props: { termId: 'ctl' },
    });
    const wrapperB = mount(TermInfoPopover, {
      attachTo: document.body,
      props: { termId: 'tsb' },
    });

    await wrapperA.get('button').trigger('click');
    await nextTick();
    expect(document.body.querySelectorAll('.sb-term-popover')).toHaveLength(1);
    expect(document.body.querySelector('.sb-term-popover')?.textContent).toContain('CTL');

    // Opening a second popover replaces the first so popovers never overlap.
    await wrapperB.get('button').trigger('click');
    await nextTick();
    expect(document.body.querySelectorAll('.sb-term-popover')).toHaveLength(1);
    expect(document.body.querySelector('.sb-term-popover')?.textContent).toContain('TSB');

    // Pressing Escape closes the popover, restores focus to trigger B, and stops bubbling.
    const escEvent = new KeyboardEvent('keydown', { key: 'Escape', cancelable: true });
    const stopSpy = vi.spyOn(escEvent, 'stopPropagation');
    document.dispatchEvent(escEvent);
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();
    expect(document.activeElement).toBe(wrapperB.get('button').element);
    expect(stopSpy).toHaveBeenCalled();

    wrapperA.unmount();
    wrapperB.unmount();
  });

  it('should move focus into pinned popover and restore focus to trigger on Tab exit or Close click', async () => {
    const wrapper = mount(TermInfoPopover, {
      attachTo: document.body,
      props: { termId: 'acwr' },
    });

    const trigger = wrapper.get('button.sb-term-info__trigger');
    await trigger.trigger('click');
    await nextTick();
    await nextTick();

    const panel = document.body.querySelector<HTMLElement>('.sb-term-popover');
    expect(panel).not.toBeNull();
    expect(panel?.contains(document.activeElement)).toBe(true);

    // Tabbing past the last focusable element closes and restores focus to trigger.
    const link = panel?.querySelector<HTMLAnchorElement>('a.sb-term-popover__link');
    link?.focus();
    panel?.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }),
    );
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();
    expect(document.activeElement).toBe(trigger.element);

    // Reopen and click close button -> restores focus to trigger.
    await trigger.trigger('click');
    await nextTick();
    const closeBtn = document.body.querySelector<HTMLButtonElement>('.sb-term-popover__close');
    closeBtn?.click();
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();
    expect(document.activeElement).toBe(trigger.element);

    wrapper.unmount();
  });

  it('should close on outside pointerdown, navigate on link click, and preserve modifier-click', async () => {
    const router = createGlossaryRouter();
    await router.push('/');
    await router.isReady();

    const wrapper = mount(TermInfoPopover, {
      attachTo: document.body,
      props: { termId: 'acwr' },
      global: { plugins: [router] },
    });

    await wrapper.get('button').trigger('click');
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).not.toBeNull();

    // Outside click dismisses popover.
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();

    // Modifier-click (e.g. Ctrl+click for new tab) must not be hijacked by router.push.
    await wrapper.get('button').trigger('click');
    await nextTick();
    const linkBefore = document.body.querySelector<HTMLAnchorElement>('a.sb-term-popover__link');
    const modEvent = new MouseEvent('click', { bubbles: true, cancelable: true, ctrlKey: true });
    linkBefore?.dispatchEvent(modEvent);
    await flushPromises();
    expect(modEvent.defaultPrevented).toBe(false);
    expect(router.currentRoute.value.path).toBe('/');

    // Standard click navigates via SPA router and closes popover.
    await wrapper.get('button').trigger('click');
    await nextTick();
    const link = document.body.querySelector<HTMLAnchorElement>('a.sb-term-popover__link');
    link?.click();
    await flushPromises();

    expect(router.currentRoute.value.path).toBe('/glossary');
    expect(router.currentRoute.value.hash).toBe('#acwr');
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();

    wrapper.unmount();
  });

  it('should stay open while moving mouse pointer from trigger onto popover and close after leave delay', async () => {
    vi.useFakeTimers();

    const wrapper = mount(TermInfoPopover, {
      attachTo: document.body,
      props: { termId: 'hrv' },
    });

    const trigger = wrapper.get('button').element;
    dispatchPointer(trigger, 'pointerenter', 'mouse');
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).not.toBeNull();

    // Mouse leaves trigger toward popover panel
    dispatchPointer(trigger, 'pointerleave', 'mouse');
    vi.advanceTimersByTime(80);
    const panel = document.body.querySelector('.sb-term-popover');
    if (panel) {
      dispatchPointer(panel, 'pointerenter', 'mouse');
    }
    vi.advanceTimersByTime(300);
    await nextTick();
    // Should remain open because cursor entered the popover box
    expect(document.body.querySelector('.sb-term-popover')).not.toBeNull();

    // Mouse leaves popover panel -> closes after grace delay
    if (panel) {
      dispatchPointer(panel, 'pointerleave', 'mouse');
    }
    vi.advanceTimersByTime(220);
    await nextTick();
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();

    wrapper.unmount();
  });

  it('should fail gracefully without throwing when given an invalid runtime termId', () => {
    const wrapper = mount(TermInfoPopover, {
      attachTo: document.body,
      // Intentionally cast an unknown runtime ID to verify defensive rendering.
      props: { termId: 'nonexistent-term' as never },
    });

    expect(wrapper.find('button').exists()).toBe(false);
    expect(document.body.querySelector('.sb-term-popover')).toBeNull();

    wrapper.unmount();
  });
});
