import { defineConfig } from 'vitest/config'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  test: {
    // Model tests are pure data tests: no DOM, no fetch, no timers.
    environment: 'node',
    include: ['src/**/*.test.ts'],
    reporters: ['default'],
  },
})
