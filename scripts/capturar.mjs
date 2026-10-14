// Descarga una vez páginas reales de MIeL a `muestras/`, con la sesión guardada en la app.
// Sirve para escribir y probar la lectura. La carpeta queda fuera de git: son datos personales.
// Uso: `npm run capturar`, o `npm run capturar -- 12345` para elegir la comisión.
import { spawn } from 'node:child_process'

const comision = process.argv[2]
if (comision !== undefined && !/^\d+$/.test(comision)) {
  console.error('La comisión tiene que ser un número.')
  process.exit(1)
}

const app = spawn('npx', ['electron-vite', 'dev'], {
  stdio: 'inherit',
  shell: true,
  env: { ...process.env, MIEL_CAPTURAR: '1', MIEL_CAPTURAR_COMISION: comision ?? '' }
})

app.on('exit', (code) => process.exit(code ?? 0))
