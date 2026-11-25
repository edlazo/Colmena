// Abre Colmena (Rust) en modo desarrollo contra el MIeL falso y el Google falso, sin tocar los sitios reales.
import { spawn } from 'node:child_process'
import { FAKE_GOOGLE_CLIENT, FAKE_GOOGLE_PORT, startFakeGoogle } from './fake-google.mjs'
import { FAKE_PORT, startFakeMiel } from './fake-miel.mjs'

const server = await startFakeMiel()
const google = await startFakeGoogle()

const app = spawn('npx', ['tauri', 'dev', ...process.argv.slice(2)], {
  stdio: 'inherit',
  shell: true,
  env: {
    ...process.env,
    COLMENA_MIEL: `http://127.0.0.1:${FAKE_PORT}`,
    COLMENA_GOOGLE: `http://127.0.0.1:${FAKE_GOOGLE_PORT}`,
    COLMENA_GOOGLE_CLIENTE: FAKE_GOOGLE_CLIENT.id,
    COLMENA_GOOGLE_SECRETO: FAKE_GOOGLE_CLIENT.secret
  }
})

app.on('exit', (code) => {
  server.close()
  google.close()
  process.exit(code ?? 0)
})
