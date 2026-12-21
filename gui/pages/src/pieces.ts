// A document cut into pieces that can be drawn one without the other, and which of them a newer text keeps (live documents spec
// §6.2). No page here: only marked's tokens.
import type { Token } from 'marked'

export interface Piece {
  /** The same for two pieces that draw the same, whatever the documents around them. */
  key: string
  tokens: Token[]
  /** One block of Markdown with no HTML in it: it draws one element, and nothing it does goes on after it. */
  plain: boolean
  /** Its HTML was still open when it was cut off ([MOST_OPEN]): the browser is to close it, before anything else is drawn. */
  torn: boolean
}

/** HTML that is still open after this much of the source ends there: a document is drawn in batches of that size. */
export const MOST_OPEN = 64 * 1024

// ---- which tokens stay together ------------------------------------------------------------------------------------------

const words = (s: string) => new Set(s.split(' '))
const VOID = words('area base br col embed hr img input link meta param source track wbr')
/** Left open, these go on in the paragraphs after them, past the end of what they are in. */
const FORMATTING = words('a b big code em font i nobr s small strike strong tt u')
/** What is in these is no HTML until their own end tag. */
const RAW_TEXT = words('iframe noembed noframes plaintext script style textarea title xmp')
/** A start tag of these ends an open `p`. */
const ENDS_P = words('address article aside blockquote center dd details dialog dir div dl dt fieldset figcaption figure footer form ' +
  'h1 h2 h3 h4 h5 h6 header hgroup hr li listing main menu nav ol p plaintext pre search section summary table ul xmp')
/** Tokens of Markdown that marked draws as such an element. */
const BLOCKS = words('blockquote code footnotes heading hr list paragraph table')
/** More open tags than this are taken for never closing: following each would take for ever. */
const MOST_TAGS = 500
/** On the stack for a tag that never got its `>`: what comes after is in it. */
const UNENDED = '<'

/** The end tag [name], for the stack of open tags. */
function close(open: string[], name: string) {
  const at = open.lastIndexOf(name)
  if (at < 0) return
  if (FORMATTING.has(name)) open.splice(at, 1)
  // It ends all that is open in it, but for the formatting, which goes on after it.
  else open.splice(at, Infinity, ...open.slice(at + 1).filter(t => FORMATTING.has(t)))
}

const TAG = /<!--[\s\S]*?(?:-->|$)|<[!?][^>]*>?|<(\/?)([a-z][^\s\/>]*)((?:[^>"']|"[^"]*"|'[^']*')*)(>?)/gi

function readTags(html: string, open: string[]) {
  for (const [, slash, tag, attributes, end] of html.matchAll(TAG)) {
    const top = open.at(-1)
    if (tag === undefined || top === UNENDED) continue
    const name = tag.toLowerCase()
    if (top !== undefined && RAW_TEXT.has(top) && !(slash && name === top)) continue
    if (!end || open.length > MOST_TAGS) open.push(UNENDED)
    else if (slash) close(open, name)
    else {
      if (ENDS_P.has(name)) close(open, 'p')
      if (name === 'a') close(open, 'a') // no link in a link
      const drawing = open.includes('svg') || open.includes('math')
      if (!VOID.has(name) && !(drawing && attributes.endsWith('/'))) open.push(name)
    }
  }
}

/** Every token in [value] (a token, or any part of one), itself first. */
function each(value: unknown, visit: (token: Token) => void) {
  if (Array.isArray(value)) for (const v of value) each(v, visit)
  else if (value && typeof value === 'object') {
    if (typeof (value as Token).type === 'string') visit(value as Token)
    // rawItems: every note there is, those no text refers to among them. They are not drawn.
    for (const [name, v] of Object.entries(value)) if (typeof v === 'object' && name !== 'rawItems') each(v, visit)
  }
}

/** What HTML the document leaves open after [token], on the stack. */
function follow(token: Token, open: string[]) {
  if (token.type === 'html') return readTags(token.raw, open)
  if (!BLOCKS.has(token.type)) return
  close(open, 'p')
  if (token.type !== 'footnotes' && !token.raw.includes('<') && !open.includes('a')) return
  const own = token.type === 'paragraph' ? 'p' : '#'
  open.push(own)
  each(token, t => {
    if (t.type === 'html') readTags(t.raw, open)
    else if (t.type === 'link' || t.type === 'footnoteRef') close(open, 'a')
  })
  close(open, own)
}

// ---- what a piece is ------------------------------------------------------------------------------------------------------

/** What [tokens] draw, in short: their source, and what of the rest of the document is in it (links by name, notes' numbers). */
function keyOf(tokens: Token[]): string {
  const parts: unknown[] = []
  for (const token of tokens) {
    parts.push(token.type, token.raw)
    if (token.type !== 'footnotes' && !token.raw.includes('[')) continue
    each(token, t => {
      if (t.type === 'link' || t.type === 'image') parts.push(t.raw, t.href, t.title)
      else if (t.type === 'footnoteRef') parts.push((t as any).id, (t as any).index, (t as any).label)
      else if (t.type === 'footnote') parts.push((t as any).label, t.raw)
    })
  }
  return JSON.stringify(parts)
}

/**
 * [tokens] in pieces: one token each, but HTML that leaves a tag open goes with all up to where it closes, or to the end, or
 * for [MOST_OPEN].
 */
export function pieces(tokens: Token[]): Piece[] {
  const out: Piece[] = [], open: string[] = []
  let from = 0, size = 0
  tokens.forEach((token, i) => {
    follow(token, open)
    size += token.raw.length
    const torn = open.length > 0 && size >= MOST_OPEN
    if (open.length > 0 && !torn && i < tokens.length - 1) return
    size = 0
    open.length = 0
    const own = tokens.slice(from, i + 1)
    const plain = own.length === 1 && token.type !== 'footnotes' && BLOCKS.has(token.type) && !token.raw.includes('<')
    out.push({ key: keyOf(own), tokens: own, plain, torn })
    from = i + 1
  })
  return out
}

// ---- what stays -------------------------------------------------------------------------------------------------------------

/** More than this many pairs to compare: all between the same head and the same tail is new. */
const MOST = 4_000_000

/** Which of [old] stay in [next]: `[index in old, index in next]`, both rising. */
export function plan(old: string[], next: string[]): { keep: [number, number][] } {
  const keep: [number, number][] = []
  let from = 0, oldEnd = old.length, nextEnd = next.length
  while (from < oldEnd && from < nextEnd && old[from] === next[from]) keep.push([from, from++])
  while (oldEnd > from && nextEnd > from && old[oldEnd - 1] === next[nextEnd - 1]) oldEnd--, nextEnd--
  const n = oldEnd - from, m = nextEnd - from
  if (n > 0 && m > 0 && n * m <= MOST) {
    // The longest common subsequence: lengths[i][j] is that of what is left from i in old and from j in next.
    const width = m + 1, lengths = new Uint32Array((n + 1) * width)
    for (let i = n - 1; i >= 0; i--) {
      for (let j = m - 1; j >= 0; j--) {
        lengths[i * width + j] = old[from + i] === next[from + j]
          ? lengths[(i + 1) * width + j + 1] + 1
          : Math.max(lengths[(i + 1) * width + j], lengths[i * width + j + 1])
      }
    }
    for (let i = 0, j = 0; i < n && j < m;) {
      if (old[from + i] === next[from + j]) keep.push([from + i++, from + j++])
      else if (lengths[(i + 1) * width + j] >= lengths[i * width + j + 1]) i++
      else j++
    }
  }
  for (let i = oldEnd, j = nextEnd; i < old.length;) keep.push([i++, j++])
  return { keep }
}
