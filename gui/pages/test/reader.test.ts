import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { extractTocHeadings } from '../src/headings'
import { createReader, type Reader } from '../src/reader'

const base = 'rapp-copy://page/'
let dark = false
const themeListeners: Array<() => void> = []
let reader: Reader

beforeAll(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  Object.defineProperty(window, 'matchMedia', {
    configurable: true,
    value: (q: string) => ({
      get matches() { return q.includes('dark') ? dark : false },
      media: q,
      addEventListener: (_: string, f: () => void) => themeListeners.push(f),
      removeEventListener: () => {},
    }),
  })
  Element.prototype.scrollIntoView = vi.fn()
})

beforeEach(() => {
  document.body.innerHTML = ''
  dark = false
  themeListeners.length = 0
  reader = createReader(document)
})
afterEach(() => vi.useRealTimers())

const md = (text: string, name = 'a.md') => reader.show({ kind: 'markdown', name, ext: 'md', text }, base)
const main = () => document.querySelector('#doc')!
async function settle() { await new Promise(r => setTimeout(r, 0)); await new Promise(r => setTimeout(r, 0)) }

describe('pictures come only from the directory', () => {
  it('one beside the document is shown from there', () => {
    md('![a](a.png) ![b](图/b.png)')
    expect([...main().querySelectorAll('img')].map(i => i.getAttribute('src'))).toEqual([base + 'a.png', base + encodeURIComponent('图') + '/b.png'])
  })
  it('one on the web is not got: a line with its address', () => {
    md('![x](https://e.test/x.png)')
    expect(main().querySelector('img')).toBeNull()
    const line = main().querySelector('.remote-image a')
    expect(line?.getAttribute('href')).toBe('https://e.test/x.png')
  })
  it('one outside the directory is a missing picture', () => {
    md('![图](../x.png)')
    expect(main().querySelector('img')).toBeNull()
    expect(main().querySelector('.missing')?.textContent).toContain('图')
  })
  it('one that is not there becomes a missing picture', () => {
    md('![没有](none.png)')
    main().querySelector('img')!.dispatchEvent(new Event('error'))
    expect(main().querySelector('.missing')).not.toBeNull()
  })
})

describe('the page reaches nothing on the network (anti-goal 3)', () => {
  it('no element but a link names a web address', async () => {
    md([
      '![x](https://e.test/a.png)', '<img src="https://e.test/b.png">', '<svg><image href="https://e.test/c"/></svg>',
      '<audio src="https://e.test/d.mp3"></audio>', '<iframe src="https://e.test/e"></iframe>', '<object data="https://e.test/f"></object>',
      '<link rel="stylesheet" href="https://e.test/g.css">', '<div style="background:url(https://e.test/h)">x</div>',
      '[ok](https://e.test/link)', '<img srcset="https://e.test/i 2x">', '<video poster="https://e.test/j"></video>',
    ].join('\n\n'))
    await settle()
    for (const el of document.querySelectorAll('*')) {
      if (el.localName === 'a') continue
      for (const attr of el.attributes) expect(attr.value, el.outerHTML).not.toMatch(/e\.test/)
    }
  })
})

describe('a document cannot reach into the page around it', () => {
  it('nothing of it is laid over the page', () => {
    md('<a href="https://e.test/p" style="position:fixed;inset:0;z-index:9;opacity:0">x</a>\n\n<div style="position:absolute">y</div>')
    for (const el of main().querySelectorAll('[style]')) expect(el.getAttribute('style'), el.outerHTML).not.toMatch(/position|z-index|inset/)
  })
  it('its ids are not the page\'s', () => {
    md('<div id="toast">x</div>\n\n<p id="outline-button">y</p>')
    expect(document.querySelectorAll('#toast').length).toBe(1)
    expect(document.querySelectorAll('#outline-button').length).toBe(1)
  })
  it('a footnote still goes to its note', () => {
    md('正文[^1]\n\n[^1]: 注释')
    vi.mocked(Element.prototype.scrollIntoView).mockClear()
    ;(main().querySelector('sup a') as HTMLElement).click()
    const target = vi.mocked(Element.prototype.scrollIntoView).mock.contexts.at(-1) as Element
    expect(target.textContent).toContain('注释')
  })
})

describe('scripts in a document do not run (anti-goal 4)', () => {
  it('neither a script nor a handler', async () => {
    md('<script>window.pwned = 1</script>\n\n<img src=x onerror="window.pwned = 2">\n\n<a href="javascript:window.pwned=3">x</a>')
    await settle()
    for (const img of main().querySelectorAll('img')) img.dispatchEvent(new Event('error'))
    expect(document.querySelector('#doc script')).toBeNull()
    expect((window as unknown as { pwned?: number }).pwned).toBeUndefined()
    expect(main().innerHTML).not.toMatch(/onerror|javascript:/)
  })
  it('a rapp-do: link that the document wrote is no link', () => {
    md('[写卡片](rapp-do:ask-card)')
    expect(main().querySelector('a[href^="rapp-do:"]')).toBeNull()
  })
})

describe('frontmatter', () => {
  it('is folded and not the text', () => {
    md('---\ntitle: 标题\n---\n# 正文')
    const fold = main().querySelector('details.frontmatter') as HTMLDetailsElement
    expect(fold.open).toBe(false)
    expect(fold.querySelector('pre')?.textContent).toBe('title: 标题')
    expect(main().querySelector('h1')?.textContent).toBe('正文')
  })
})

describe('diagrams', () => {
  const flow = '```mermaid\nflowchart LR\n A[中文开始] --> B[完成]\n```'
  it('a mermaid block is drawn in the text', () => {
    md(flow)
    const svg = main().querySelector('figure.diagram svg')
    expect(svg?.textContent).toContain('中文开始')
  })
  it('one that cannot be drawn keeps its code and says why', () => {
    md('```mermaid\nthis is not a diagram\n```')
    expect(main().querySelector('figure.diagram pre')?.textContent).toContain('this is not a diagram')
    expect(main().querySelector('.diagram-error')?.textContent).toMatch(/\S/)
  })
  it('a source of more than 50 000 characters is not drawn', () => {
    md('```mermaid\nflowchart TD\n A[' + 'x'.repeat(50_000) + ']\n```')
    expect(main().querySelector('figure.diagram svg')).toBeNull()
    expect(main().querySelector('.diagram-error')).not.toBeNull()
  })
  it('follows the system into dark', () => {
    md(flow)
    const before = (main().querySelector('figure.diagram svg') as SVGElement).style.getPropertyValue('--pele-bg')
    dark = true
    for (const f of themeListeners) f()
    const after = (main().querySelector('figure.diagram svg') as SVGElement).style.getPropertyValue('--pele-bg')
    expect(after).not.toBe(before)
  })
})

describe('the outline', () => {
  const doc = '# 一\n\n正文\n\n## 二\n\n> ## 引用里的\n\n## 三'
  it('lists the headings that headings.ts finds', async () => {
    md(doc)
    await settle()
    const button = document.querySelector('#outline-button') as HTMLElement
    expect(button.hidden).toBe(false)
    button.click()
    const items = document.querySelectorAll('#outline li')
    expect(items.length).toBe(extractTocHeadings(doc).length)
    ;(items[2].querySelector('a') as HTMLElement).click()
    expect(Element.prototype.scrollIntoView).toHaveBeenCalled()
    const target = vi.mocked(Element.prototype.scrollIntoView).mock.contexts.at(-1) as Element
    expect(target.textContent).toBe('三')
  })
  it('a heading written in HTML does not shift the outline', async () => {
    md('<h1 align="center">名字</h1>\n\n# 甲\n\n# 乙')
    await settle()
    ;(document.querySelector('#outline-button') as HTMLElement).click()
    vi.mocked(Element.prototype.scrollIntoView).mockClear()
    ;([...document.querySelectorAll('#outline a')].find(a => a.textContent === '乙') as HTMLElement).click()
    const target = vi.mocked(Element.prototype.scrollIntoView).mock.contexts.at(-1) as Element
    expect(target.textContent).toBe('乙')
  })
  it('one heading has no outline', async () => {
    md('# 只有一个')
    await settle()
    expect((document.querySelector('#outline-button') as HTMLElement).hidden).toBe(true)
  })
  it('a .toc.md takes its place, and its links go to the headings', async () => {
    md(doc)
    reader.beside({ card: null, toc: { text: '- [第三](#三)', old: true }, ask: null, said: null })
    await settle()
    ;(document.querySelector('#outline-button') as HTMLElement).click()
    expect(document.querySelector('#outline')?.textContent).toContain('文档后来改过')
    vi.mocked(Element.prototype.scrollIntoView).mockClear()
    ;([...document.querySelectorAll('#outline a')].find(a => a.textContent === '第三') as HTMLElement).click()
    const target = vi.mocked(Element.prototype.scrollIntoView).mock.contexts.at(-1) as Element
    expect(target.textContent).toBe('三')
  })
})

describe('the card', () => {
  it('is behind 「卡片」', () => {
    md('# x')
    reader.beside({ card: { text: '**结论**', old: true }, toc: null, ask: null, said: null })
    const button = [...document.querySelectorAll('#bar button')].find(b => b.textContent === '卡片') as HTMLElement
    button.click()
    const sheet = document.querySelector('#sheet')!
    expect(sheet.querySelector('strong')?.textContent).toBe('结论')
    expect(sheet.textContent).toContain('文档后来改过')
  })
  it('「生成卡片」 is a rapp-do: link', () => {
    md('# x')
    reader.beside({ card: null, toc: null, ask: 'can', said: null })
    const ask = document.querySelector('#bar a[href="rapp-do:ask-card"]')
    expect(ask?.textContent).toBe('生成卡片')
  })
  it('cannot be tapped again while asking', () => {
    md('# x')
    reader.beside({ card: null, toc: null, ask: 'asking', said: null })
    const ask = document.querySelector('#bar a[href="rapp-do:ask-card"]') as HTMLElement
    expect(ask.getAttribute('aria-disabled')).toBe('true')
    const click = new MouseEvent('click', { bubbles: true, cancelable: true })
    ask.dispatchEvent(click)
    expect(click.defaultPrevented).toBe(true)
  })
  it('says what came of asking', () => {
    md('# x')
    reader.beside({ card: null, toc: null, ask: null, said: '已经请它写了，写好会出现在这里' })
    expect(document.querySelector('#bar')?.textContent).toContain('已经请它写了')
  })
})

describe('links', () => {
  it('one outside the directory goes nowhere and says so', () => {
    md('[上面](../x.md)')
    const a = main().querySelector('a') as HTMLElement
    const click = new MouseEvent('click', { bubbles: true, cancelable: true })
    a.dispatchEvent(click)
    expect(click.defaultPrevented).toBe(true)
    expect(document.querySelector('#toast')?.textContent).toBe('这里打不开这个链接')
  })
  it('one beside it is a link into the directory', () => {
    md('[旁边](sub/b.md)')
    expect(main().querySelector('a')?.getAttribute('href')).toBe(base + 'sub/b.md')
  })
  it('a footnote reference scrolls to its note', () => {
    md('正文[^1]\n\n[^1]: 注释')
    const click = new MouseEvent('click', { bubbles: true, cancelable: true })
    main().querySelector('sup a')!.dispatchEvent(click)
    expect(click.defaultPrevented).toBe(true)
  })
})

describe('a big document', () => {
  it('shows its head at once and the rest soon after', async () => {
    const para = '这是一段用来撑大文档的文字，里面有 **粗体** 和 `代码`。\n\n'
    const text = '# 开头\n\n' + para.repeat(Math.ceil(1_000_000 / para.length)) + '# 结尾\n'
    md(text)
    expect(main().querySelector('h1')?.textContent).toBe('开头')
    expect(main().textContent).not.toContain('结尾')
    for (let i = 0; i < 100 && !main().textContent!.includes('结尾'); i++) await settle()
    expect(main().textContent).toContain('结尾')
  })
  it('a second document replaces the first, batches and all', async () => {
    const para = '字\n\n'
    md('# 旧\n\n' + para.repeat(60_000))
    md('# 新')
    for (let i = 0; i < 20; i++) await settle()
    expect(main().textContent).not.toContain('旧')
    expect(main().textContent).not.toContain('字')
  })
})

describe('a card keeps its lines, as on the viewer', () => {
  it('opened by itself', () => {
    reader.show({ kind: 'markdown', name: 'x.card.md', ext: 'md', text: '结论\n第二行', lines: true }, base)
    expect(main().querySelector('p')?.innerHTML).toBe('结论<br>第二行')
  })
  it('behind 「卡片」', () => {
    md('# x')
    reader.beside({ card: { text: '一\n二', old: false, lines: true }, toc: null, ask: null, said: null })
    ;([...document.querySelectorAll('#bar button')].find(b => b.textContent === '卡片') as HTMLElement).click()
    expect(document.querySelector('#sheet p')?.innerHTML).toBe('一<br>二')
  })
  it('a document does not', () => {
    md('结论\n第二行')
    expect(main().querySelector('p')?.innerHTML).toBe('结论第二行')
  })
})

describe('text', () => {
  it('is coloured by its extension and not read as Markdown', () => {
    reader.show({ kind: 'text', name: 'a.rs', ext: 'rs', text: '# x\nfn main() {}' }, base)
    expect(main().querySelector('.hljs-keyword')).not.toBeNull()
    expect(main().querySelector('h1')).toBeNull()
    expect(main().textContent).toContain('# x')
  })
})

describe('tell', () => {
  it('shows a line for a while', () => {
    vi.useFakeTimers()
    reader.tell('这个文件没有取来')
    const toast = document.querySelector('#toast') as HTMLElement
    expect(toast.hidden).toBe(false)
    expect(toast.textContent).toBe('这个文件没有取来')
    vi.advanceTimersByTime(3500)
    expect(toast.hidden).toBe(true)
  })
})
