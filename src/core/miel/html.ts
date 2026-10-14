import { selectAll, selectOne } from 'css-select'
import type { AnyNode, Document, Element } from 'domhandler'
import { textContent } from 'domutils'
import { parse } from 'parse5'
import { adapter } from 'parse5-htmlparser2-tree-adapter'

/**
 * Lectura de HTML con las mismas reglas que un navegador. Las páginas de MIeL tienen
 * etiquetas sin cerrar, así que hace falta un parser que las repare igual que Chrome.
 */

export type { Element }
export type Root = Document | Element

export function parseHtml(html: string): Document {
  return parse(html, { treeAdapter: adapter })
}

export function all(selector: string, root: Root): Element[] {
  return selectAll<AnyNode, Element>(selector, root)
}

export function first(selector: string, root: Root): Element | null {
  return selectOne<AnyNode, Element>(selector, root)
}

/** Texto visible, con los espacios y saltos de línea reducidos a un espacio. */
export function text(node: AnyNode | AnyNode[] | null): string {
  return node ? textContent(node).replace(/\s+/g, ' ').trim() : ''
}

export function attr(element: Element | null, name: string): string | null {
  return element?.attribs[name] ?? null
}
