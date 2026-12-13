// The canvas page (project canvas spec §10): it only draws. The shell gives it a scene and patches through window.rapp; the
// only ways back are two navigations, rapp-do:open (a card tapped) and rapp-do:place (a frame dragged or sized).
import { applyCanvasTheme, DEFAULT_THEME, type CanvasTheme } from '../theme'
import { drawDiagram } from './diagram'
import { arrowDefs, drawEdge, drawFrame, drawNode, isMore, redecorate, type DrawCtx } from './draw'
import { Store } from './store'
import type { CanvasApi, CanvasEdge, CanvasNode } from './types'

export interface CanvasDeps {
  /** Where the page tells the shell: a navigation. */
  go?: (url: string) => void
  /** Now, Unix seconds: "today" for the times on the page (R9; a patch does not say what day it is). */
  now?: () => number
}

const SVG = 'http://www.w3.org/2000/svg'

export function createCanvas(document: Document, deps: CanvasDeps = {}): CanvasApi {
  const go = deps.go ?? ((url: string) => document.defaultView!.location.assign(url))
  const now = deps.now ?? (() => Date.now() / 1000)
  const el = <K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> = {}) =>
    Object.assign(document.createElement(tag), props)

  // body > #stage > .world (panned and zoomed by a transform) > frames, then the edges, then the nodes. Over the world: the
  // frames' names when zoomed far out, the zoom bar, and the line of help.
  const stage = el('div', { id: 'stage' })
  const world = el('div', { className: 'world' })
  const frames = el('div', { className: 'frames' })
  const edges = document.createElementNS(SVG, 'svg')
  edges.setAttribute('class', 'edges')
  const defs = arrowDefs(document)
  edges.append(defs)
  const nodes = el('div', { className: 'nodes' })
  world.append(frames, edges, nodes)
  const labels = el('div', { className: 'labels' })
  const zoom = el('div', { className: 'zoom' })
  const hint = el('div', { className: 'hint', hidden: true })
  // Only the page knows a scene has nothing on it (B2).
  const empty = el('div', { className: 'empty', hidden: true, textContent: '这张画布上还没有图。在电脑上运行 rapp canvas add 加一个。' })
  stage.append(world, labels, zoom, hint, empty)
  document.body.append(stage)

  const store = new Store()
  /** The element drawn for each node and each edge, by id. */
  const nodeEls = new Map<string, HTMLElement>()
  const edgeEls = new Map<string, SVGGElement>()
  /** What the last set's options said: frames can be dragged (drag), the screen is touched (touch). */
  const page = { drag: false, touch: false }
  /** The colours the page is in now: the last ones the app gave. */
  let theme: CanvasTheme = DEFAULT_THEME

  const layerOf = (n: CanvasNode) => (n.type === 'group' ? frames : nodes)
  const ctx = (): DrawCtx => ({ document, ref: now(), drag: page.drag, theme })

  /** What is drawn in a frame: its lanes, its text diagram, whether older records are folded into a "+N". */
  const inside = (frameId: string) => {
    const lanes: CanvasNode[] = []
    let diagram: CanvasNode | undefined
    let more = false
    for (const id of store.members(frameId)) {
      const n = store.nodes.get(id)!
      if (n.rapp?.role === 'lane') lanes.push(n)
      else if (n.rapp?.role === 'diagram') diagram ??= n
      else if (isMore(n)) more = true
    }
    return { lanes, diagram, more }
  }

  const draw = (n: CanvasNode, c: DrawCtx): HTMLElement => {
    if (n.type !== 'group') return drawNode(n, c)
    const { lanes, diagram, more } = inside(n.id)
    const e = drawFrame(n, lanes, diagram, c)
    // The "+N" sits at the right end of the title bar (R13): the corner's words make room for it.
    e.classList.toggle('more', more)
    return e
  }

  /** The frame's corner and decoration drawn again, the frame's element kept. */
  const redecorateFrame = (id: string, c: DrawCtx) => {
    const n = store.nodes.get(id)
    const e = nodeEls.get(id)
    if (!n || !e || n.type !== 'group') return
    const { lanes, diagram, more } = inside(id)
    redecorate(e, n, lanes, diagram, c)
    e.classList.toggle('more', more)
  }

  /** An edge between two nodes on the canvas; none when one of its ends is not there. */
  const edgeOf = (e: CanvasEdge): SVGGElement | null => {
    const from = store.nodes.get(e.fromNode)
    const to = store.nodes.get(e.toNode)
    return from && to ? drawEdge(e, from, to, document) : null
  }

  const redrawEdge = (id: string) => {
    const e = store.edges.get(id)
    const next = e ? edgeOf(e) : null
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
        if (opts.theme) {
          theme = opts.theme
          applyCanvasTheme(document.documentElement.style, theme)
        }
        page.drag = opts.drag === true
        page.touch = opts.touch === true
      }
      store.set(scene)
      nodeEls.clear()
      edgeEls.clear()
      empty.hidden = store.nodes.size > 0
      const c = ctx()
      const inFrames: HTMLElement[] = []
      const inNodes: HTMLElement[] = []
      for (const n of store.nodes.values()) {
        const e = draw(n, c)
        nodeEls.set(n.id, e)
        ;(layerOf(n) === frames ? inFrames : inNodes).push(e)
      }
      frames.replaceChildren(...inFrames)
      nodes.replaceChildren(...inNodes)
      const lines: SVGGElement[] = []
      for (const e of store.edges.values()) {
        const g = edgeOf(e)
        if (g) {
          edgeEls.set(e.id, g)
          lines.push(g)
        }
      }
      edges.replaceChildren(defs, ...lines)
    },
    patch(p) {
      const changed = store.apply(p)
      const c = ctx()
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
        const next = draw(n, c)
        // In place, so the layer keeps its order; a new node (or one that changed layer) goes last.
        if (old && old.parentNode === layerOf(n)) old.replaceWith(next)
        else {
          old?.remove()
          layerOf(n).append(next)
        }
        nodeEls.set(id, next)
      }
      for (const id of redo) redrawEdge(id)
      // A frame whose lanes, diagram or "+N" changed, but which the patch did not name itself, keeps its element.
      const named = new Set(changed.nodes)
      for (const id of changed.frames) if (!named.has(id)) redecorateFrame(id, c)
      empty.hidden = store.nodes.size > 0
    },
    theme(t) {
      theme = t
      applyCanvasTheme(document.documentElement.style, t)
      // Pele bakes the colours into the drawing: each text diagram is drawn again in place, everything else stays.
      for (const n of store.nodes.values()) {
        if (n.rapp?.role !== 'diagram') continue
        const old = nodeEls.get(n.id)
        if (!old) continue
        const next = drawDiagram(n, t, document)
        old.replaceWith(next)
        nodeEls.set(n.id, next)
      }
    },
    fit() {},
    select() {},
  }
}
