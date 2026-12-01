// Arma los avisos de licencia de los componentes de terceros que van adentro de los instaladores, en `build/licencias/`
// (fuera de git): MIT, BSD, Apache y MPL piden que acompañen a lo que se distribuye. Los de Electron y Chromium no van
// acá, porque electron-builder ya pone los suyos.
import { execFileSync } from 'node:child_process'
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = fileURLToPath(new URL('..', import.meta.url))

/** Los que usa la interfaz, que son de desarrollo y terminan adentro de las dos apps. */
const INTERFACE = ['react', 'react-dom', 'driver.js', '@fontsource/roboto', '@fontsource-variable/material-symbols-rounded']

/** Lo que lleva cada app. La de Rust, solo la interfaz: lo demás de `dependencies` es del proceso principal de Electron. */
export const npmOf = (lock) => ({
  electron: [...Object.keys(lock.packages[''].dependencies), ...INTERFACE],
  rust: ['@tauri-apps/api', 'unpdf', ...INTERFACE]
})

const isLicense = (path) => /^(licen[cs]e|copying|notice|unlicense)([.-]|$)/i.test(basename(path)) && !/\.(rs|js|ts|json|html)$/i.test(path)

/** Los textos de licencia de una carpeta, sin los de los paquetes que tenga instalados adentro. */
export function licenseTexts(dir, { nested = false } = {}) {
  return readdirSync(dir, { recursive: nested, withFileTypes: true })
    .filter((f) => f.isFile() && isLicense(f.name))
    .map((f) => join(f.parentPath, f.name))
    .sort()
    .map((path) => readFileSync(path, 'utf8'))
}

/** Los paquetes de npm con esos nombres, y los que ellos usan. */
export function npmPackages(lock, names) {
  const packages = new Map()
  const add = (name, from) => {
    // Como busca Node: primero en el propio paquete y después hacia afuera.
    for (let base = from; ; base = base.slice(0, Math.max(0, base.lastIndexOf('/node_modules/')))) {
      const path = `${base ? `${base}/` : ''}node_modules/${name}`
      const found = lock.packages[path]
      if (found) {
        if (packages.has(path)) return
        packages.set(path, { name, version: found.version, license: found.license, url: `https://www.npmjs.com/package/${name}`, path })
        for (const dep of Object.keys(found.dependencies ?? {})) add(dep, path)
        return
      }
      if (!base) throw new Error(`Falta ${name} en package-lock.json.`)
    }
  }
  for (const name of names) add(name, '')
  return [...packages.values()]
}

/** Los crates que van en el ejecutable: sin los que solo se usan para compilar o para los tests. */
export function rustPackages(metadata) {
  const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]))
  const crates = new Map(metadata.packages.map((p) => [p.id, p]))
  const seen = new Set([metadata.resolve.root])
  for (const id of seen) for (const dep of nodes.get(id).deps) if (dep.dep_kinds.some((k) => k.kind === null)) seen.add(dep.pkg)
  seen.delete(metadata.resolve.root)
  return [...seen].map((id) => {
    const { name, version, license, manifest_path } = crates.get(id)
    return { name, version, license, url: `https://crates.io/crates/${name}/${version}`, path: dirname(manifest_path) }
  })
}

/** El archivo entero: la lista y, después, cada texto una sola vez con los componentes que lo usan. */
export function notices(components) {
  const sorted = [...components].sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))
  const texts = new Map()
  for (const c of sorted) {
    for (const text of c.texts) {
      const key = text.replace(/\s+/g, ' ').trim()
      const entry = texts.get(key) ?? { text: text.trim(), users: [] }
      const user = `${c.name} ${c.version}`
      if (!entry.users.includes(user)) entry.users.push(user)
      texts.set(key, entry)
    }
  }
  const line = '-'.repeat(80)
  return [
    'COMPONENTES DE TERCEROS DE COLMENA',
    'Colmena incluye estos componentes, cada uno con su licencia. El código de cada uno está en su dirección.',
    sorted.map((c) => `${c.name} ${c.version} (${c.license}) ${c.url}${c.texts.length === 0 ? ' [sin archivo de licencia: vale la declarada]' : ''}`).join('\n'),
    ...[...texts.values()].map((t) => `${line}\n${t.users.join(', ')}\n${line}\n\n${t.text}`),
    ''
  ].join('\n\n')
}

/** Escribe los avisos y devuelve dónde. Con `rust`, también los de la parte en Rust: es lo que lleva su instalador. */
export function writeNotices({ rust = false } = {}) {
  const lock = JSON.parse(readFileSync(join(ROOT, 'package-lock.json'), 'utf8'))
  const components = npmPackages(lock, npmOf(lock)[rust ? 'rust' : 'electron']).map((p) => ({ ...p, texts: licenseTexts(join(ROOT, p.path)) }))
  // unpdf trae adentro a PDF.js, sin nombrarlo en su licencia. El texto de la Apache es siempre el mismo.
  const unpdf = JSON.parse(readFileSync(join(ROOT, 'node_modules', 'unpdf', 'package.json'), 'utf8'))
  const version = unpdf.devDependencies['pdfjs-dist'].replace(/^[~^]/, '')
  const apache = readFileSync(join(ROOT, 'node_modules', '@tauri-apps', 'api', 'LICENSE-APACHE-2.0'), 'utf8')
  components.push({ name: 'pdf.js (Mozilla Foundation)', version, license: 'Apache-2.0', url: 'https://github.com/mozilla/pdf.js', texts: [apache] })
  if (rust) {
    const args = ['metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc']
    const metadata = JSON.parse(execFileSync('cargo', args, { cwd: join(ROOT, 'src-tauri'), maxBuffer: 1 << 28 }).toString())
    // También los de adentro: BoringSSL y zstd vienen en el crate que los compila.
    components.push(...rustPackages(metadata).map((p) => ({ ...p, texts: licenseTexts(p.path, { nested: true }) })))
  }
  const folder = join(ROOT, 'build', 'licencias')
  mkdirSync(folder, { recursive: true })
  const file = join(folder, rust ? 'rust.txt' : 'electron.txt')
  writeFileSync(file, notices(components))
  return file
}

if (process.argv[1] === fileURLToPath(import.meta.url)) console.log(`Licencias de terceros: ${writeNotices()}`)
