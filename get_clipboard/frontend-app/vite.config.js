import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  base: '/dashboard/',
  server: {
    port: 5173,
    proxy: Object.fromEntries(
      ['/changes', '/dir', '/export', '/import', '/item', '/search', '/stats']
        .map(path => [path, 'http://127.0.0.1:3016'])
    )
  },
  build: {
    rollupOptions: {
      input: 'index.html',
    },
    outDir: '../frontend-dist',
    emptyOutDir: true,
    assetsDir: 'assets',
  }
})
