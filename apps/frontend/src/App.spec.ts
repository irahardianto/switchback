import { describe, expect, it } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createMemoryHistory, createRouter } from 'vue-router';
import App from './App.vue';

describe('App', () => {
  it('should render active route inside RouterView root container', async () => {
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: { template: '<p>Home View</p>' } },
        { path: '/about', component: { template: '<p>About View</p>' } },
      ],
    });
    await router.push('/');
    await router.isReady();

    const wrapper = mount(App, {
      global: {
        plugins: [router],
      },
    });

    expect(wrapper.find('.sb-app-root').exists()).toBe(true);
    expect(wrapper.text()).toContain('Home View');

    await router.push('/about');
    await flushPromises();
    expect(wrapper.text()).toContain('About View');
    wrapper.unmount();
  });
});
