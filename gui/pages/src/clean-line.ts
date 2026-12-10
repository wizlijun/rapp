// 来自 note.md（~/git/note.md，提交 060974be8）src/lib/search/preview.ts 的 cleanLineText 部分，Apache-2.0。
// 只搬标题抽取要用的这一个函数；note.md 的搜索预览别的部分不搬。

/** A line that is nothing but a thematic break. Checked before anything else:
 *  the paired-emphasis rules below would otherwise chew `***` down to `*`. */
const DIVIDER = /^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/

/** One leading block marker: heading, quote, task item, bullet, ordered item.
 *  The task-item alternative has to precede the bare bullet, or `- [ ] x`
 *  would lose only the `- `. */
const BLOCK_PREFIX = /^\s*(?:#{1,6}\s+|>\s?|[-*+]\s+\[[ xX]\]\s+|[-*+]\s+|\d+[.)]\s+)/

const ENTITIES: Record<string, string> = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  nbsp: ' ',
}

function decodeEntities(s: string): string {
  return s.replace(/&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z]+);/g, (whole, body: string) => {
    if (body[0] === '#') {
      const code =
        body[1] === 'x' || body[1] === 'X'
          ? Number.parseInt(body.slice(2), 16)
          : Number.parseInt(body.slice(1), 10)
      return Number.isFinite(code) && code > 0 ? String.fromCodePoint(code) : whole
    }
    return ENTITIES[body.toLowerCase()] ?? whole
  })
}

/**
 * Strips markup from a single line, keeping the words.
 *
 * The order is load-bearing and must not be shuffled:
 *
 * - entities decode *after* tags are stripped, and the result is never
 *   re-scanned for tags — text written as `&lt;div&gt;` is there to be read as
 *   `<div>`, not to be swallowed as one;
 * - images before markdown links (`![](…)` is a superset of `[](…)`);
 * - wikilinks before inline marks;
 * - CriticMarkup before inline marks, or `{==x==}`'s `==` gets eaten by the
 *   highlight-mark rule first.
 *
 * Emphasis marks are only removed in *pairs*. A blanket delete of `*`/`_`
 * would turn `entity_boost` into `entityboost` — and lines out of JSON and
 * code fences, full of snake_case, are exactly what this function sees most.
 */
export function cleanLineText(line: string): string {
  if (DIVIDER.test(line)) return ''
  let s = line

  // 1–2. HTML: tags become a space (so `a<br/>b` does not fuse into `ab`),
  // then entities decode.
  s = s.replace(/<[^>]*>/g, ' ')
  s = decodeEntities(s)

  // 3. Images — alt text goes too; it is not prose.
  s = s.replace(/!\[\[[^\]]*\]\]/g, ' ')
  s = s.replace(/!\[[^\]]*\]\([^)]*\)/g, ' ')

  // 4–5. Wikilinks, then markdown links.
  s = s.replace(/\[\[[^\]|]*\|([^\]]*)\]\]/g, '$1')
  s = s.replace(/\[\[([^\]]*)\]\]/g, '$1')
  s = s.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')

  // 6. CriticMarkup. Substitution first — `{~~a~>b~~}` contains no other
  // form, but running it late would leave its `~~` to the strikethrough rule.
  s = s.replace(/\{~~.*?~>(.*?)~~\}/g, '$1')
  s = s.replace(/\{==(.*?)==\}/g, '$1')
  s = s.replace(/\{\+\+(.*?)\+\+\}/g, '$1')
  s = s.replace(/\{--.*?--\}/g, '')
  s = s.replace(/\{>>.*?<<\}/g, '')

  // 7. Leading block markers, repeatedly — `> - nested` carries two.
  for (let i = 0; i < 3; i++) {
    const next = s.replace(BLOCK_PREFIX, '')
    if (next === s) break
    s = next
  }

  // 8. Paired inline marks.
  s = s.replace(/\*\*\*(.+?)\*\*\*/g, '$1')
  s = s.replace(/\*\*(.+?)\*\*/g, '$1')
  s = s.replace(/\*(.+?)\*/g, '$1')
  s = s.replace(/`([^`]+)`/g, '$1')
  s = s.replace(/~~(.+?)~~/g, '$1')
  s = s.replace(/\^\^(.+?)\^\^/g, '$1')
  s = s.replace(/==(.+?)==/g, '$1')
  // Underscores only when the delimiters are not intraword — the whole point
  // of the paired-only rule above. Written with a leading capture instead of a
  // lookbehind so it runs on every WebView this ships to.
  s = s.replace(/(^|[^\w])__([^_]+?)__(?![\w])/g, '$1$2')
  s = s.replace(/(^|[^\w])_([^_]+?)_(?![\w])/g, '$1$2')

  // 10. Whitespace.
  return s.replace(/\s+/g, ' ').trim()
}
