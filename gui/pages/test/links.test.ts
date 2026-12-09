import { describe, expect, it } from 'vitest'
import { headingName, resolveRef } from '../src/links'

const base = 'rapp-copy://page/'

describe('resolveRef', () => {
  it.each([
    ['a.md', base + 'a.md'],
    ['sub/图 1.png', base + 'sub/' + encodeURIComponent('图 1.png')],
    ['./x/../a.md', base + 'a.md'],
    ['a.md#part', base + 'a.md'],
    ['a%20b.md', base + 'a%20b.md'],
    ['a%2.md', base + 'a%252.md'],
  ])('%s is in the directory', (ref, url) => {
    expect(resolveRef(ref, base)).toEqual({ kind: 'in', url })
  })
  it.each(['../a.md', '/etc/hosts', 'sub/../../a', '..', '', '.', 'sub/..'])('%s leads out', ref => {
    expect(resolveRef(ref, base)).toEqual({ kind: 'out' })
  })
  it('a file base works the same way', () => {
    expect(resolveRef('img/a.png', 'file:///data/x/from/d/')).toEqual({ kind: 'in', url: 'file:///data/x/from/d/img/a.png' })
    expect(resolveRef('../a.png', 'file:///data/x/from/d/')).toEqual({ kind: 'out' })
  })
  it.each(['https://e.test/a', 'HTTP://e.test'])('%s is the web', ref => {
    expect(resolveRef(ref, base)).toEqual({ kind: 'web', url: new URL(ref).href })
  })
  it('a heading', () => expect(resolveRef('#标题-1', base)).toEqual({ kind: 'anchor', name: '标题-1' }))
  it('an escaped heading', () => expect(resolveRef('#%E6%A0%87', base)).toEqual({ kind: 'anchor', name: '标' }))
  it.each(['mailto:a@b.c', 'file:///x', 'javascript:alert(1)', 'rapp-do:ask-card', 'data:text/html,x', 'tel:1'])('%s is other', ref => {
    expect(resolveRef(ref, base)).toEqual({ kind: 'other' })
  })
})

describe('headingName, as headingNames in md_blocks.dart', () => {
  it('small letters, - for a blank, no other signs', () => {
    const seen = new Map<string, number>()
    expect(headingName('Hello, World!', seen)).toBe('hello-world')
    expect(headingName('中文 标题', seen)).toBe('中文-标题')
    expect(headingName('Hello World', seen)).toBe('hello-world-1')
    expect(headingName('Hello World', seen)).toBe('hello-world-2')
  })
})
