// The notes on a document, on its page (live documents step 2 spec §12.3): a tap on the sign of one opens what was said right
// there. Only signs and threads are added, and taken away again; the document stays as it was drawn.
export interface NoteItem {
  key: string
  quote: string
  text: string
  answer?: string
  state: 'ok' | 'dangling' | 'waiting'
  /** Of the source, from 1: tells two places with the same words apart. */
  line?: number
  /** Only a highlight: there is nothing to open. */
  mark?: boolean
  /** How it stands, in the app's words; without it the page goes by the text. */
  says?: string
}

/** Letters on the page: [from, to) of each text. */
export type Run = { node: Text; from: number; to: number }

export interface NoteWords { answered: string; open: string }

export interface Threads {
  set(list: NoteItem[], words: NoteWords): void
  /** The page was drawn again, or some of it. */
  again(): void
  /** The sign of the note [key], or its highlight, when it has one. */
  sign(key: string): HTMLElement | null
  /** A tap on [sign]: false when there is nothing to show for it. */
  tap(sign: HTMLElement): boolean
}

/** As it stands in the text: on one line, a bar in a table is another sign. */
const said = (s: string) => s.replace(/｜/g, '|').replace(/< <\}/g, '<<}').replace(/\s+/g, ' ').trim()
/** Words, without the signs that Markdown has around them. */
const bare = (s: string) => s.replace(/[*_`~\\\s]/g, '')

/** What a paragraph is, behind which a thread opens. */
const BLOCK = 'p, li, h1, h2, h3, h4, h5, h6, td, th'

/** [place]: the words of a note that is not in the document, on the page; null: nobody can tell where they are. */
export function createThreads(main: HTMLElement, place: (note: NoteItem) => Run[] | null): Threads {
  const document = main.ownerDocument
  let list: NoteItem[] = [], words: NoteWords = { answered: '', open: '' }
  const open = new Set<string>()
  let signs = new Map<HTMLElement, NoteItem>()
  let marks = new Map<string, HTMLElement>()

  function thread(note: NoteItem): HTMLElement {
    const el = (className: string, text: string) => Object.assign(document.createElement('span'), { className, textContent: text })
    const view = el('thread', '')
    view.append(el('thread-text', note.text))
    // Only a question waits for an answer (note.md: whatever has a question mark in it).
    const state = note.says ?? (note.answer !== undefined ? words.answered : /[?？]/.test(note.text) ? words.open : '')
    if (state) view.append(el('thread-state', state))
    if (note.answer !== undefined) view.append(el('thread-answer', note.answer))
    return view
  }

  /** Opens the threads of [open] again, each behind the paragraph of its sign, so that no sentence is cut. */
  function unfold() {
    for (const old of main.querySelectorAll('.thread')) old.remove()
    for (const [sign, note] of signs) {
      if (!open.has(note.key)) continue
      const block = sign.closest<HTMLElement>(BLOCK)
      if (!block) sign.after(thread(note))
      else {
        const lists = [...block.children].filter(c => /^[UO]L$/.test(c.tagName) && sign.compareDocumentPosition(c) & 4 /* it is after */)
        block.insertBefore(thread(note), lists[0] ?? null)
      }
    }
  }

  function clear() {
    const from = new Set<Node>()
    for (const old of main.querySelectorAll('.crit-badge.own, mark.own')) {
      from.add(old.parentNode!)
      if (old.tagName === 'MARK') old.replaceWith(...old.childNodes)
      else old.remove()
    }
    for (const node of from) node.normalize()
  }

  function draw() {
    for (const old of main.querySelectorAll('.thread')) old.remove()
    clear()
    signs = new Map()
    marks = new Map()
    const left = list.filter(n => n.state !== 'dangling')
    for (const sign of main.querySelectorAll<HTMLElement>('.crit-badge')) {
      const same = left.filter(n => !n.mark && said(n.text) === said(sign.title))
      const on = sign.previousElementSibling?.classList.contains('crit-anno') ? bare(sign.previousElementSibling.textContent ?? '') : null
      const note = same.find(n => on !== null && bare(n.quote) === on) ?? same[0]
      if (!note) continue
      left.splice(left.indexOf(note), 1)
      signs.set(sign, note)
    }
    for (const note of left) {
      const runs = place(note)
      if (!runs?.length) continue
      if (note.mark) {
        for (const { node, from, to } of runs) {
          if (to < node.data.length) node.splitText(to)
          const words = from > 0 ? node.splitText(from) : node
          const mark = Object.assign(document.createElement('mark'), { className: 'own' })
          words.replaceWith(mark)
          mark.append(words)
          if (!marks.has(note.key)) marks.set(note.key, mark)
        }
        continue
      }
      const sign = Object.assign(document.createElement('sup'), {
        className: 'crit-badge own', title: note.text, textContent: /[?？]/.test(note.text) ? '⁇' : '※',
      })
      const { node, to } = runs[runs.length - 1]
      if (to < node.data.length) node.splitText(to)
      node.after(sign)
      signs.set(sign, note)
    }
    for (const key of open) if (!list.some(n => n.key === key)) open.delete(key)
    unfold()
  }

  return {
    set(next, nextWords) {
      list = next
      words = nextWords
      draw()
    },
    again() { if (list.length) draw() },
    sign: key => [...signs].find(([, n]) => n.key === key)?.[0] ?? marks.get(key) ?? null,
    tap(sign) {
      const note = signs.get(sign)
      if (!note) return false
      if (!open.delete(note.key)) open.add(note.key)
      unfold()
      return true
    },
  }
}
