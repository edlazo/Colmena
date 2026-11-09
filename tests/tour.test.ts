import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import type { AuthState } from '../src/shared/auth'
import { estadoFirme, pedirRecorrido, quedoVisto, RECORRIDO } from '../src/renderer/src/view/tour'

const RENDERER = join(process.cwd(), 'src', 'renderer', 'src')
const source = readdirSync(RENDERER)
  .filter((file) => file.endsWith('.tsx'))
  .map((file) => readFileSync(join(RENDERER, file), 'utf8'))
  .join('\n')
const sidebar = readFileSync(join(RENDERER, 'Sidebar.tsx'), 'utf8')

describe('recorrido guiado', () => {
  it('empieza con la bienvenida y termina diciendo dónde volver a verlo, los dos sin resaltar nada', () => {
    expect(RECORRIDO[0]?.anchor).toBeNull()
    expect(RECORRIDO.at(-1)?.anchor).toBeNull()
    expect(RECORRIDO.at(-1)?.texto).toContain('Cuenta')
  })

  it('cada paso del medio resalta algo distinto que existe en la interfaz', () => {
    const anchors = RECORRIDO.slice(1, -1).map((paso) => paso.anchor)

    expect(new Set(anchors).size).toBe(anchors.length)
    for (const anchor of anchors) {
      // Una sección de la barra lateral (data-tour={item.id}) o un data-tour escrito en un componente.
      const inSidebar = source.includes(`id: '${anchor}'`) && sidebar.includes('data-tour={item.id}')
      const found = inSidebar || source.includes(`data-tour="${anchor}"`)
      expect(found, `no hay nada con data-tour="${anchor}"`).toBe(true)
    }
  })

  it('queda visto si la persona lo termina o lo saltea, no si lo corta la app', () => {
    for (const motivo of ['done', 'close', 'escape', 'overlay']) expect(quedoVisto(motivo)).toBe(true)
    for (const motivo of ['api', 'replaced']) expect(quedoVisto(motivo)).toBe(false)
  })

  it('se pide al quedar con la sesión iniciada, no después de volver a entrar en segundo plano', () => {
    /** Cuántas veces se pide el recorrido a lo largo de los estados de la sesión. */
    const pedidos = (estados: AuthState['status'][], visto = false) => {
      let firme: AuthState['status'] | null = null
      let veces = 0
      for (const estado of estados) {
        if (pedirRecorrido(firme, estado, visto)) veces++
        firme = estadoFirme(firme, estado)
      }
      return veces
    }

    // Al abrir la app: con internet o sin él.
    expect(pedidos(['signedOut', 'signingIn', 'signedIn'])).toBe(1)
    expect(pedidos(['signedOut', 'signingIn', 'offline'])).toBe(1)
    // La sesión de MIeL vence y se vuelve a entrar sola, o se toca "Reintentar".
    expect(pedidos(['signedOut', 'signingIn', 'signedIn', 'signingIn', 'signedIn', 'signingIn', 'offline', 'signingIn', 'signedIn'])).toBe(1)
    // Cerrar sesión y volver a entrar sin haberlo visto lo pide de nuevo.
    expect(pedidos(['signedOut', 'signingIn', 'signedIn', 'signedOut', 'signingIn', 'rejected', 'signingIn', 'signedIn'])).toBe(2)
    // Ya visto en esta PC: nunca.
    expect(pedidos(['signedOut', 'signingIn', 'signedIn'], true)).toBe(0)
  })

  it('los textos entran cómodos en el globo', () => {
    for (const paso of RECORRIDO) {
      expect(paso.titulo.length).toBeLessThanOrEqual(30)
      expect(paso.texto.length).toBeLessThanOrEqual(160)
    }
  })
})
