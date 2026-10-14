import { selectAll, selectOne } from 'css-select'
import { isTag, isText, type AnyNode, type Document, type Element } from 'domhandler'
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
  return node ? collect(Array.isArray(node) ? node : [node], false).replace(/\s+/g, ' ').trim() : ''
}

/**
 * Texto de un bloque con formato (el cuerpo de un mensaje o de una publicación): cada
 * párrafo, salto de línea o elemento de lista queda en su propio renglón.
 */
export function richText(node: AnyNode | null): string {
  if (!node) return ''
  return collect([node], true)
    .split('\n')
    .map((line) => line.replace(/\s+/g, ' ').trim())
    .join('\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
}

export function attr(element: Element | null, name: string): string | null {
  return element?.attribs[name] ?? null
}

const BLOCKS = new Set(['p', 'div', 'li', 'ul', 'ol', 'tr', 'table', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'blockquote'])

/**
 * Junta el texto de los nodos. Se saltean los íconos de Material Icons: se dibujan con
 * una palabra (por ejemplo "school") que no es parte del contenido.
 */
function collect(nodes: AnyNode[], keepLines: boolean): string {
  let out = ''
  for (const node of nodes) {
    if (isText(node)) {
      out += node.data
    } else if (isTag(node)) {
      if ((node.attribs['class'] ?? '').split(/\s+/).includes('material-icons')) continue
      if (keepLines && node.name === 'br') {
        out += '\n'
        continue
      }
      const block = keepLines && BLOCKS.has(node.name)
      if (block) out += '\n'
      out += collect(node.children, keepLines)
      if (block) out += '\n'
    }
  }
  return out
}
