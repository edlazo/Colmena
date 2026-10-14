// Abre la app en modo desarrollo contra el MIeL real con la sincronización automática prendida.
// Con `npm run dev` solo sincroniza cuando se toca "Actualizar ahora".
import { spawn } from 'node:child_process'

const app = spawn('npx', ['electron-vite', 'dev', ...process.argv.slice(2)], {
  stdio: 'inherit',
  shell: true,
  env: { ...process.env, MIEL_SINCRONIZAR: '1' }
})

app.on('exit', (code) => process.exit(code ?? 0))
