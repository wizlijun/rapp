// A section of the document, or all of it, as the app is told when the person edits it on the phone (live documents step 3
// spec §6.1; C group's contract §2.2). Like pick.ts, the page is asked and never says so by itself; what it gives has no signs of
// notes in it, as the service sees a document.
import { bytes, clean, plain } from './pick'

export interface Section {
  heading: string
  old: string
  before: string
  after: string
  /** Too long to be edited here, and [old] is not given. */
  long?: true
}

/** Letters around it (as around a paragraph, step 2 spec §7.1), and the most an edit can be. */
const AROUND = 200, MOST = 32 * 1024

/** [from, to) of [md] without the signs of notes, its empty lines at either end left out, as the app is told. */
export function sectionOf(md: string, from: number, to: number, heading: string): Section {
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
  let c = near(from), d = near(to)
  for (let m; c < d && (m = /^[ \t]*\n/.exec(text.slice(c, c + 200))); ) c += m[0].length
  while (c < d && /\s/.test(text[d - 1])) d--
  const old = text.slice(c, d)
  if (bytes(old) > MOST) return { heading: clean(heading.slice(0, 500)), old: '', before: '', after: '', long: true }
  return {
    heading: clean(heading.slice(0, 500)), old,
    before: clean(text.slice(Math.max(0, c - AROUND), c)), after: clean(text.slice(d, d + AROUND)),
  }
}

/** All of [md]. */
export function wholeOf(md: string): Section {
  const s = sectionOf(md, 0, md.length, '')
  return { ...s, before: '', after: '' }
}
