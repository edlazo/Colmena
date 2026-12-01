import react from '@vitejs/plugin-react'
import { defineConfig } from 'electron-vite'

export default defineConfig({
  main: {
    build: {
      // Se entra por `entrada.ts`, que abre la app de siempre (`index.ts`) o, en la última versión, la de Rust.
      rollupOptions: { input: { entrada: 'src/main/entrada.ts', index: 'src/main/index.ts' } },
      // Estos paquetes solo existen como módulos ES; se incluyen en el archivo del proceso principal.
      externalizeDeps: {
        exclude: ['parse5', 'parse5-htmlparser2-tree-adapter', 'css-select', 'domutils', 'domhandler']
      }
    }
  },
  preload: {},
  renderer: {
    plugins: [react()]
  }
})
