// Which words of the source are picked on the page (live documents step 2 spec §12.1): the page is asked, it never says so by
// itself. What it gives has no signs of notes in it, as the service sees a document (rust/docs/src/marks.rs).
import type { Token, Tokens } from 'marked'
import type { Run } from './threads'

export interface Picked {
  quote: string
  heading: string
  before: string
  after: string
  /** The block it is in, or the first of them. [long]: too long to be edited here, and not given. */
  para: { old: string; before: string; after: string; long?: true }
}

/** Letters around the words, and around the paragraph (the service's numbers, spec §9.4 and §7.1). */
const AROUND = 30, AROUND_PARA = 200
/** A note goes on this many letters at most; one more says that it is too many. */
const MOST_QUOTE = 1000
/** An edit is this long at most, its old and its new text together (spec §7.1); and all that is given, as JSON. */
const MOST_PARA = 32 * 1024, MOST = 48 * 1024

// ---- without the signs of notes --------------------------------------------------------------------------------------------

/** note.md's own expression (its src/lib/outline/derive.ts): what is a mark, and what is none as it is in something else. */
const MARKS = /\{==([^=\n]+?)==\}\{>>(.*?)<<\}|\{>>(.*?)<<\}|\^\^([^^\n]+?)\^\^|(?<![\w=])==([^\s=][^=\n]*?)==(?![\w=])|\[\[([^\]\n]+?)\]\]/g

/** [text] without the signs of notes and what the notes say, and where each of its letters is in [md]. Highlights stay. */
export function plain(md: string): { text: string; map: number[] } {
  let text = ''
  const map: number[] = []
  const add = (from: number, to: number) => {
    text += md.slice(from, to)
    for (let i = from; i < to; i++) map.push(i)
  }
  for (const { at, end, code } of linesOf(md)) {
    let from = at
    if (!code) {
      for (const m of md.slice(at, end).matchAll(MARKS)) {
        const words = m[1]
        if (words === undefined ? m[3] === undefined : !words.trim()) continue
        const start = at + m.index
        add(from, start)
        if (words !== undefined) add(start + 3, start + 3 + words.length)
        from = start + m[0].length
      }
    }
    add(from, Math.min(end + 1, md.length))
  }
  return { text, map }
}

/** The lines of [md], and which are of the front matter or of fenced code, where nothing is a mark or a heading. */
function linesOf(md: string): { at: number; end: number; code: boolean }[] {
  const lines = md.split('\n')
  const bare = (s: string) => s.replace(/\r$/, '')
  const close = bare(lines[0]).replace(/^\u{FEFF}/u, '') === '---' ? lines.findIndex((l, i) => i > 0 && bare(l) === '---') : -1
  let at = 0, fence = false
  return lines.map((line, i) => {
    const mark = i > close && /^(?:```|~~~)/.test(line.trim())
    const out = { at, end: at + line.length, code: i <= close || fence || mark }
    if (mark) fence = !fence
    at += line.length + 1
    return out
  })
}

/** The heading that [at] is under or in, in its own words (anchor.rs, heading_at). */
function headingAt(md: string, at: number): string {
  let found = ''
  for (const line of linesOf(md)) {
    if (line.at > at) break
    const m = line.code ? null : /^#{1,6}\s+(.*)$/.exec(md.slice(line.at, line.end))
    if (m) found = m[1]
  }
  return headingWords(found)
}

/** What a heading's line says after its #s, in its own words: no signs of notes, highlights or links. */
export function headingWords(found: string): string {
  return plain(found).text
    .replace(/\^\^([^^\n]+?)\^\^/g, '$1')
    .replace(/(?<![\w=])==([^\s=][^=\n]*?)==(?![\w=])/g, '$1')
    .replace(/\[\[([^\]\n]+?)\]\]/g, '$1')
    .replace(/\s{2,}/g, ' ').trim()
}

// ---- what a piece draws, letter by letter ------------------------------------------------------------------------------------

/** Signs that go around words: a selection over the edge of them takes them all. */
interface Box {
  from: number
  to: number
  /** `code`, \\* and &amp;: never cut, not even by a selection inside. */
  whole: boolean
  /** A selection over the edge of it is none that the source can say. */
  link: boolean
  up: Box | null
  first: number
  last: number
}

/** A letter on the page that is no space: where it is in the source of its piece. */
interface Letter {
  ch: string
  from: number
  to: number
  box: Box | null
}

const BLANK = /\s/
const ENTITY = /&(?:#x[0-9a-f]+|#\d+|[a-z][a-z0-9]*);/iy
const TAG = /<!--[\s\S]*?-->|<[^>]*>/g

const lineStart = (s: string, at: number) => /^[ \t>]*/.exec(s.slice(at, at + 200))![0]

/** Where each letter of [child], from [from] on, is in [parent]: the lexer takes off what a line of a list or a quote begins with. */
function within(parent: string, child: string, from: number): number[] | null {
  for (let start = from; start < parent.length; start++) {
    const at: number[] = []
    let i = start, j = 0, lead = false
    while (j < child.length && i < parent.length) {
      const p = parent[i], c = child[j]
      if (p === c) {
        at[j++] = i++
        lead = p === '\n'
        if (!lead) continue
        // Of what the parent's line begins with, the child has the end: its own spaces are the last ones.
        const [own, its] = [lineStart(parent, i), lineStart(child, j)]
        if (j + its.length < child.length && own.endsWith(its)) i += own.length - its.length
      } else if (p === '\\' && parent[i + 1] === '|' && c === '|') {
        at[j++] = i
        i += 2
        lead = false
      } else if (p === '\t' && c === ' ') {
        while (child[j] === ' ') at[j++] = i
        i++
      } else if (lead && /[ \t>]/.test(p)) i++
      else break
    }
    // What is left of the child is line ends that the parent does not have.
    if (j > 0 && j < child.length && !child.slice(j).trim()) while (j < child.length) at[j++] = i - 1
    if (j === child.length) return at
  }
  return null
}

/** What [tokens] draw, and where in their source; null: something in them draws what their source does not say. */
function lettersOf(tokens: Token[]): Letter[] | null {
  const out: Letter[] = []
  let sound = true

  const enter = (from: number, to: number, up: Box | null, as: { whole?: boolean; link?: boolean } = {}): Box =>
    ({ from, to, whole: as.whole ?? false, link: as.link ?? false, up, first: out.length, last: -1 })
  const leave = (box: Box) => { box.last = out.length - 1 }

  /** [raw], each letter of which is at [at] in the source. */
  const say = (raw: string, at: number[], box: Box | null, names = true) => {
    for (let i = 0; i < raw.length;) {
      ENTITY.lastIndex = i
      const name = names && raw[i] === '&' ? ENTITY.exec(raw)?.[0] : undefined
      const drawn = name === undefined ? raw[i] : decode(name)
      if (name === undefined || drawn === name) {
        if (!BLANK.test(raw[i])) out.push({ ch: raw[i], from: at[i], to: at[i] + 1, box })
        i++
        continue
      }
      const from = at[i], to = at[i + name.length - 1] + 1, own = enter(from, to, box, { whole: true })
      for (const ch of drawn.split('')) if (!BLANK.test(ch)) out.push({ ch, from, to, box: own })
      leave(own)
      i += name.length
    }
  }

  const walk = (list: Token[], raw: string, at: number[], box: Box | null, skip = 0) => {
    let from = skip
    for (const token of list) {
      if (!token.raw) continue
      const rows = within(raw, token.raw, from)
      if (!rows) {
        // A break, a line end: nothing to lose. Anything else would be put in the wrong place.
        if (token.raw.trim()) sound = false
        continue
      }
      from = rows[rows.length - 1] + 1
      each(token, rows.map(i => at[i]), box)
    }
  }

  const each = (token: Token, at: number[], box: Box | null) => {
    const { raw } = token, from = at[0], to = at[at.length - 1] + 1
    const children = (token as Tokens.Generic).tokens as Token[] | undefined
    const inside = (as?: { whole?: boolean; link?: boolean }) => {
      const own = enter(from, to, box, as)
      if (children?.length) walk(children, raw, at, own)
      else {
        const text = String((token as Tokens.Text).text ?? ''), rows = within(raw, text, 0)
        if (rows) say(text, rows.map(i => at[i]), own, false)
        else sound = false
      }
      leave(own)
    }
    switch (token.type) {
      case 'space': case 'hr': case 'def': case 'br': case 'image': case 'checkbox': case 'footnote': case 'footnoteRef':
      case 'inlineKatex': case 'blockKatex':
        return
      case 'heading':
        return walk(children ?? [], raw, at, box, /^ {0,3}#{1,6}[ \t]+/.exec(raw)?.[0].length ?? 0)
      case 'list':
        return walk((token as Tokens.List).items as unknown as Token[], raw, at, box)
      case 'list_item':
        return walk(children ?? [], raw, at, box, /^\s*(?:[*+-]|\d{1,9}[.)])(?:[ \t]+|$)/.exec(raw)?.[0].length ?? 0)
      case 'table': {
        const { header, rows } = token as Tokens.Table
        const cells = (row: Tokens.TableCell[], skip: number) => {
          for (const cell of row) {
            if (!cell.text) continue
            const own = within(raw, cell.text, skip)
            if (!own) return void (sound = false)
            walk(cell.tokens, cell.text, own.map(i => at[i]), box)
            skip = own[own.length - 1] + 1
          }
        }
        cells(header, 0)
        let line = raw.indexOf('\n', raw.indexOf('\n') + 1)
        for (const row of rows) {
          if (line < 0) break
          cells(row, line + 1)
          line = raw.indexOf('\n', line + 1)
        }
        return
      }
      case 'code': {
        // A diagram is drawn (reader.ts, finish).
        if (/^\s*(?:`{3,}|~{3,})[ \t]*mermaid(?:\s|$)/i.test(raw)) return
        const head = /^ {0,3}(`{3,}|~{3,})[^\n]*(?:\n|$)/.exec(raw), start = head ? head[0].length : 0
        const foot = head ? new RegExp(`(?:^|\\n) {0,3}${head[1][0]}{${head[1].length},}[ \\t]*\\n*$`).exec(raw.slice(start)) : null
        const end = foot ? start + foot.index : raw.length
        return say(raw.slice(start, end), at.slice(start, end), box, false)
      }
      // A text file (reader.ts): it is what it is.
      case 'file':
        return say(raw, at, box, false)
      case 'codespan': {
        const own = enter(from, to, box, { whole: true }), signs = /^`+/.exec(raw)?.[0].length ?? 0
        say(raw.slice(signs, raw.length - signs), at.slice(signs), own, false)
        return leave(own)
      }
      case 'escape': {
        const own = enter(from, to, box, { whole: true })
        say(raw.slice(1), at.slice(1), own, false)
        return leave(own)
      }
      case 'html': {
        let done = 0
        for (const tag of [...raw.matchAll(TAG), null]) {
          const next = tag ? tag.index : raw.length
          say(raw.slice(done, next), at.slice(done, next), box)
          done = tag ? next + tag[0].length : next
        }
        return
      }
      case 'link':
        return inside({ link: true })
      case 'strong': case 'em': case 'del': case 'highlightCaret': case 'highlightEq':
        return inside()
      default:
        // A paragraph, a quote, words with a note on them; text is itself.
        if (children?.length) walk(children, raw, at, box)
        else if (token.type === 'text') say(raw, at, box)
        else if (token.type !== 'criticAnnotation' && raw.trim()) sound = false
    }
  }

  let base = 0
  for (const token of tokens) {
    if (token.type === 'footnotes') return null
    const from = base
    each(token, Array.from({ length: token.raw.length }, (_, i) => from + i), null)
    base += token.raw.length
  }
  return sound ? out : null
}

let decoder: HTMLElement | null = null
/** What the browser makes of [name], such as &amp;. */
function decode(name: string): string {
  decoder ??= document.implementation.createHTMLDocument('').createElement('div')
  decoder.innerHTML = name
  return decoder.textContent ?? name
}

// ---- the page and the source ---------------------------------------------------------------------------------------------------

/** Put there by the page, not by the words of the document: a selection slides over it. */
const ADDED = '.crit-badge, .thread'
/** Drawn from the source, but not letter by letter. */
const DRAWN = '.katex, .katex-error, .missing, .remote-image, figure.diagram, [data-footnote-ref]'

export interface Spot { node: Text; offset: number }

function textsOf(nodes: Node[]): Text[] {
  const out: Text[] = []
  const own = (t: Text) => { if (!t.parentElement?.closest(`${ADDED}, ${DRAWN}`)) out.push(t) }
  for (const node of nodes) {
    if (node.nodeType === 3) own(node as Text)
    else {
      const walker = node.ownerDocument!.createTreeWalker(node, 4 /* text */)
      for (let n = walker.nextNode(); n; n = walker.nextNode()) own(n as Text)
    }
  }
  return out
}

const lettersIn = (s: string) => s.replace(/\s/g, '').length

/** The letters of a piece on the page and in its source, when they are the same. */
export class Spelled {
  private constructor(private letters: Letter[], private texts: Text[]) {}

  static of(tokens: Token[], nodes: Node[]): Spelled | null {
    const letters = lettersOf(tokens)
    if (!letters) return null
    const texts = textsOf(nodes)
    const there = texts.map(t => t.data).join('').replace(/\s/g, '')
    return there === letters.map(l => l.ch).join('') ? new Spelled(letters, texts) : null
  }

  /** How many letters are before [spot]. */
  private count({ node, offset }: Spot): number {
    let n = 0
    for (const t of this.texts) {
      if (t === node) return n + lettersIn(t.data.slice(0, offset))
      if (t.compareDocumentPosition(node) & 2 /* it is before */) return n
      n += lettersIn(t.data)
    }
    return n
  }

  /** What of the source is from [from] to [to]; null: no letter is, or the source cannot say it. */
  range(from: Spot | null, to: Spot | null): [number, number] | null {
    const { letters } = this
    const a = from ? this.count(from) : 0, b = (to ? this.count(to) : letters.length) - 1
    if (b < a) return null
    let start = letters[a].from, end = letters[b].to
    for (const at of [a, b]) {
      for (let box = letters[at].box; box; box = box.up) {
        const all = box.first >= a && box.last <= b, inside = box.first <= a && box.last >= b
        if (inside && !box.whole) continue
        if (box.link && !all) return null
        start = Math.min(start, box.from)
        end = Math.max(end, box.to)
      }
    }
    return [start, end]
  }

  /** The letters on the page that are from [from] to [to] in the source, and the spaces between them. */
  runs(from: number, to: number): Run[] {
    const own = this.letters.flatMap((l, i) => (l.from >= from && l.from < to ? [i] : []))
    if (!own.length) return []
    const first = own[0], last = own[own.length - 1], out: Run[] = []
    let n = 0
    for (const node of this.texts) {
      const at = [...node.data.matchAll(/\S/gu)].flatMap(m => m[0].split('').map((_, i) => m.index + i))
      const start = Math.max(first - n, 0), end = Math.min(last - n, at.length - 1)
      if (start <= end) {
        // Spaces at an edge belong to it when the words go on there.
        out.push({ node, from: n + start > first ? 0 : at[start], to: n + end < last ? node.data.length : at[end] + 1 })
      }
      n += at.length
    }
    return out
  }
}

/**
 * From [from] to [to] (null: its start, its end) in the source of [tokens], whose nodes on the page are [nodes]; null when that
 * cannot be said: half a link, a formula, a picture.
 */
export function sourceOf(tokens: Token[], nodes: Node[], from: Spot | null, to: Spot | null): [number, number] | null {
  for (const spot of [from, to]) if (spot?.node.parentElement?.closest(DRAWN)) return null
  return Spelled.of(tokens, nodes)?.range(from, to) ?? null
}

// ---- what is given ---------------------------------------------------------------------------------------------------------------

/** What a block begins with that is not its words. */
const PREFIX = /^(?:\s*(?:#{1,6}\s+|>\s?|[-*+]\s+(?:\[[ xX]\]\s+)?|\d{1,9}[.)]\s+))+/

export const bytes = (s: string) => new TextEncoder().encode(s).length
/** No half of a letter at either end. */
export const clean = (s: string) => s.replace(/^[\u{DC00}-\u{DFFF}]/u, '').replace(/[\u{D800}-\u{DBFF}]$/u, '')

/** The words [from, to) of [md], in the block [block], as the app is told. [whole]: the words are that block. */
export function pickedOf(md: string, from: number, to: number, block: [number, number], whole = false): Picked | null {
  const { text, map } = plain(md)
  /** The first letter of the plain text that is not before [at]. */
  const near = (at: number) => {
    let lo = 0, hi = map.length
    while (lo < hi) {
      const mid = (lo + hi) >> 1
      if (map[mid] < at) lo = mid + 1
      else hi = mid
    }
    return lo
  }
  let a = near(from), b = near(to)
  if (whole) a += PREFIX.exec(text.slice(a, b))?.[0].length ?? 0
  while (a < b && BLANK.test(text[a])) a++
  while (a < b && BLANK.test(text[b - 1])) b--
  if (a === b) return null
  let c = near(block[0]), d = near(block[1])
  while (c < d && text[c] === '\n') c++
  while (c < d && text[d - 1] === '\n') d--
  const old = text.slice(c, d)
  const out: Picked = {
    quote: clean(text.slice(a, Math.min(b, a + MOST_QUOTE + 1))),
    heading: clean(headingAt(md, map[a]).slice(0, 500)),
    before: clean(text.slice(Math.max(0, a - AROUND), a)), after: clean(text.slice(b, b + AROUND)),
    para: { old, before: clean(text.slice(Math.max(0, c - AROUND_PARA), c)), after: clean(text.slice(d, d + AROUND_PARA)) },
  }
  if (bytes(old) > MOST_PARA || bytes(JSON.stringify(out)) > MOST) out.para = { old: '', before: '', after: '', long: true }
  return out
}
