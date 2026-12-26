// The canvas page (project canvas spec §10): it only draws. The shell gives it a scene and patches through window.rapp; the
// only ways back are navigations: rapp-do:open (a card tapped), rapp-do:place (a frame dragged or sized) and rapp-do:hold (a
// seat of the round table held down).
import { applyCanvasTheme, DEFAULT_THEME, type CanvasTheme } from '../theme'
import { wireDrag } from './drag'
import { arrowDefs, drawEdge, drawFrame, drawNode, isMore, redecorate, type DrawCtx } from './draw'
import { wireHold } from './hold'
import { edgeMiddle, HANDLE_BOX, HANDLE_BOX_TOUCH, HANDLE_DOT, handleOpacity, lineAt } from './lines'
import { wireSeatDrag } from './seatdrag'
import { LOADING, picturePath, Pictures, whyWords } from './images'
import { cardOf, holdable, leashLine } from './seat'
import { Store } from './store'
import type { CanvasApi, CanvasEdge, CanvasNode } from './types'
import { lineOpenUrl } from './urls'
import { createView, LOD_BELOW, STEP, zoomAt, type Bounds, type View } from './view'
import { cornerText, isRoundTable } from './words'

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
  // The handles of the lines between two Hosts (rt-handle): over the world, in window terms, so they keep their size.
  const handles = el('div', { className: 'knobs' })
  // The line from a seat to the app's card of what that Host asks (round table): over the world, in window terms.
  const leash = document.createElementNS(SVG, 'svg')
  leash.setAttribute('class', 'leash')
  leash.setAttribute('aria-hidden', 'true')
  const zoom = el('div', { className: 'zoom' })
  const hint = el('div', { className: 'hint', hidden: true })
  hint.append(el('div', { textContent: '两指张开放大，拖动平移' }), el('div', { textContent: '点卡片看汇报；正在干活的卡片点了进终端' }))
  // Only the page knows a scene has nothing on it (B2).
  const empty = el('div', { className: 'empty', hidden: true, textContent: '这张画布上还没有图。在电脑上运行 rapp canvas add 加一个。' })
  stage.append(world, labels, handles, leash, zoom, hint, empty)
  document.body.append(stage)

  const store = new Store()
  /** The element drawn for each node and each edge, by id. */
  const nodeEls = new Map<string, HTMLElement>()
  const edgeEls = new Map<string, SVGGElement>()
  /** What the last set's options said: frames can be dragged (drag), the screen is touched (touch). */
  const page = { drag: false, touch: false }
  /** The colours the page is in now: the last ones the app gave. */
  let theme: CanvasTheme = DEFAULT_THEME
  /** The node the app marked (select): kept across set, patch and theme while it is drawn. */
  let picked: string | null = null
  /** The canvas the last set came from; a set from another one (or the first) fits the window. */
  let shown: { from: string | undefined } | null = null
  /** The person has panned or zoomed once: the line of help stays away. */
  let helped = false
  /** The pictures the app gave (images.ts); the file nodes that are pictures; the picture each one's element has, or is
   *  decoding. */
  const pictures = new Pictures()
  let pictureNodes: string[] = []
  const pictureOf = new WeakMap<HTMLElement, string>()

  /** The theme onto the page: its CSS variables, and .flat and .solid on the root for what a variable cannot say (e-ink,
   *  filled boxes; U22). */
  const paint = (t: CanvasTheme) => {
    const root = document.documentElement
    applyCanvasTheme(root.style, t)
    root.classList.toggle('flat', t.flat === 'true')
    root.classList.toggle('solid', t.boxes === 'solid')
  }

  const layerOf = (n: CanvasNode) => (n.type === 'group' ? frames : nodes)
  const ctx = (): DrawCtx => ({ document, ref: now(), drag: page.drag, theme, node: (id) => store.nodes.get(id), picture: (key) => pictures.of(key) })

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

  /** The one way a node is drawn (set, patch, theme), marked when it is the one the app picked. */
  const draw = (n: CanvasNode, c: DrawCtx): HTMLElement => {
    let e: HTMLElement
    if (n.type !== 'group') e = drawNode(n, c)
    else {
      const { lanes, diagram, more } = inside(n.id)
      e = drawFrame(n, lanes, diagram, c)
      // The "+N" sits at the right end of the title bar (R13): the corner's words make room for it.
      e.classList.toggle('more', more)
    }
    if (n.id === picked) e.classList.add('picked')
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

  // ---- pictures in file nodes (WIZ-261224-76): put in once in sight, decoded off the drawing ------------------------------

  /** The file nodes that are pictures, again from the scene. */
  const findPictures = () => {
    pictureNodes = []
    for (const n of store.nodes.values()) {
      const p = n.type === 'file' && !n.rapp ? picturePath(n.file) : null
      if (p && 'path' in p) pictureNodes.push(n.id)
    }
  }

  /** Whether node n, with half a window around the window, is in sight: only then is its picture put in. A stage not laid
   *  out yet sees everything. */
  const inSight = (n: CanvasNode, v: View) => {
    const w = stage.clientWidth, h = stage.clientHeight
    if (!(w > 0 && h > 0)) return true
    const x0 = v.x + n.x * v.scale, y0 = v.y + n.y * v.scale
    return x0 + n.width * v.scale > -w / 2 && x0 < w * 1.5 && y0 + n.height * v.scale > -h / 2 && y0 < h * 1.5
  }

  /** One picture node as what the app said: the bar saying it is coming, the bar saying why not, or the picture. A picture
   *  is decoded first (img.decode, off the main drawing) and only then put in, in place of the one before. */
  const showPicture = (id: string, v: View) => {
    const n = store.nodes.get(id)
    const e = nodeEls.get(id)
    const path = e?.dataset.pic
    if (!n || !e || path === undefined) return
    const got = pictures.of(path)
    const why = e.querySelector('.why')
    if (!got || 'error' in got) {
      pictureOf.delete(e)
      e.querySelector(':scope > img')?.remove()
      e.classList.remove('shown')
      e.classList.toggle('bad', !!got)
      if (why) why.textContent = got ? whyWords(got.error) : LOADING
      return
    }
    if (pictureOf.get(e) === got.src || !inSight(n, v)) return
    pictureOf.set(e, got.src)
    const img = document.createElement('img')
    img.alt = ''
    img.decoding = 'async'
    img.draggable = false
    img.src = got.src
    const decoded = typeof img.decode === 'function' ? img.decode() : Promise.resolve()
    decoded.then(() => {
      if (pictureOf.get(e) !== got.src) return
      e.querySelector(':scope > img')?.remove()
      e.append(img)
      e.classList.add('shown')
      e.classList.remove('bad')
    }, () => {
      if (pictureOf.get(e) !== got.src) return
      pictures.failed(path)
      showPicture(id, control.get())
    })
  }
  const showPictures = () => {
    const v = control.get()
    for (const id of pictureNodes) showPicture(id, v)
  }

  // ---- the view: pan, zoom, fit; the zoom bar; the frames' names when zoomed far out (B10–B12) -------------------------

  /** Around every node; nothing when there is none. */
  const bounds = (): Bounds => {
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity
    for (const n of store.nodes.values()) {
      x0 = Math.min(x0, n.x)
      y0 = Math.min(y0, n.y)
      x1 = Math.max(x1, n.x + n.width)
      y1 = Math.max(y1, n.y + n.height)
    }
    return x0 === Infinity ? { x: 0, y: 0, width: 0, height: 0 } : { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }
  }

  /** Each frame's name and corner words over the world, at their size whatever the zoom (B12): only when zoomed far out. */
  const labelEls = new Map<string, HTMLElement>()
  /** The labels' words are those of the scene now. */
  let labelsFresh = false
  const drawLabels = () => {
    const v = control.get()
    if (v.scale >= LOD_BELOW) {
      if (labelEls.size) labels.replaceChildren()
      labelEls.clear()
      labelsFresh = false
      return
    }
    if (!labelsFresh) {
      labelEls.clear()
      const ref = now()
      for (const n of store.nodes.values()) {
        // The round table shows no name or count of its own (its template's name is not for people).
        if (n.type !== 'group' || isRoundTable(n)) continue
        const f = el('div', { className: 'flabel' })
        f.append(el('div', { className: 'a', textContent: n.label ?? '' }), el('div', { className: 'b', textContent: cornerText(n, inside(n.id).diagram, ref) }))
        labelEls.set(n.id, f)
      }
      labels.replaceChildren(...labelEls.values())
      labelsFresh = true
    }
    for (const [id, f] of labelEls) {
      const n = store.nodes.get(id)!
      Object.assign(f.style, { left: `${v.x + n.x * v.scale}px`, top: `${v.y + n.y * v.scale}px`, maxWidth: `${n.width * v.scale}px` })
    }
  }
  /** The line from the avatar of the Host whose question is out on the app's card to that card (roundtable spec §5.4):
   *  again whenever the view or the scene moves, so it still joins the two after a pan or a zoom. The card's place is the
   *  app's (seat.card, in the window); none, or no seat drawn: no line. */
  const drawLeash = () => {
    let line: ReturnType<typeof leashLine> = null
    for (const n of store.nodes.values()) {
      const card = cardOf(n.rapp?.seat)
      if (!card) continue
      const av = nodeEls.get(n.id)?.querySelector('.av')
      if (av) {
        const s = stage.getBoundingClientRect()
        const a = av.getBoundingClientRect()
        line = leashLine({ x: a.left - s.left, y: a.top - s.top, width: a.width, height: a.height }, { ...card, x: card.x - s.left, y: card.y - s.top })
      }
      break
    }
    if (!line) {
      if (leash.firstChild) leash.replaceChildren()
      return
    }
    const l = document.createElementNS(SVG, 'line')
    l.setAttribute('x1', String(line.x1))
    l.setAttribute('y1', String(line.y1))
    l.setAttribute('x2', String(line.x2))
    l.setAttribute('y2', String(line.y2))
    leash.replaceChildren(l)
  }

  /** Each line's handle (rt-handle): a button in the middle of each line between two Hosts, a dot drawn HANDLE_DOT across
   *  with an arrow from who spoke to whom, in a box a tap falls in (HANDLE_BOX, a finger's HANDLE_BOX_TOUCH). Again whenever
   *  the view or the scene moves; an element is kept while its line is there, so a pointer over it stays over it. */
  const handleEls = new Map<string, HTMLButtonElement>()
  /** Where each handle's middle is now, in the page's window. */
  const handleAt = new Map<string, { x: number; y: number }>()
  const newHandle = (id: string) => {
    const b = el('button', { type: 'button', className: 'knob' })
    b.dataset.edge = id
    b.setAttribute('aria-label', '看这两位说了什么')
    const dot = el('span', { className: 'dot' })
    Object.assign(dot.style, { width: `${HANDLE_DOT}px`, height: `${HANDLE_DOT}px` })
    const svg = document.createElementNS(SVG, 'svg')
    svg.setAttribute('viewBox', '0 0 10 10')
    svg.setAttribute('aria-hidden', 'true')
    const arrow = document.createElementNS(SVG, 'path')
    arrow.setAttribute('d', 'M 3.5 2 L 6.5 5 L 3.5 8')
    svg.append(arrow)
    dot.append(svg)
    b.append(dot)
    // Its line, as a tap by the line opens it (lineAt below): where the handle is says where the card goes.
    b.addEventListener('click', (e) => {
      if (e.defaultPrevented) return
      e.preventDefault()
      const at = handleAt.get(id)
      if (at) go(lineOpenUrl(id, at.x, at.y))
    })
    return b
  }
  const drawHandles = () => {
    const v = control.get()
    const box = page.touch ? HANDLE_BOX_TOUCH : HANDLE_BOX
    const seen = new Set<string>()
    for (const e of store.edges.values()) {
      if (e.rapp?.rel !== 'says') continue
      const from = store.nodes.get(e.fromNode)
      const to = store.nodes.get(e.toNode)
      const on = e.rapp.on === true
      const opacity = handleOpacity(e.rapp.fade, on)
      if (!from || !to || opacity === null) continue
      seen.add(e.id)
      let b = handleEls.get(e.id)
      if (!b) {
        b = newHandle(e.id)
        handleEls.set(e.id, b)
        handles.append(b)
      }
      const m = edgeMiddle(e, from, to)
      const at = { x: v.x + m.x * v.scale, y: v.y + m.y * v.scale }
      handleAt.set(e.id, at)
      Object.assign(b.style, {
        left: `${at.x}px`, top: `${at.y}px`, width: `${box}px`, height: `${box}px`, marginLeft: `${-box / 2}px`, marginTop: `${-box / 2}px`,
        opacity: on || opacity === 1 ? '' : String(opacity),
      })
      b.classList.toggle('on', on)
      b.setAttribute('aria-pressed', String(on))
      const svg = b.querySelector<SVGSVGElement>('svg')!
      const angle = String(Math.round(m.angle * 10) / 10)
      if (svg.dataset.angle !== angle) {
        svg.dataset.angle = angle
        svg.style.transform = `rotate(${angle}deg)`
      }
    }
    for (const [id, b] of handleEls) {
      if (seen.has(id)) continue
      b.remove()
      handleEls.delete(id)
      handleAt.delete(id)
    }
  }

  /** The scene changed: the labels' words again. */
  const relabel = () => {
    labelsFresh = false
    drawLabels()
  }

  const percent = el('button', { type: 'button', textContent: '100%' })
  const onView = (v: View) => {
    percent.textContent = `${Math.round(v.scale * 100)}%`
    if (control.touched() && !helped) {
      helped = true
      hint.hidden = true
    }
    drawLabels()
    showPictures()
    drawLeash()
    drawHandles()
  }
  const control = createView(stage, world, (v) => onView(v))
  const fitAll = () => control.fitTo(bounds())

  /** The zoom bar's − and +: about the middle of the window. */
  const zoomBy = (factor: number) => control.set(zoomAt(control.get(), factor, stage.clientWidth / 2, stage.clientHeight / 2))
  const button = (text: string, label: string, act: () => void) => {
    const b = el('button', { type: 'button', textContent: text })
    b.setAttribute('aria-label', label)
    b.addEventListener('click', act)
    return b
  }
  percent.className = 'v'
  zoom.append(button('−', '缩小', () => zoomBy(1 / STEP)), percent, button('+', '放大', () => zoomBy(STEP)), button('适合', '适合窗口', fitAll))

  // A press on the zoom bar is the button's, never a pan's; its click is always the button's.
  zoom.addEventListener('pointerdown', (e) => e.stopPropagation())
  // A press that panned or pinched is not a tap: what it started on does not open.
  stage.addEventListener('click', (e) => {
    if (!control.moved() || (e.target instanceof Element && e.target.closest('.zoom'))) return
    e.preventDefault()
    e.stopPropagation()
    // One click a press: a later click with no press of its own is a tap.
    control.clearMoved()
  }, true)
  // A tap off every card near a line between two Hosts (round table, rt-line): that line, and where the tap fell, for the
  // app's card of what they said. A finger is given more room than a pointer.
  stage.addEventListener('click', (e) => {
    if (e.defaultPrevented || (e.target instanceof Element && e.target.closest('.node, .zoom, a, button'))) return
    const s = stage.getBoundingClientRect()
    const sx = e.clientX - s.left
    const sy = e.clientY - s.top
    const v = control.get()
    const id = lineAt(store.edges.values(), store.nodes, (sx - v.x) / v.scale, (sy - v.y) / v.scale, (page.touch ? 16 : 8) / v.scale)
    if (id) go(lineOpenUrl(id, sx, sy))
  })

  // ---- dragging and sizing a container (B13): only where the app says so (a computer, a tablet) ----------------------------

  let tipEl: HTMLElement | null = null
  const dragger = wireDrag({
    stage,
    view: () => control.get(),
    allowed: () => page.drag,
    frame(id) {
      const n = store.nodes.get(id)
      return n?.type === 'group' ? n : undefined
    },
    element: (id) => nodeEls.get(id) ?? null,
    members: (id) => store.members(id),
    lines(ids) {
      const on = new Set(ids)
      const out: SVGGElement[] = []
      for (const e of store.edges.values()) {
        const g = on.has(e.fromNode) && on.has(e.toNode) ? edgeEls.get(e.id) : undefined
        if (g) out.push(g)
      }
      return out
    },
    shift(ids, dx, dy) {
      const redo = new Set<string>()
      for (const id of ids) {
        const n = store.nodes.get(id)
        if (!n) continue
        const m = { ...n, x: n.x + dx, y: n.y + dy }
        store.nodes.set(id, m)
        const e = nodeEls.get(id)
        if (e) Object.assign(e.style, { left: `${m.x}px`, top: `${m.y}px` })
        for (const edge of store.edgesOf(id)) redo.add(edge)
      }
      for (const id of redo) redrawEdge(id)
      drawLabels()
      showPictures()
      drawHandles()
    },
    resize(id, w, h) {
      const n = store.nodes.get(id)
      if (!n) return
      const m = { ...n, width: w, height: h }
      store.nodes.set(id, m)
      // Its decoration (the time ticks) depends on its size: the container is drawn again.
      const old = nodeEls.get(id)
      const next = draw(m, ctx())
      old?.replaceWith(next)
      nodeEls.set(id, next)
      for (const edge of store.edgesOf(id)) redrawEdge(edge)
      drawLabels()
      drawHandles()
    },
    go: (url) => go(url),
    tip(text, sx = 0, sy = 0) {
      if (text === null) {
        tipEl?.remove()
        tipEl = null
        return
      }
      tipEl ??= el('div', { className: 'tip' })
      if (!tipEl.parentNode) stage.append(tipEl)
      tipEl.textContent = text
      Object.assign(tipEl.style, { left: `${sx}px`, top: `${sy}px` })
    },
  })

  // ---- holding a seat of the round table (rt-s4 contract §4) ----------------------------------------------------------------

  const holder = wireHold({
    stage,
    seat(target) {
      const id = target?.closest<HTMLElement>('.node[data-node]')?.dataset.node
      const n = id === undefined ? undefined : store.nodes.get(id)
      return holdable(n) ? n : undefined
    },
    again(id) {
      const n = store.nodes.get(id)
      return holdable(n) ? n : undefined
    },
    menu: (n, target) => n.rapp?.seat?.kind === 'host' && !target?.closest('.av'),
    rect(n) {
      const v = control.get()
      const r = stage.getBoundingClientRect()
      return { x: r.left + v.x + n.x * v.scale, y: r.top + v.y + n.y * v.scale, width: n.width * v.scale, height: n.height * v.scale }
    },
    go: (url) => go(url),
  })

  // ---- dragging a Host's seat of the round table (rt-desk): moved before it holds ---------------------------------------------

  const seatDragger = wireSeatDrag({
    stage,
    view: () => control.get(),
    seat(target) {
      const id = target?.closest<HTMLElement>('.node[data-node]')?.dataset.node
      const n = id === undefined ? undefined : store.nodes.get(id)
      return holdable(n) && n!.rapp?.seat?.kind === 'host' ? n : undefined
    },
    element: (id) => nodeEls.get(id) ?? null,
    holding: () => holder.holding(),
    shift(id, dx, dy) {
      const n = store.nodes.get(id)
      if (!n) return
      const m = { ...n, x: n.x + dx, y: n.y + dy }
      store.nodes.set(id, m)
      const e = nodeEls.get(id)
      if (e) Object.assign(e.style, { left: `${m.x}px`, top: `${m.y}px` })
      for (const edge of store.edgesOf(id)) redrawEdge(edge)
      drawLabels()
      drawLeash()
      drawHandles()
    },
    go: (url) => go(url),
  })

  // A new window size: fitted again until the person has moved the view.
  document.defaultView?.addEventListener('resize', () => {
    if (shown && !control.touched()) fitAll()
    else drawLeash()
  })

  return {
    set(scene, opts) {
      // A whole new scene: a drag in it is over, and so is a press waiting to hold.
      dragger.cancel()
      holder.cancel()
      seatDragger.cancel()
      // The options first (R6): what follows draws with them.
      if (opts) {
        if (opts.theme) {
          theme = opts.theme
          paint(theme)
        }
        page.drag = opts.drag === true
        page.touch = opts.touch === true
      }
      stage.classList.toggle('drag', page.drag)
      // Another canvas: the pictures of the one before go.
      if (shown && shown.from !== scene.rapp?.from) pictures.clear()
      const wasEmpty = store.nodes.size === 0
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
      hint.hidden = !page.touch || helped
      labelsFresh = false
      findPictures()
      const from = scene.rapp?.from
      // A canvas that was empty and has something now is fitted too, while the person has not moved the view.
      if (!shown || shown.from !== from || (wasEmpty && store.nodes.size > 0 && !control.touched())) {
        shown = { from }
        fitAll()
      } else drawLabels()
      showPictures()
      drawLeash()
      drawHandles()
    },
    patch(p) {
      const wasEmpty = store.nodes.size === 0
      const changed = store.apply(p)
      const gotPictures = new Set(pictures.put(p.images))
      // A seat whose avatar came (or changed) in this patch is drawn again with it, named by the patch or not.
      if (gotPictures.size) {
        for (const n of store.nodes.values()) {
          const key = n.rapp?.seat?.avatar
          if (typeof key === 'string' && gotPictures.has(key) && !changed.nodes.includes(n.id)) changed.nodes.push(n.id)
        }
      }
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
      // The first things on an empty canvas: fitted, while the person has not moved the view.
      if (wasEmpty && store.nodes.size > 0 && !control.touched()) fitAll()
      relabel()
      findPictures()
      showPictures()
      // A drag goes on through a patch (B13): what was drawn again is put where the drag has it.
      dragger.again()
      drawLeash()
      drawHandles()
    },
    theme(t) {
      theme = t
      paint(t)
      // Pele bakes the colours into the drawing: each text diagram is drawn again in place, everything else stays.
      const c = ctx()
      for (const n of store.nodes.values()) {
        if (n.rapp?.role !== 'diagram') continue
        const old = nodeEls.get(n.id)
        if (!old) continue
        const next = draw(n, c)
        old.replaceWith(next)
        nodeEls.set(n.id, next)
      }
      // A diagram in a container being dragged keeps the drag's look.
      dragger.again()
    },
    fit: fitAll,
    select(id) {
      if (picked !== null) nodeEls.get(picked)?.classList.remove('picked')
      picked = id
      if (id !== null) nodeEls.get(id)?.classList.add('picked')
    },
  }
}
