// What the page says when the shell asks for a section to edit (live documents step 3 spec §6.1; C group's contract §2.2): the
// source of the section the selection is in, or the one under the heading nearest the top of the screen, without the signs of
// notes; or the whole document.
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { createReader, type Reader } from '../src/reader'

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

/** The headings of the page stand at [tops] on the screen, in their order. */
function at(...tops: number[]) {
  const hs = [...main().querySelectorAll('h1, h2, h3, h4, h5, h6')]
  expect(hs).toHaveLength(tops.length)
  hs.forEach((h, i) => {
    const top = tops[i]
    h.getBoundingClientRect = () => ({ top, bottom: top + 30, left: 0, right: 300, width: 300, height: 30, x: 0, y: top, toJSON() {} })
  })
}

/** Selects [words] as they stand on the page. */
function select(words: string) {
  const walker = document.createTreeWalker(main(), NodeFilter.SHOW_TEXT)
  for (let n = walker.nextNode() as Text | null; n; n = walker.nextNode() as Text | null) {
    const i = n.data.indexOf(words)
    if (i >= 0) return getSelection()!.setBaseAndExtent(n, i, n, i + words.length)
  }
  throw new Error(words)
}

const DOC = '# 一\n\n甲。\n\n## 一点一\n\n乙。\n\n# 二\n\n丙。\n'

describe('the section under the heading nearest the top of the screen', () => {
  it('the last heading above the top, down to the next of its level or higher', () => {
    show(DOC)
    at(-500, -100, 300)
    expect(reader.section()).toEqual({ heading: '一点一', old: '## 一点一\n\n乙。', before: '# 一\n\n甲。\n\n', after: '\n\n# 二\n\n丙。\n' })
  })
  it('a section has the deeper ones under it', () => {
    show(DOC)
    at(-500, 200, 600)
    expect(reader.section()).toMatchObject({ heading: '一', old: '# 一\n\n甲。\n\n## 一点一\n\n乙。', before: '' })
  })
  it('a heading a little below the top is the one being read', () => {
    show(DOC)
    at(-500, -100, 40)
    expect(reader.section()?.heading).toBe('二')
  })
  it('the last one goes to the end', () => {
    show(DOC)
    at(-900, -500, -100)
    expect(reader.section()).toMatchObject({ heading: '二', old: '# 二\n\n丙。', after: '\n' })
  })
  it('the screen before the first heading: the first one', () => {
    show('开头。\n\n# 一\n\n甲。')
    at(300)
    expect(reader.section()).toEqual({ heading: '一', old: '# 一\n\n甲。', before: '开头。\n\n', after: '' })
  })
  it('no heading: none', () => {
    show('只有一段。\n\n又一段。')
    expect(reader.section()).toBeNull()
  })
  it('nothing shown: none', () => {
    expect(reader.section()).toBeNull()
    expect(reader.section(true)).toBeNull()
  })
  it('a # in fenced code or the front matter is no heading', () => {
    show('---\n# 不是\n---\n\n```\n# 也不是\n```\n\n# 是\n\nx')
    at(-50)
    expect(reader.section()).toMatchObject({ heading: '是', old: '# 是\n\nx' })
  })
  it('headings underlined too', () => {
    show('一\n===\n\n甲\n\n二\n---\n\n乙\n\n三\n===\n\n丙')
    at(-100, 300, 600)
    expect(reader.section()).toMatchObject({ heading: '一', old: '一\n===\n\n甲\n\n二\n---\n\n乙' })
  })
})

describe('with a selection', () => {
  it('the section its start is in, wherever the screen is', () => {
    show(DOC)
    at(-900, -500, -100)
    select('乙')
    expect(reader.section()).toMatchObject({ heading: '一点一', old: '## 一点一\n\n乙。' })
  })
  it('in a heading: its own section', () => {
    show(DOC)
    at(-900, -500, -100)
    select('一点')
    expect(reader.section()?.heading).toBe('一点一')
  })
  it('before the first heading: the first one', () => {
    show('开头。\n\n# 一\n\n甲。')
    at(300)
    select('开头')
    expect(reader.section()?.heading).toBe('一')
  })
})

describe('what it gives', () => {
  it('has no signs of notes', () => {
    show('# 一 {==重点==}{>>注<<}\n\n甲{>>批<<}。==亮==\n\n# 二\n\n乙')
    at(-100, 300)
    expect(reader.section()).toEqual({ heading: '一 重点', old: '# 一 重点\n\n甲。==亮==', before: '', after: '\n\n# 二\n\n乙' })
  })
  it('at most 200 letters around it', () => {
    const long = '字'.repeat(300)
    show(`${long}\n\n# 一\n\n甲\n\n# 二\n\n${long}`)
    at(-100, 300)
    const s = reader.section()!
    expect(s.before).toBe('字'.repeat(198) + '\n\n')
    expect(s.after).toBe('\n\n# 二\n\n' + '字'.repeat(193))
  })
  it('more than 32 KB: too long, and not given', () => {
    show('# 一\n\n' + '字'.repeat(11000) + '\n\n# 二\n\n乙')
    at(-100, 300)
    expect(reader.section()).toEqual({ heading: '一', old: '', before: '', after: '', long: true })
  })
  it('just under 32 KB is given', () => {
    show('# 一\n\n' + 'a'.repeat(32 * 1024 - 7))
    at(-100)
    expect(new TextEncoder().encode(reader.section()?.old).length).toBe(32 * 1024)
  })
})

describe('the whole document', () => {
  it('all of it without the signs of notes, no heading, nothing around it', () => {
    show('\n\n前言{>>x<<}\n\n# 一\n\n甲。\n\n')
    expect(reader.section(true)).toEqual({ heading: '', old: '前言\n\n# 一\n\n甲。', before: '', after: '' })
  })
  it('with no heading too', () => {
    show('只有一段。')
    expect(reader.section(true)).toEqual({ heading: '', old: '只有一段。', before: '', after: '' })
  })
  it('more than 32 KB: too long', () => {
    show('字'.repeat(11000))
    expect(reader.section(true)).toEqual({ heading: '', old: '', before: '', after: '', long: true })
  })
  it('a text file has no sections, but is whole', () => {
    reader.show({ kind: 'text', name: 'a.txt', ext: 'txt', text: '# 不是标题\n内容\n' }, base)
    expect(reader.section()).toBeNull()
    expect(reader.section(true)).toEqual({ heading: '', old: '# 不是标题\n内容', before: '', after: '' })
  })
})
