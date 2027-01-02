import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { getGlossaryTerm } from '../search';
import GlossaryTermCard from './GlossaryTermCard.vue';

describe('GlossaryTermCard', () => {
  it('should render detailed explanation, formula, impact factors, interpretation bands, and emit selectRelated', async () => {
    const entry = getGlossaryTerm('acwr');

    const wrapper = mount(GlossaryTermCard, {
      props: { entry, highlighted: true },
    });

    expect(wrapper.attributes('id')).toBe('acwr');
    expect(wrapper.classes()).toContain('sb-glossary-term--highlighted');
    expect(wrapper.text()).toContain('ACWR');
    expect(wrapper.text()).toContain('Acute:Chronic Workload Ratio');
    expect(wrapper.text()).toContain('Sweet Spot');
    expect(wrapper.text()).toContain('Model / Formula');

    const relatedButtons = wrapper.findAll('.sb-glossary-term__chip');
    expect(relatedButtons.length).toBe(entry.relatedIds.length);
    await relatedButtons[0]?.trigger('click');
    expect(wrapper.emitted('selectRelated')).toEqual([[entry.relatedIds[0]]]);
  });
});
