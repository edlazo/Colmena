import react from '@vitejs/plugin-react'
import { resolve } from 'node:path'
import { defineConfig } from 'vite'

// La interfaz de Colmena (Rust): la misma de src/renderer, con otra entrada (tauri.html).
export default defineConfig({
  root: 'src/renderer',
  plugins: [react()],
  clearScreen: false,
  server: { port: 5174, strictPort: true },
  build: {
    outDir: resolve(__dirname, 'out/tauri'),
    emptyOutDir: true,
    rollupOptions: { input: resolve(__dirname, 'src/renderer/tauri.html') }
  }
})
