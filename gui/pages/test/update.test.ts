// The reader changed in place (live documents spec §6.2): what update() leaves is what show() would draw, only the changed
// pieces are new, and what is being read does not move.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { createReader, type Reader } from '../src/reader'
import { samples } from './fixtures/live-samples'

const base = 'rapp-copy://page/'
let reader: Reader

beforeAll(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  Element.prototype.scrollIntoView = vi.fn()
})
beforeEach(() => {
  document.body.innerHTML = ''
  reader = createReader(document)
})
afterEach(() => vi.useRealTimers())

const doc = (text: string) => ({ kind: 'markdown' as const, name: 'a.md', ext: 'md', text })
const main = () => document.querySelector<HTMLElement>('#doc')!
const tick = () => new Promise(r => setTimeout(r, 0))
/** Until the whole document is drawn: the batches go one a tick. */
async function drawn() {
  for (let same = 0, n = -1; same < 3; await tick()) {
    same = main().childNodes.length === n ? same + 1 : 0
    n = main().childNodes.length
  }
}

describe('show draws what it drew before update() was there', () => {
  it.each(Object.keys(samples))('%s', async name => {
    reader.show(doc(samples[name]), base)
    await drawn()
    const html = main().innerHTML
    if (html.length < 20_000) expect(html).toMatchSnapshot()
    else expect({ length: html.length, hash: [...html].reduce((h, c) => (Math.imul(h, 31) + c.codePointAt(0)!) | 0, 7) }).toMatchSnapshot()
  })
})
