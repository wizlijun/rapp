import { afterEach, describe, expect, it, vi } from 'vitest'
import { openUrl } from '../src/canvas/urls'
import type { CanvasNode } from '../src/canvas/types'
import { bigScene, el, examplePatch, exampleScene, mount } from './canvas-helpers'

const all = () => [...document.querySelectorAll<HTMLElement>('[data-node]')]
const ids = () => all().map((e) => e.dataset.node)
const EDGE = 'c2/l/250068177-1797160200-01'
const edges = () => [...document.querySelectorAll<SVGGElement>('g.edge')]
const edgeEl = (id = EDGE) => edges().find((g) => g.dataset.edge === id)
const READER = { bg: '#000001', text: '#000002', muted: '#000003', line: '#000004', raise: '#000005', link: '#000006', warn: '#000007' }

afterEach(() => {
  vi.restoreAllMocks()
  document.documentElement.removeAttribute('style')
})

describe('set', () => {
  it('set draws one element per node', () => {
    mount()
    const scene = exampleScene()
    expect(all()).toHaveLength(15)
    expect(new Set(ids())).toEqual(new Set(scene.nodes.map((n) => n.id)))
    expect([...document.querySelectorAll<HTMLElement>('.frames > [data-node]')].map((e) => e.dataset.node)).toEqual(['c1', 'c2'])
    expect(document.querySelectorAll('a.card')).toHaveLength(5)
    expect(el('c2/k/item:RAPP-261213-01')?.getAttribute('href')).toBe(openUrl('c2/k/item:RAPP-261213-01'))
    const c1 = el('c1')!.style
    expect([c1.left, c1.top, c1.width, c1.height]).toEqual(['0px', '0px', '960px', '300px'])
    expect(document.querySelectorAll(`g.edge[data-edge="${CSS.escape(EDGE)}"]`)).toHaveLength(1)
    expect(edgeEl()!.querySelector('path')!.getAttribute('d')).toBeTruthy()
  })

  it('set applies its options before it draws', () => {
    document.documentElement.removeAttribute('style')
    const seen: string[] = []
    const mo = new MutationObserver(() => {})
    mo.observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['style'] })
    mount({ theme: READER, drag: true, touch: true })
    for (const r of mo.takeRecords()) {
      if (r.type === 'attributes' && r.target === document.documentElement) seen.push('theme')
      if (r.type === 'childList' && [...r.addedNodes].some((n) => n instanceof HTMLElement && n.dataset.node !== undefined)) seen.push('node')
    }
    mo.disconnect()
    expect(document.documentElement.style.getPropertyValue('--danger')).toBe(READER.warn)
    expect(seen.indexOf('theme')).toBeGreaterThanOrEqual(0)
    expect(seen.indexOf('theme')).toBeLessThan(seen.indexOf('node'))
  })

  it('unknown keys and roles do not break it', () => {
    const { api } = mount()
    const odd: CanvasNode = {
      id: 'g1', type: 'text', x: 10, y: 10, width: 100, height: 40, text: '怪的', 'x-foo': {},
      rapp: { v: 1, role: 'gizmo', 'x-bar': [1] },
    }
    expect(() => api.set({ nodes: [odd], edges: [] })).not.toThrow()
    expect(all()).toHaveLength(1)
    expect(el('g1')!.textContent).toBe('怪的')
    expect(el('g1')!.tagName).not.toBe('A')
  })

  it('a thousand cards: set reads no layout, a patch touches one card', () => {
    const { api } = mount()
    const rect = vi.spyOn(Element.prototype, 'getBoundingClientRect')
    api.set(bigScene(5, 200))
    expect(document.querySelectorAll('a.card')).toHaveLength(1000)
    expect(rect).not.toHaveBeenCalled()

    const old = el('f2/r/7')!
    const mo = new MutationObserver(() => {})
    mo.observe(document.body, { subtree: true, childList: true, attributes: true })
    const card = bigScene(5, 200).nodes.find((n) => n.id === 'f2/r/7')!
    api.patch({ v: 1, seq: 2, upsert: { nodes: [{ ...card, x: card.x + 40 }] } })
    const touched = new Set<Element>()
    for (const r of mo.takeRecords()) {
      for (const n of [r.target, ...r.addedNodes, ...r.removedNodes]) {
        if (n instanceof Element && n.matches('a.card')) touched.add(n)
      }
    }
    mo.disconnect()
    const now = el('f2/r/7')!
    expect(now).not.toBe(old)
    expect(touched).toEqual(new Set([old, now]))
  })

  it('set again keeps nothing of the old scene', () => {
    const { api } = mount()
    const t1 = exampleScene().nodes.find((n) => n.id === 't1')!
    api.set({ nodes: [t1], edges: [] })
    expect(ids()).toEqual(['t1'])
    expect(edges()).toHaveLength(0)
  })
})

describe('patch', () => {
  it('patch replaces the named nodes and leaves the rest alone', () => {
    const { api } = mount()
    const before = new Map(all().map((e) => [e.dataset.node!, e]))
    const order = ids()
    const d = edgeEl()!.querySelector('path')!.getAttribute('d')
    const p = examplePatch()
    const named = new Set(p.upsert!.nodes!.map((n) => n.id))
    api.patch(p)
    expect(named.size).toBe(3)
    for (const id of named) expect(el(id)).not.toBe(before.get(id))
    expect(el('c2/k/item:RAPP-261213-01')!.style.left).toBe('500px')
    const rest = [...before.keys()].filter((id) => !named.has(id))
    expect(rest).toHaveLength(12)
    for (const id of rest) expect(el(id)).toBe(before.get(id))
    expect(ids()).toEqual(order)
    expect(edgeEl()!.querySelector('path')!.getAttribute('d')).not.toBe(d)
  })

  it('patch adds and removes', () => {
    const { api } = mount()
    const card = exampleScene().nodes.find((n) => n.id === 'c2/k/item:RAPP-261213-02')!
    api.patch({ v: 1, seq: 10, upsert: { nodes: [{ ...card, id: 'c2/k/new', x: 740 }] } })
    expect(document.querySelectorAll('a.card')).toHaveLength(6)
    expect((document.querySelector('.nodes')!.lastElementChild as HTMLElement).dataset.node).toBe('c2/k/new')

    api.patch({ v: 1, seq: 11, remove: { nodes: ['c2/k/item:RAPP-261213-02'], edges: [EDGE] } })
    expect(el('c2/k/item:RAPP-261213-02')).toBeNull()
    expect(edgeEl()).toBeUndefined()

    // Only the card goes, not the edge: an edge without one of its ends is not drawn.
    const { api: again } = mount()
    expect(edgeEl()).toBeDefined()
    again.patch({ v: 1, seq: 12, remove: { nodes: ['c2/k/item:RAPP-261213-02'] } })
    expect(el('c2/k/item:RAPP-261213-02')).toBeNull()
    expect(edgeEl()).toBeUndefined()
  })
})
