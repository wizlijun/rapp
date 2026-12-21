// What the page says when the shell asks which words are picked (live documents step 2 spec §12.1): the source of them, without
// the signs of notes, and where they are.
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { plain } from '../src/pick'
import { createReader, type Reader } from '../src/reader'
import marks from '../../../rust/docs/tests/fixtures/marks.json'

const base = 'rapp-copy://page/'
let reader: Reader

beforeAll(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  Element.prototype.scrollIntoView = vi.fn()
})
beforeEach(() => {
  document.body.innerHTML = ''
  getSelection()!.removeAllRanges()
  reader = createReader(document)
})

const main = () => document.querySelector<HTMLElement>('#doc')!
const show = (text: string) => reader.show({ kind: 'markdown', name: 'a.md', ext: 'md', text }, base)

/** Every text on the page, and where each starts. */
function texts(root: Node = main()) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  const out: { node: Text; at: number }[] = []
  let at = 0
  for (let n = walker.nextNode() as Text | null; n; n = walker.nextNode() as Text | null) {
    out.push({ node: n, at })
    at += n.data.length
  }
  return out
}

/** Selects the [nth] (from 0) of [words] as they stand on the page, whatever elements they go over. */
function select(words: string, nth = 0, root: Node = main()) {
  const all = texts(root), whole = all.map(t => t.node.data).join('')
  let from = -1
  for (let i = 0; i <= nth; i++) from = whole.indexOf(words, from + 1)
  expect(from, words).toBeGreaterThanOrEqual(0)
  const first = all.filter(t => t.at <= from && t.node.data.length > 0).at(-1)!, to = from + words.length
  const last = all.filter(t => t.at < to && t.node.data.length > 0).at(-1)!
  getSelection()!.setBaseAndExtent(first.node, from - first.at, last.node, to - last.at)
}

const quote = (md: string, words: string, nth = 0) => {
  show(md)
  select(words, nth)
  return reader.picked()?.quote
}

describe('plain agrees with the service', () => {
  it.each(marks.map(s => [s.name, s] as const))('%s', (_, s) => {
    const { text, map } = plain(s.md)
    expect(text).toBe(s.plain)
    expect(map).toHaveLength(text.length)
    expect(map.map(i => s.md[i]).join('')).toBe(text)
  })
})

describe('a selection is found in the source', () => {
  it('plain words, with what is around them', () => {
    show('# 甲\n\n## 2. 上线步骤\n\n这次分两步上：先换缓存，再换数据库，都能单独退回。\n\n别的。\n')
    select('先换缓存，再换数据库')
    expect(reader.picked()).toEqual({
      quote: '先换缓存，再换数据库', heading: '2. 上线步骤',
      before: '# 甲\n\n## 2. 上线步骤\n\n这次分两步上：', after: '，都能单独退回。\n\n别的。\n',
      para: {
        old: '这次分两步上：先换缓存，再换数据库，都能单独退回。', before: '# 甲\n\n## 2. 上线步骤\n\n', after: '\n\n别的。\n',
      },
    })
  })
  it('the signs of notes are nowhere in it', () => {
    show('一{==二三==}{>>为什么？<<}四{>>在这<<}五\n')
    select('四')
    expect(reader.picked()).toEqual({
      quote: '四', heading: '', before: '一二三', after: '五\n', para: { old: '一二三四五', before: '', after: '\n' },
    })
    select('三')
    expect(reader.picked()!.quote).toBe('三')
  })
  it('in bold', () => expect(quote('a **bold words** b', 'bold')).toBe('bold'))
  it('over the edge of bold: all of the bold', () => expect(quote('see a **bold words** b', 'a bold')).toBe('a **bold words**'))
  it('inline code is taken with its signs', () => expect(quote('run `rapp doc ls` now', 'doc')).toBe('`rapp doc ls`'))
  it('the third item of a list', () => expect(quote('- one\n- two **x**\n- three words\n  go on\n', 'three words')).toBe('three words'))
  it('an item in an item', () => expect(quote('1. one\n   - 1 in *it*\n   - deep one\n2. two\n', 'one', 1)).toBe('one'))
  it('a cell of a table', () => expect(quote('| a | b |\n| - | - |\n| one | two \\| three |\n| one | a |\n', 'a', 1)).toBe('a'))
  it('a cell with a bar in it', () => expect(quote('| a |\n| - |\n| two \\| three |\n', 'two | three')).toBe('two \\| three'))
  it('a heading', () => {
    show('## 1. One\n\nx\n\n## 2. *Two* it\n')
    select('it')
    expect(reader.picked()).toMatchObject({ quote: 'it', heading: '2. *Two* it', para: { old: '## 2. *Two* it' } })
  })
  it('of the same sentence twice, the one that is picked', () => {
    show('同一句。别的。同一句。完。\n\n同一句。\n')
    select('同一句。', 1)
    expect(reader.picked()).toMatchObject({ quote: '同一句。', before: '同一句。别的。', after: '完。\n\n同一句。\n' })
    select('同一句。', 2)
    expect(reader.picked()).toMatchObject({ after: '\n', para: { old: '同一句。', before: '同一句。别的。同一句。完。\n\n' } })
  })
  it('over a line end in a paragraph', () => {
    expect(quote('第一行的字\n第二行的字\n', '行的字第二')).toBe('行的字\n第二')
    expect(quote('first line\nsecond line\n', 'line second')).toBe('line\nsecond')
  })
  it('in a quote', () => expect(quote('> one\n> two three\n', 'two')).toBe('two'))
  it('escapes and names of letters', () => expect(quote('a \\*b\\* &amp; c', '*b* &')).toBe('\\*b\\* &amp;'))
  it('in code, and after front matter', () => {
    show('---\ntitle: x\n---\n\n```js\nconst a = 1\nconst b = 2\n```\n')
    select('b = 2')
    expect(reader.picked()).toMatchObject({ quote: 'b = 2', para: { old: '```js\nconst a = 1\nconst b = 2\n```' } })
  })
  it('over several blocks: the paragraph is the first', () => {
    show('one two\n\n- three\n- four\n')
    select('two\nthree'.replace('\n', texts().map(t => t.node.data).join('').match(/two(\s*)three/)![1]))
    expect(reader.picked()).toMatchObject({ quote: 'two\n\n- three', para: { old: 'one two' } })
  })
  it('half a link: all of its block, without the sign of the block', () => {
    expect(quote('## See [the page](https://e.test) now\n', 'See the')).toBe('See [the page](https://e.test) now')
  })
  it('a whole link and the words before it', () => {
    expect(quote('See [the page](https://e.test) now\n', 'See the page')).toBe('See [the page](https://e.test)')
  })
  it('a formula: all of its block', () => {
    show('so $a+b$ it is\n')
    const inside = texts(main().querySelector('.katex')!).at(-1)!.node
    getSelection()!.setBaseAndExtent(inside, 0, inside, inside.data.length)
    expect(reader.picked()!.quote).toBe('so $a+b$ it is')
  })
  it('a formula in the middle does not matter', () => {
    show('so $a+b$ it is\n')
    const all = texts(), it_ = all.at(-1)!.node.data.trim() ? all.at(-1)! : all.at(-2)!
    getSelection()!.setBaseAndExtent(all[0].node, 0, it_.node, 3)
    expect(reader.picked()!.quote).toBe('so $a+b$ it')
  })
  it('a file with \\r\\n is given with \\n', () => {
    show('one two\r\n\r\nthree\r\nfour\r\n')
    select('three')
    expect(reader.picked()).toEqual({ quote: 'three', heading: '', before: 'one two\n\n', after: '\nfour\n',
      para: { old: 'three\nfour', before: 'one two\n\n', after: '\n' } })
  })
  it.each([
    ['three lists in one another', '- top words\n  - mid\n    - low\n- other item\n', ['top', 'mid', 'low', 'other']],
    ['a line of an inner item that goes on', '- top\n  - mid is\n      long here\n  - next\n- last\n', ['top', 'mid', 'long here', 'next', 'last']],
    ['code in an item', '- top\n\n      code a\n        code b\n\n- last\n', ['top', 'code a', 'code b', 'last']],
    ['fenced code in an inner item', '- top\n  - mid\n\n    ```\n    a\n      b\n    ```\n- last\n', ['mid', 'a', 'b', 'last']],
    ['lists in a quote', '> - top\n>   - mid\n>     - low\n>\n> after\n', ['top', 'mid', 'low', 'after']],
    ['numbers, and an empty line', '1. top\n\n   more\n\n   - mid\n\n     more mid\n2. last\n', ['top', 'more', 'more mid', 'last']],
    ['a tab', '- top\n\t- mid\n\t\t- low\n- last\n', ['top', 'mid', 'low', 'last']],
  ])('%s: each by itself', (_, md, all) => {
    show(md)
    for (const words of all) {
      select(words)
      const p = reader.picked()!
      expect(p.quote, words).toBe(words)
      expect(md.indexOf(p.before + p.quote + p.after), words).toBeGreaterThanOrEqual(0)
    }
  })
  it('a paragraph picked by its element', () => {
    show('one\n\ntwo *it*\n')
    getSelection()!.selectAllChildren(main().querySelectorAll('p')[1])
    expect(reader.picked()!.quote).toBe('two *it*')
  })
  it('after an update, where it is now', () => {
    show('one\n\nsame\n')
    reader.update({ kind: 'markdown', name: 'a.md', ext: 'md', text: 'one more\n\nand\n\nsame\n' },
      { below: { one: '', many: '' }, above: { one: '', many: '' } })
    select('same')
    expect(reader.picked()).toMatchObject({ quote: 'same', before: 'one more\n\nand\n\n' })
  })
  it('a text file: the lines between empty ones', () => {
    reader.show({ kind: 'text', name: 'a.txt', ext: 'txt', text: 'a b\n\nc d\ne f\n\ng\n' }, base)
    select('d')
    expect(reader.picked()).toEqual({ quote: 'd', heading: '', before: 'a b\n\nc ', after: '\ne f\n\ng\n',
      para: { old: 'c d\ne f', before: 'a b\n\n', after: '\n\ng\n' } })
  })
})

describe('nothing selected is null', () => {
  it('nothing, a place, the outline, the card', async () => {
    show('# One\n\n## Two\n\nwords\n')
    expect(reader.picked()).toBeNull()
    const text = texts().at(-2)!.node
    getSelection()!.setBaseAndExtent(text, 1, text, 1)
    expect(reader.picked()).toBeNull()
    await new Promise(r => setTimeout(r, 0))
    reader.panel('outline')
    select('Two', 0, document.querySelector('#outline')!)
    expect(reader.picked()).toBeNull()
    reader.beside({ card: { text: 'a card', old: false }, toc: null })
    reader.panel('card')
    select('a card', 0, document.querySelector('#sheet')!)
    expect(reader.picked()).toBeNull()
  })
  it('the front matter and the notes at the end, which are not where they are drawn', () => {
    show('---\ntitle: x\n---\n\nwords[^1]\n\n[^1]: a foot note\n')
    select('title')
    expect(reader.picked()).toBeNull()
    select('a foot note')
    expect(reader.picked()).toBeNull()
  })
})

describe('what it gives is held to 48 KB', () => {
  const size = (v: unknown) => new TextEncoder().encode(JSON.stringify(v)).length
  it('a paragraph too long to edit is not given, and said to be long', () => {
    show(`start ${'字'.repeat(20_000)} end\n`)
    select('start')
    const p = reader.picked()!
    expect(p).toMatchObject({ quote: 'start', para: { old: '', long: true } })
    expect(size(p)).toBeLessThan(48 * 1024)
  })
  it('nor are more words than a note can be on, all of them', () => {
    const long = 'word '.repeat(8000).trim()
    expect(quote(long + '\n', long)!.length).toBe(1001)
    expect(size(reader.picked())).toBeLessThan(48 * 1024)
  })
  it('signs that JSON writes longer count as written', () => {
    show(`\`\`\`\nstart\n${'"\\'.repeat(14_000)}\n\`\`\`\n`)
    select('start')
    expect(size(reader.picked())).toBeLessThan(48 * 1024)
  })
})
