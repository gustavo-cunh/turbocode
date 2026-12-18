import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  // WebView2 Evergreen: sempre um Chromium recente.
  build: { target: 'chrome120', chunkSizeWarningLimit: 4000 },
})