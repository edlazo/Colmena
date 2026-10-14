import react from '@vitejs/plugin-react'
import { defineConfig } from 'electron-vite'

export default defineConfig({
  main: {
    build: {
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
