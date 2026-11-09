import { driver, type Driver } from 'driver.js'
import 'driver.js/dist/driver.css'
import { quedoVisto, RECORRIDO } from './view/tour'

// En localStorage, que no se borra al cerrar sesión.
const SEEN_KEY = 'colmena:recorrido-visto'
let current: Driver | undefined

export const tourSeen = (): boolean => localStorage.getItem(SEEN_KEY) !== null

/** Arranca el recorrido guiado sobre la pantalla que está a la vista. */
export function startTour(): void {
  current?.destroy()
  current = driver({
    steps: RECORRIDO.map((paso, i) => ({
      element: paso.anchor ? `[data-tour="${paso.anchor}"]` : undefined,
      popover: {
        title: paso.titulo,
        description: paso.texto,
        side: paso.lado,
        align: paso.lado === 'bottom' ? 'end' : 'start',
        // En el primer paso no hay a dónde volver.
        showButtons: i === 0 ? ['next', 'close'] : ['next', 'previous', 'close']
      }
    })),
    animate: !matchMedia('(prefers-reduced-motion: reduce)').matches,
    // Si un elemento no está (por ejemplo, la tarjeta de sincronización mientras carga), se saltea el paso.
    skipMissingElement: true,
    showProgress: true,
    progressText: '{{current}} de {{total}}',
    nextBtnText: 'Siguiente',
    prevBtnText: 'Atrás',
    doneBtnText: 'Listo',
    closeBtnLabel: 'Saltar el recorrido',
    popoverClass: 'colmena-tour',
    stageRadius: 10,
    // onDestroyed se saltea si se cierra antes de que el paso termine de dibujarse (con la ventana oculta, nunca termina).
    onDestroyStarted: (_element, _step, { reason, driver }) => {
      if (quedoVisto(reason)) localStorage.setItem(SEEN_KEY, '1')
      driver.destroy()
    }
  })
  current.drive()
}

/** Cierra el recorrido si está abierto, sin darlo por visto (por ejemplo, si se cae la sesión). */
export function stopTour(): void {
  current?.destroy()
  current = undefined
}
