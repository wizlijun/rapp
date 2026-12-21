// The pieces of a document and which of them stay (live documents spec §6.2).
import type { Token } from 'marked'
import { describe, expect, it } from 'vitest'
import { pieces, plan } from '../src/pieces'
import { createMarked } from '../src/render'

const cut = (text: string) => pieces(createMarked().lexer(text))
/** What each piece is of the text, without the blank ones and the list of notes, which is there even when it is empty. */
const raws = (text: string) => cut(text).filter(p => p.tokens[0].type !== 'footnotes').map(p => p.tokens.map((t: Token) => t.raw).join('').trim()).filter(Boolean)
const keyFor = (text: string, start: string) => cut(text).find(p => p.tokens[0].raw.startsWith(start))!.key

describe('pieces', () => {
  it('a block is one', () => {
    expect(raws('# 一\n\n甲\n\n- a\n- b\n\n乙')).toEqual(['# 一', '甲', '- a\n- b', '乙'])
  })
  it('<details> to </details> is one', () => {
    expect(raws('前\n\n<details>\n<summary>x</summary>\n\n里\n\n</details>\n\n后')).toEqual([
      '前', '<details>\n<summary>x</summary>\n\n里\n\n</details>', '后',
    ])
  })
  it('an open <div> goes to the end', () => {
    expect(raws('前\n\n<div>\n\n里\n\n# 也在里面')).toEqual(['前', '<div>\n\n里\n\n# 也在里面'])
  })
  it.each([
    ['HTML that closes itself', '<div>a</div>\n\n后', 2],
    ['a void tag', '<img src="a.png">\n\n后', 2],
    ['a tag in a comment', '<!-- <div> -->\n\n后', 2],
    ['a tag in a code block', '```html\n<div>\n```\n\n后', 2],
    ['a <span> left open ends with its paragraph', '甲 <span>乙\n\n后', 2],
    ['a <b> left open goes on after its paragraph', '甲 <b>乙\n\n后\n\n尾', 1],
    ['a <p> ends with the next paragraph', '<p align="center">\n\n中\n\n后', 2],
    ['a table without its small end tags', '<table><tr><td>x</table>\n\n后', 2],
    ['a picture of its own tags', '<svg>\n\n<path d="M0 0"/>\n\n</svg>\n\n后', 2],
    ['a > in an attribute', '<div title="</div>">\n\n里\n\n</div>\n\n后', 2],
    ['an end tag of nothing', '</div>\n\n后', 2],
    ['an <a> that never closes ends with the next one', '<a name="top"/>\n\n甲\n\n<a href="x.md">x</a>\n\n乙\n\n丙', 3],
    ['or with the next link', '<a name="top"/>\n\n甲\n\n[x](x.md)\n\n乙\n\n丙', 3],
  ])('%s', (_, text, n) => expect(raws(text).length).toBe(n))
})

describe('what never closes', () => {
  it('goes no further than a batch', () => {
    const list = pieces(createMarked().lexer('甲 <i>斜\n\n' + '字'.repeat(100).concat('\n\n').repeat(3000)))
    const sizes = list.map(p => p.tokens.reduce((n, t) => n + t.raw.length, 0))
    expect(Math.max(...sizes)).toBeLessThan(66_000)
    expect(list.filter(p => p.torn).length).toBe(1)
    expect(list.length).toBeGreaterThan(3000)
  })
  it('a page of nothing but open tags is read in no time', () => {
    const start = performance.now()
    pieces(createMarked().lexer('<b>'.repeat(60_000)))
    expect(performance.now() - start).toBeLessThan(3000)
  })
})

describe('the key of a piece', () => {
  it('changes with the definition of its link, and only then', () => {
    const doc = (href: string) => `用 [甲][a]\n\n[直接](x.md)\n\n没有\n\n[a]: ${href}`
    for (const [start, same] of [['用', false], ['[直接]', true], ['没有', true]] as const) {
      expect(keyFor(doc('1.md'), start) === keyFor(doc('2.md'), start), start).toBe(same)
    }
  })
  it('changes when its link is defined no more', () => {
    expect(keyFor('用 [甲][a]\n\n[a]: 1.md', '用')).not.toBe(keyFor('用 [甲][a]', '用'))
  })
  it('changes when another of its words is the link', () => {
    expect(keyFor('见 [a] 和 [b]\n\n[a]: x.md', '见')).not.toBe(keyFor('见 [a] 和 [b]\n\n[b]: x.md', '见'))
  })
  it('changes with the number of its note and which mention of it this is', () => {
    const notes = '\n\n[^a]: 一\n[^b]: 二'
    expect(keyFor('甲[^a]\n\n乙[^b]' + notes, '乙')).not.toBe(keyFor('乙[^b]\n\n甲[^a]' + notes, '乙'))
    expect(keyFor('甲[^a]\n\n乙[^a]' + notes, '乙')).not.toBe(keyFor('乙[^a]\n\n甲[^a]' + notes, '乙'))
  })
  it('stays when only the words of its note change', () => {
    expect(keyFor('甲[^a]\n\n[^a]: 一', '甲')).toBe(keyFor('甲[^a]\n\n[^a]: 二', '甲'))
  })
  it('that of the notes changes with their words, their order and who refers to them', () => {
    const notes = (text: string) => cut(text).flatMap(p => p.tokens[0].type === 'footnotes' ? [p.key] : [])[0]
    const one = notes('甲[^a] 乙[^b]\n\n[^a]: 一\n[^b]: 二')
    for (const text of ['甲[^a] 乙[^b]\n\n[^a]: 一!\n[^b]: 二', '乙[^b] 甲[^a]\n\n[^a]: 一\n[^b]: 二', '甲[^a] 乙[^b] [^a]\n\n[^a]: 一\n[^b]: 二']) {
      expect(notes(text), text).not.toBe(one)
    }
  })
})

describe('plan', () => {
  it('keeps what is in both', () => {
    expect(plan(['a', 'b', 'c'], ['a', 'x', 'b', 'c']).keep).toEqual([[0, 0], [1, 2], [2, 3]])
    expect(plan(['a', 'b', 'c', 'd'], ['x', 'b', 'y', 'd', 'z']).keep).toEqual([[1, 1], [3, 3]])
  })
  it('of nothing, or to nothing', () => {
    expect(plan([], ['a']).keep).toEqual([])
    expect(plan(['a'], []).keep).toEqual([])
    expect(plan(['a', 'a'], ['a']).keep.length).toBe(1)
  })
  it('too much to compare: the head and the tail stay, all between is new', () => {
    const middle = (p: string) => Array.from({ length: 2101 }, (_, i) => (i % 2 ? 'same' : p + i))
    expect(plan(['h', ...middle('a'), 't'], ['h', ...middle('b'), 't']).keep).toEqual([[0, 0], [2102, 2102]])
  })
})
