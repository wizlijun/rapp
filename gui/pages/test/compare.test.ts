// The reader drawing two versions side by side in one (live documents step 3 spec §9.2; C group's contract §2.3): read only; what
// did not change in a row of 3 or more is one line that opens; what changed is marked, word by word.
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { createReader, type Part, type Reader } from '../src/reader'

const base = 'rapp-copy://page/'
const theme = { bg: '#fafafa', text: '#111111', muted: '#666666', line: '#dddddd', raise: '#ffffff', link: '#0066cc', warn: '#cc6600' }
const words = { unchanged: '没变的 {n} 段' }
let reader: Reader

beforeAll(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  Element.prototype.scrollIntoView = vi.fn()
})
beforeEach(() => {
  document.body.innerHTML = ''
  document.documentElement.removeAttribute('style')
  reader = createReader(document)
})

const main = () => document.querySelector<HTMLElement>('#doc')!
const same = (b: string): Part => ({ do: 'same', b })
const SAMPLE: Part[] = [
  same('# 计划'),
  { do: 'changed', heading: '2. 上线步骤', a: '先换缓存。', b: '先换缓存，观察一天。',
    bits: [{ do: 'same', t: '先换缓存' }, { do: 'removed', t: '。' }, { do: 'added', t: '，观察一天。' }] },
  { do: 'added', heading: '3. 收尾', b: '写**总结**。' },
  { do: 'removed', heading: '3. 收尾', a: '散会。' },
]

describe('what did not change', () => {
  it('two in a row are drawn as Markdown', () => {
    reader.compare([same('**甲**'), same('乙'), SAMPLE[1]], [], words)
    expect(main().querySelector('.cmp-fold')).toBeNull()
    expect(main().querySelector('strong')?.textContent).toBe('甲')
    expect(main().textContent).toContain('乙')
  })
  it('three in a row are one line, that opens when tapped', () => {
    reader.compare([same('甲'), same('**乙**'), same('丙'), SAMPLE[1]], [], words)
    const fold = main().querySelectorAll<HTMLElement>('.cmp-fold')
    expect(fold).toHaveLength(1)
    expect(fold[0].textContent).toBe('没变的 3 段')
    expect(main().textContent).not.toContain('甲')
    fold[0].click()
    expect(main().querySelector('.cmp-fold')).toBeNull()
    expect(main().querySelector('strong')?.textContent).toBe('乙')
    expect(main().textContent!.indexOf('甲')).toBeLessThan(main().textContent!.indexOf('先换缓存'))
  })
  it('each row by itself: at the start, between, at the end', () => {
    reader.compare([same('1'), same('2'), same('3'), SAMPLE[1], same('4'), same('5'), SAMPLE[2], same('6'), same('7'), same('8'), same('9')], [], words)
    expect([...main().querySelectorAll('.cmp-fold')].map(f => f.textContent)).toEqual(['没变的 3 段', '没变的 4 段'])
    expect(main().textContent).toContain('4')
  })
  it('a document with nothing changed is one line', () => {
    reader.compare([same('1'), same('2'), same('3')], [], words)
    expect(main().children).toHaveLength(1)
  })
})

describe('what changed', () => {
  it('a changed block: what went is struck out, what came is marked, the rest as it is', () => {
    reader.compare(SAMPLE, [], words)
    const block = main().querySelector('.cmp-changed')!
    expect(block.querySelector('.cmp-removed')?.textContent).toBe('。')
    expect(block.querySelector('.cmp-removed')?.localName).toBe('del')
    expect(block.querySelector('.cmp-added')?.textContent).toBe('，观察一天。')
    expect(block.querySelector('.cmp-added')?.localName).toBe('ins')
    expect(block.querySelector('.cmp-body')?.textContent).toBe('先换缓存。，观察一天。')
  })
  it('its words are words, not Markdown or HTML', () => {
    reader.compare([{ do: 'changed', a: 'x', b: '**y** <b>z</b>', bits: [{ do: 'removed', t: 'x' }, { do: 'added', t: '**y** <b>z</b>' }] }], [], words)
    expect(main().querySelector('strong, b')).toBeNull()
    expect(main().querySelector('.cmp-added')?.textContent).toBe('**y** <b>z</b>')
  })
  it('a changed block without bits: the old struck out, the new marked', () => {
    reader.compare([{ do: 'changed', a: '旧', b: '新' }], [], words)
    expect(main().querySelector('.cmp-removed')?.textContent).toBe('旧')
    expect(main().querySelector('.cmp-added')?.textContent).toBe('新')
  })
  it('an added block is marked as a whole, a removed one struck out', () => {
    reader.compare(SAMPLE, [], words)
    expect(main().querySelector('.cmp-added-block strong')?.textContent).toBe('总结')
    expect(main().querySelector('.cmp-removed-block')?.textContent).toContain('散会。')
  })
})

describe('who changed it', () => {
  it('above each block that has it, as the app wrote it', () => {
    reader.compare(SAMPLE, [{ part: 1, label: '第 43 版 · Claude Code（rapp-3 · MacBook Air）' }, { part: 3, label: '第 41 版 · 手机' }], words)
    const label = (sel: string) => main().querySelector(`${sel} > .cmp-who`)?.textContent ?? null
    expect(label('.cmp-changed')).toBe('第 43 版 · Claude Code（rapp-3 · MacBook Air）')
    expect(label('.cmp-added-block')).toBeNull()
    expect(label('.cmp-removed-block')).toBe('第 41 版 · 手机')
    expect(main().querySelector('.cmp-changed')!.firstElementChild?.className).toBe('cmp-who')
  })
  it('never on what did not change', () => {
    reader.compare([same('甲'), SAMPLE[1]], [{ part: 0, label: '不该有' }], words)
    expect(main().textContent).not.toContain('不该有')
  })
})

describe('the page', () => {
  it('takes the place of what was shown', () => {
    reader.show({ kind: 'markdown', name: 'a.md', ext: 'md', text: '# 旧的\n\n原文' }, base, theme)
    reader.compare(SAMPLE, [], words)
    expect(main().textContent).not.toContain('原文')
    expect(main().querySelectorAll('.cmp-part')).toHaveLength(4)
  })
  it('has the app\'s colours, and colours of its own that it can do without', () => {
    reader.compare(SAMPLE, [], words, theme)
    expect(document.documentElement.style.getPropertyValue('--bg')).toBe('#fafafa')
    reader.compare(SAMPLE, [], words, { ...theme, added: '#00ff00', removed: '#ff0000' })
    expect(document.documentElement.style.getPropertyValue('--added')).toBe('#00ff00')
    expect(document.documentElement.style.getPropertyValue('--removed')).toBe('#ff0000')
    reader.compare(SAMPLE, [], words, theme)
    expect(document.documentElement.style.getPropertyValue('--added')).toBe('')
  })
  it('has no section to edit', () => {
    reader.compare(SAMPLE, [], words)
    expect(reader.section()).toBeNull()
    expect(reader.section(true)).toBeNull()
  })
  it('pictures and links still come only from the directory', () => {
    reader.compare([same('![a](a.png) [b](https://e.test/b)'), SAMPLE[1]], [], words, theme, base)
    expect(main().querySelector('img')?.getAttribute('src')).toBe(base + 'a.png')
  })
})
