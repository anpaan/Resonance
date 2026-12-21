import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
  // Keep cargo output visible under `tauri dev`.
  clearScreen: false,
  // Must match `devUrl` in src-tauri/tauri.conf.json.
  server: { port: 5173, strictPort: true },
})
