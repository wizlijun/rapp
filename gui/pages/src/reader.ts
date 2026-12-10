// The reader: Markdown or text of a copy, its outline and its card (built-in browser spec §5.1). The shell gives it everything
// through window.rapp (show, beside, panel); the only way back is a link the person taps, which the shell judges (§4.4). The
// bar over it is the app's (reader-toolbar spec §4.3): the page draws no button of its own, the app opens its panels.
import type { Marked, Token } from 'marked'
import { extractTocHeadings, type TocHeading } from './headings'
import { headingName, resolveRef } from './links'
import { renderPeleSvg, type PeleRenderOptions } from './pele-renderer'
import { createMarked, joinSoftBreaks, renderText, sanitize, splitFrontmatter } from './render'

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

/** The app's colours (RappTokens), which the page takes for its own. */
export interface Theme {
  bg: string
  text: string
  muted: string
  line: string
  raise: string
  link: string
  warn: string
}

export type Panel = 'outline' | 'card'

export interface Reader {
  show(doc: Doc, base: string, theme?: Theme): void
  beside(state: BesideState): void
  /** Opens [name], or closes it when it is open; null closes either. */
  panel(name: Panel | null): void
}

/** Drawn at once, then a batch at a time: a 1 MB document shows its head first (§10, check 10). */
const FIRST = 32 * 1024, BATCH = 64 * 1024
const HEADINGS = 'h1, h2, h3, h4, h5, h6'
/** Wider than this, the outline stands on the right; narrower, it comes up from below. */
const WIDE = 700
const TOLD_FOR = 3000

/** Until the app says otherwise: the app's themes are all dark. */
const DEFAULT_THEME: Theme = {
  bg: '#121212', text: '#f4f4f2', muted: '#a3a3a0', line: '#3a3a3a', raise: '#1e1e1e', link: '#6fb8ff', warn: '#ff9f0a',
}

/** Diagrams in the app's colours. */
function appearance(t: Theme): NonNullable<PeleRenderOptions['appearance']> {
  return {
    theme: 'dark',
    themeVariables: {
      background: t.bg, primaryColor: t.link, primaryTextColor: t.text, primaryBorderColor: t.muted,
      lineColor: t.text, secondaryColor: t.raise, tertiaryColor: t.line,
    },
  }
}

const COLOURS: (keyof Theme)[] = ['bg', 'text', 'muted', 'line', 'raise', 'link', 'warn']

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
  function finish(part: HTMLElement) {
    joinSoftBreaks(part)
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
        img.addEventListener('error', () => img.replaceWith(missing(alt)), { once: true })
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
    for (const h of part.querySelectorAll(HEADINGS)) h.setAttribute('data-anchor', headingName(h.textContent ?? '', names))
    for (const pre of [...part.querySelectorAll<HTMLElement>('pre.diagram-src')]) {
      const figure = el('figure', { className: 'diagram' })
      diagrams.set(figure, pre.textContent ?? '')
      pre.replaceWith(figure)
      drawDiagram(figure)
    }
  }

  function append(html: string) {
    const part = el('div')
    part.innerHTML = html
    finish(part)
    main.append(...part.childNodes)
  }

  function renderBatch(m: Marked, tokens: Token[]) {
    const walk = m.defaults.walkTokens
    if (walk) m.walkTokens(tokens, walk)
    append(sanitize(m.parser(tokens)))
  }

  /** The tokens from [from] on that make about [size] characters of the source. */
  function cut(tokens: Token[], from: number, size: number): number {
    let to = from, chars = 0
    while (to < tokens.length && (chars < size || to === from)) chars += tokens[to++].raw.length
    return to
  }

  function showMarkdown(text: string, lines: boolean) {
    const { yaml, body } = splitFrontmatter(text)
    if (yaml !== null) {
      const fold = el('details', { className: 'frontmatter' })
      fold.append(el('summary', { textContent: '属性' }), el('pre', { textContent: yaml }))
      main.append(fold)
    }
    const m = markedFor(lines)
    const tokens = m.lexer(body)
    // marked-footnote leaves its list at the top; it belongs at the end, which its own walk would do on the whole list.
    if (tokens[0]?.type === 'footnotes') tokens.push(tokens.splice(0, 1, { type: 'space', raw: '' } as Token)[0])
    const mine = generation
    let at = cut(tokens, 0, FIRST)
    renderBatch(m, tokens.slice(0, at))
    const more = () => {
      if (mine !== generation || at >= tokens.length) return
      const to = cut(tokens, at, BATCH)
      renderBatch(m, tokens.slice(at, to))
      at = to
      setTimeout(more, 0)
    }
    setTimeout(more, 0)
    setTimeout(() => {
      if (mine !== generation) return
      headings = extractTocHeadings(text)
      if (!outline.hidden) drawOutline()
    }, 0)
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

  function setTheme(t: Theme) {
    theme = t
    const style = document.documentElement.style
    for (const name of COLOURS) style.setProperty(`--${name}`, t[name])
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

  return {
    show(doc, newBase, newTheme = DEFAULT_THEME) {
      generation++
      setTheme(newTheme)
      base = newBase
      kind = doc.kind
      names = new Map()
      headings = []
      diagrams.clear()
      drawnWidth = main.clientWidth
      main.replaceChildren()
      closeOutline()
      closeSheet()
      document.title = doc.name
      if (doc.kind === 'text') main.innerHTML = renderText(doc.text, doc.ext.toLowerCase())
      else showMarkdown(doc.text, doc.lines === true)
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
  }
}
