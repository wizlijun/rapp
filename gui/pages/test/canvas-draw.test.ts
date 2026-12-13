import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import derivedText from './fixtures/progress.scene.canvas?raw'
import { openUrl } from '../src/canvas/urls'
import type { CanvasEdge, CanvasNode, Scene } from '../src/canvas/types'
import { el, exampleScene, mount } from './canvas-helpers'

const node = (id: string) => exampleScene().nodes.find((n) => n.id === id)!
const q = (id: string, sel: string) => el(id)!.querySelector<HTMLElement>(sel)
const qa = (id: string, sel: string) => [...el(id)!.querySelectorAll<HTMLElement>(sel)]
const text = (id: string, sel: string) => q(id, sel)?.textContent
const edgeEl = (id: string) => [...document.querySelectorAll<SVGGElement>('g.edge')].find((g) => g.dataset.edge === id)
const EDGE = 'c2/l/250068177-1797160200-01'
const card = (id: string, rapp: Record<string, unknown>): CanvasNode =>
  ({ id, type: 'text', x: 20, y: 700, width: 200, height: 56, rapp: { v: 1, role: 'card', frame: 'c2', record: 'r-' + id, ...rapp } })

// jsdom has no canvas; Pele measures the text diagrams' words without one (as in pele-renderer.test.ts).
beforeAll(() => { vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null) })
afterEach(() => document.documentElement.removeAttribute('style'))

describe('frames', () => {
  it('frames have a header', () => {
    mount()
    expect(text('c1', '.fh .lb')).toBe('谁在何时交付')
    expect(text('c1', '.fh .chip')).toBe('时间线')
    expect(text('c1', '.fh .corner')).toBe('3 条，最新 18:20')
    expect(text('c2', '.fh .chip')).toBe('看板')
    expect(text('c2', '.fh .corner')).toBe('2 条，最新 20:06')
    expect(document.querySelector('.grip')).toBeNull()
    expect(document.querySelector('.handle')).toBeNull()
  })

  it('frames that can be dragged have a grip and a handle', () => {
    mount({ drag: true })
    expect(text('c1', '.fh .grip')).toBe('⠿')
    expect(q('c1', '.fh')!.firstElementChild!.className).toBe('grip')
    expect(el('c1')!.lastElementChild!.className).toBe('handle')
  })

  it('time ticks and lane lines', () => {
    mount()
    // Ticks map like the cards (R3): onto [lo, hi - CARD_W] = [152, 740].
    const ticks = qa('c1', '.deco .tick')
    expect(ticks).toHaveLength(8)
    expect([ticks[0].textContent, ticks[0].style.left]).toEqual(['12-13 09:00', '176px'])
    expect([ticks[7].textContent, ticks[7].style.left]).toEqual(['06:00', '691px'])
    expect(qa('c1', '.deco .tickline').map((t) => t.style.left)).toEqual(ticks.map((t) => t.style.left))
    expect(qa('c1', '.deco .rowline').map((r) => r.style.top)).toEqual(['120px', '200px'])
    expect(qa('c2', '.deco .coldiv').map((r) => r.style.left)).toEqual(['240px', '480px', '720px'])
    expect(qa('c2', '.tick')).toHaveLength(0)
  })

  it('a time axis down: ticks below the lanes across', () => {
    const { api } = mount()
    const f: CanvasNode = { id: 'v', type: 'group', x: 100, y: 1000, width: 400, height: 600, label: '竖的',
      rapp: { v: 1, role: 'frame', template: 'lanes', data: { count: 0, y: { axis: 'time', from: 1797120000, to: 1797206400, scale: 'day' } } } }
    const head: CanvasNode = { id: 'v/x/a', type: 'text', x: 120, y: 1040, width: 360, height: 32,
      rapp: { v: 1, role: 'lane', frame: 'v', axis: 'x', data: { label: 'a', count: 0 } } }
    api.set({ nodes: [f, head], edges: [] })
    // lo = 1072 + 12, hi = 1580 - CARD_H: 09:00 at 1084 + 18, 06:00 at 1084 + 403; relative to the frame's top.
    const ticks = qa('v', '.deco .tick.y')
    expect(ticks).toHaveLength(8)
    expect([ticks[0].textContent, ticks[0].style.top]).toEqual(['12-13 09:00', '102px'])
    expect([ticks[7].textContent, ticks[7].style.top]).toEqual(['06:00', '487px'])
    expect(qa('v', '.deco .tickline.y').map((t) => t.style.top)).toEqual(ticks.map((t) => t.style.top))
    expect(qa('v', '.tick.x')).toHaveLength(0)
  })

  it('a text diagram container is named by its source', () => {
    const { api } = mount()
    const f: CanvasNode = { id: 'g', type: 'group', x: 0, y: 0, width: 300, height: 400, label: '数据怎么走',
      rapp: { v: 1, role: 'frame', template: 'board', source: { file: 'docs/arch.mmd' } } }
    const d: CanvasNode = { id: 'g/d', type: 'text', x: 20, y: 40, width: 260, height: 340, text: 'graph TD\nA-->B',
      rapp: { v: 1, role: 'diagram', frame: 'g', data: { path: 'docs/arch.mmd', modified: 1797150000 } } }
    api.set({ nodes: [f, d], edges: [] })
    expect(text('g', '.chip')).toBe('文本图')
    expect(text('g', '.corner')).toBe('改于 16:20')
    expect(q('g/d', 'svg')).not.toBeNull()
  })

  it('an error frame says why', () => {
    const { api } = mount()
    const f: CanvasNode = { id: 'bad', type: 'group', x: 0, y: 0, width: 400, height: 200, label: '坏的',
      rapp: { v: 1, role: 'frame', template: 'nope', data: { count: 0, error: '没有叫 nope 的模板' } } }
    api.set({ nodes: [f], edges: [] })
    expect(text('bad', '.ferr')).toBe('没有叫 nope 的模板')
    expect(text('bad', '.corner')).toBe('')
  })

  it('a frame with older records folded keeps its header clear of the +N', () => {
    const { api } = mount()
    expect(el('c2')!.classList.contains('more')).toBe(false)
    const c2 = el('c2')
    api.patch({ v: 1, seq: 10, upsert: { nodes: [{ id: 'c2/more', type: 'text', x: 860, y: 346, width: 80, height: 28, text: '+3',
      rapp: { v: 1, role: 'card', frame: 'c2', record: '', data: { title: '+3', more: 3 } } }] } })
    expect(el('c2')).toBe(c2)
    expect(el('c2')!.classList.contains('more')).toBe(true)
  })

  it('frame decoration follows its lanes', () => {
    const { api } = mount()
    const c1 = el('c1')
    const c2 = el('c2')
    api.patch({ v: 1, seq: 10, remove: { nodes: ['c1/y/你'] } })
    expect(qa('c1', '.rowline')).toHaveLength(1)
    expect(el('c1')).toBe(c1)

    // A lane that moves to the other frame: both frames draw their lines again, neither element is replaced.
    const lane = node('c1/y/Windows 上的 Host')
    api.patch({ v: 1, seq: 11, upsert: { nodes: [{ ...lane, x: 0, y: 700, rapp: { ...lane.rapp!, frame: 'c2', axis: 'x' } }] } })
    expect(qa('c1', '.rowline')).toHaveLength(0)
    expect(qa('c2', '.coldiv')).toHaveLength(4)
    expect(el('c1')).toBe(c1)
    expect(el('c2')).toBe(c2)
  })

  it('a frame named in a patch is drawn anew with its lanes', () => {
    const { api } = mount()
    const c1 = el('c1')
    const f = node('c1')
    api.patch({ v: 1, seq: 10, upsert: { nodes: [{ ...f, rapp: { ...f.rapp!, data: { ...f.rapp!.data, count: 4, latest: 1797163000 } } }] } })
    expect(el('c1')).not.toBe(c1)
    expect(text('c1', '.corner')).toBe('4 条，最新 19:56')
    expect(qa('c1', '.rowline')).toHaveLength(2)
    expect(qa('c1', '.tick')).toHaveLength(8)
  })
})

describe('lanes', () => {
  it('lane heads count and limit', () => {
    const { api } = mount()
    const doing = el('c2/x/doing')!
    expect(doing.classList.contains('lane')).toBe(true)
    expect(doing.classList.contains('x')).toBe(true)
    expect(text('c2/x/doing', '.lb')).toBe('进行中')
    expect(text('c2/x/doing', '.n')).toBe('1 / 3')
    expect(doing.classList.contains('over')).toBe(false)
    expect(q('c2/x/doing', '.ov')).toBeNull()
    expect(el('c1/y/你')!.classList.contains('y')).toBe(true)
    expect(text('c1/y/你', '.n')).toBe('1 条')

    const lane = node('c2/x/doing')
    api.patch({ v: 1, seq: 10, upsert: { nodes: [{ ...lane, color: '1',
      rapp: { ...lane.rapp!, data: { label: '进行中', count: 4, limit: 3 }, style: { tone: 'bad' } } }] } })
    expect(el('c2/x/doing')!.classList.contains('over')).toBe(true)
    expect(text('c2/x/doing', '.ov')).toBe('超了 1 张')
    expect(text('c2/x/doing', '.n')).toBe('4 / 3')
  })

  it('a bad lane without a limit only changes colour', () => {
    const { api } = mount()
    const lane = node('c2/x/todo')
    api.patch({ v: 1, seq: 10, upsert: { nodes: [{ ...lane, rapp: { ...lane.rapp!, style: { tone: 'bad' } } }] } })
    expect(el('c2/x/todo')!.classList.contains('over')).toBe(true)
    expect(q('c2/x/todo', '.ov')).toBeNull()
    expect(text('c2/x/todo', '.n')).toBe('1')
  })
})

describe('cards', () => {
  it('historic cards', () => {
    const { api } = mount()
    const item = 'c2/k/item:RAPP-261213-01'
    expect(text(item, '.t')).toBe('中心服务加 gather')
    expect(text(item, '.s .sub')).toBe('Mac 上的 Host')
    expect(text(item, '.bd')).toBe('High')
    // The badge is drawn right before the title, which stops short of it (canvas.css floats it).
    expect(q(item, '.bd')!.nextElementSibling).toBe(q(item, '.t'))
    // A title that fits has no tooltip.
    expect(el(item)!.hasAttribute('title')).toBe(false)
    expect(el(item)!.getAttribute('aria-label')).toBe('看汇报：中心服务加 gather')
    expect(el(item)!.getAttribute('href')).toBe(openUrl(item))

    const win = 'c1/r/462920235-1797153600-01'
    expect(q(win, '.tone.ok')).not.toBeNull()
    expect(text(win, '.bd')).toBe('delivery')
    expect(qa(win, '.lk span').map((s) => s.textContent)).toEqual(['>_', '#3cf4f28'])
    expect(q(win, '.sub')).toBeNull()
    const n = node(win)
    api.patch({ v: 1, seq: 10, upsert: { nodes: [{ ...n, rapp: { ...n.rapp!, data: { ...n.rapp!.data, at: 1797153600 } } }] } })
    expect(text(win, '.s .sub')).toBe('17:20')

    expect(q('c2/k/item:RAPP-261213-02', '.tone')).toBeNull()
  })

  it('value, unit and every ref', () => {
    const { api } = mount()
    api.patch({ v: 1, seq: 10, upsert: { nodes: [card('c2/k/m', {
      data: { title: '主干的测试', value: 97.5, unit: '%', sub: '目标 99' },
      ref: { session: '1/2T00', commit: '0123456789abcdef', file: 'docs/a.md', url: 'https://e.test' } })] } })
    expect(text('c2/k/m', '.s .v')).toBe('97.5')
    expect(text('c2/k/m', '.s .u')).toBe('%')
    expect(text('c2/k/m', '.s .sub')).toBe('目标 99')
    expect(qa('c2/k/m', '.lk span').map((s) => s.textContent)).toEqual(['>_', '#0123456', '文件', '网址'])
  })

  it('a value that is not text or a number is shown as JSON', () => {
    const { api } = mount()
    api.patch({ v: 1, seq: 10, upsert: { nodes: [card('c2/k/o', { data: { title: 'o', value: { a: 1 } } }), card('c2/k/b', { data: { title: 'b', value: false } })] } })
    expect(text('c2/k/o', '.v')).toBe('{"a":1}')
    expect(text('c2/k/b', '.v')).toBe('false')
    api.patch({ v: 1, seq: 11, upsert: { nodes: [card('c2/k/w', { data: { title: 'w', badge: { a: 1 } }, ref: { commit: 7 } })] } })
    expect(text('c2/k/w', '.bd')).toBe('{"a":1}')
    expect(q('c2/k/w', '.lk')).toBeNull()
    const lane = node('c2/x/todo')
    api.patch({ v: 1, seq: 12, upsert: { nodes: [{ ...lane, rapp: { ...lane.rapp!, value: { b: 2 } as unknown as string, data: { count: 1 } } }] } })
    expect(text('c2/x/todo', '.lb')).toBe('{"b":2}')
  })

  it('a title that may be cut is whole in the tooltip', () => {
    const { api } = mount()
    const long = '把画布页的拖动、拉大容器和松手以后的写回都在三台设备上试一遍'
    api.patch({ v: 1, seq: 10, upsert: { nodes: [card('c2/k/long', { data: { title: long } }), card('c2/k/short', { data: { title: '我的' } })] } })
    expect(el('c2/k/long')!.title).toBe(long)
    expect(el('c2/k/short')!.hasAttribute('title')).toBe(false)
    // A badge or the personal mark leaves less room.
    const mid = 'Windows 门禁跑通了'
    api.patch({ v: 1, seq: 11, upsert: { nodes: [card('c2/k/mid', { data: { title: mid } })] } })
    expect(el('c2/k/mid')!.hasAttribute('title')).toBe(false)
    api.patch({ v: 1, seq: 12, upsert: { nodes: [card('c2/k/mid', { data: { title: mid, badge: 'delivery' }, style: { personal: true } })] } })
    expect(el('c2/k/mid')!.title).toBe(mid)
  })

  it('personal cards are marked', () => {
    const { api } = mount()
    api.patch({ v: 1, seq: 10, upsert: { nodes: [card('c2/k/p', { data: { title: '我的' }, style: { personal: true } })] } })
    const p = el('c2/k/p')!
    expect(p.classList.contains('personal')).toBe(true)
    expect(q('c2/k/p', '.ear')).not.toBeNull()
    expect(text('c2/k/p', '.pc')).toBe('个人')
    for (const other of document.querySelectorAll<HTMLElement>('.card')) {
      if (other === p) continue
      expect(other.classList.contains('personal')).toBe(false)
      expect(other.querySelector('.ear, .pc')).toBeNull()
    }
  })

  it('the +N card is not a link', () => {
    const { api } = mount()
    api.patch({ v: 1, seq: 10, upsert: { nodes: [{ id: 'c1/more', type: 'text', x: 860, y: 6, width: 80, height: 28, text: '+3',
      rapp: { v: 1, role: 'card', frame: 'c1', record: '', data: { title: '+3', more: 3 } } }] } })
    const more = el('c1/more')!
    expect(more.tagName).toBe('DIV')
    expect(more.classList.contains('card')).toBe(true)
    expect(more.classList.contains('more')).toBe(true)
    expect(more.textContent).toBe('+3')
    expect(more.hasAttribute('href')).toBe(false)
  })

  it('a card whose key ends in /more is still a card', () => {
    const { api } = mount()
    api.patch({ v: 1, seq: 10, upsert: { nodes: [card('c2/k/x/more', { data: { title: '一件事' } })] } })
    expect(el('c2/k/x/more')!.getAttribute('href')).toBe(openUrl('c2/k/x/more'))
    expect(el('c2/k/x/more')!.classList.contains('more')).toBe(false)
  })

  it('record text is text, not markup', () => {
    const { api } = mount()
    const title = '<img src=x onerror="alert(1)">**粗**'
    api.patch({ v: 1, seq: 10, upsert: { nodes: [card('c2/k/x', { data: { title, sub: '<b>x</b>', badge: '<i>b</i>' } })] } })
    const c = el('c2/k/x')!
    expect(c.querySelector('img, b, i, strong')).toBeNull()
    expect(text('c2/k/x', '.t')).toBe(title)
    expect(text('c2/k/x', '.sub')).toBe('<b>x</b>')
    expect(c.getAttribute('aria-label')).toBe('看汇报：' + title)
  })
})

describe('human nodes', () => {
  it('human nodes', () => {
    const { api } = mount()
    expect(text('t1', 'h2')).toBe('0.16')
    expect(el('t1')!.classList.contains('tnode')).toBe(true)
    api.patch({ v: 1, seq: 10, upsert: { nodes: [
      { id: 't2', type: 'text', x: 0, y: 900, width: 200, height: 80, text: '看 [x](https://e.test)', color: '#123456' },
      { id: 't3', type: 'text', x: 0, y: 800, width: 200, height: 80,
        text: '<svg><a xlink:href="https://evil.test"><text>hi</text></a><a href="https://evil.test"><text>yo</text></a></svg>' },
      { id: 'f 1', type: 'file', x: 0, y: 1000, width: 200, height: 60, file: 'docs/a.md' },
      { id: 'l1', type: 'link', x: 0, y: 1100, width: 200, height: 60, url: 'https://e.test', color: '5' },
    ] } })
    const a = q('t2', 'a')!
    expect(a.textContent).toBe('x')
    expect(a.hasAttribute('href')).toBe(false)
    expect(el('t2')!.style.borderColor).toBe('rgb(18, 52, 86)')
    // SVG links in what people wrote lose their address too, xlink:href or href.
    expect(el('t3')!.textContent).toContain('hi')
    for (const x of el('t3')!.querySelectorAll('*')) expect([...x.attributes].map((a) => a.localName)).not.toContain('href')
    const f = el('f 1')!
    expect([f.tagName, f.className.includes('fnode'), f.getAttribute('href')]).toEqual(['A', true, openUrl('f 1')])
    expect(text('f 1', '.w')).toBe('文件')
    expect(f.textContent).toContain('docs/a.md')
    const l = el('l1')!
    expect([l.tagName, l.className.includes('lnode'), l.getAttribute('href')]).toEqual(['A', true, openUrl('l1')])
    expect(text('l1', '.w')).toBe('网址')
    expect(l.textContent).toContain('https://e.test')
    expect(l.style.borderColor).toBe('rgb(79, 193, 201)')
  })
})

describe('edges', () => {
  it('edges', () => {
    const { api } = mount()
    const derived = edgeEl(EDGE)!
    expect(derived.classList.contains('derived')).toBe(true)
    expect(derived.querySelector('path')!.getAttribute('marker-end')).toBe('url(#arrow)')
    expect(derived.querySelector('path')!.hasAttribute('marker-start')).toBe(false)
    expect(derived.querySelector('text')!.textContent).toBe('depends')
    // From the right middle of one card to the left middle of the other, a curve 60 out of each side.
    expect(derived.querySelector('path')!.getAttribute('d')).toBe('M 220 456 C 280 456, 200 456, 260 456')
    expect(document.querySelector('svg.edges > defs marker#arrow')).not.toBeNull()

    const human: CanvasEdge = { id: 'e1', fromNode: 't1', toNode: 'c1', toEnd: 'none' }
    const both: CanvasEdge = { id: 'e2', fromNode: 't1', toNode: 'c2', fromEnd: 'arrow' }
    const lost: CanvasEdge = { id: 'e3', fromNode: 't1', toNode: 'nope' }
    api.patch({ v: 1, seq: 10, upsert: { edges: [human, both, lost] } })
    const e1 = edgeEl('e1')!
    expect(e1.querySelector('path')!.hasAttribute('marker-end')).toBe(false)
    expect(e1.classList.contains('derived')).toBe(false)
    expect(e1.querySelector('text')).toBeNull()
    // t1 (1000, 0, 280×120) is right of c1 (0, 0, 960×300): from t1's left to c1's right.
    expect(e1.querySelector('path')!.getAttribute('d')).toBe('M 1000 60 C 940 60, 1020 150, 960 150')
    const e2 = edgeEl('e2')!.querySelector('path')!
    expect([e2.getAttribute('marker-start'), e2.getAttribute('marker-end')]).toEqual(['url(#arrow-start)', 'url(#arrow)'])
    expect(edgeEl('e3')).toBeUndefined()
    // set again keeps the arrow's definition.
    api.set(exampleScene())
    expect(document.querySelector('svg.edges > defs marker#arrow')).not.toBeNull()
  })

  it('an edge picks the sides it does not name', () => {
    const { api } = mount()
    const box = (id: string, x: number, y: number): CanvasNode => ({ id, type: 'text', x, y, width: 100, height: 50, text: id })
    api.set({ nodes: [box('a', 0, 0), box('b', 20, 300)], edges: [{ id: 'ab', fromNode: 'a', toNode: 'b' }] })
    expect(edgeEl('ab')!.querySelector('path')!.getAttribute('d')).toBe('M 50 50 C 50 110, 70 240, 70 300')
  })
})

describe('scenes', () => {
  it('an empty scene says so', () => {
    const { api } = mount()
    const empty = document.querySelector<HTMLElement>('#stage .empty')!
    expect(empty.hidden).toBe(true)
    api.set({ nodes: [], edges: [] })
    expect(empty.hidden).toBe(false)
    expect(empty.textContent).toBe('这张画布上还没有图。在电脑上运行 rapp canvas add 加一个。')
    api.set(exampleScene())
    expect(empty.hidden).toBe(true)
  })

  it('a derived scene draws every node and never says undefined', () => {
    const { api } = mount({ drag: true })
    const scene = JSON.parse(derivedText) as Scene
    api.set(scene)
    for (const n of scene.nodes) expect(el(n.id), n.id).not.toBeNull()
    for (const e of scene.edges) expect(edgeEl(e.id), e.id).toBeDefined()
    const words = document.getElementById('stage')!.textContent!
    expect(words).not.toMatch(/undefined|null|NaN|\[object/)
    const first = scene.nodes.find((n) => n.rapp?.role === 'card' && n.rapp.frame === 'c1')!
    expect(text(first.id, '.sub')).toMatch(/^\d\d-\d\d \d\d:\d\d$|^\d\d:\d\d$/)
  })
})
