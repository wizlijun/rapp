// Notes on the page (live documents step 2 spec §12.3): a badge opens what was said in its place, and nothing of the document
// changes for it.
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { createReader, type Reader } from '../src/reader'
import type { NoteItem } from '../src/threads'

const base = 'rapp-copy://page/'
const words = { answered: 'Answered', open: 'Waiting for an answer' }
const wordsMoved = { below: { one: '', many: '' }, above: { one: '', many: '' } }
let reader: Reader
const scrolled = vi.fn()

beforeAll(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  Element.prototype.scrollIntoView = function (this: Element) { scrolled(this) }
})
beforeEach(() => {
  document.body.innerHTML = ''
  scrolled.mockClear()
  reader = createReader(document)
})

const main = () => document.querySelector<HTMLElement>('#doc')!
const doc = (text: string) => ({ kind: 'markdown' as const, name: 'a.md', ext: 'md', text })
const show = (text: string) => reader.show(doc(text), base)
const badges = () => [...main().querySelectorAll<HTMLElement>('.crit-badge')]
const threads = () => [...main().querySelectorAll<HTMLElement>('.thread')]
const note = (key: string, quote: string, text: string, more: Partial<NoteItem> = {}): NoteItem => ({ key, quote, text, state: 'ok', ...more })

describe('a badge opens its thread in place', () => {
  it('what was said and the answer, and closes it again', () => {
    show('先{==换缓存==}{>>能不能再拆小？<<}，再说。\n\n别的。\n')
    reader.notes([note('k1', '换缓存', '能不能再拆小？', { answer: '能。\n见 <a href="https://e.test">这里</a>' })], words)
    expect(threads()).toHaveLength(0)
    badges()[0].click()
    expect(threads()).toHaveLength(1)
    expect(threads()[0].closest('p')).toBe(main().firstElementChild)
    expect(threads()[0].textContent).toContain('能不能再拆小？')
    expect(threads()[0].textContent).toContain('Answered')
    expect(threads()[0].textContent).toContain('能。\n见 <a href="https://e.test">这里</a>')
    expect(main().querySelectorAll('a')).toHaveLength(0)
    badges()[0].click()
    expect(threads()).toHaveLength(0)
  })
  it('a question nobody answered says so; a note just is', () => {
    show('{==a==}{>>why?<<} {==b==}{>>so<<}\n')
    reader.notes([note('1', 'a', 'why?'), note('2', 'b', 'so')], words)
    badges().forEach(b => b.click())
    expect(threads()[0].textContent).toContain(words.open)
    expect(threads()[1].textContent).toBe('so')
  })
  it('says what the app says of it, when that is given', () => {
    show('{==a==}{>>why?<<} {==b==}{>>so?<<}\n')
    reader.notes([note('1', 'a', 'why?', { says: 'Closed' }), note('2', 'b', 'so?', { answer: '› more?', says: words.open })], words)
    badges().forEach(b => b.click())
    expect(threads()[0].textContent).toBe('why?Closed')
    expect(threads()[1].textContent).toBe(`so?${words.open}› more?`)
  })
  it('does not cut the sentence: it is behind the paragraph, and before the lists of an item', () => {
    show('one {==two==}{>>n<<}, three [{==l==}{>>m<<}](https://e.test) four.\n\n- top {==x==}{>>o<<} end\n  - inner\n')
    reader.notes([note('1', 'two', 'n'), note('2', 'l', 'm'), note('3', 'x', 'o')], words)
    badges().reverse().forEach(b => b.click())
    expect(main().children[0].textContent).toMatch(/four\.nm$/)
    expect(threads()[1].closest('a')).toBeNull()
    expect(threads()[2].nextElementSibling!.tagName).toBe('UL')
    expect(threads()[2].parentElement!.tagName).toBe('LI')
  })
  it('two that say the same: each its own', () => {
    show('{==one==}{>>?<<} {==two==}{>>?<<} {==two==}{>>?<<}\n')
    reader.notes([note('b', 'two', '?', { answer: 'B' }), note('a', 'one', '?', { answer: 'A' }), note('c', 'two', '?', { answer: 'C' })], words)
    badges().forEach(b => b.click())
    expect(threads().map(t => t.textContent!.at(-1))).toEqual(['A', 'B', 'C'])
  })
  it('one in a link does not go where the link goes', () => {
    show('[{==a==}{>>n<<}](https://e.test)\n')
    reader.notes([note('1', 'a', 'n')], words)
    const click = new MouseEvent('click', { bubbles: true, cancelable: true })
    badges()[0].dispatchEvent(click)
    expect(click.defaultPrevented).toBe(true)
    expect(threads()).toHaveLength(1)
  })
  it('stays open when the document or the notes change, and says what is new', () => {
    show('{==a==}{>>why?<<}\n\nb\n')
    reader.notes([note('1', 'a', 'why?')], words)
    badges()[0].click()
    reader.update(doc('{==a==}{>>why?<<} c\n\nb\n'), wordsMoved)
    expect(threads()).toHaveLength(1)
    reader.notes([note('1', 'a', 'why?', { answer: 'so' })], words)
    expect(threads()).toHaveLength(1)
    expect(threads()[0].textContent).toContain('so')
    reader.notes([], words)
    expect(threads()).toHaveLength(0)
  })
  it('without notes a badge is as it was', () => {
    show('{==a==}{>>why?<<}\n')
    const before = document.body.innerHTML
    badges()[0].click()
    expect(document.body.innerHTML).toBe(before)
  })
})

describe('notes that are not written in the text (outside a Vault)', () => {
  it('get a badge behind their words', () => {
    show('one\n\n- two *three* four\n- five\n')
    reader.notes([note('1', 'three', 'why?')], words)
    expect(badges()).toHaveLength(1)
    expect(badges()[0].closest('em')!.textContent).toMatch(/^three/)
    badges()[0].click()
    expect(threads()).toHaveLength(1)
  })
  it('right behind them, in the middle of a sentence', () => {
    show('one two three\n')
    reader.notes([note('1', 'two', 'x')], words)
    expect(badges()[0].previousSibling!.textContent).toBe('one two')
    reader.notes([], words)
    expect(main().querySelector('p')!.childNodes).toHaveLength(1)
  })
  it('a highlight is drawn as one, over bold too, with nothing to open', () => {
    show('one two **three** four\n')
    const before = main().innerHTML
    reader.notes([note('1', 'two **three** fo', '', { mark: true })], words)
    expect([...main().querySelectorAll('mark.own')].map(m => m.textContent)).toEqual(['two ', 'three', ' fo'])
    expect(badges()).toHaveLength(0)
    expect(main().textContent!.trim()).toBe('one two three four')
    expect(reader.goTo('1')).toBe(true)
    // It can be selected in as before.
    const inside = main().querySelector('strong')!.querySelector('mark')!.firstChild!
    getSelection()!.setBaseAndExtent(inside, 0, inside, 5)
    expect(reader.picked()!.quote).toBe('three')
    main().querySelector('.changed')!.classList.remove('changed')
    reader.notes([], words)
    expect(main().innerHTML.replace(' class=""', '')).toBe(before)
  })
  it('the same words twice: by the line, or nowhere', () => {
    show('same\n\nsame\n')
    reader.notes([note('1', 'same', 'x')], words)
    expect(badges()).toHaveLength(0)
    expect(reader.goTo('1')).toBe(false)
    reader.notes([note('1', 'same', 'x', { line: 3 })], words)
    expect(badges()).toHaveLength(1)
    expect(main().children[1].contains(badges()[0])).toBe(true)
  })
  it('one whose words are gone is nowhere on the page', () => {
    show('one\n')
    reader.notes([note('1', 'one', 'x', { state: 'dangling' })], words)
    expect(badges()).toHaveLength(0)
    expect(reader.goTo('1')).toBe(false)
  })
})

it('notes change nothing of the document', () => {
  show('# T\n\none {==two==}{>>why?<<} three\n\n- a **b** c\n- d\n\n```js\nlet a = 1\n```\n')
  const before = main().innerHTML, texts = main().textContent
  reader.notes([note('1', 'two', 'why?', { answer: 'x' }), note('2', 'b', 'y'), note('3', 'a = 1', 'z')], words)
  badges().forEach(b => b.click())
  expect(threads()).toHaveLength(3)
  threads().forEach(t => t.remove())
  main().querySelectorAll('.crit-badge.own').forEach(b => b.remove())
  expect(main().innerHTML).toBe(before)
  expect(main().textContent).toBe(texts)
})

it('goTo scrolls', () => {
  show('one\n\n{==two==}{>>why?<<}\n\nthree\n')
  reader.notes([note('1', 'two', 'why?'), note('2', 'three', 'y')], words)
  expect(reader.goTo('1')).toBe(true)
  expect(scrolled.mock.calls.at(-1)![0]).toBe(main().children[1])
  expect(main().children[1].classList.contains('changed')).toBe(true)
  expect(reader.goTo('2')).toBe(true)
  expect(scrolled.mock.calls.at(-1)![0]).toBe(main().children[2])
  expect(reader.goTo('none')).toBe(false)
})
