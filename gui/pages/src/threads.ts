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
}

export interface NoteWords { answered: string; open: string }

export interface Threads {
  set(list: NoteItem[], words: NoteWords): void
  /** The page was drawn again, or some of it. */
  again(): void
  /** The sign of the note [key], when it has one. */
  sign(key: string): HTMLElement | null
  /** A tap on [sign]: false when there is nothing to show for it. */
  tap(sign: HTMLElement): boolean
}

/** As it stands in the text: on one line, a bar in a table is another sign. */
const said = (s: string) => s.replace(/｜/g, '|').replace(/< <\}/g, '<<}').replace(/\s+/g, ' ').trim()
/** Words, without the signs that Markdown has around them. */
const bare = (s: string) => s.replace(/[*_`~\\\s]/g, '')

/** [after]: the text on the page behind which the sign of a note goes that is not in the document; null: nobody can tell. */
export function createThreads(main: HTMLElement, after: (note: NoteItem) => Text | null): Threads {
  const document = main.ownerDocument
  let list: NoteItem[] = [], words: NoteWords = { answered: '', open: '' }
  const open = new Set<string>()
  let signs = new Map<HTMLElement, NoteItem>()

  function thread(note: NoteItem): HTMLElement {
    const el = (className: string, text: string) => Object.assign(document.createElement('span'), { className, textContent: text })
    const view = el('thread', '')
    view.append(el('thread-text', note.text))
    // Only a question waits for an answer (note.md: whatever has a question mark in it).
    const state = note.answer !== undefined ? words.answered : /[?？]/.test(note.text) ? words.open : ''
    if (state) view.append(el('thread-state', state))
    if (note.answer !== undefined) view.append(el('thread-answer', note.answer))
    return view
  }

  function draw() {
    for (const old of main.querySelectorAll('.thread, .crit-badge.own')) old.remove()
    signs = new Map()
    const left = list.filter(n => n.state !== 'dangling')
    for (const sign of main.querySelectorAll<HTMLElement>('.crit-badge')) {
      const same = left.filter(n => said(n.text) === said(sign.title))
      const on = sign.previousElementSibling?.classList.contains('crit-anno') ? bare(sign.previousElementSibling.textContent ?? '') : null
      const note = same.find(n => on !== null && bare(n.quote) === on) ?? same[0]
      if (!note) continue
      left.splice(left.indexOf(note), 1)
      signs.set(sign, note)
    }
    for (const note of left) {
      const text = after(note)
      if (!text) continue
      const sign = Object.assign(document.createElement('sup'), {
        className: 'crit-badge own', title: note.text, textContent: /[?？]/.test(note.text) ? '⁇' : '※',
      })
      text.after(sign)
      signs.set(sign, note)
    }
    for (const key of open) if (!list.some(n => n.key === key)) open.delete(key)
    for (const [sign, note] of signs) if (open.has(note.key)) sign.after(thread(note))
  }

  return {
    set(next, nextWords) {
      list = next
      words = nextWords
      draw()
    },
    again() { if (list.length) draw() },
    sign: key => [...signs].find(([, n]) => n.key === key)?.[0] ?? null,
    tap(sign) {
      const note = signs.get(sign)
      if (!note) return false
      if (open.delete(note.key)) {
        if (sign.nextElementSibling?.classList.contains('thread')) sign.nextElementSibling.remove()
      } else {
        open.add(note.key)
        sign.after(thread(note))
      }
      return true
    },
  }
}
