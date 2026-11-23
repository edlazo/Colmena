// Entrada de Colmena (Rust): arma `window.app` sobre Tauri y recién después carga la misma interfaz.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { createTauriApi } from './view/tauri-api'

window.app = createTauriApi({ invoke, listen })
void import('./main')
