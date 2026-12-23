// Pictures in file nodes (WIZ-261224-76): which paths the page shows, the bar until the picture is in or why it never
// will be, the picture put in once in sight and decoded, never the SVG's text in the page.
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest'
import { createCanvas } from '../src/canvas/canvas'
import { Pictures, picturePath, whyWords } from '../src/canvas/images'
import type { CanvasApi, CanvasNode, Scene } from '../src/canvas/types'
import { openUrl } from '../src/canvas/urls'
import { el } from './canvas-helpers'

describe('picturePath', () => {
  it('takes a picture path relative to the repo', () => {
    for (const p of ['docs/model/13-决策记录.svg', 'a.SVG', 'x/y.png', 'x/y.jpg', 'x/y.JPEG', 'x/y.webp', 'x/a b%2e.svg']) {
      expect(picturePath(p), p).toEqual({ path: p })
    }
  })
  it('leaves what is not a picture alone', () => {
    for (const p of ['docs/a.md', 'a.svg.txt', 'a.gif', 'svg', '', undefined, 3]) expect(picturePath(p), String(p)).toBeNull()
  })
  it('refuses .. out of the repo', () => {
    for (const p of ['../a.svg', 'docs/../../a.svg', 'docs/..', 'a/../b.png']) {
      if (picturePath(p) !== null) expect(picturePath(p), p).toEqual({ refused: 'outside' })
    }
    expect(picturePath('../a.svg')).toEqual({ refused: 'outside' })
    expect(picturePath('a/../b.png')).toEqual({ refused: 'outside' })
  })
  it('refuses absolute paths', () => {
    for (const p of ['/etc/a.svg', '/Users/x/a.png', 'C:\\x\\a.png', 'c:/x/a.png', '\\\\server\\a.png', '~/a.png']) {
      expect(picturePath(p), p).toEqual({ refused: 'absolute' })
    }
  })
  it('refuses addresses', () => {
    for (const p of ['https://e.test/a.svg', 'http://e.test/a.png', 'file:///etc/a.svg', 'data:image/svg+xml,x.svg', 'rapp-do:open?node=a.svg', 'javascript:a.svg']) {
      expect(picturePath(p), p).toEqual({ refused: 'url' })
    }
  })
  it('refuses paths written wrong', () => {
    for (const p of ['docs//a.svg', './a.svg', 'docs/./a.svg', 'docs\\a.svg']) expect(picturePath(p), p).toEqual({ refused: 'bad' })
  })
  it('says why in words', () => {
    expect(whyWords('not_found')).toBe('文件不存在')
    expect(whyWords('outside')).toBe('路径跳出了仓库')
    expect(whyWords('url')).toContain('网址')
    expect(whyWords('absolute')).toContain('绝对路径')
    expect(whyWords('decode')).toBe('格式不认识')
    expect(whyWords('something else')).toBe('读不到这个文件')
  })
})

describe('Pictures', () => {
  it('keeps an answer, and an answer the same changes nothing', () => {
    const p = new Pictures()
    expect(p.put({ 'a.png': { type: 'image/png', data: 'AAAA' } })).toEqual(['a.png'])
    expect(p.of('a.png')).toEqual({ src: 'data:image/png;base64,AAAA' })
    expect(p.put({ 'a.png': { type: 'image/png', data: 'AAAA' } })).toEqual([])
    expect(p.put({ 'a.png': { error: 'not_found' } })).toEqual(['a.png'])
    expect(p.put({ 'a.png': { error: 'not_found' } })).toEqual([])
    expect(p.of('a.png')).toEqual({ error: 'not_found' })
  })
  it('takes nothing but the five types in base64', () => {
    const p = new Pictures()
    p.put({ a: { type: 'text/html', data: 'AAAA' }, b: { type: 'image/svg+xml', data: 'AA"><script>' }, c: {} as never })
    for (const k of ['a', 'b', 'c']) expect(p.of(k), k).toEqual({ error: 'decode' })
  })
})

// ---- on the page ----------------------------------------------------------------------------------------------------

const SVG_WITH_SCRIPT = '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" onload="window.__ran=1">' +
  '<script>window.__ran=2</script><a href="https://evil.test"><text id="t" x="0" y="20">hi</text></a></svg>'
const b64 = (s: string) => btoa(unescape(encodeURIComponent(s)))

const file = (id: string, path: string, x = 0, y = 0): CanvasNode => ({ id, type: 'file', x, y, width: 400, height: 300, file: path })
const scene = (nodes: CanvasNode[], from = 'a.canvas'): Scene => ({ nodes, edges: [], rapp: { v: 1, kind: 'scene', from } })

let api: CanvasApi
let go: Mock<(url: string) => void>
const flush = () => new Promise((r) => setTimeout(r, 0))

function page(nodes: CanvasNode[]) {
  document.body.replaceChildren()
  go = vi.fn()
  api = createCanvas(document, { go, now: () => 0 })
  const stage = document.getElementById('stage')!
  Object.defineProperty(stage, 'clientWidth', { configurable: true, get: () => 1000 })
  Object.defineProperty(stage, 'clientHeight', { configurable: true, get: () => 800 })
  api.set(scene(nodes))
}

beforeEach(() => {
  delete (window as { __ran?: number }).__ran
})
afterEach(() => {
  vi.restoreAllMocks()
  delete (HTMLImageElement.prototype as { decode?: unknown }).decode
})

/** img.decode, which jsdom has not. */
function stubDecode(fn: () => Promise<void>) {
  const f = vi.fn(fn)
  Object.defineProperty(HTMLImageElement.prototype, 'decode', { configurable: true, writable: true, value: f })
  return f
}

describe('a picture node', () => {
  it('is its bar until the picture comes, then the picture, still a tap to open the file', async () => {
    page([file('m', 'docs/model/a.svg')])
    const e = el('m')!
    expect([e.tagName, e.getAttribute('href'), e.dataset.pic]).toEqual(['A', openUrl('m'), 'docs/model/a.svg'])
    expect(e.classList.contains('pic')).toBe(true)
    expect(e.querySelector('.why')!.textContent).toBe('正在读图…')
    expect(e.querySelector('img')).toBeNull()
    api.patch({ v: 1, seq: 2, images: { 'docs/model/a.svg': { type: 'image/svg+xml', data: b64(SVG_WITH_SCRIPT) } } })
    await flush()
    const img = e.querySelector('img')!
    expect(img.getAttribute('src')).toBe('data:image/svg+xml;base64,' + b64(SVG_WITH_SCRIPT))
    expect(e.classList.contains('shown')).toBe(true)
    expect(e.getAttribute('href')).toBe(openUrl('m'))
    // The SVG is only an <img>'s source: none of its text is in the page, nothing of it ran, no address of it is anywhere.
    expect(document.querySelectorAll('.nodes svg, .nodes script, .nodes text').length).toBe(0)
    expect(document.body.innerHTML).not.toContain('evil.test')
    expect((window as { __ran?: number }).__ran).toBeUndefined()
    for (const x of e.querySelectorAll('*')) expect([...x.attributes].map((a) => a.localName)).not.toContain('href')
  })

  it('decodes before it is put in', async () => {
    let done!: () => void
    const decode = stubDecode(() => new Promise<void>((r) => { done = r }))
    page([file('m', 'a.png')])
    api.patch({ v: 1, seq: 2, images: { 'a.png': { type: 'image/png', data: 'AAAA' } } })
    await flush()
    expect(decode).toHaveBeenCalledTimes(1)
    expect(el('m')!.querySelector('img')).toBeNull()
    done()
    await flush()
    expect(el('m')!.querySelector('img')).not.toBeNull()
  })

  it('is its bar and why when the picture cannot be read or drawn', async () => {
    page([file('m', 'a.svg'), file('n', 'b.png', 500)])
    api.patch({ v: 1, seq: 2, images: { 'a.svg': { error: 'not_found' } } })
    await flush()
    expect(el('m')!.querySelector('.why')!.textContent).toBe('文件不存在')
    expect(el('m')!.classList.contains('bad')).toBe(true)
    expect(el('m')!.querySelector('img')).toBeNull()
    stubDecode(() => Promise.reject(new Error('EncodingError')))
    api.patch({ v: 1, seq: 3, images: { 'b.png': { type: 'image/png', data: 'AAAA' } } })
    await flush()
    await flush()
    expect(el('n')!.querySelector('.why')!.textContent).toBe('格式不认识')
    expect(el('n')!.querySelector('img')).toBeNull()
  })

  it('goes back to its bar when the file is gone, and the other nodes stay', async () => {
    page([file('m', 'a.svg'), file('n', 'b.svg', 500), { id: 't', type: 'text', x: 0, y: 400, width: 200, height: 60, text: '字' }])
    const ok = { type: 'image/svg+xml', data: b64(SVG_WITH_SCRIPT) }
    api.patch({ v: 1, seq: 2, images: { 'a.svg': ok, 'b.svg': ok } })
    await flush()
    expect(el('m')!.querySelector('img')).not.toBeNull()
    api.patch({ v: 1, seq: 3, images: { 'a.svg': { error: 'not_found' } } })
    await flush()
    expect(el('m')!.querySelector('img')).toBeNull()
    expect(el('m')!.classList.contains('shown')).toBe(false)
    expect(el('m')!.querySelector('.why')!.textContent).toBe('文件不存在')
    expect(el('n')!.querySelector('img')).not.toBeNull()
    expect(el('t')!.textContent!.trim()).toBe('字')
  })

  it('refuses a path out of the repo, an absolute one, an address: its bar says why and nothing is asked for', () => {
    page([file('a', '../secret.svg'), file('b', '/etc/x.png', 500), file('c', 'https://e.test/x.svg', 0, 400), file('d', 'docs/a.md', 500, 400)])
    expect(el('a')!.querySelector('.why')!.textContent).toBe('路径跳出了仓库')
    expect(el('b')!.querySelector('.why')!.textContent).toContain('绝对路径')
    expect(el('c')!.querySelector('.why')!.textContent).toContain('网址')
    for (const id of ['a', 'b', 'c']) {
      expect(el(id)!.classList.contains('bad'), id).toBe(true)
      expect(el(id)!.dataset.pic, id).toBeUndefined()
    }
    // A file that is no picture is the bar it always was.
    expect(el('d')!.classList.contains('pic')).toBe(false)
    expect(el('d')!.querySelector('.why')).toBeNull()
    // Bytes for a refused path are never drawn there.
    api.patch({ v: 1, seq: 2, images: { '../secret.svg': { type: 'image/svg+xml', data: 'AAAA' } } })
    expect(el('a')!.querySelector('img')).toBeNull()
  })

  it('is put in only once it is in sight', async () => {
    page([file('near', 'a.svg'), file('far', 'b.svg', 20000, 20000)])
    // The whole canvas is fitted into the window: zoomed in far on the near one (where it is drawn now), the far one is out
    // of sight.
    const ok = { type: 'image/svg+xml', data: b64(SVG_WITH_SCRIPT) }
    const stage = document.getElementById('stage')!
    const world = document.querySelector<HTMLElement>('.world')!
    const [, tx, ty] = /translate\(([-\d.e]+)px, ([-\d.e]+)px\)/.exec(world.style.transform)!.map(Number)
    for (let i = 0; i < 40; i++) {
      stage.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, ctrlKey: true, clientX: tx + 2, clientY: ty + 2, bubbles: true, cancelable: true }))
    }
    expect(document.querySelector('.zoom .v')!.textContent).toBe('400%')
    api.patch({ v: 1, seq: 2, images: { 'a.svg': ok, 'b.svg': ok } })
    await flush()
    const shown = ['near', 'far'].map((id) => el(id)!.querySelector('img') !== null)
    expect(shown.filter(Boolean).length).toBe(1)
    // Brought into sight (the app moved it next to the other), it comes in.
    const where = shown[0] ? 'far' : 'near'
    const other = shown[0] ? el('near')! : el('far')!
    const left = parseFloat(other.style.left), top = parseFloat(other.style.top)
    api.patch({ v: 1, seq: 3, upsert: { nodes: [file(where, where === 'far' ? 'b.svg' : 'a.svg', left, top)] } })
    await flush()
    expect(el(where)!.querySelector('img')).not.toBeNull()
  })

  it('keeps its picture through a set of the same canvas, not of another', async () => {
    page([file('m', 'a.svg')])
    api.patch({ v: 1, seq: 2, images: { 'a.svg': { type: 'image/svg+xml', data: b64(SVG_WITH_SCRIPT) } } })
    await flush()
    api.set(scene([file('m', 'a.svg')]))
    await flush()
    expect(el('m')!.querySelector('img')).not.toBeNull()
    api.set(scene([file('m', 'a.svg')], 'b.canvas'))
    await flush()
    expect(el('m')!.querySelector('img')).toBeNull()
    expect(el('m')!.querySelector('.why')!.textContent).toBe('正在读图…')
  })

  it('a tap on the picture opens the file, as before', async () => {
    page([file('m', 'a.svg')])
    api.patch({ v: 1, seq: 2, images: { 'a.svg': { type: 'image/svg+xml', data: b64(SVG_WITH_SCRIPT) } } })
    await flush()
    const img = el('m')!.querySelector('img')!
    const link = img.closest('a')!
    expect(link.getAttribute('href')).toBe(openUrl('m'))
    expect(img.draggable).toBe(false)
  })
})
