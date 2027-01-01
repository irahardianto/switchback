import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import { isSafeYoutubeSearchUrl } from '../types';
import CoachFormCueCard from './CoachFormCueCard.vue';

describe('CoachFormCueCard & YouTube URL safety', () => {
  it('renders a safe YouTube search link with target=_blank and rel=noopener noreferrer', () => {
    const url =
      'https://www.youtube.com/results?search_query=single%20leg%20glute%20bridge-form_v1.~2';
    const wrapper = mount(CoachFormCueCard, {
      props: {
        cue: {
          exercise: 'Single-Leg Glute Bridge',
          cues: ['Press through heel', 'Keep pelvis level'],
          youtube_search_url: url,
        },
      },
    });

    const link = wrapper.find('a');
    expect(link.exists()).toBe(true);
    expect(link.attributes('href')).toBe(url);
    expect(link.attributes('target')).toBe('_blank');
    expect(link.attributes('rel')).toBe('noopener noreferrer');
  });

  it.each([
    'javascript:alert(1)',
    'JAVASCRIPT:alert(document.cookie)',
    'data:text/html,<script>alert(1)</script>',
    'http://www.youtube.com/results?search_query=glute%20bridge',
    'https://evil.com/results?search_query=glute%20bridge',
    'https://evil.com/?redirect=https://www.youtube.com/results?search_query=glute',
    'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
    'https://www.youtube.com/results?search_query=',
    'https://www.youtube.com/results?search_query=glute%20bridge&list=PL123',
    'https://www.youtube.com/results?search_query=glute#fragment',
    'https://www.youtube.com/results?search_query=glute bridge',
    'https://www.youtube.com/results?search_query=glute+bridge',
    'https://www.youtube.com/results?search_query=glute%ZZ',
    'https://www.youtube.com/results?search_query=glute%2',
    'https://www.youtube.com/results?search_query=glute\n',
    '',
  ])('rejects unsafe or non-search URL: %s', (maliciousUrl) => {
    expect(isSafeYoutubeSearchUrl(maliciousUrl)).toBe(false);

    const wrapper = mount(CoachFormCueCard, {
      props: {
        cue: {
          exercise: 'Hip Hinge Drill',
          cues: ['Neutral spine'],
          youtube_search_url: maliciousUrl,
        },
      },
    });

    expect(wrapper.find('a').exists()).toBe(false);
    expect(wrapper.text()).toContain('omitted for safety');
  });
});
