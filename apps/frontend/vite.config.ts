import { fileURLToPath, URL } from 'node:url';
import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  plugins: [vue(), tailwindcss()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  build: {
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            {
              name: 'vendor-firebase',
              test: /node_modules[\\/]@?firebase/,
              priority: 30,
            },
            {
              name: 'vendor-charts',
              test: /node_modules[\\/](?:chart\.js|vue-chartjs)/,
              priority: 25,
            },
            {
              name: 'vendor-vue',
              test: /node_modules[\\/](?:vue|vue-router|pinia|@vue)/,
              priority: 20,
            },
            {
              name: 'vendor-ui',
              test: /node_modules[\\/](?:lucide-vue-next|zod)/,
              priority: 15,
            },
          ],
        },
      },
    },
  },
  server: {
    port: 5173,
    proxy: {
      '/api': {
        target: 'http://localhost:8080',
        changeOrigin: true,
      },
      '/health': {
        target: 'http://localhost:8080',
        changeOrigin: true,
      },
      '/ready': {
        target: 'http://localhost:8080',
        changeOrigin: true,
      },
    },
  },
});
