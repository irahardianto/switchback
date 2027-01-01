import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import type { CoachMessage } from '../types';
import CoachMessageBubble from './CoachMessageBubble.vue';

describe('CoachMessageBubble', () => {
  it('renders safe markdown subset without v-html and escapes raw HTML/XSS payloads', () => {
    const xssPayload = [
      '### Recovery Brief',
      '',
      'Your **HRV** is `47.2 ms` (*caution*).',
      '',
      '- <script>alert("xss")</script>',
      '- <img src=x onerror=alert(1)>',
      '- [click me](javascript:alert(1))',
    ].join('\n');

    const message: CoachMessage = {
      message_id: 'msg-xss-1',
      role: 'assistant',
      content: xssPayload,
      tool_calls: [],
      proposal_cards: [],
      form_cues: [],
      usage: null,
      created_at: '2026-12-31T08:20:00Z',
    };

    const wrapper = mount(CoachMessageBubble, {
      props: { message, streaming: true },
    });

    // No executable HTML nodes injected
    expect(wrapper.find('script').exists()).toBe(false);
    expect(wrapper.find('img').exists()).toBe(false);
    expect(wrapper.find('a').exists()).toBe(false);

    // Markdown subset rendered declaratively
    expect(wrapper.find('h4').text()).toBe('Recovery Brief');
    expect(wrapper.find('strong').text()).toBe('HRV');
    expect(wrapper.find('code').text()).toBe('47.2 ms');
    expect(wrapper.find('em').text()).toBe('caution');
    expect(wrapper.findAll('li')).toHaveLength(3);

    // Raw XSS text remains visible as escaped literal text
    expect(wrapper.text()).toContain('<script>alert("xss")</script>');
    expect(wrapper.text()).toContain('<img src=x onerror=alert(1)>');

    // Live streaming caret displayed
    expect(wrapper.find('.stream-caret').exists()).toBe(true);
  });

  it('renders user messages right-aligned without parsing HTML', () => {
    const message: CoachMessage = {
      message_id: 'msg-user-1',
      role: 'user',
      content: '<b>Should I rest?</b>',
      tool_calls: [],
      proposal_cards: [],
      form_cues: [],
      usage: null,
      created_at: '2026-12-31T08:20:00Z',
    };

    const wrapper = mount(CoachMessageBubble, {
      props: { message },
    });

    expect(wrapper.find('b').exists()).toBe(false);
    expect(wrapper.text()).toContain('<b>Should I rest?</b>');
  });
});
