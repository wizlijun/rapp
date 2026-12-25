// Two versions in one, read only (live documents step 3 spec §9.2; C group's contract §2.3): what the service compared
// (rust/docs/src/diff.rs), as the page draws it. What did not change in a row of [FOLD] or more is one line, which opens when
// tapped. No page here but what the reader gives: how a block of Markdown is drawn.

/** A sentence, a word or a letter of a changed block. */
export interface Bit {
  do: 'same' | 'removed' | 'added'
  t: string
}

/** A block: [b] alone when it is the same, [a] alone when it went, both and [bits] when it changed, [b] when it came. */
export interface Part {
  do: 'same' | 'changed' | 'added' | 'removed'
  heading?: string
  a?: string
  b?: string
  bits?: Bit[]
}

/** Who changed the block [part] (its index in the parts) last, as the app wrote it. */
export interface Who {
  part: number
  label: string
}

/** [unchanged]: the line for blocks that did not change; {n} is their number. */
export interface CompareWords {
  unchanged: string
}

/** This many blocks or more that did not change, side by side, are one line. */
export const FOLD = 3

/** The blocks in their order, those that did not change in rows of [FOLD] or more as one. */
export function rows(parts: Part[]): ({ fold: Part[] } | { part: Part; at: number })[] {
  const out: ({ fold: Part[] } | { part: Part; at: number })[] = []
  for (let i = 0; i < parts.length;) {
    let j = i
    while (j < parts.length && parts[j].do === 'same') j++
    if (j - i >= FOLD) {
      out.push({ fold: parts.slice(i, j) })
      i = j
      continue
    }
    for (const end = Math.max(j, i + 1); i < end; i++) out.push({ part: parts[i], at: i })
  }
  return out
}

/**
 * Draws [parts] into [into], in place of what was there. [markdown] draws a block of Markdown as the reader does: its pictures
 * and links from the directory only.
 */
export function drawCompare(into: HTMLElement, parts: Part[], who: Who[], words: CompareWords, markdown: (md: string) => Node[]) {
  const document = into.ownerDocument
  const el = (tag: string, className: string, text?: string) => {
    const e = document.createElement(tag)
    e.className = className
    if (text !== undefined) e.textContent = text
    return e
  }
  const labels = new Map<number, string>()
  for (const w of Array.isArray(who) ? who : []) if (typeof w?.label === 'string' && w.label) labels.set(w.part, w.label)

  const same = (p: Part) => {
    const box = el('div', 'cmp-part cmp-same')
    box.append(...markdown(p.b ?? ''))
    return box
  }

  const block = (p: Part, at: number): HTMLElement => {
    if (p.do === 'same') return same(p)
    const box = el('div', `cmp-part ${p.do === 'changed' ? 'cmp-changed' : p.do === 'added' ? 'cmp-added-block' : 'cmp-removed-block'}`)
    const label = labels.get(at)
    if (label) box.append(el('p', 'cmp-who', label))
    const body = el('div', 'cmp-body')
    if (p.do === 'changed') {
      body.classList.add('cmp-bits')
      const bits = Array.isArray(p.bits) && p.bits.length ? p.bits
        : [{ do: 'removed', t: p.a ?? '' }, { do: 'added', t: p.b ?? '' }] as Bit[]
      for (const bit of bits) {
        if (!bit.t) continue
        if (bit.do === 'removed') body.append(el('del', 'cmp-removed', bit.t))
        else if (bit.do === 'added') body.append(el('ins', 'cmp-added', bit.t))
        else body.append(document.createTextNode(bit.t))
      }
    } else body.append(...markdown((p.do === 'added' ? p.b : p.a) ?? ''))
    box.append(body)
    return box
  }

  into.replaceChildren()
  for (const row of rows(Array.isArray(parts) ? parts : [])) {
    if ('part' in row) {
      into.append(block(row.part, row.at))
      continue
    }
    const button = el('button', 'cmp-fold', words.unchanged.replace('{n}', String(row.fold.length))) as HTMLButtonElement
    button.type = 'button'
    button.addEventListener('click', () => button.replaceWith(...row.fold.map(same)))
    into.append(button)
  }
}
