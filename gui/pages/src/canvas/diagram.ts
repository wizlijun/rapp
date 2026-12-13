// A text diagram container's drawing (project canvas spec §10, plan B): the file's Mermaid source drawn by the reader's Pele,
// in the page's colours, scaled into the node's box. When it cannot be drawn, its source and why, as the reader does.
import { renderPeleSvg } from '../pele-renderer'
import { appearance, type CanvasTheme } from '../theme'
import { make, place } from './draw'
import type { CanvasNode } from './types'

/** The diagram's source: data.source as the derivation gives it, else the node's text without its Mermaid fence. */
export function diagramSource(node: CanvasNode): string {
  const source = node.rapp?.data?.source
  if (typeof source === 'string') return source
  const text = node.text ?? ''
  const fenced = /^\s*(`{3,}|~{3,})\s*mermaid[^\n]*\n([\s\S]*?)\n?\1\s*$/.exec(text)
  return fenced ? fenced[2] : text
}

/** div.diagram[data-node] in the node's box: the drawing, or the source and 「图画不出来：…」. */
export function drawDiagram(node: CanvasNode, theme: CanvasTheme, document: Document): HTMLElement {
  const e = make(document, 'div', 'node diagram')
  place(e, node)
  const source = diagramSource(node)
  try {
    e.innerHTML = renderPeleSvg(source, { maxWidth: node.width, appearance: appearance(theme) })
  } catch (err) {
    const pre = document.createElement('pre')
    pre.append(make(document, 'code', '', source))
    e.append(pre, make(document, 'p', 'diagram-error', `图画不出来：${err instanceof Error ? err.message : String(err)}`))
  }
  return e
}
