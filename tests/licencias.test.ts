import { mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
// @ts-expect-error: script de Node sin tipos.
import { licenseTexts, notices, npmOf, npmPackages, rustPackages } from '../scripts/licencias.mjs'

type Package = { name: string; version: string; license?: string; path: string }

describe('licencias de terceros', () => {
  const lock = JSON.parse(readFileSync('package-lock.json', 'utf8'))
  const of = (app: 'electron' | 'rust') => npmPackages(lock, npmOf(lock)[app]) as Package[]

  it('de npm van los que usa cada app, con los que ellos usan, y no los de desarrollo', () => {
    const names = { electron: of('electron').map((p) => p.name), rust: of('rust').map((p) => p.name) }

    expect(names.electron).toEqual(expect.arrayContaining(['react', 'scheduler', 'electron-updater', 'sql.js', 'unpdf', '@fontsource/roboto']))
    expect(names.electron).not.toContain('@tauri-apps/api')
    expect(names.rust).toEqual(expect.arrayContaining(['react', 'scheduler', '@tauri-apps/api', 'unpdf', '@fontsource/roboto']))
    expect(names.rust).not.toContain('electron-updater')
    expect(names.rust).not.toContain('sql.js')
    for (const list of Object.values(names)) expect(list).not.toContain('vitest')
  })

  it('de cada paquete que importa la interfaz van sus licencias en las dos apps', () => {
    const files = readdirSync('src/renderer/src', { recursive: true, withFileTypes: true }).filter((f) => f.isFile() && /\.tsx?$/.test(f.name))
    const code = files.map((f) => readFileSync(join(f.parentPath, f.name), 'utf8')).join('\n')
    const imported = [...code.matchAll(/(?:from|import) '((?:@[\w-]+\/)?[a-z][\w.-]*)[^']*'/g)].map((m) => m[1]!)

    expect(imported).toContain('react')
    for (const name of new Set(imported)) {
      expect(of('rust').map((p) => p.name)).toContain(name)
      // Lo de Tauri solo se importa desde la entrada de la de Rust.
      if (name !== '@tauri-apps/api') expect(of('electron').map((p) => p.name)).toContain(name)
    }
  })

  it('todos los de npm que van en la app tienen una licencia compatible con MIT', () => {
    const allowed = ['MIT', 'ISC', 'BSD-2-Clause', 'BSD-3-Clause', 'Apache-2.0', 'Apache-2.0 OR MIT', 'OFL-1.1', 'BlueOak-1.0.0', 'Python-2.0', '0BSD']

    expect([...of('electron'), ...of('rust')].filter((p) => !allowed.includes(p.license ?? ''))).toEqual([])
  })

  it('un paquete con su propia copia de otro lleva esa versión', () => {
    const lock = {
      packages: {
        '': { dependencies: { a: '1' } },
        'node_modules/a': { version: '1.0.0', license: 'MIT', dependencies: { b: '2' } },
        'node_modules/a/node_modules/b': { version: '2.0.0', license: 'MIT' },
        'node_modules/b': { version: '1.0.0', license: 'MIT' }
      }
    }

    expect((npmPackages(lock, ['a']) as Package[]).filter((p) => p.name === 'b').map((p) => p.version)).toEqual(['2.0.0'])
  })

  it('de Rust van los del ejecutable, sin los de compilar ni los de los tests', () => {
    const crate = (id: string) => ({ id, name: id, version: '1.0.0', license: 'MIT', manifest_path: `C:/crates/${id}/Cargo.toml` })
    const dep = (pkg: string, kind: string | null) => ({ pkg, dep_kinds: [{ kind }] })
    const metadata = {
      packages: ['colmena', 'serde', 'serde_core', 'tauri-build', 'tempfile'].map(crate),
      resolve: {
        root: 'colmena',
        nodes: [
          { id: 'colmena', deps: [dep('serde', null), dep('tauri-build', 'build'), dep('tempfile', 'dev')] },
          { id: 'serde', deps: [dep('serde_core', null)] },
          { id: 'serde_core', deps: [] },
          { id: 'tauri-build', deps: [] },
          { id: 'tempfile', deps: [] }
        ]
      }
    }

    expect((rustPackages(metadata) as Package[]).map((p) => p.name)).toEqual(['serde', 'serde_core'])
  })

  it('junta los textos de licencia, también los de adentro si se pide', () => {
    const dir = mkdtempSync(join(tmpdir(), 'licencias-'))
    mkdirSync(join(dir, 'deps', 'boringssl'), { recursive: true })
    writeFileSync(join(dir, 'LICENSE-MIT'), 'texto MIT')
    writeFileSync(join(dir, 'licenses.rs'), 'código')
    writeFileSync(join(dir, 'deps', 'boringssl', 'LICENSE'), 'texto de BoringSSL')

    expect(licenseTexts(dir)).toEqual(['texto MIT'])
    expect(licenseTexts(dir, { nested: true })).toEqual(['texto MIT', 'texto de BoringSSL'])
  })

  it('cada texto va una sola vez, con quiénes lo usan, y se marca el que no lo trae', () => {
    const c = (name: string, texts: string[]) => ({ name, version: '1.0.0', license: 'MIT', url: `https://ejemplo/${name}`, texts })
    const text = notices([c('b', ['Permiso\n de uso']), c('a', ['Permiso de uso']), c('sin', [])]) as string

    expect(text.match(/Permiso/g)).toHaveLength(1)
    expect(text).toContain('a 1.0.0, b 1.0.0\n')
    expect(text).toContain('sin 1.0.0 (MIT) https://ejemplo/sin [sin archivo de licencia: vale la declarada]')
  })
})
