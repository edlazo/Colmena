import type { FormularioDeEntrega } from '../../shared/entregas'
import { readAgainIfExpired } from '../miel/pages'

export interface EntregasPages {
  deliveryForm(comisionId: string, practicaId: string): Promise<FormularioDeEntrega | null>
}

/** Lo que pide entregar una práctica. Se hace en el momento, fuera de las vueltas de sincronización. */
export class EntregasService {
  private readonly pages: EntregasPages
  private readonly ensureSession: () => Promise<boolean>

  constructor(pages: EntregasPages, ensureSession: () => Promise<boolean>) {
    this.pages = pages
    this.ensureSession = ensureSession
  }

  /** El formulario de entrega, o `null` si MIeL no lo muestra. Si la sesión venció, vuelve a entrar una sola vez. */
  async form(comisionId: string, practicaId: string): Promise<FormularioDeEntrega | null> {
    return readAgainIfExpired(() => this.pages.deliveryForm(comisionId, practicaId), this.ensureSession)
  }
}
