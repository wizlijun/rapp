// The reader changed in place (live documents spec §6.2): what update() leaves is what show() would draw, only the changed
// pieces are new, and what is being read does not move.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { createReader, type Reader, type UpdateWords } from '../src/reader'
import { samples } from './fixtures/live-samples'

const base = 'rapp-copy://page/'
const words: UpdateWords = {
  below: { one: '1 change below', many: '{n} changes below' },
  above: { one: '1 change above', many: '{n} changes above' },
}
let reader: Reader

beforeAll(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  Element.prototype.scrollIntoView = vi.fn()
})
beforeEach(() => {
  document.body.innerHTML = ''
  reader = createReader(document)
})
afterEach(() => {
  vi.useRealTimers()
  layout?.undo()
  layout = null
})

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
  it('HTML that closes what nothing opened, or never closes', () => {
    for (const [text, html] of [
      ['</i>\n\n</p>', ''], ['<table>', '<table></table>'], ['甲\n\n<table>\n\n乙', '<p>甲</p><p>乙</p><table> </table>'], ['</div>\n\n甲', '<p>甲</p>'],
    ]) {
      reader.show(doc(text), base)
      expect(main().innerHTML, text).toContain(html)
      if (!html) expect(main().innerHTML).toBe('')
    }
  })
  it.each(Object.keys(samples))('%s', async name => {
    reader.show(doc(samples[name]), base)
    await drawn()
    const html = main().innerHTML
    if (html.length < 20_000) expect(html).toMatchSnapshot()
    else expect({ length: html.length, hash: [...html].reduce((h, c) => (Math.imul(h, 31) + c.codePointAt(0)!) | 0, 7) }).toMatchSnapshot()
  }, 60_000)
})

/** What is drawn, but for the mark of what changed. */
function plainHtml(): string {
  const copy = main().cloneNode(true) as HTMLElement
  for (const e of copy.querySelectorAll('.changed')) {
    e.classList.remove('changed')
    if (!e.classList.length) e.removeAttribute('class')
  }
  return copy.innerHTML
}

/** What show() draws of [text], on a page of its own. */
async function shownWhole(text: string): Promise<string> {
  const here = document.body
  document.documentElement.replaceChild(document.createElement('body'), here)
  try {
    createReader(document).show(doc(text), base)
    await drawn()
    return main().innerHTML
  } finally {
    document.documentElement.replaceChild(here, document.body)
  }
}

/**
 * A page laid out by counting, as jsdom lays out nothing: each child of the document is [height] high, and what is in one
 * shares it evenly. The screen is 800 high.
 */
let layout: { undo(): void; scroll: number; height: (e: Element) => number } | null = null
function layOut() {
  const at = { scroll: 0, height: (_: Element): number => 100, undo: () => spies.forEach(s => s.mockRestore()) }
  const box = (e: Element): { top: number; height: number } => {
    if (e.parentElement === main()) {
      let top = 0
      for (let p = e.previousElementSibling; p; p = p.previousElementSibling) top += at.height(p)
      return { top: top - at.scroll, height: at.height(e) }
    }
    if (!e.parentElement || !main().contains(e)) return { top: 0, height: 0 }
    const outer = box(e.parentElement), all = [...e.parentElement.children]
    return { top: outer.top + (outer.height / all.length) * all.indexOf(e), height: outer.height / all.length }
  }
  const spies = [
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
      const { top, height } = box(this)
      return { top, height, bottom: top + height, left: 0, right: 0, width: 0, x: 0, y: top, toJSON() {} }
    }),
    vi.spyOn(window, 'innerHeight', 'get').mockReturnValue(800),
    vi.spyOn(window, 'scrollY', 'get').mockImplementation(() => at.scroll),
    vi.spyOn(window, 'scrollBy').mockImplementation(((_x: number, y: number) => { at.scroll += y }) as typeof window.scrollBy),
    vi.spyOn(window, 'scrollTo').mockImplementation(((_x: number, y: number) => { at.scroll = y }) as typeof window.scrollTo),
  ]
  return (layout = at)
}

const paras = (n: number, from = 0) => Array.from({ length: n }, (_, i) => `第 ${i + from} 段`)
const text = (blocks: string[]) => blocks.join('\n\n') + '\n'
const moved = () => document.querySelector<HTMLElement>('#moved')
const child = (t: string) => [...main().children].find(e => e.textContent === t)!

describe('an update equals a full draw', () => {
  const small = Object.keys(samples).filter(n => n !== 'more than one batch')
  it.each(small)('to %s, from each of the others', async name => {
    const whole = await shownWhole(samples[name])
    for (const from of small) {
      reader.show(doc(samples[from]), base)
      reader.update(doc(samples[name]), words)
      expect(plainHtml(), `from ${from}`).toBe(whole)
    }
  }, 60_000)

  it.each([
    ['notes in another order', samples.footnotes, samples['footnotes in another order']],
    ['the words of a note', '甲[^a]\n\n乙\n\n[^a]: 一\n', '甲[^a]\n\n乙\n\n[^a]: 二\n'],
    ['one more mention of a note before the others', '甲[^a]\n\n[^a]: 一\n', '先[^a]\n\n甲[^a]\n\n[^a]: 一\n'],
    ['a note that is there no more', '甲[^a]\n\n乙[^b]\n\n[^a]: 一\n[^b]: 二\n', '甲[^a]\n\n乙[^b]\n\n[^b]: 二\n'],
    ['a link defined elsewhere', '见 [甲][a]\n\n乙\n\n[a]: a.md\n', '见 [甲][a]\n\n乙\n\n[a]: b.md\n'],
    ['a heading before others of its name', '# 甲\n\n字\n\n# 甲\n', '# 甲\n\n# 甲\n\n字\n\n# 甲\n'],
    ['line ends between Chinese and other text', '中\n\n文\n\nabc\n', '中\n\nabc\n\n文\n\n中\n'],
    ['a <div> opened before what stays', '甲\n\n乙\n', '甲\n\n<div>\n\n乙\n'],
    ['code in a note that stays, when another note changes', '甲[^a] 乙[^b]\n\n[^a]: 看\n\n    ```js\n    const a = "<b>"\n    ```\n\n[^b]: 二\n', '甲[^a] 乙[^b]\n\n[^a]: 看\n\n    ```js\n    const a = "<b>"\n    ```\n\n[^b]: 三\n'],
    ['a table and code', samples.table + '\n' + samples.code, samples.table.replace('| a | 1 |', '| a | 9 |') + '\n' + samples.code],
  ])('%s', async (_, from, to) => {
    for (const [a, b] of [[from, to], [to, from]]) {
      reader.show(doc(a), base)
      reader.update(doc(b), words)
      expect(plainHtml()).toBe(await shownWhole(b))
    }
  })

  it('notes keep their numbers when no number is drawn again in between', async () => {
    const notes = '\n\n[^a]: 一\n[^b]: 二\n'
    reader.show(doc('甲[^a]\n\n乙' + notes), base)
    reader.update(doc('甲[^a]\n\n丙' + notes), words)
    reader.update(doc('甲[^a]\n\n丁[^b]' + notes), words)
    expect(plainHtml()).toBe(await shownWhole('甲[^a]\n\n丁[^b]' + notes))
  })

  it('many updates in a row, of any blocks in any order', async () => {
    let seed = 20261221
    const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n
    const pool = [
      '甲', '乙\n折行', 'plain\nfold', '# 题', '# 题', '## b', '- a\n- b', '> 引', '[x][r]', '甲[^n]', '乙[^m] [^n]', '[^n]: 注', '[^m]: 注 [x][r]',
      '[r]: r.md', '[r]: s.md', '<div>', '</div>', '<details>', '</details>', '<p align="center">', '甲 <b>粗', '甲 <span>乙', '</b>', '<br>', '---',
      '<img src="a.png">', '![p](p.png)', '<table><tr><td>', '</td></tr></table>', '```\n<div>\n```', '<!-- x -->', '<button>按</button>', '</p>', '$$\na\n$$', '| a |\n|---|\n| b |',
    ]
    const some = () => text(Array.from({ length: random(9) }, () => pool[random(pool.length)]))
    let trail = some()
    reader.show(doc(trail), base)
    for (let i = 0; i < 150; i++) {
      const next = some()
      reader.update(doc(next), words)
      expect(plainHtml(), JSON.stringify([trail, next])).toBe(await shownWhole(next))
      trail = next
    }
  }, 60_000)

  it('a text of more than one batch', async () => {
    const long = samples['more than one batch'], changed = long.replace('第 700 段', '# 新的\n\n第 700 段').replace('第 3 段', '改了')
    reader.show(doc(long), base)
    await drawn()
    reader.update(doc(changed), words)
    expect(plainHtml() === await shownWhole(changed)).toBe(true)
  }, 60_000)

  it('an update during the first draw loses nothing', async () => {
    const long = samples['more than one batch'], changed = long.replace('第 700 段', '改了')
    reader.show(doc(long), base)
    expect(main().textContent!.includes('第 1399 段')).toBe(false)
    expect(reader.update(doc(changed), words).changed).toBe(1)
    await drawn()
    expect(plainHtml() === await shownWhole(changed)).toBe(true)
  }, 60_000)
})

describe('a document with a tag that never closes', () => {
  const long = '<a name="top"/>\n\n' + Array.from({ length: 2000 }, (_, i) => (i % 50 ? `第 ${i} 段，${'有些字，再有些字。'.repeat(8)}` : `## 第 ${i} 节 <i>`)).join('\n\n') + '\n'
  it('is still drawn a batch at a time, with its headings where the outline finds them', async () => {
    reader.show(doc(long), base)
    expect(main().textContent!.includes('第 1999 段')).toBe(false)
    await drawn()
    expect(main().textContent!.includes('第 1999 段')).toBe(true)
    expect([...main().children].filter(e => e.matches('h2[data-md]')).length).toBeGreaterThan(0)
  }, 60_000)
  it('an update equals a full draw', async () => {
    reader.show(doc(long), base)
    await drawn()
    for (const next of [long.replace('第 3 段', '改了'), long.replace('第 1990 段', '改了'), long.replace('第 3 段', '# 新\n\n第 3 段')]) {
      reader.update(doc(next), words)
      expect(plainHtml() === await shownWhole(next)).toBe(true)
    }
  }, 60_000)
})

describe('only what changed is drawn again', () => {
  it('one paragraph of a long document', async () => {
    const long = text(paras(20_000).map(p => p + '，后面还有一些字，让整篇有 1 MB 那么长，读起来像真的'))
    reader.show(doc(long), base)
    const { changed } = reader.update(doc(long.replace('第 9000 段', '改过的一段')), words)
    expect(changed).toBe(1)
    const before = [...main().childNodes]
    expect(reader.update(doc(long.replace('第 9000 段', '又改过的一段')), words).changed).toBe(1)
    const now = [...main().childNodes]
    expect(now.length).toBe(before.length)
    const other = now.filter((n, i) => n !== before[i])
    expect(other.map(n => n.textContent!.trim().slice(0, 6)).filter(Boolean)).toEqual(['又改过的一段'])
  }, 120_000)
  it('the same text changes nothing', () => {
    reader.show(doc('# 甲\n\n乙\n'), base)
    const before = [...main().childNodes]
    expect(reader.update(doc('# 甲\n\n乙\n'), words)).toEqual({ changed: 0 })
    expect([...main().childNodes].every((n, i) => n === before[i])).toBe(true)
    expect(document.querySelector('.changed')).toBeNull()
    expect(moved()?.hidden ?? true).toBe(true)
  })
  it('what changed is marked for 4 seconds, and leaves no trace', () => {
    vi.useFakeTimers()
    reader.show(doc('甲\n\n乙\n'), base)
    reader.update(doc('甲\n\n丙\n'), words)
    expect([...document.querySelectorAll('.changed')].map(e => e.textContent)).toEqual(['丙'])
    vi.advanceTimersByTime(3900)
    expect(document.querySelector('.changed')).not.toBeNull()
    vi.advanceTimersByTime(200)
    expect(main().innerHTML).not.toContain('class')
  })
  it('a diagram that is gone is not drawn again', () => {
    const flow = (a: string) => `\`\`\`mermaid\nflowchart LR\n A[${a}] --> B[完]\n\`\`\`\n`
    reader.show(doc(flow('旧')), base)
    const old = main().querySelector('figure')!
    reader.update(doc(flow('新')), words)
    expect(main().querySelector('figure svg')!.textContent).toContain('新')
    old.replaceChildren()
    vi.useFakeTimers()
    vi.spyOn(main(), 'clientWidth', 'get').mockReturnValue(500)
    window.dispatchEvent(new Event('resize'))
    vi.advanceTimersByTime(300)
    expect(old.childNodes.length).toBe(0)
  })
  it('a <details> that was opened and did not change stays open', () => {
    reader.show(doc('甲\n\n<details>\n\n里\n\n</details>\n'), base)
    main().querySelector('details')!.open = true
    reader.update(doc('乙\n\n<details>\n\n里\n\n</details>\n'), words)
    expect(main().querySelector('details')!.open).toBe(true)
  })
})

describe('what is being read does not move', () => {
  it('20 lines before it', () => {
    const page = layOut(), blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    page.scroll = 2050 // the 21st paragraph is half off the top
    const top = child('第 20 段').getBoundingClientRect().top
    reader.update(doc(text([...paras(20, 100), ...blocks])), words)
    expect(page.scroll).toBe(2050 + 2000)
    expect(child('第 20 段').getBoundingClientRect().top).toBe(top)
  })
  it('the paragraph at the top is the one that changed: the next one holds', () => {
    const page = layOut(), blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    page.scroll = 2050
    blocks.splice(20, 1, '新一', '新二', '新三')
    reader.update(doc(text(blocks)), words)
    expect(child('第 21 段').getBoundingClientRect().top).toBe(50)
  })
  it('all in sight changed: it begins where the old text began', () => {
    const page = layOut(), blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    page.scroll = 2050
    reader.update(doc(text([...paras(10, 500), ...blocks.slice(0, 15), ...paras(3, 600), ...blocks.slice(35)])), words)
    expect(child('第 14 段').getBoundingClientRect().top).toBe(1400 - 2050)
  })
  it('in the middle of one long list', () => {
    const page = layOut()
    page.height = e => (e.localName === 'ul' ? e.children.length * 50 : 100)
    const items = Array.from({ length: 100 }, (_, i) => `- 第 ${i} 条`)
    const item = (t: string) => [...main().querySelectorAll('li')].find(e => e.textContent!.trim() === t)!
    reader.show(doc('# 单子\n\n' + items.join('\n') + '\n'), base)
    page.scroll = 2620
    const top = item('第 51 条').getBoundingClientRect().top
    reader.update(doc('# 单子\n\n' + [...Array.from({ length: 20 }, (_, i) => `- 新 ${i}`), ...items].join('\n') + '\n'), words)
    expect(item('第 51 条').getBoundingClientRect().top).toBeCloseTo(top)
  })
  it('a picture above it comes in later', () => {
    const page = layOut(), blocks = paras(40)
    let loaded = false
    page.height = e => (e.querySelector('img') && loaded ? 400 : 100)
    reader.show(doc(text(blocks)), base)
    page.scroll = 2050
    const top = child('第 20 段').getBoundingClientRect().top
    reader.update(doc(text(['![图](a.png)', ...blocks])), words)
    loaded = true
    main().querySelector('img')!.dispatchEvent(new Event('load'))
    expect(child('第 20 段').getBoundingClientRect().top).toBe(top)
  })
  /** 20 paragraphs and a picture come in above; then iOS loses the first of the two moves, as it does when they come close. */
  function movedTwice() {
    const page = layOut(), blocks = paras(40)
    vi.useFakeTimers()
    let loaded = false
    page.height = e => (e.querySelector('img') && loaded ? 400 : 100)
    reader.show(doc(text(blocks)), base)
    page.scroll = 2050
    const top = child('第 20 段').getBoundingClientRect().top
    reader.update(doc(text(['![图](a.png)', ...paras(20, 100), ...blocks])), words)
    loaded = true
    main().querySelector('img')!.dispatchEvent(new Event('load'))
    expect(child('第 20 段').getBoundingClientRect().top).toBe(top)
    return { page, top }
  }
  it('nor when the system takes back one of the moves', () => {
    const { page, top } = movedTwice()
    page.scroll -= 2100
    vi.advanceTimersByTime(1000)
    expect(child('第 20 段').getBoundingClientRect().top).toBe(top)
  })
  it('a move taken back only for a moment is not made twice', () => {
    const { page, top } = movedTwice()
    page.scroll -= 300
    vi.advanceTimersByTime(70)
    vi.advanceTimersByTime(1000)
    expect(child('第 20 段').getBoundingClientRect().top).toBe(top)
  })
  it('at the end of the document, where the page can go no further, it is let be', () => {
    const page = layOut(), blocks = paras(12)
    vi.useFakeTimers()
    let end = 400, asked = 0
    vi.mocked(window.scrollBy).mockImplementation(((_x: number, y: number) => { asked++; page.scroll = Math.min(end, page.scroll + y) }) as typeof window.scrollBy)
    vi.mocked(window.scrollTo).mockImplementation(((_x: number, y: number) => { asked++; page.scroll = Math.min(end, y) }) as typeof window.scrollTo)
    reader.show(doc(text(blocks)), base)
    page.scroll = 350
    reader.update(doc(text(['新', ...blocks])), words)
    vi.advanceTimersByTime(5000)
    expect(page.scroll).toBe(400)
    expect(asked).toBeLessThan(10)
  })
  it('a person who scrolls right after is let go', () => {
    const { page } = movedTwice()
    page.scroll += 37
    const there = page.scroll
    vi.advanceTimersByTime(5000)
    expect(page.scroll).toBe(there)
  })
  it('but once the person has scrolled, nothing pulls back', () => {
    const page = layOut(), blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    page.scroll = 2050
    reader.update(doc(text(['![图](a.png)', ...blocks])), words)
    page.scroll = 300
    page.height = e => (e.querySelector('img') ? 400 : 100)
    main().querySelector('img')!.dispatchEvent(new Event('load'))
    expect(page.scroll).toBe(300)
  })
  it('a picture that comes long after the text', () => {
    const page = layOut(), blocks = paras(40)
    vi.useFakeTimers()
    page.height = e => (e.querySelector('img') ? 400 : 100)
    reader.show(doc(text(blocks)), base)
    page.scroll = 2050
    const next = doc(text(['![图](a.png)', ...blocks]))
    reader.update(next, words)
    main().querySelector('img')!.dispatchEvent(new Event('error'))
    const top = child('第 20 段').getBoundingClientRect().top
    vi.advanceTimersByTime(60_000)
    const made: HTMLImageElement[] = [], clone = HTMLImageElement.prototype.cloneNode
    const spy = vi.spyOn(HTMLImageElement.prototype, 'cloneNode').mockImplementation(function (this: HTMLImageElement) {
      made.push(clone.call(this) as HTMLImageElement)
      return made.at(-1)!
    })
    reader.update(next, words)
    spy.mockRestore()
    made[0].dispatchEvent(new Event('load'))
    expect(main().querySelector('img')).not.toBeNull()
    expect(child('第 20 段').getBoundingClientRect().top).toBe(top)
  })
  it('text with long lines stays where it was scrolled sideways', () => {
    const show = (text: string) => ({ kind: 'text' as const, name: 'a.log', ext: 'log', text })
    layOut()
    reader.show(show('一\n'), base)
    main().querySelector('pre')!.scrollLeft = 300
    reader.update(show('一\n二\n'), words)
    expect(main().querySelector('pre')!.scrollLeft).toBe(300)
  })
  it('text is drawn again and stays scrolled where it was', () => {
    const page = layOut(), show = (text: string) => ({ kind: 'text' as const, name: 'a.txt', ext: 'txt', text })
    reader.show(show('一\n二\n'), base)
    page.scroll = 70
    expect(reader.update(show('一\n三\n'), words)).toEqual({ changed: 1 })
    expect(main().textContent).toBe('一\n三\n')
    expect(page.scroll).toBe(70)
  })
})

describe('changes out of sight are counted', () => {
  const change = (blocks: string[], ...at: number[]) => blocks.map((b, i) => (at.includes(i) ? `${b}，改了` : b))
  it('three below, and a tap goes to the nearest', () => {
    layOut()
    const blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    reader.update(doc(text(change(blocks, 20, 25, 30))), words)
    expect(moved()!.hidden).toBe(false)
    expect(moved()!.textContent).toBe('3 changes below')
    vi.mocked(Element.prototype.scrollIntoView).mockClear()
    moved()!.click()
    expect((vi.mocked(Element.prototype.scrollIntoView).mock.contexts.at(-1) as Element).textContent).toBe('第 20 段，改了')
    expect(moved()!.hidden).toBe(true)
  })
  it('one above; one in sight is not counted; paragraphs side by side are one place', () => {
    const page = layOut(), blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    page.scroll = 2000
    expect(reader.update(doc(text(change(blocks, 3, 4, 5, 22))), words).changed).toBe(2)
    expect(moved()!.textContent).toBe('1 change above')
  })
  it('on both sides', () => {
    const page = layOut(), blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    page.scroll = 1500
    reader.update(doc(text(change(blocks, 1, 30, 35))), words)
    expect(moved()!.textContent).toBe('2 changes below · 1 change above')
  })
  it('it goes when the person gets there, and one more change adds to what is left', async () => {
    const page = layOut(), blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    reader.update(doc(text(change(blocks, 20))), words)
    reader.update(doc(text(change(blocks, 20, 35))), words)
    expect(moved()!.textContent).toBe('2 changes below')
    const scrolled = async (to: number) => {
      page.scroll = to
      window.dispatchEvent(new Event('scroll'))
      await new Promise(r => window.requestAnimationFrame(r))
    }
    await scrolled(1500)
    expect(moved()!.textContent).toBe('1 change below')
    await scrolled(3200)
    expect(moved()!.hidden).toBe(true)
  })
  it('paragraphs added one update after the other, side by side, are one place', () => {
    layOut()
    const blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    for (let i = 0; i < 5; i++) {
      blocks.push(`又一段 ${i}`)
      reader.update(doc(text(blocks)), words)
    }
    expect(moved()!.textContent).toBe('1 change below')
  })
  it('what is there but not to be seen is not counted', () => {
    const page = layOut(), blocks = paras(40)
    page.height = e => (e.localName === 'div' ? 0 : 100)
    reader.show(doc(text(blocks)), base)
    page.scroll = 1000
    reader.update(doc(text(['<div style="display:none">x</div>', ...blocks])), words)
    expect(moved()?.hidden ?? true).toBe(true)
  })
  it('a paragraph that went is a change with nothing to go to', () => {
    layOut()
    const blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    expect(reader.update(doc(text(blocks.filter((_, i) => i !== 30))), words)).toEqual({ changed: 1 })
    expect(moved()?.hidden ?? true).toBe(true)
  })
  it('another document shown takes it away', () => {
    layOut()
    const blocks = paras(40)
    reader.show(doc(text(blocks)), base)
    reader.update(doc(text(change(blocks, 20))), words)
    reader.show(doc('别的'), base)
    expect(moved()!.hidden).toBe(true)
  })
})

describe('the rest of the page', () => {
  it('the outline follows', async () => {
    reader.show(doc('# 一\n\n# 二\n'), base)
    await drawn()
    reader.panel('outline')
    reader.update(doc('# 一\n\n# 新\n\n# 二\n'), words)
    await tick()
    const items = [...document.querySelectorAll<HTMLElement>('#outline a')]
    expect(items.map(a => a.textContent)).toEqual(['一', '新', '二'])
    vi.mocked(Element.prototype.scrollIntoView).mockClear()
    items[2].click()
    expect((vi.mocked(Element.prototype.scrollIntoView).mock.contexts.at(-1) as Element).textContent).toBe('二')
  })
  it('a picture that was not there and is by now', () => {
    reader.show(doc('![图](a.png)\n\n甲\n'), base)
    main().querySelector('img')!.dispatchEvent(new Event('error'))
    expect(main().querySelector('.missing')).not.toBeNull()
    const made: HTMLImageElement[] = [], clone = HTMLImageElement.prototype.cloneNode
    const spy = vi.spyOn(HTMLImageElement.prototype, 'cloneNode').mockImplementation(function (this: HTMLImageElement) {
      made.push(clone.call(this) as HTMLImageElement)
      return made.at(-1)!
    })
    reader.update(doc('![图](a.png)\n\n乙\n'), words)
    spy.mockRestore()
    expect(main().querySelector('.missing')).not.toBeNull()
    made[0].dispatchEvent(new Event('load'))
    expect(main().querySelector('.missing')).toBeNull()
    expect(main().querySelector('img')!.getAttribute('src')).toBe(base + 'a.png')
  })
  it('a picture of the document itself that was not there goes with its piece', () => {
    reader.show(doc('甲\n\n<img src="a.png">\n\n乙\n'), base)
    main().querySelector('img')!.dispatchEvent(new Event('error'))
    reader.update(doc('甲\n\n新\n\n<img src="a.png">\n\n乙\n'), words)
    expect([...main().children].map(e => e.textContent)).toEqual(['甲', '新', '缺图', '乙'])
    reader.update(doc('甲\n\n乙\n'), words)
    expect([...main().children].map(e => e.textContent)).toEqual(['甲', '乙'])
  })
  it('a page that is not what was asked for throws, for the shell to hear', () => {
    reader.show(doc('甲\n'), base)
    expect(() => reader.update(null as never, words)).toThrow()
  })
  it('scripts in a newer text do not run either', async () => {
    reader.show(doc('甲\n'), base)
    reader.update(doc('甲\n\n<img src=x onerror="window.pwned = 1">\n\n<script>window.pwned = 2</script>\n'), words)
    for (const img of main().querySelectorAll('img')) img.dispatchEvent(new Event('error'))
    await tick()
    expect((window as unknown as { pwned?: number }).pwned).toBeUndefined()
    expect(document.querySelector('#doc script')).toBeNull()
  })
})
