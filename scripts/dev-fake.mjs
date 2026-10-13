// Abre la app en modo desarrollo contra el MIeL falso, sin tocar el sitio real.
import { spawn } from 'node:child_process'
import { FAKE_PORT, startFakeMiel } from './fake-miel.mjs'

const server = await startFakeMiel()

const app = spawn('npx', ['electron-vite', 'dev', ...process.argv.slice(2)], {
  stdio: 'inherit',
  shell: true,
  env: { ...process.env, MIEL_BASE_URL: `http://127.0.0.1:${FAKE_PORT}` }
})

app.on('exit', (code) => {
  server.close()
  process.exit(code ?? 0)
})
