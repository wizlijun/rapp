// The reader: Markdown or text of a copy, its outline and its card (built-in browser spec §5.1). The shell gives it everything
// through window.rapp (show, beside, panel); the only way back is a link the person taps, which the shell judges (§4.4). The
// bar over it is the app's (reader-toolbar spec §4.3): the page draws no button of its own, the app opens its panels. A newer
// text of the same document goes in place (update; live documents spec §6.2): only the pieces that changed are drawn again.
import type { Marked, Token, Tokens } from 'marked'
import { extractTocHeadings, type TocHeading } from './headings'
import { headingName, resolveRef } from './links'
import { renderPeleSvg } from './pele-renderer'
import { drawCompare, type CompareWords, type Part, type Who } from './compare'
import { headingWords, pickedOf, sourceOf, Spelled, type Picked, type Spot } from './pick'
import { MOST_OPEN, pieces, plan, type Piece } from './pieces'
import { createMarked, joinLines, joinSoftBreaks, renderText, sanitize, softTexts, splitFrontmatter } from './render'
import { sectionOf, wholeOf, type Section } from './section'
import { appearance, applyTheme, DEFAULT_THEME, type Theme } from './theme'
import { createThreads, type NoteItem, type NoteWords, type Run } from './threads'

export type { Theme } from './theme'
export type { Bit, CompareWords, Part, Who } from './compare'
export type { Section } from './section'

/** The app's colours, and two of the comparison's own (live documents step 3 spec §9.2) that the page has its own for. */
export type ReaderTheme = Theme & { added?: string; removed?: string }

export interface Doc {
  kind: 'markdown' | 'text'
  name: string
  ext: string
  text: string
  /** Each line stays one (a card opened by itself). */
  lines?: boolean
}

export interface Companion {
  text: string
  /** The document was changed after it was written. */
  old: boolean
  /** Each line stays one (a card). */
  lines?: boolean
}

export interface BesideState {
  card: Companion | null
  toc: Companion | null
}

export type Panel = 'outline' | 'card'

/** What the line says of changes out of sight; {n} in [many] is their number. */
export interface UpdateWords {
  below: { one: string; many: string }
  above: { one: string; many: string }
}

export interface Reader {
  show(doc: Doc, base: string, theme?: Theme): void
  /** The shown document is [doc] now. What is being read stays where it is on the screen. [changed]: in how many places. */
  update(doc: Doc, words: UpdateWords): { changed: number }
  beside(state: BesideState): void
  /** Opens [name], or closes it when it is open; null closes either. */
  panel(name: Panel | null): void
  /** What is selected in the document, as its source says it; null: nothing, or nothing that can be told. */
  picked(): Picked | null
  /** The notes on the document, all of them (live documents step 2 spec §12.3). */
  notes(list: NoteItem[], words: NoteWords): void
  /** Goes to where the note [key] is; false when it is nowhere on the page. */
  goTo(key: string): boolean
  /**
   * The section to edit (live documents step 3 spec §6.1): the one the selection begins in, else the one under the heading
   * nearest the top of the screen (the first, when the screen is before it); [whole]: the whole document. null: no heading, or
   * nothing shown. Asked for, never told.
   */
  section(whole?: boolean): Section | null
  /** Two versions in one, read only, in place of what is shown (step 3 spec §9.2). [base]: where its pictures are, as for show. */
  compare(parts: Part[], who: Who[], words: CompareWords, theme?: ReaderTheme, base?: string): void
}

/** Drawn at once, then a batch at a time: a 1 MB document shows its head first (§10, check 10). */
const FIRST = 32 * 1024, BATCH = MOST_OPEN
const HEADINGS = 'h1, h2, h3, h4, h5, h6'
/** Wider than this, the outline stands on the right; narrower, it comes up from below. */
const WIDE = 700
const TOLD_FOR = 3000
/** A heading this near the top of the screen, or above it, is the one being read (as in the outline). */
const NEAR_TOP = 80
/** How long what changed is marked, and how long what is being read is held still for pictures that come in late. */
const MARKED_FOR = 4000

/** When to look again whether the page is where it was moved to (ms). */
const CHECKS = [60, 200, 500]

/** A piece on the page. */
interface Drawn {
  key: string
  /** What it was drawn from. */
  tokens: Token[]
  /** Of its source, for the batches. */
  size: number
  /** Its nodes as they were drawn: see [live]. */
  nodes: ChildNode[]
  /** The first character and the last text that line ends of its neighbours look at (joinSoftBreaks); null: it has no text. */
  first: string | null
  last: Text | null
  edges: Edge[]
}

/** A text of a piece that begins or ends with a line end, so that what is left of it depends on the piece before or after. */
interface Edge {
  node: Text
  source: string
  /** The text before it in its piece, and the character after it there; null: that is in another piece. */
  before: Text | null
  after: string | null
}

export function createReader(document: Document): Reader {
  const window = document.defaultView!
  const el = <K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> = {}) =>
    Object.assign(document.createElement(tag), props)

  const main = el('main', { id: 'doc' })
  const outline = el('aside', { id: 'outline', hidden: true })
  const sheet = el('div', { id: 'sheet', hidden: true })
  const toast = el('div', { id: 'toast', hidden: true, role: 'status' } as Partial<HTMLDivElement>)
  document.body.append(main, outline, sheet, toast)

  const markeds = new Map<boolean, Marked>()
  const markedFor = (lines = false) => {
    let m = markeds.get(lines)
    if (!m) markeds.set(lines, (m = createMarked(lines)))
    return m
  }
  let base = ''
  let kind: Doc['kind'] = 'markdown'
  /** Changes with every document: batches of the one before stop. */
  let generation = 0
  let names = new Map<string, number>()
  let headings: TocHeading[] = []
  let state: BesideState = { card: null, toc: null }
  let theme = DEFAULT_THEME
  const diagrams = new Map<HTMLElement, string>()
  let drawnWidth = 0
  let shown: Doc | null = null
  let marked = markedFor()
  /** The pieces on the page in their order, and those still to draw. */
  let drawn: Drawn[] = []
  let rest: Piece[] = []
  /** What stands where a picture was, for a picture of the document itself: Drawn.nodes has the picture. */
  const standIns = new WeakMap<Node, ChildNode>()
  /** The pictures that were not there, by what stands in for them. */
  const lost = new Map<HTMLElement, HTMLImageElement>()
  /** What a heading is called by: its text when it was drawn. */
  const titles = new WeakMap<Element, string>()
  let toldTimer: ReturnType<typeof setTimeout> | undefined

  // ---- the document -----------------------------------------------------------------------------------------------------

  /** The headings that headings.ts counts: Markdown's own, not those a document wrote in HTML. */
  function topHeadings(): Element[] {
    return [...main.children].filter(c => c.matches(HEADINGS) && c.hasAttribute('data-md'))
  }

  function headingNamed(name: string): Element | null {
    const lower = name.toLowerCase()
    // A document's ids have the prefix that sanitize() gives them.
    return main.querySelector(`[data-anchor="${CSS.escape(lower)}"]`) ?? document.getElementById(`user-content-${name}`)
  }

  function missing(alt: string): HTMLElement {
    return el('span', { className: 'missing', textContent: alt ? `缺图：${alt}` : '缺图' })
  }

  function drawDiagram(figure: HTMLElement) {
    const source = diagrams.get(figure)!
    try {
      const width = main.clientWidth
      figure.innerHTML = renderPeleSvg(source, { maxWidth: width > 0 ? width : undefined, appearance: appearance(theme) })
    } catch (e) {
      const code = el('pre')
      code.append(el('code', { textContent: source }))
      figure.replaceChildren(code, el('p', { className: 'diagram-error', textContent: `图画不出来：${e instanceof Error ? e.message : String(e)}` }))
    }
  }

  function redrawDiagrams() {
    drawnWidth = main.clientWidth
    for (const figure of diagrams.keys()) if (figure.isConnected) drawDiagram(figure)
  }

  /** What only the reader knows: where pictures and links lead, the names of headings, diagrams, line ends. */
  function finish(part: HTMLElement, texts = softTexts(part)) {
    joinSoftBreaks(part, texts)
    for (const img of [...part.querySelectorAll('img')]) {
      const src = img.getAttribute('src') ?? '', alt = img.getAttribute('alt') ?? ''
      const ref = /^data:image\//i.test(src) ? null : resolveRef(src, base)
      if (ref?.kind === 'web') {
        const line = el('span', { className: 'remote-image' })
        line.append('网上的图：', el('a', { href: ref.url, textContent: ref.url }))
        img.replaceWith(line)
      } else if (ref && ref.kind !== 'in') {
        img.replaceWith(missing(alt))
      } else {
        if (ref) img.setAttribute('src', ref.url)
        img.addEventListener('error', () => {
          const span = missing(alt)
          lost.set(span, img)
          swap(img, span)
          holdStill()
        }, { once: true })
      }
    }
    for (const a of [...part.querySelectorAll('a[href]')]) {
      const ref = resolveRef(a.getAttribute('href')!, base)
      if (ref.kind === 'in') a.setAttribute('href', ref.url)
      else if (ref.kind === 'out') {
        a.removeAttribute('href')
        a.classList.add('out')
      } else if (ref.kind === 'other') a.removeAttribute('href')
    }
    for (const h of part.querySelectorAll(HEADINGS)) {
      const title = h.textContent ?? ''
      titles.set(h, title)
      h.setAttribute('data-anchor', headingName(title, names))
    }
    for (const pre of [...part.querySelectorAll<HTMLElement>('pre.diagram-src')]) {
      const figure = el('figure', { className: 'diagram' })
      diagrams.set(figure, pre.textContent ?? '')
      pre.replaceWith(figure)
      drawDiagram(figure)
    }
  }

  function swap(old: ChildNode, now: ChildNode) {
    old.replaceWith(now)
    standIns.set(old, now)
  }

  /** What is on the page for [node] of a piece. */
  function live(node: ChildNode): ChildNode {
    for (let now; (now = standIns.get(node));) node = now
    return node
  }

  const sizeOf = (p: Piece) => p.tokens.reduce((sum, t) => sum + t.raw.length, 0)
  const elementsOf = (d: Drawn) => d.nodes.map(live).filter((n): n is HTMLElement => n instanceof window.HTMLElement)

  /** Where one piece ends and the next begins, while they are HTML: a name that no document can know. */
  const cutName = `cut-${Math.random().toString(36).slice(2)}`
  const markPattern = new RegExp(`<wbr data-${cutName}="\\d+">`, 'g')
  let strays = 0

  /** Tokens that have been through [colour]: a second time would colour the colours. */
  let coloured = new WeakSet<Token>()

  /** What marked does before it draws: code gets its colours. That in a note too, which is drawn with the list of notes. */
  function colour(tokens: Token[]) {
    const walk = marked.defaults.walkTokens
    if (!walk) return
    const notes = tokens.flatMap(t => (t.type === 'footnotes' ? (t as Tokens.Generic).items as Token[] : []))
    marked.walkTokens([...tokens, ...notes], function (this: unknown, t) {
      if (coloured.has(t)) return
      coloured.add(t)
      return walk.call(this as never, t)
    })
  }

  /**
   * Draws [list]: cleaned in one go, as cleaning each by itself takes far longer. Their nodes are in no document yet. Pieces
   * that turn out to be one in the other (what HTML makes of them is not what pieces.ts read) are one, and never kept.
   * [inside]: something of the document is before them, which counts for an end tag that nothing opened.
   */
  function draw(list: Piece[], inside = false): Drawn[] {
    const torn = list.findIndex(p => p.torn) + 1
    if (torn > 0 && torn < list.length) return [...draw(list.slice(0, torn), inside), ...draw(list.slice(torn))]
    const out = list.map((p): Drawn => ({ key: p.key, tokens: p.tokens, size: sizeOf(p), nodes: [], first: null, last: null, edges: [] }))
    /** Those that draw something. A plain block is one element; there is a mark before and behind any other. */
    const filled: Drawn[] = [], plain: boolean[] = [], htmls: string[] = []
    list.forEach((p, i) => {
      colour(p.tokens)
      const own = marked.parser(p.tokens)
      if (!own) return
      filled.push(out[i])
      plain.push(p.plain)
      htmls.push(own)
    })
    if (!filled.length) return out
    const part = el('div')
    const last = htmls.length - 1, lead = inside ? `<wbr data-${cutName}="lead">` : ''
    let html = sanitize(lead + htmls.map((own, i) => (i === last || (plain[i] && plain[i + 1]) ? own : `${own}<wbr data-${cutName}="${i}">`)).join(''))
    // Marks that made something else of the document (tags that close nothing, tables that never end) go: it is drawn as it is
    // without them, and all of it is one.
    if (plain.includes(false)) {
      const clean = sanitize(lead + htmls.join(''))
      if (html.replace(markPattern, '') !== clean) {
        html = clean
        plain.fill(false)
      }
    }
    part.innerHTML = html
    for (const mark of part.querySelectorAll(`[data-${cutName}]`)) {
      if (mark.parentNode !== part || mark.getAttribute(`data-${cutName}`) === 'lead') mark.remove()
    }

    /** Gives each piece its nodes. */
    const share = () => {
      const nodes = [...part.childNodes], marks = new Map<number, number>()
      nodes.forEach((n, at) => {
        const mark = (n as Element).getAttribute?.(`data-${cutName}`)
        if (mark) marks.set(Number(mark), at)
      })
      const isText = (n?: ChildNode) => n?.nodeType === window.Node.TEXT_NODE
      let at = 0
      for (let i = 0; i < filled.length; i++) {
        const from = at, d = filled[i]
        if (plain[i] && plain[i + 1]) {
          if (at < nodes.length) at++
          while (isText(nodes[at])) at++
          d.nodes = nodes.slice(from, at)
          continue
        }
        const first = i
        while (i < filled.length - 1 && !marks.has(i)) i++
        at = marks.get(i) ?? nodes.length
        d.nodes = nodes.slice(from, at++)
        if (i > first) for (const s of filled.slice(first, i + 1)) s.key = `stray ${strays++}`
      }
    }
    share()
    // Before the line ends go: what the edges of each piece were.
    const texts = softTexts(part), of = new Map<Node, Text[]>()
    for (const text of texts) {
      let top: Node = text
      while (top.parentNode !== part) top = top.parentNode!
      const own = of.get(top)
      if (own) own.push(text)
      else of.set(top, [text])
    }
    for (const d of filled) Object.assign(d, edgesOf(d.nodes.flatMap(n => of.get(n) ?? [])))
    finish(part, texts)
    share()
    return out
  }

  function edgesOf(texts: Text[]): Pick<Drawn, 'first' | 'last' | 'edges'> {
    const edges: Edge[] = [], end = texts.length - 1
    texts.forEach((node, i) => {
      if (i !== 0 && i !== end) return
      const source = node.data
      if ((i === 0 && /^[ \t]*\n/.test(source)) || (i === end && /\n[ \t]*$/.test(source))) {
        edges.push({ node, source, before: texts[i - 1] ?? null, after: texts[i + 1]?.data[0] ?? null })
      }
    })
    return { first: texts[0]?.data[0] ?? null, last: texts[end] ?? null, edges }
  }

  /** The pieces from [from] on that make about [size] characters of the source: up to the index given back. */
  function cut(sizes: number[], from: number, size: number): number {
    let to = from, chars = 0
    while (to < sizes.length && (chars < size || to === from)) chars += sizes[to++]
    return to
  }

  /** The line ends at the edges of pieces, as if the page had been drawn in one go: batches are what joinSoftBreaks sees. */
  function joinEdges() {
    const sizes = drawn.map(d => d.size)
    for (let from = 0, to; from < drawn.length; from = to) {
      to = cut(sizes, from, from === 0 ? FIRST : BATCH)
      const afters: string[] = []
      for (let i = to - 1, after = ''; i >= from; i--) {
        afters[i] = after
        after = drawn[i].first ?? after
      }
      let before = ''
      for (let i = from; i < to; i++) {
        for (const e of drawn[i].edges) {
          const joined = joinLines(e.source, e.before ? e.before.data.slice(-1) : before, e.after ?? afters[i])
          if (e.node.data !== joined) e.node.data = joined
        }
        if (drawn[i].last) before = drawn[i].last!.data.slice(-1)
      }
    }
  }

  /** The names of all headings, as if they had been drawn in one go. */
  function nameHeadings() {
    names = new Map()
    for (const h of main.querySelectorAll(HEADINGS)) {
      const name = headingName(titles.get(h) ?? '', names)
      if (h.getAttribute('data-anchor') !== name) h.setAttribute('data-anchor', name)
    }
  }

  function drawBatch(size: number) {
    const to = cut(rest.map(sizeOf), 0, size)
    const batch = draw(rest.slice(0, to))
    rest = rest.slice(to)
    main.append(...batch.flatMap(d => d.nodes))
    drawn = drawn.concat(batch)
  }

  /** The frontmatter, a piece of its own that is no Markdown, and the pieces of the rest. */
  function read(text: string, lines: boolean): { fold: Drawn | null; list: Piece[] } {
    const { yaml, body } = splitFrontmatter(text)
    let fold: Drawn | null = null
    if (yaml !== null) {
      const node = el('details', { className: 'frontmatter' })
      node.append(el('summary', { textContent: '属性' }), el('pre', { textContent: yaml }))
      fold = { key: `frontmatter ${yaml}`, tokens: [], size: 0, nodes: [node], first: null, last: null, edges: [] }
    }
    // Its own for each text: marked-footnote counts on where it left off when no note's number was drawn.
    marked = createMarked(lines)
    const tokens = marked.lexer(body)
    // marked-footnote leaves its list at the top; it belongs at the end, which its own walk would do on the whole list.
    if (tokens[0]?.type === 'footnotes') tokens.push(tokens.splice(0, 1, { type: 'space', raw: '' })[0])
    return { fold, list: pieces(tokens) }
  }

  function readHeadings(text: string) {
    const mine = generation
    setTimeout(() => {
      if (mine !== generation) return
      headings = extractTocHeadings(text)
      if (!outline.hidden) drawOutline()
    }, 0)
  }

  function showMarkdown(text: string, lines: boolean) {
    const { fold, list } = read(text, lines)
    if (fold) {
      main.append(...fold.nodes)
      drawn.push(fold)
    }
    rest = list
    const mine = generation
    drawBatch(FIRST)
    const more = () => {
      if (mine !== generation || rest.length === 0) return
      drawBatch(BATCH)
      if (rest.length === 0) threads.again()
      setTimeout(more, 0)
    }
    setTimeout(more, 0)
    readHeadings(text)
  }

  function showText(doc: Doc) {
    main.innerHTML = renderText(doc.text, doc.ext.toLowerCase())
  }

  // ---- a newer text (live documents spec §6.2) -----------------------------------------------------------------------------

  /** What is being read: where [node] is to stay, as long as nobody scrolls. */
  let held: Held | null = null
  let checks: ReturnType<typeof setTimeout>[] = []
  interface Held {
    node: Element
    top: number
    /** Where the page is scrolled to by now, and how far it was moved to get there, each time. */
    scroll: number
    moves: number[]
    until: number
  }

  /**
   * Moves the page so that what is being read is where it was: something above it has another height now. iOS scrolls in
   * another process, and of two moves close together it may take one back; so where the page is, is looked at again.
   */
  function holdStill() {
    if (!held) return
    const off = Math.abs(held.scroll - window.scrollY), all = held.moves.reduce((a, b) => a + b, 0)
    const byTheSystem = [...held.moves, all].some(m => Math.abs(off - Math.abs(m)) <= 1)
    if ((off > 1 && !byTheSystem) || Date.now() > held.until || !held.node.isConnected) {
      held = null
      return
    }
    const by = held.node.getBoundingClientRect().top - held.top
    if (Math.abs(by) < 0.5) return
    const before = window.scrollY
    // The first is relative, so that it goes with a page that still glides; one more says where, which can be said twice.
    if (held.moves.length === 0) window.scrollBy(0, by)
    else window.scrollTo(window.scrollX, before + by)
    if (off <= 1) held.moves.push(by)
    held.scroll = window.scrollY
    checks.forEach(clearTimeout)
    // At the end of the document it goes no further: nothing to look at again.
    checks = Math.abs(held.scroll - before) < 0.5 ? [] : CHECKS.map(ms => setTimeout(holdStill, ms))
  }
  main.addEventListener('load', holdStill, true)
  // Told before it is painted: a picture has its height before it is all there.
  if (window.ResizeObserver) new window.ResizeObserver(() => holdStill()).observe(main)

  /** From now on [node] stays at [top] on the screen. */
  function hold(node: Element | undefined, top: number) {
    held = node ? { node, top, scroll: window.scrollY, moves: [], until: Date.now() + MARKED_FOR } : null
    holdStill()
  }

  /** Of [d], the first element that is not all above the screen. */
  const firstBelowTop = (d: Drawn) => elementsOf(d).find(e => e.getBoundingClientRect().bottom > 0)

  /**
   * What the person reads, and what it will be: the first piece in sight that stays; before it, a row, an item or a paragraph
   * in a piece that is drawn again, if its text is there once in [fresh]. All in sight is new: the last piece above it.
   */
  function reading(stays: Set<Drawn>, fresh: Drawn[]): { from: Element; to: Element } | null {
    let above: Element | undefined
    for (const d of drawn) {
      const seen = firstBelowTop(d)
      if (!seen) {
        if (stays.has(d)) above = elementsOf(d).at(-1) ?? above
        continue
      }
      if (seen.getBoundingClientRect().top >= window.innerHeight) break
      if (stays.has(d)) return { from: seen, to: seen }
      for (const part of [seen, ...seen.querySelectorAll('li, tr, p, pre')]) {
        const { top, bottom } = part.getBoundingClientRect()
        if (bottom <= 0) continue
        if (top >= window.innerHeight) break
        const same = fresh.flatMap(f => elementsOf(f)).flatMap(e => [e, ...e.querySelectorAll(part.localName)])
          .filter(e => e.localName === part.localName && e.textContent === part.textContent)
        if (same.length === 1 && part.textContent!.trim()) return { from: part, to: same[0] }
      }
    }
    return above ? { from: above, to: above } : null
  }

  /** The places that changed, each what is new between two pieces that stayed; and in how many places something only went. */
  function placesOf(old: Drawn[], next: Drawn[], keep: [number, number][]) {
    const places: HTMLElement[][] = []
    let gone = 0, now: HTMLElement[] = [], had = false, o = 0, n = 0
    const end = () => {
      if (now.length) places.push(now)
      else if (had) gone++
      now = []
      had = false
    }
    for (const [ko, kn] of [...keep, [old.length, next.length]]) {
      for (; o < ko; o++) had ||= elementsOf(old[o]).length > 0
      for (; n < kn; n++) now.push(...elementsOf(next[n]))
      if (ko === old.length || elementsOf(old[ko]).length) end()
      o = ko + 1
      n = kn + 1
    }
    return { places, gone }
  }

  function markChanged(place: Element[]) {
    for (const e of place) e.classList.add('changed')
    setTimeout(() => {
      for (const e of place) {
        e.classList.remove('changed')
        if (!e.classList.length) e.removeAttribute('class')
      }
    }, MARKED_FOR)
  }

  /** The changes that nobody has seen yet, and the line that says so: made with the first update. */
  let unseen: HTMLElement[][] = []
  let words: UpdateWords | null = null
  let moved: HTMLButtonElement | null = null

  /** How far [place] is from the screen: less than 0 above it, more than 0 below; 0: in sight, or never to be seen. */
  function away(place: HTMLElement[]): number {
    const rects = place.map(e => e.getBoundingClientRect()).filter(r => r.width > 0 || r.height > 0)
    if (!rects.length) return 0
    const top = Math.min(...rects.map(r => r.top)), bottom = Math.max(...rects.map(r => r.bottom))
    return top >= window.innerHeight ? top - window.innerHeight + 1 : bottom <= 0 ? bottom - 1 : 0
  }

  /** [elements] as places: those with nothing between them are one, whichever update brought them. */
  function sideBySide(elements: Set<HTMLElement>): HTMLElement[][] {
    const out: HTMLElement[][] = []
    let before: Element | null = null
    for (const e of main.children as Iterable<Element> & HTMLCollection) {
      if (!elements.has(e as HTMLElement)) continue
      if (before && e.previousElementSibling === before) out.at(-1)!.push(e as HTMLElement)
      else out.push([e as HTMLElement])
      before = e
    }
    return out
  }

  function sayMoved() {
    unseen = unseen.map(p => p.filter(e => e.isConnected)).filter(p => p.length && away(p) !== 0)
    if (!moved) {
      if (!unseen.length) return
      moved = el('button', { id: 'moved', type: 'button', onclick: toNearest })
      document.body.append(moved)
    }
    const below = unseen.filter(p => away(p) > 0).length
    const say = (n: number, w: UpdateWords['below']) => n === 0 ? [] : [n === 1 ? w.one : w.many.replace('{n}', String(n))]
    moved.textContent = words ? [...say(below, words.below), ...say(unseen.length - below, words.above)].join(' · ') : ''
    moved.hidden = unseen.length === 0
  }

  function toNearest() {
    const nearest = unseen.reduce((a, b) => (Math.abs(away(b)) < Math.abs(away(a)) ? b : a))
    unseen = []
    sayMoved()
    nearest[0].scrollIntoView({ block: 'start' })
    markChanged(nearest)
  }

  /** The pictures that were not there may be by now: one that is takes its place again. */
  function retryPictures() {
    for (const [span, img] of lost) {
      lost.delete(span)
      if (!span.isConnected) continue
      const again = img.cloneNode() as HTMLImageElement
      again.addEventListener('load', () => {
        if (!span.isConnected) return
        // By now the person may have read on.
        const at = reading(new Set(drawn), [])
        const top = at?.from.getBoundingClientRect().top ?? 0
        swap(span, again)
        hold(at?.to, top)
      }, { once: true })
      again.addEventListener('error', () => { if (span.isConnected) lost.set(span, img) }, { once: true })
    }
  }

  function updateMarkdown(doc: Doc): number {
    // What is still to come of the text before goes in first, so that there is one page to compare with.
    while (rest.length) drawBatch(BATCH)
    generation++
    const { fold, list } = read(doc.text, doc.lines === true)
    const old = drawn
    const { keep } = plan(old.map(d => d.key), [...(fold ? [fold.key] : []), ...list.map(p => p.key)])
    const at = fold ? 1 : 0, stay = new Set(keep.map(([, n]) => n))
    const first = list.findIndex(p => !p.tokens.every(t => t.type === 'space' || t.type === 'def' || t.type === 'footnote'))
    const fresh = draw(list.filter((_, i) => !stay.has(i + at)), stay.has(first + at))
    if (fold && !stay.has(0)) fresh.unshift(fold)
    const next: Drawn[] = []
    for (const [o, n] of keep) next[n] = old[o]
    let taken = 0
    for (let i = 0; i < list.length + at; i++) next[i] ??= fresh[taken++]

    const kept = new Set(keep.map(([o]) => old[o]))
    const read0 = reading(kept, fresh)
    const top = read0?.from.getBoundingClientRect().top ?? 0
    const { places, gone } = placesOf(old, next, keep)
    // The page is moved here, once: a web view that does it too (Android's) keeps out until it is done.
    document.documentElement.classList.add('updating')
    try {
      for (const d of old) if (!kept.has(d)) for (const n of d.nodes) live(n).remove()
      let before: ChildNode | null = null
      for (let i = next.length - 1; i >= 0; i--) {
        if (!stay.has(i)) for (const n of next[i].nodes) main.insertBefore(n, before)
        if (next[i].nodes.length) before = live(next[i].nodes[0])
      }
      drawn = next
      joinEdges()
      nameHeadings()
      threads.again()
      for (const figure of [...diagrams.keys()]) if (!figure.isConnected) diagrams.delete(figure)
      places.forEach(markChanged)
      hold(read0?.to, top)
    } finally {
      document.documentElement.classList.remove('updating')
    }
    unseen = sideBySide(new Set([...unseen, ...places].flat()))
    sayMoved()
    readHeadings(doc.text)
    return places.length + gone
  }

  // ---- what is picked, and the notes (live documents step 2 spec §12.1, §12.3) ----------------------------------------------

  /** The document as the pieces were cut from it: marked reads every line end as \n. */
  const source = () => (shown?.text ?? '').replace(/\r\n|\r/g, '\n')

  /** The pieces on the page that are words of the source, and where each is in it. A text file is one. */
  function placed(): { tokens: Token[]; nodes: Node[]; from: number; to: number }[] {
    const text = source()
    if (kind === 'text') return [{ tokens: [{ type: 'file', raw: text }], nodes: [...main.childNodes], from: 0, to: text.length }]
    const { yaml, body } = splitFrontmatter(text)
    let at = yaml === null ? 0 : text.length - body.length
    const out: ReturnType<typeof placed> = []
    for (const d of drawn) {
      const raw = d.tokens.filter(t => t.type !== 'footnotes').map(t => t.raw).join('')
      if (!raw) continue
      const from = text.startsWith(raw, at) ? at : text.indexOf(raw, at)
      if (from < 0) continue
      at = from + raw.length
      if (d.nodes.length) out.push({ tokens: d.tokens, nodes: d.nodes.map(live), from, to: at })
    }
    return out
  }

  /** The first and the last text that are selected, in the document. */
  function selected(): { from: Spot; to: Spot } | null {
    const selection = window.getSelection()
    if (!selection?.rangeCount || selection.isCollapsed) return null
    const range = selection.getRangeAt(0), root = range.commonAncestorContainer
    if (!main.contains(root)) return null
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
    const texts: Text[] = root.nodeType === window.Node.TEXT_NODE ? [root as Text] : []
    for (let n = walker.nextNode(); n; n = walker.nextNode()) if (range.intersectsNode(n)) texts.push(n as Text)
    const from = (t: Text) => (t === range.startContainer ? range.startOffset : 0)
    const to = (t: Text) => (t === range.endContainer ? range.endOffset : t.data.length)
    const own = texts.filter(t => t.data.slice(from(t), to(t)).trim())
    if (!own.length) return null
    const first = own[0], last = own.at(-1)!
    return { from: { node: first, offset: from(first) }, to: { node: last, offset: to(last) } }
  }

  function picked(): Picked | null {
    const spots = selected()
    if (!spots) return null
    const all = placed(), holds = (at: Spot) => all.findIndex(p => p.nodes.some(n => n.contains(at.node)))
    const a = holds(spots.from), b = holds(spots.to)
    if (a < 0 || b < a) return null
    const first = all[a], last = all[b], one = a === b
    const start = sourceOf(first.tokens, first.nodes, spots.from, one ? spots.to : null)
    const end = one ? start : sourceOf(last.tokens, last.nodes, null, spots.to)
    const text = source()
    let block: [number, number] = [first.from, first.to]
    if (kind === 'text' && start) {
      // What is between two empty lines.
      const empty = [...text.matchAll(/\n(?=[ \t]*\n)/g)].map(m => m.index)
      block = [(empty.filter(i => i < start[0]).at(-1) ?? -1) + 1, empty.find(i => i >= start[0]) ?? text.length]
    }
    return pickedOf(text, first.from + (start?.[0] ?? 0), end ? last.from + end[1] : last.to, block, !start)
  }

  /** Where the words of a note are that is not written in the text, when they are there once, or once in its line. */
  function wordsOf(note: NoteItem): Run[] | null {
    const text = source(), at: number[] = []
    if (!note.quote) return null
    for (let i = text.indexOf(note.quote); i >= 0 && at.length < 500; i = text.indexOf(note.quote, i + 1)) at.push(i)
    const line = (i: number) => text.slice(0, i).split('\n').length
    const own = at.length > 1 ? at.filter(i => line(i) === note.line) : at
    if (own.length !== 1) return null
    const end = own[0] + note.quote.length
    const piece = placed().find(p => p.from < end && end <= p.to)
    return piece ? Spelled.of(piece.tokens, piece.nodes)?.runs(own[0] - piece.from, end - piece.from) ?? null : null
  }

  const threads = createThreads(main, wordsOf)
  main.addEventListener('click', e => {
    const sign = (e.target as Element | null)?.closest?.<HTMLElement>('.crit-badge')
    // In a link too it is the note that was tapped.
    if (sign && threads.tap(sign)) e.preventDefault(), e.stopPropagation()
  })

  function goTo(key: string): boolean {
    while (rest.length) drawBatch(BATCH)
    threads.again()
    let place: Element | null = threads.sign(key)
    if (!place) return false
    while (place.parentElement !== main) place = place.parentElement!
    place.scrollIntoView({ block: 'center' })
    markChanged([place])
    return true
  }

  // ---- a section to edit (live documents step 3 spec §6.1) ----------------------------------------------------------------

  /** The headings of the document that Markdown draws, where each is in the source, and of which piece it is the [nth]. */
  function headsOf(text: string) {
    const { yaml, body } = splitFrontmatter(text)
    let at = yaml === null ? 0 : text.length - body.length
    const out: { at: number; depth: number; raw: string; piece: Drawn | null; nth: number }[] = []
    const pieces: { tokens: Token[]; own: Drawn | null }[] = [
      ...drawn.map(d => ({ tokens: d.tokens, own: d })),
      ...rest.map(p => ({ tokens: p.tokens, own: null })),
    ]
    for (const piece of pieces) {
      let nth = 0
      for (const t of piece.tokens) {
        if (t.type === 'footnotes' || !t.raw) continue
        const from = text.startsWith(t.raw, at) ? at : text.indexOf(t.raw, at)
        if (from < 0) continue
        at = from + t.raw.length
        if (t.type !== 'heading') continue
        out.push({ at: from, depth: (t as Tokens.Heading).depth, raw: t.raw, piece: piece.own, nth: nth++ })
      }
    }
    return out
  }

  /** Where in the source the selection begins; -1: there is none, or it cannot be told. */
  function selectionAt(): number {
    const spots = selected()
    if (!spots) return -1
    const piece = placed().find(p => p.nodes.some(n => n.contains(spots.from.node)))
    if (!piece) return -1
    return piece.from + (sourceOf(piece.tokens, piece.nodes, spots.from, null)?.[0] ?? 0)
  }

  function section(whole = false): Section | null {
    if (!shown) return null
    const text = source()
    if (whole) return wholeOf(text)
    if (kind !== 'markdown') return null
    const heads = headsOf(text)
    if (!heads.length) return null
    let at = selectionAt()
    if (at < 0) {
      let near: Element | null = null
      for (const h of topHeadings()) {
        if (h.getBoundingClientRect().top > NEAR_TOP) break
        near = h
      }
      const piece = near ? drawn.find(d => elementsOf(d).includes(near as HTMLElement)) : undefined
      if (piece) {
        const nth = elementsOf(piece).filter(e => e.matches(HEADINGS) && e.hasAttribute('data-md')).indexOf(near as HTMLElement)
        at = heads.find(h => h.piece === piece && h.nth === nth)?.at ?? -1
      }
    }
    let i = 0
    heads.forEach((h, n) => { if (h.at <= at) i = n })
    const head = heads[i], next = heads.slice(i + 1).find(h => h.depth <= head.depth)
    const line = head.raw.split('\n')[0]
    const words = /^ {0,3}#{1,6}(?:[ \t]+(.*))?$/.exec(line)?.[1] ?? line
    return sectionOf(text, head.at, next?.at ?? text.length, headingWords(words))
  }

  // ---- the bar, the outline, the card ------------------------------------------------------------------------------------

  function companionView(c: Companion): HTMLElement {
    const view = el('div', { className: 'companion' })
    if (c.old) view.append(el('p', { className: 'old', textContent: '文档后来改过' }))
    const body = el('div')
    body.innerHTML = sanitize(markedFor(c.lines).parse(c.text, { async: false }) as string)
    finish(body)
    view.append(...body.childNodes)
    return view
  }

  function drawOutline() {
    if (state.toc) {
      outline.replaceChildren(companionView(state.toc))
      return
    }
    const list = el('ul')
    headings.forEach((h, i) => {
      const item = el('li', { className: `depth-${Math.min(h.depth, 5)}` })
      item.append(el('a', { href: '#', textContent: h.text, onclick: (e: Event) => {
        e.preventDefault()
        topHeadings()[h.headingIndex]?.scrollIntoView({ block: 'start' })
        if (!wide()) closeOutline()
      } }))
      item.dataset.index = String(i)
      list.append(item)
    })
    outline.replaceChildren(list)
    markCurrent()
  }

  function wide() {
    return window.innerWidth >= WIDE
  }

  function closeOutline() {
    outline.hidden = true
    document.body.classList.remove('outline-open')
  }

  function openOutline() {
    closeSheet()
    drawOutline()
    outline.hidden = false
    document.body.classList.add('outline-open')
  }

  function setTheme(t: ReaderTheme) {
    theme = t
    const style = document.documentElement.style
    applyTheme(style, t)
    // Those not given are the page's own (reader.css).
    for (const name of ['added', 'removed'] as const) {
      const value = t[name]
      if (typeof value === 'string' && value) style.setProperty(`--${name}`, value)
      else style.removeProperty(`--${name}`)
    }
  }

  /** The heading the text is at, marked in the outline. */
  function markCurrent() {
    if (outline.hidden || state.toc) return
    const tops = topHeadings()
    let current = -1
    for (const h of headings) {
      const node = tops[h.headingIndex]
      if (node && node.getBoundingClientRect().top <= 80) current = h.headingIndex
    }
    for (const item of outline.querySelectorAll('li')) {
      item.classList.toggle('current', headings[Number(item.dataset.index)]?.headingIndex === current)
    }
  }

  let marking = false
  window.addEventListener('scroll', () => {
    if (marking) return
    marking = true
    window.requestAnimationFrame?.(() => {
      marking = false
      markCurrent()
      if (unseen.length) sayMoved()
    }) ?? (marking = false)
  }, { passive: true })

  function openSheet(content: HTMLElement) {
    closeOutline()
    const close = el('button', { type: 'button', className: 'close', textContent: '关闭', onclick: closeSheet })
    sheet.replaceChildren(close, content)
    sheet.hidden = false
    document.body.classList.add('sheet-open')
  }

  function closeSheet() {
    sheet.hidden = true
    document.body.classList.remove('sheet-open')
  }

  // ---- taps ---------------------------------------------------------------------------------------------------------------

  function tell(text: string) {
    toast.textContent = text
    toast.hidden = false
    clearTimeout(toldTimer)
    toldTimer = setTimeout(() => { toast.hidden = true }, TOLD_FOR)
  }

  document.addEventListener('click', e => {
    const a = (e.target as Element | null)?.closest?.('a')
    if (!a) return
    if (a.getAttribute('aria-disabled') === 'true') return e.preventDefault()
    if (a.classList.contains('out')) {
      e.preventDefault()
      return tell('这里打不开这个链接')
    }
    const href = a.getAttribute('href') ?? ''
    if (href.startsWith('#') && href.length > 1) {
      e.preventDefault()
      const ref = resolveRef(href, base)
      if (ref.kind === 'anchor') headingNamed(ref.name)?.scrollIntoView({ block: 'start' })
      if (!wide()) {
        closeOutline()
        closeSheet()
      }
    }
    // Anything else is a navigation, for the shell to judge.
  })

  let resizing: ReturnType<typeof setTimeout> | undefined
  window.addEventListener('resize', () => {
    clearTimeout(resizing)
    resizing = setTimeout(() => { if (Math.abs(main.clientWidth - drawnWidth) > 40) redrawDiagrams() }, 200)
  })

  /** An empty page in the colours [t], for a document of [newBase]. */
  function reset(t: ReaderTheme, newBase: string) {
    generation++
    setTheme(t)
    base = newBase
    kind = 'markdown'
    names = new Map()
    headings = []
    diagrams.clear()
    drawnWidth = main.clientWidth
    drawn = []
    rest = []
    lost.clear()
    held = null
    unseen = []
    if (moved) moved.hidden = true
    shown = null
    threads.set([], { answered: '', open: '' })
    main.replaceChildren()
    closeOutline()
    closeSheet()
  }

  /** A block of Markdown of the comparison, drawn as the document is but by itself. */
  function block(md: string): Node[] {
    const body = el('div')
    body.innerHTML = sanitize(markedFor().parse(md, { async: false }) as string)
    finish(body)
    return [...body.childNodes]
  }

  return {
    show(doc, newBase, newTheme = DEFAULT_THEME) {
      reset(newTheme, newBase)
      kind = doc.kind
      shown = doc
      document.title = doc.name
      if (doc.kind === 'text') showText(doc)
      else showMarkdown(doc.text, doc.lines === true)
    },
    update(doc, newWords) {
      words = newWords
      const before = shown
      shown = doc
      document.title = doc.name
      retryPictures()
      if (before?.text === doc.text) return { changed: 0 }
      if (kind === 'markdown') return { changed: updateMarkdown(doc) }
      // Text is one piece: drawn again as a whole, where the person had scrolled to.
      const { scrollX, scrollY } = window, sideways = main.firstElementChild?.scrollLeft ?? 0
      showText(doc)
      threads.again()
      if (main.firstElementChild) main.firstElementChild.scrollLeft = sideways
      window.scrollTo(scrollX, scrollY)
      return { changed: 1 }
    },
    beside(next) {
      state = next
      if (!outline.hidden) drawOutline()
      if (!sheet.hidden && state.card) openSheet(companionView(state.card))
    },
    panel(name) {
      const open = name === 'outline' ? !outline.hidden : name === 'card' ? !sheet.hidden : false
      closeOutline()
      closeSheet()
      if (open || name === null) return
      if (name === 'outline') openOutline()
      else if (state.card) openSheet(companionView(state.card))
    },
    picked,
    notes: (list, newWords) => threads.set(list, newWords),
    goTo,
    section,
    compare(parts, who, compareWords, newTheme = DEFAULT_THEME, newBase = '') {
      reset(newTheme, newBase)
      document.title = ''
      drawCompare(main, parts, who, compareWords, block)
    },
  }
}
