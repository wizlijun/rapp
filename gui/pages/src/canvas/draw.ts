// How each node of a scene is drawn, by its role (project canvas spec §10, plan B): containers with their header and
// decoration, lane heads, cards, what people wrote, and edges. What records say is set as text, never as markup.
import { renderMarkdown } from '../render'
import type { CanvasTheme } from '../theme'
import { drawDiagram } from './diagram'
import { CARD_H, CARD_W, PAD, pos, timeSpan } from './layout'
import { LOADING, picturePath, whyWords } from './images'
import { drawLive } from './live'
import { drawSeat } from './seat'
import { localTime, ticks } from './time'
import type { CanvasEdge, CanvasNode, Side } from './types'
import { openUrl } from './urls'
import { cornerText, isDiagramFrame, isRoundTable, templateName } from './words'

export interface DrawCtx {
  document: Document
  /** "Today", Unix seconds: what the times are written against. */
  ref: number
  /** Frames can be dragged and sized. */
  drag: boolean
  /** The page's colours now: what text diagrams are drawn in. */
  theme: CanvasTheme
  /** A node of the scene by its id (a card's container). */
  node?: (id: string) => CanvasNode | undefined
  /** A picture the app gave (images.ts) by its key: its address, why there is none, or nothing yet. */
  picture?: (key: string) => { src: string } | { error: string } | undefined
}

const SVG = 'http://www.w3.org/2000/svg'

/** JSON Canvas's preset colours 1–6, then any hex colour as it is. */
const PRESETS = ['var(--danger)', 'var(--warn)', '#e0c341', 'var(--ok)', '#4fc1c9', '#a882ff']
export function colorOf(c: string | undefined): string | undefined {
  if (!c) return undefined
  if (/^[1-6]$/.test(c)) return PRESETS[Number(c) - 1]
  return /^#[0-9a-fA-F]{3,8}$/.test(c) ? c : undefined
}

type Data = Record<string, unknown>
const str = (v: unknown): string | undefined => (typeof v === 'string' ? v : undefined)
const num = (v: unknown): number | undefined => (typeof v === 'number' && Number.isFinite(v) ? v : undefined)
/** A value from a record as words (R14): text and numbers as they are, anything else as JSON. */
const shown = (v: unknown): string => (typeof v === 'string' || typeof v === 'number' ? String(v) : JSON.stringify(v) ?? '')

/** About how wide text is in a card's title (12.5 px, bold): wide characters a full em, the rest a little over half. A
 *  guess without reading the layout, only to decide whether the title may be cut and wants a tooltip. */
const guessWidth = (s: string, wide: number, narrow: number) => [...s].reduce((w, c) => w + (c.codePointAt(0)! >= 0x2e80 ? wide : narrow), 0)

export function make(document: Document, tag: string, className: string, text?: string): HTMLElement {
  const e = document.createElement(tag)
  e.className = className
  if (text !== undefined) e.textContent = text
  return e
}

/** Puts the element where the node is, in canvas coordinates. */
export function place(e: HTMLElement, n: CanvasNode): void {
  e.dataset.node = n.id
  Object.assign(e.style, { left: `${n.x}px`, top: `${n.y}px`, width: `${n.width}px`, height: `${n.height}px` })
}

// ---- containers ---------------------------------------------------------------------------------------------------------

/** A container: its title bar, its decoration (time ticks, lines between lanes), why it could not be drawn, and when it can
 *  be dragged a grip and a handle to size it. lanes and diagram are what is drawn in it. */
export function drawFrame(frame: CanvasNode, lanes: CanvasNode[], diagram: CanvasNode | undefined, ctx: DrawCtx): HTMLElement {
  const { document } = ctx
  const e = make(document, 'div', 'node frame')
  place(e, frame)
  // The round table: no box, no title bar (its template's name is not for people), no count, nothing to drag it by.
  if (isRoundTable(frame)) {
    e.classList.add('round')
    e.append(drawDeco(frame, lanes, document))
    const error = str(frame.rapp?.data?.error)
    if (error) e.append(make(document, 'div', 'ferr', error))
    return e
  }
  const color = colorOf(frame.color)
  if (color) {
    e.style.borderColor = color
    e.style.setProperty('--tone', color)
  }
  const fh = make(document, 'div', 'fh')
  if (ctx.drag) fh.append(make(document, 'span', 'grip', '⠿'))
  fh.append(make(document, 'span', 'lb', frame.label ?? ''))
  const template = str(frame.rapp?.template)
  const chip = isDiagramFrame(frame) ? '文本图' : template ? templateName(template) : ''
  if (chip) fh.append(make(document, 'span', 'chip', chip))
  fh.append(make(document, 'span', 'corner', cornerText(frame, diagram, ctx.ref)))
  e.append(fh, drawDeco(frame, lanes, document))
  const error = str(frame.rapp?.data?.error)
  if (error) e.append(make(document, 'div', 'ferr', error))
  if (ctx.drag) e.append(make(document, 'div', 'handle'))
  return e
}

/** What changes in a container when what is drawn in it changes: the corner's words and the decoration. The element itself
 *  stays. */
export function redecorate(e: HTMLElement, frame: CanvasNode, lanes: CanvasNode[], diagram: CanvasNode | undefined, ctx: DrawCtx): void {
  const corner = e.querySelector('.fh .corner')
  if (corner) corner.textContent = cornerText(frame, diagram, ctx.ref)
  e.querySelector('.deco')?.replaceWith(drawDeco(frame, lanes, ctx.document))
}

interface TimeAxis {
  axis: 'time'
  from: number
  to: number
}
const timeAxis = (v: unknown): TimeAxis | undefined => {
  const a = v as Partial<TimeAxis> | undefined
  return a?.axis === 'time' && num(a.from) !== undefined && num(a.to) !== undefined ? (a as TimeAxis) : undefined
}

/** The decoration, placed relative to the container: a tick for each moment on a time axis (where a card of that moment
 *  starts, R3), a line between lanes down (above each but the first), a line between lanes across (left of each but the
 *  first). Only decoration: it places no card. */
function drawDeco(frame: CanvasNode, lanes: CanvasNode[], document: Document): HTMLElement {
  const deco = make(document, 'div', 'deco')
  const data = frame.rapp?.data ?? {}
  const x = timeAxis(data.x)
  if (x) {
    const { lo, hi } = timeSpan(frame, lanes, 'x')
    for (const t of ticks(x.from, x.to)) {
      const left = `${pos(t.at, x.from, x.to, lo, Math.max(lo, hi - CARD_W)) - frame.x}px`
      const line = make(document, 'div', 'tickline x')
      line.style.left = left
      const tick = make(document, 'div', 'tick x', t.label)
      Object.assign(tick.style, { left, top: `${frame.height - PAD}px` })
      deco.append(line, tick)
    }
  }
  const y = timeAxis(data.y)
  if (y) {
    const { lo, hi } = timeSpan(frame, lanes, 'y')
    for (const t of ticks(y.from, y.to)) {
      const top = `${pos(t.at, y.from, y.to, lo, Math.max(lo, hi - CARD_H)) - frame.y}px`
      const line = make(document, 'div', 'tickline y')
      line.style.top = top
      const tick = make(document, 'div', 'tick y', t.label)
      tick.style.top = top
      deco.append(line, tick)
    }
  }
  const down = lanes.filter((l) => l.rapp?.axis === 'y').sort((a, b) => a.y - b.y)
  for (const l of down.slice(1)) {
    const line = make(document, 'div', 'rowline')
    line.style.top = `${l.y - frame.y}px`
    deco.append(line)
  }
  const across = lanes.filter((l) => l.rapp?.axis === 'x').sort((a, b) => a.x - b.x)
  for (const l of across.slice(1)) {
    const line = make(document, 'div', 'coldiv')
    line.style.left = `${l.x - frame.x}px`
    deco.append(line)
  }
  return deco
}

// ---- nodes --------------------------------------------------------------------------------------------------------------

/** The "+N" of older records folded away (R1): known by its empty record, not by its id. */
export const isMore = (n: CanvasNode): boolean => n.rapp?.role === 'card' && n.rapp.record === ''

/** Any node but a container, by its role. */
export function drawNode(node: CanvasNode, ctx: DrawCtx): HTMLElement {
  const role = node.rapp?.role
  let e: HTMLElement
  if (node.rapp?.seat && typeof node.rapp.seat === 'object') e = drawSeat(node, ctx)
  else if (role === 'lane') e = drawLane(node, ctx.document)
  else if (role === 'card') {
    if (isMore(node)) e = make(ctx.document, 'div', 'node card more', str(node.rapp!.data?.title) ?? '')
    else e = node.rapp!.live ? drawLive(node, ctx) : drawCard(node, ctx)
  }
  else if (role === 'diagram') e = drawDiagram(node, ctx.theme, ctx.document)
  else if (!node.rapp) e = drawHuman(node, ctx.document)
  else e = make(ctx.document, 'div', 'node tnode', node.text ?? node.label ?? '')
  place(e, node)
  return e
}

/** A lane's head: its name and its count, "count / limit" with a limit; over the limit (or bad) it changes colour and, with
 *  a limit, says by how many. */
function drawLane(node: CanvasNode, document: Document): HTMLElement {
  const ext = node.rapp!
  const data: Data = ext.data ?? {}
  const axis = ext.axis === 'y' ? 'y' : 'x'
  const e = make(document, 'div', `node lane ${axis}`)
  const count = num(data.count) ?? 0
  const limit = num(data.limit)
  let n = limit === undefined ? String(count) : `${count} / ${limit}`
  if (axis === 'y') n += ' 条'
  e.append(make(document, 'span', 'lb', str(data.label) ?? (ext.value === undefined || ext.value === null ? '' : shown(ext.value))), make(document, 'span', 'n', n))
  if ((limit !== undefined && count > limit) || ext.style?.tone === 'bad') {
    e.classList.add('over')
    if (limit !== undefined && count > limit) e.append(make(document, 'span', 'ov', `超了 ${count - limit} 张`))
  }
  return e
}

/** A record's card (B9): a link the shell opens; its tone, the personal mark, the badge, the title, and a line of the
 *  value, the sub line (or the time) and where it came from. */
function drawCard(node: CanvasNode, ctx: DrawCtx): HTMLElement {
  const { document } = ctx
  const ext = node.rapp!
  const data: Data = ext.data ?? {}
  const title = str(data.title) ?? ''
  const e = make(document, 'a', 'node card') as HTMLAnchorElement
  e.href = openUrl(node.id)
  e.setAttribute('aria-label', `看汇报：${title}`)
  const tone = ext.style?.tone
  if (tone && tone !== 'idle') e.append(make(document, 'div', `tone ${tone}`))
  // A session's card that is not at work and whose template calls it idle (a session board's ended card, §10.1.1): grey.
  if (tone === 'idle' && ext.ref?.session) e.classList.add('past')
  if (ext.style?.personal) {
    e.classList.add('personal')
    e.append(make(document, 'div', 'ear'), make(document, 'div', 'pc', '个人'))
  }
  const badge = data.badge
  const hasBadge = badge !== undefined && badge !== null && badge !== ''
  if (hasBadge) e.append(make(document, 'div', 'bd', shown(badge)))
  e.append(make(document, 'div', 't', title))
  // A title that may be cut by its ellipsis is whole in the tooltip: the room is the card less its padding, the badge (10.5 px
  // text, its padding and gap) and the personal mark.
  const room = node.width - 22 - (hasBadge ? guessWidth(shown(badge), 10.5, 6.5) + 16 : 0) - (ext.style?.personal ? 40 : 0)
  if (title && guessWidth(title, 12.5, 7) > room) e.title = title
  const s = make(document, 'div', 's')
  if (data.value !== undefined && data.value !== null) {
    const v = data.value
    s.append(make(document, 'span', 'v', shown(v)))
    const unit = str(data.unit)
    if (unit) s.append(make(document, 'span', 'u', unit))
  }
  const sub = str(data.sub)
  const at = num(data.at)
  if (sub) s.append(make(document, 'span', 'sub', sub))
  else if (at !== undefined) s.append(make(document, 'span', 'sub', localTime(at, ctx.ref)))
  const ref = ext.ref ?? {}
  const marks: string[] = []
  if (ref.session) marks.push('>_')
  if (typeof ref.commit === 'string' && ref.commit) marks.push('#' + ref.commit.slice(0, 7))
  if (ref.file) marks.push('文件')
  if (ref.url) marks.push('网址')
  if (marks.length) {
    const lk = make(document, 'span', 'lk')
    lk.append(...marks.map((m) => make(document, 'span', '', m)))
    s.append(lk)
  }
  e.append(s)
  return e
}

/** What people wrote in JSON Canvas: text as Markdown (the reader's, links without an address), a file or a link the shell
 *  opens; anything else as its words. A file that is a picture (picturePath) is its bar until the picture is in, with a
 *  line that says it is coming or why it will not (the page puts the picture in, canvas.ts); its path is kept in data-pic,
 *  never as an address. */
function drawHuman(node: CanvasNode, document: Document): HTMLElement {
  let e: HTMLElement
  if (node.type === 'text') {
    e = make(document, 'div', 'node tnode')
    e.innerHTML = renderMarkdown(node.text ?? '')
    // No address anywhere: not on links, not on SVG's (xlink:)href, so nothing in it navigates (B16).
    for (const x of e.querySelectorAll('*')) {
      for (const attr of [...x.attributes]) if (attr.localName === 'href') x.removeAttributeNode(attr)
    }
  } else if (node.type === 'file' || node.type === 'link') {
    const file = node.type === 'file'
    e = make(document, 'a', file ? 'node fnode' : 'node lnode')
    ;(e as HTMLAnchorElement).href = openUrl(node.id)
    e.append(make(document, 'span', 'w', file ? '文件' : '网址'), make(document, 'span', 'p', (file ? node.file : node.url) ?? ''))
    const pic = file ? picturePath(node.file) : null
    if (pic) {
      e.classList.add('pic')
      if ('path' in pic) {
        e.dataset.pic = pic.path
        e.append(make(document, 'span', 'why', LOADING))
      } else {
        e.classList.add('bad')
        e.append(make(document, 'span', 'why', whyWords(pic.refused)))
      }
    }
  } else e = make(document, 'div', 'node tnode', node.text ?? node.label ?? '')
  const color = colorOf(node.color)
  if (color) e.style.borderColor = color
  return e
}

// ---- edges --------------------------------------------------------------------------------------------------------------

const OUT = 60

/** The middle of a node's side, and the way out of it. */
function sidePoint(n: CanvasNode, side: Side): { x: number; y: number; dx: number; dy: number } {
  const cx = n.x + n.width / 2
  const cy = n.y + n.height / 2
  switch (side) {
    case 'top': return { x: cx, y: n.y, dx: 0, dy: -1 }
    case 'bottom': return { x: cx, y: n.y + n.height, dx: 0, dy: 1 }
    case 'left': return { x: n.x, y: cy, dx: -1, dy: 0 }
    default: return { x: n.x + n.width, y: cy, dx: 1, dy: 0 }
  }
}

/** The sides an edge leaves and enters by when it does not say: left and right when the two are further apart across than
 *  down, else top and bottom. */
function sides(from: CanvasNode, to: CanvasNode): [Side, Side] {
  const dx = to.x + to.width / 2 - (from.x + from.width / 2)
  const dy = to.y + to.height / 2 - (from.y + from.height / 2)
  if (Math.abs(dx) > Math.abs(dy)) return dx >= 0 ? ['right', 'left'] : ['left', 'right']
  return dy >= 0 ? ['bottom', 'top'] : ['top', 'bottom']
}

/** The curve an edge is drawn as: from a to b, leaving and entering straight out (c1, c2 its control points). */
export function edgeCurve(e: CanvasEdge, from: CanvasNode, to: CanvasNode): { a: Pt; c1: [number, number]; c2: [number, number]; b: Pt } {
  const [fs, ts] = sides(from, to)
  const a = sidePoint(from, e.fromSide ?? fs)
  const b = sidePoint(to, e.toSide ?? ts)
  return { a, c1: [a.x + a.dx * OUT, a.y + a.dy * OUT], c2: [b.x + b.dx * OUT, b.y + b.dy * OUT], b }
}

interface Pt {
  x: number
  y: number
}

/** An edge from the middle of one side to the middle of another, a curve leaving each side straight out; arrows as it says
 *  (one at the end unless told none); its label at the middle. Derived edges are marked. */
export function drawEdge(e: CanvasEdge, from: CanvasNode, to: CanvasNode, document: Document): SVGGElement {
  const { a, c1, c2, b } = edgeCurve(e, from, to)
  const g = document.createElementNS(SVG, 'g')
  // Host to Host (roundtable spec §5.7): a faint thin line, no arrows, nothing moving. It fades as its words get older
  // (rt-line: the app says how much is left); the one whose card is out is drawn plain.
  const says = e.rapp?.rel === 'says'
  const on = says && e.rapp?.on === true
  g.setAttribute('class', says ? (on ? 'edge says on' : 'edge says') : e.rapp?.role === 'link' ? 'edge derived' : 'edge')
  g.dataset.edge = e.id
  const fade = e.rapp?.fade
  if (says && !on && typeof fade === 'number' && Number.isFinite(fade)) g.style.opacity = String(Math.min(1, Math.max(0, fade)))
  const color = colorOf(e.color)
  if (color && !says) g.style.color = color
  const path = document.createElementNS(SVG, 'path')
  path.setAttribute('d', `M ${a.x} ${a.y} C ${c1[0]} ${c1[1]}, ${c2[0]} ${c2[1]}, ${b.x} ${b.y}`)
  if (e.fromEnd === 'arrow' && !says) path.setAttribute('marker-start', 'url(#arrow-start)')
  if (e.toEnd !== 'none' && !says) path.setAttribute('marker-end', 'url(#arrow)')
  g.append(path)
  if (e.label) {
    const text = document.createElementNS(SVG, 'text')
    text.setAttribute('x', String((a.x + 3 * c1[0] + 3 * c2[0] + b.x) / 8))
    text.setAttribute('y', String((a.y + 3 * c1[1] + 3 * c2[1] + b.y) / 8))
    text.textContent = e.label
    g.append(text)
  }
  return g
}

/** The arrows' definitions, for the edges' svg: one for the end, one turned round for the start. */
export function arrowDefs(document: Document): SVGDefsElement {
  const defs = document.createElementNS(SVG, 'defs')
  for (const [id, d] of [['arrow', 'M 0 0 L 10 5 L 0 10 z'], ['arrow-start', 'M 10 0 L 0 5 L 10 10 z']]) {
    const marker = document.createElementNS(SVG, 'marker')
    for (const [k, v] of Object.entries({ id, viewBox: '0 0 10 10', refX: id === 'arrow' ? '9' : '1', refY: '5',
      markerWidth: '8', markerHeight: '8', orient: 'auto', markerUnits: 'userSpaceOnUse' })) marker.setAttribute(k, v)
    const path = document.createElementNS(SVG, 'path')
    path.setAttribute('d', d)
    marker.append(path)
    defs.append(marker)
  }
  return defs
}
