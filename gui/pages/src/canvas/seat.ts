// The round table's seats (roundtable spec §5, §10; rt-s4 contract §3): what the app puts on a node as rapp.seat, drawn as
// it says. A Host's seat and yours: two bars over the avatar, the avatar (a Host's picture as the app drew it, the mark of
// its status in the middle, the ring round it; your picture, else your initial), the name, its marks, its last line. The summary in the middle of the table: a button with its words.
// The page works nothing out: what is urgent, the words, the levels are the app's. Everything a seat says is text.
import { make, type DrawCtx } from './draw'
import type { CanvasNode, FeedRow, Seat, SeatBar, SeatFeed } from './types'
import { openUrl } from './urls'

const str = (v: unknown): string => (typeof v === 'string' ? v : '')

const STATUSES = ['needs_you', 'news', 'working', 'idle', 'offline'] as const
type Status = (typeof STATUSES)[number]
const statusOf = (v: unknown): Status | undefined => (STATUSES as readonly unknown[]).includes(v) ? (v as Status) : undefined

/** The status in words, for those who hear the page (spec §2). */
const STATUS_WORDS: Record<Status, string> = { needs_you: '等你', news: '有话说', working: '在干活', idle: '空着', offline: '离线' }

/** A seat that can be held down (rapp-do:hold): a Host's and yours, never the summary. */
export function holdable(n: CanvasNode | undefined): boolean {
  const k = n?.rapp?.seat?.kind
  return k === 'host' || k === 'me'
}

/** A seat or the summary, by its kind. */
export function drawSeat(node: CanvasNode, ctx: DrawCtx): HTMLElement {
  const seat = node.rapp!.seat!
  return seat.kind === 'summary' ? drawSummary(node, seat, ctx) : drawPlace(node, seat, ctx)
}

/** A Host's seat or yours: a link the shell opens (a tap is open, as every card's). */
function drawPlace(node: CanvasNode, seat: Seat, ctx: DrawCtx): HTMLElement {
  const { document } = ctx
  const me = seat.kind === 'me'
  const status = me ? undefined : statusOf(seat.status)
  const e = make(document, 'a', `node seat ${me ? 'me' : 'host'}`) as HTMLAnchorElement
  e.href = openUrl(node.id)
  if (status) e.classList.add(`st-${status}`)
  if (seat.dim === true) e.classList.add('dim')
  const name = str(seat.name) || str(node.rapp?.data?.title) || str(node.label)
  const note = str(seat.note).trim()
  const line = str(seat.line).trim()
  const strong = !note && !!line && seat.strong === true
  if (strong) e.classList.add('strong')

  // Behind the first ring (rt-ring): the avatar, the name, the roles and the mark only; the rest when pointed at (its
  // title) or opened. Its mark still says 等你 and 有话说.
  const fold = seat.fold === true
  if (fold) e.classList.add('fold')
  const bars = fold ? [] : Array.isArray(seat.bars) ? seat.bars.slice(0, 2) : []
  if (bars.length) e.append(drawBars(bars, status === 'offline', document))

  // The avatar: the ring; a Host's picture inside it (the app's: its own, or its maze) and its mark in the middle (a shape
  // for each status, not only a colour); your picture (你的头像, owner-face spec), else your initial.
  const av = make(document, 'div', 'av')
  av.append(make(document, 'div', 'ring'))
  const key = str(seat.avatar)
  const got = key ? ctx.picture?.(key) : undefined
  const initial = () => make(document, 'div', 'ini', [...str(seat.initial)].slice(0, 2).join(''))
  if (got && 'src' in got) {
    const img = make(document, 'img', 'pic') as HTMLImageElement
    img.alt = ''
    img.draggable = false
    img.src = got.src
    // Bytes the web view cannot draw: the ring and the mark (yours: your initial), as before the picture came.
    img.addEventListener('error', () => {
      img.remove()
      e.classList.remove('photo')
      if (me) av.insertBefore(initial(), av.children[1] ?? null)
    })
    av.append(img)
    // The well under the mark: yours has no mark.
    if (seat.photo === true && !me) e.classList.add('photo')
  } else if (me) av.append(initial())
  if (status) av.append(drawMark(status, document))
  // Held and listened to: three rings of sound round the avatar (sketch 05).
  if (seat.talk === true) {
    e.classList.add('talk')
    const waves = make(document, 'div', 'waves')
    waves.setAttribute('aria-hidden', 'true')
    waves.append(make(document, 'i', ''), make(document, 'i', ''), make(document, 'i', ''))
    av.append(waves)
  }
  e.append(av)

  e.append(make(document, 'div', 'nm', name))
  // Its roles right under its name, filled (东家 12-25: 突出他们的角色); the marks (上位, 接话) stay outlined further down.
  const roles = (Array.isArray(seat.roles) ? seat.roles : []).map(str).map((r) => r.trim()).filter(Boolean)
  if (roles.length) {
    e.classList.add('roled')
    const rs = make(document, 'div', 'roles')
    rs.append(...roles.map((r) => make(document, 'span', 'role', r)))
    e.append(rs)
  }
  const device = str(seat.device).trim()
  if (device && !fold) e.append(make(document, 'div', 'dv', device))
  const marks = (Array.isArray(seat.marks) ? seat.marks : []).map(str).filter(Boolean)
  if (marks.length) {
    const ms = make(document, 'div', 'tags')
    ms.append(...marks.map((m) => make(document, 'span', 'tag', m)))
    e.append(ms)
  }
  // A note (「离线 · 3 小时前」) takes the line's place.
  if (fold) {
    // Folded away; the title below still has it.
  } else if (note) e.append(make(document, 'div', 'ln note', note))
  else if (line) e.append(make(document, 'div', 'ln', line))
  if (note || line) e.title = note || line

  e.setAttribute('aria-label', [name, roles.join('、'), device, status ? STATUS_WORDS[status] : '', marks.join('、'), note || line, bars.map(barWords).filter(Boolean).join('，')]
    .filter(Boolean).join('，'))
  return e
}

/** The mark in the middle of the avatar (spec §5.3): a diamond (waiting for you), three dots (has news), a dot (at work), a
 *  dim dot (idle), a triangle (offline). */
function drawMark(status: Status, document: Document): HTMLElement {
  const m = make(document, 'div', `mark ${status}`)
  if (status === 'news') m.append(make(document, 'i', ''), make(document, 'i', ''), make(document, 'i', ''))
  return m
}

interface Box {
  x: number
  y: number
  width: number
  height: number
}

/** The seat's card as the app put it (seat.card): four finite numbers, a size above nothing; anything else is none. */
export function cardOf(seat: Seat | undefined): Box | null {
  const c = seat?.card
  if (!c || typeof c !== 'object') return null
  const { x, y, width, height } = c
  if (![x, y, width, height].every((v) => typeof v === 'number' && Number.isFinite(v)) || !(width > 0) || !(height > 0)) return null
  return { x, y, width, height }
}

/** How far in from a card's top and bottom the line may meet it. */
const LEASH_INSET = 12

/** The line from an avatar to the card that leans out of its seat (spec §5.4, sketch 04): level with the middle of the
 *  avatar where the card is that high, else as near as the card goes; from the avatar's side that faces the card to the
 *  card's edge. None when the two overlap side to side (nothing to draw between them). */
export function leashLine(av: Box, card: Box): { x1: number; y1: number; x2: number; y2: number } | null {
  const cy = av.y + av.height / 2
  const inset = Math.min(LEASH_INSET, card.height / 2)
  const y2 = Math.min(Math.max(cy, card.y + inset), card.y + card.height - inset)
  if (card.x >= av.x + av.width) return { x1: av.x + av.width, y1: cy, x2: card.x, y2 }
  if (card.x + card.width <= av.x) return { x1: av.x, y1: cy, x2: card.x + card.width, y2 }
  return null
}

const clamp = (v: number) => Math.min(100, Math.max(0, v))
const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null)

/** A bar's words for those who hear the page: its abbreviation and how much is left, or the words it has. */
function barWords(b: SeatBar): string {
  const v = num(b?.value)
  const words = str(b?.words)
  return [str(b?.abbr), v === null ? '' : String(Math.round(clamp(v))), words].filter(Boolean).join(' ')
}

/** Two bars over the avatar, as wide as it (spec §10.1): each one whole, round at both ends, filled with how much is left; at
 *  least a dot. Red when the source says danger; a warning keeps the colour. Grey with its words on the right when the number
 *  is old (or the seat offline); an empty slot with its words when nothing feeds it. */
function drawBars(bars: SeatBar[], offline: boolean, document: Document): HTMLElement {
  const box = make(document, 'div', 'bars')
  box.setAttribute('aria-hidden', 'true')
  let lastWords = ''
  for (const b of bars) {
    const v = num(b?.value)
    const level = b?.level === 'danger' || b?.level === 'warn' ? b.level : 'ok'
    const bar = make(document, 'div', `bar ${level}`)
    if (v === null) bar.classList.add('none')
    else if (b.stale === true || offline) bar.classList.add('stale')
    bar.append(make(document, 'span', 'ab', [...str(b?.abbr)].slice(0, 2).join('')))
    const track = make(document, 'span', 'tr')
    if (v !== null) {
      const fill = make(document, 'span', 'fl')
      fill.style.width = `${clamp(v)}%`
      track.append(fill)
    }
    bar.append(track)
    // Words once for the two bars when they say the same (「2 小时前」).
    const words = v === null || b.stale === true ? str(b?.words) : ''
    if (words && words !== lastWords) bar.append(make(document, 'span', 'wd', words))
    lastWords = words
    box.append(bar)
  }
  return box
}

/** The table under the summary, centred on it: as big as fits inside the first ring of rust/canvas's ring layout (a seat
 *  220×216 on an ellipse of 480×320, wider for 7 or 8) with some room to the nearest card. The first ring is laid out the
 *  same whatever sits behind it (rt-ring), so the table is one size however many rings there are. */
export const TABLE = { width: 560, height: 340 }

/** Where things are on the table, from its centre (rt-feed, round-table spec §5.8): the summary's button on its top edge
 *  (its middle at [button]), the bubbles under it from [top] to [bottom], [row] each, [width] wide: all of it inside the
 *  ellipse (canvas-feed.test.ts). */
export const DESK = { button: -112, top: -76, bottom: 104, row: 36, width: 420 } as const

/** How many bubbles the desk holds: as many rows as it is high. */
export const FEED_ROWS = Math.floor((DESK.bottom - DESK.top) / DESK.row)

/** The summary in the middle of the table (spec §5.5): a button with the app's words, a tap opens the next thing. When there
 *  is nothing (「都没事」) it looks as if it cannot be pressed, and it cannot: no link. The table is drawn behind it, under
 *  every seat, and is never tapped. */
function drawSummary(node: CanvasNode, seat: Seat, ctx: DrawCtx): HTMLElement {
  const { document } = ctx
  const on = seat.enabled !== false
  const text = str(seat.text) || str(node.rapp?.data?.title)
  const e = make(document, on ? 'a' : 'div', on ? 'node summary' : 'node summary off')
  const b = make(document, 'span', 'btn')
  b.append(make(document, 'span', 'tx', text))
  if (on) {
    ;(e as HTMLAnchorElement).href = openUrl(node.id)
    b.append(make(document, 'span', 'go', '›'))
  } else e.setAttribute('aria-disabled', 'true')
  e.setAttribute('role', 'button')
  e.setAttribute('aria-label', text)
  const table = make(document, 'div', 'table r1')
  table.setAttribute('aria-hidden', 'true')
  Object.assign(table.style, { width: `${TABLE.width}px`, height: `${TABLE.height}px` })
  // On the table's top edge: the desk under it is the bubbles'.
  b.style.transform = `translateY(${DESK.button}px)`
  e.append(table, b)
  const feed = drawFeed(node, seat.feed, ctx)
  if (feed) e.append(feed)
  return e
}

/** The bubbles on the desk (rt-feed, round-table spec §5.8): the last [FEED_ROWS] rows the app gave, newest at the bottom, one
 *  line each. A row the summary drawn before did not have slides in from below and the one that drops off the top fades
 *  (the page keeps nothing: what was drawn is read off the element still in the page); drawn the first time, again the
 *  same, or [still], nothing moves. Only a Host's row takes a tap (its chat); the rest of the desk lets it through. */
function drawFeed(node: CanvasNode, feed: SeatFeed | undefined, ctx: DrawCtx): HTMLElement | null {
  const { document } = ctx
  const rows = (Array.isArray(feed?.rows) ? feed.rows : [])
    .filter((r): r is FeedRow => !!r && typeof r === 'object' && typeof r.id === 'string' && str(r.text) !== '')
    .slice(-FEED_ROWS)
  if (!rows.length) return null
  const box = make(document, 'div', 'feed')
  Object.assign(box.style, {
    left: `calc(50% - ${DESK.width / 2}px)`, top: `calc(50% - ${-DESK.top}px)`,
    width: `${DESK.width}px`, height: `${DESK.bottom - DESK.top}px`,
  })
  const list = make(document, 'div', 'rows')
  const before = [...document.querySelectorAll<HTMLElement>(`[data-node="${CSS.escape(node.id)}"] > .feed > .rows > .fr:not(.out)`)]
  const ids = new Set(rows.map((r) => r.id))
  const had = new Set(before.map((r) => r.dataset.id))
  const added = before.length && feed?.still !== true ? rows.filter((r) => !had.has(r.id)) : []
  if (added.length) {
    list.classList.add('step')
    list.style.setProperty('--n', String(added.length))
    for (const old of before.filter((r) => !ids.has(r.dataset.id ?? '')).slice(-added.length)) {
      const out = make(document, 'div', old.className.replace(/\b(in|out)\b/g, '').trim() + ' out')
      out.dataset.id = old.dataset.id ?? ''
      out.setAttribute('aria-hidden', 'true')
      out.append(...[...old.childNodes].map((c) => c.cloneNode(true)))
      list.append(out)
    }
  }
  for (const r of rows) list.append(feedRow(r, added.includes(r), ctx))
  box.append(list)
  return box
}

/** One bubble: a Host's avatar (its seat's picture, else its initial), its name and words, a link to its chat; the owner's
 *  name (「你」, 「你 → 小布」) and words on the right. */
function feedRow(r: FeedRow, fresh: boolean, ctx: DrawCtx): HTMLElement {
  const { document } = ctx
  const me = r.me === true
  const open = me ? '' : str(r.open)
  const e = make(document, open ? 'a' : 'div', `fr ${me ? 'me' : 'host'}${fresh ? ' in' : ''}`)
  e.dataset.id = r.id
  if (open) (e as HTMLAnchorElement).href = openUrl(open)
  const name = str(r.name)
  const text = str(r.text)
  if (!me) {
    const av = make(document, 'span', 'av')
    const key = str(r.avatar)
    const got = key ? ctx.picture?.(key) : undefined
    if (got && 'src' in got) {
      const img = make(document, 'img', '') as HTMLImageElement
      img.alt = ''
      img.draggable = false
      img.src = got.src
      img.addEventListener('error', () => {
        img.remove()
        av.textContent = [...str(r.initial)].slice(0, 1).join('')
      })
      av.append(img)
    } else av.textContent = [...str(r.initial)].slice(0, 1).join('')
    e.append(av)
  }
  e.append(make(document, 'span', 'nm', name), make(document, 'span', 'tx', text))
  e.setAttribute('aria-label', `${name}：${text}`)
  e.title = text
  return e
}
