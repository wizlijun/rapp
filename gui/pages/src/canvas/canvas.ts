// The canvas page (project canvas spec §10): it only draws. The shell gives it a scene and patches through window.rapp; the
// only ways back are two navigations, rapp-do:open (a card tapped) and rapp-do:place (a frame dragged or sized).
import { applyCanvasTheme } from '../theme'
import { Store } from './store'
import type { CanvasApi, CanvasEdge, CanvasNode, Side } from './types'
import { openUrl } from './urls'

export interface CanvasDeps {
  /** Where the page tells the shell: a navigation. */
  go?: (url: string) => void
}

const SVG = 'http://www.w3.org/2000/svg'

export function createCanvas(document: Document, deps: CanvasDeps = {}): CanvasApi {
  const go = deps.go ?? ((url: string) => document.defaultView!.location.assign(url))
  const el = <K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> = {}) =>
    Object.assign(document.createElement(tag), props)

  // body > #stage > .world (panned and zoomed by a transform) > frames, then the edges, then the nodes. Over the world: the
  // frames' names when zoomed far out, the zoom bar, and the line of help.
  const stage = el('div', { id: 'stage' })
  const world = el('div', { className: 'world' })
  const frames = el('div', { className: 'frames' })
  const edges = document.createElementNS(SVG, 'svg')
  edges.setAttribute('class', 'edges')
  const nodes = el('div', { className: 'nodes' })
  world.append(frames, edges, nodes)
  const labels = el('div', { className: 'labels' })
  const zoom = el('div', { className: 'zoom' })
  const hint = el('div', { className: 'hint', hidden: true })
  stage.append(world, labels, zoom, hint)
  document.body.append(stage)

  const store = new Store()
  /** The element drawn for each node and each edge, by id. */
  const nodeEls = new Map<string, HTMLElement>()
  const edgeEls = new Map<string, SVGGElement>()
  /** What the last set's options said: frames can be dragged (drag), the screen is touched (touch). */
  const page = { drag: false, touch: false }

  const layerOf = (n: CanvasNode) => (n.type === 'group' ? frames : nodes)
  // A card is a link the shell reads; the "+N" of older records (record '') is not.
  const isCard = (n: CanvasNode) => n.rapp?.role === 'card' && n.rapp.record !== ''

  const drawNode = (n: CanvasNode): HTMLElement => {
    const e = isCard(n)
      ? el('a', { className: 'card', href: openUrl(n.id) })
      : el('div', { className: n.type === 'group' ? 'frame' : 'node' })
    e.dataset.node = n.id
    Object.assign(e.style, { left: `${n.x}px`, top: `${n.y}px`, width: `${n.width}px`, height: `${n.height}px` })
    e.textContent = n.label ?? n.text ?? ''
    return e
  }

  // Where an edge meets its node: the middle of the side it names, else the middle of the node.
  const end = (n: CanvasNode, side?: Side): [number, number] => {
    const cx = n.x + n.width / 2
    const cy = n.y + n.height / 2
    switch (side) {
      case 'top': return [cx, n.y]
      case 'right': return [n.x + n.width, cy]
      case 'bottom': return [cx, n.y + n.height]
      case 'left': return [n.x, cy]
      default: return [cx, cy]
    }
  }

  /** An edge between two nodes on the canvas; none when one of its ends is not there. */
  const drawEdge = (e: CanvasEdge): SVGGElement | null => {
    const from = store.nodes.get(e.fromNode)
    const to = store.nodes.get(e.toNode)
    if (!from || !to) return null
    const [x1, y1] = end(from, e.fromSide)
    const [x2, y2] = end(to, e.toSide)
    const g = document.createElementNS(SVG, 'g')
    g.setAttribute('class', 'edge')
    g.dataset.edge = e.id
    const path = document.createElementNS(SVG, 'path')
    path.setAttribute('d', `M ${x1} ${y1} L ${x2} ${y2}`)
    g.append(path)
    return g
  }

  const redrawEdge = (id: string) => {
    const e = store.edges.get(id)
    const next = e ? drawEdge(e) : null
    const old = edgeEls.get(id)
    if (old && next) old.replaceWith(next)
    else if (old) old.remove()
    else if (next) edges.append(next)
    if (next) edgeEls.set(id, next)
    else edgeEls.delete(id)
  }

  return {
    set(scene, opts) {
      // The options first (R6): what follows draws with them.
      if (opts) {
        if (opts.theme) applyCanvasTheme(document.documentElement.style, opts.theme)
        page.drag = opts.drag === true
        page.touch = opts.touch === true
      }
      store.set(scene)
      nodeEls.clear()
      edgeEls.clear()
      const inFrames: HTMLElement[] = []
      const inNodes: HTMLElement[] = []
      for (const n of store.nodes.values()) {
        const e = drawNode(n)
        nodeEls.set(n.id, e)
        ;(layerOf(n) === frames ? inFrames : inNodes).push(e)
      }
      frames.replaceChildren(...inFrames)
      nodes.replaceChildren(...inNodes)
      const lines: SVGGElement[] = []
      for (const e of store.edges.values()) {
        const g = drawEdge(e)
        if (g) {
          edgeEls.set(e.id, g)
          lines.push(g)
        }
      }
      edges.replaceChildren(...lines)
    },
    patch(p) {
      const changed = store.apply(p)
      // Every edge the patch named, and every edge one of whose ends it moved, changed or took away.
      const redo = new Set(changed.edges)
      for (const id of changed.nodes) {
        for (const e of store.edgesOf(id)) redo.add(e)
        const n = store.nodes.get(id)
        const old = nodeEls.get(id)
        if (!n) {
          old?.remove()
          nodeEls.delete(id)
          continue
        }
        const next = drawNode(n)
        // In place, so the layer keeps its order; a new node (or one that changed layer) goes last.
        if (old && old.parentNode === layerOf(n)) old.replaceWith(next)
        else {
          old?.remove()
          layerOf(n).append(next)
        }
        nodeEls.set(id, next)
      }
      for (const id of redo) redrawEdge(id)
    },
    theme(t) {
      applyCanvasTheme(document.documentElement.style, t)
    },
    fit() {},
    select() {},
  }
}
