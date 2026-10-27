/** Lo que dice el proceso principal, sin el "Error invoking remote method…" que agrega Electron. */
export function ipcMessage(err: unknown): string {
  const text = err instanceof Error ? err.message : String(err)
  return text.replace(/^Error invoking remote method '[^']+': (Error: )?/, '')
}
