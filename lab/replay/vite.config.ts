import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

// Static, read-only viewer. `base: './'` keeps built asset URLs relative so the
// coordinator can serve `dist/` from any path on localhost or the tailnet.
export default defineConfig({
  plugins: [vue()],
  base: './',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
  },
})
