import { readFileSync, writeFileSync } from 'node:fs'

/**
 * El modo simulación de las entregas: hace todos los pasos menos el envío. Va en un archivo de
 * texto aparte, como el tema: es de esta PC, no de la cuenta. Sin archivo está prendido: la
 * primera entrega real sale solo después de apagarlo a propósito.
 */
export class SimulationSetting {
  private readonly file: string
  private on: boolean

  constructor(file: string) {
    this.file = file
    let saved: string | null = null
    try {
      saved = readFileSync(file, 'utf8').trim()
    } catch {
      // Todavía no se tocó: queda prendido.
    }
    this.on = saved !== 'apagado'
  }

  get(): boolean {
    return this.on
  }

  set(on: boolean): boolean {
    writeFileSync(this.file, on ? 'prendido' : 'apagado')
    this.on = on
    return on
  }
}
