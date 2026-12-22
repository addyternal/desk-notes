import { defineConfig } from 'vitest/config'

export default defineConfig({
  clearScreen: false,
  server: { port: 5173, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  build: { target: 'chrome120', assetsInlineLimit: 0, rollupOptions: { input: ['index.html', 'manager.html'] } },
  test: { environment: 'happy-dom' },
})
