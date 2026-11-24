import { randomBytes } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { MielStore } from '../src/core/db/miel-store'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

/** Las tablas que escribe `MielStore`, en el orden en que se muestran. */
const TABLAS = ['ajustes', 'comisiones', 'mensajes', 'foro_temas', 'foro_publicaciones', 'practicas', 'practica_historial', 'eventos', 'material']

// Lo que hace `MielStore` con los pasos de `fixtures/espejo/guardado/escenario.json`: lo que devuelve
// cada paso y cómo quedan las tablas. Colmena (Rust) corre el mismo escenario y compara con este
// archivo. Si cambia el guardado, este test falla: `npx vitest run -u` lo actualiza.
it('lo que guarda la app de Electron con el escenario de guardado', async () => {
  const escenario = JSON.parse(readFileSync(join(process.cwd(), 'fixtures', 'espejo', 'guardado', 'escenario.json'), 'utf8')) as {
    inicio: string
    pasos: [string, ...unknown[]][]
  }
  let ahora = new Date(escenario.inicio)
  const db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES), now: () => ahora })
  const store = new MielStore(db, () => ahora)

  const resultados: unknown[] = []
  for (const [paso, ...args] of escenario.pasos) {
    if (paso === 'avanzar') {
      ahora = new Date(ahora.getTime() + (args[0] as number) * 60_000)
      resultados.push(null)
      continue
    }
    const metodo = (store as unknown as Record<string, (...a: unknown[]) => unknown>)[paso]
    if (!metodo) throw new Error(`Paso desconocido: ${paso}`)
    const resultado = await metodo.apply(store, paso === 'recordFullCheck' ? [ahora] : args)
    resultados.push(resultado instanceof Date ? resultado.toISOString() : (resultado ?? null))
  }

  // Un renglón por resultado y por fila, para que las diferencias se lean fácil.
  const renglones = (valores: unknown[], sangria: string) => valores.map((v) => `${sangria}${JSON.stringify(v)}`).join(',\n')
  const tablas = TABLAS.map((tabla) => {
    const filas = db.all(`SELECT * FROM ${tabla} ORDER BY rowid`)
    const columnas = filas.length > 0 ? Object.keys(filas[0]!) : []
    const valores = renglones(filas.map((fila) => Object.values(fila)), '        ')
    return `    ${JSON.stringify(tabla)}: {\n      "columnas": ${JSON.stringify(columnas)},\n      "filas": [\n${valores}\n      ]\n    }`
  })
  const salida = `{\n  "resultados": [\n${renglones(resultados, '    ')}\n  ],\n  "tablas": {\n${tablas.join(',\n')}\n  }\n}\n`
  await expect(salida).toMatchFileSnapshot('../fixtures/espejo/guardado/resultado.json')
})
