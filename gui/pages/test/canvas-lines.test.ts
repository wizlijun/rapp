// rt-line: a line between two Hosts fades as the app says, and a tap near it (off every card) opens it, saying where.
import { describe, expect, it } from 'vitest'
import { distanceToEdge, lineAt } from '../src/canvas/lines'
import { lineOpenUrl } from '../src/canvas/urls'
import type { CanvasEdge, CanvasNode, Scene } from '../src/canvas/types'
import { mount } from './canvas-helpers'

const seat = (id: string, x: number): CanvasNode => ({ id, type: 'text', x, y: 0, width: 100, height: 100, text: id })
const says = (from: string, to: string, rapp: Partial<NonNullable<CanvasEdge['rapp']>> = {}): CanvasEdge => ({
  id: `rt/l/line:${from}:${to}`, fromNode: from, toNode: to, fromSide: 'right', toSide: 'left', toEnd: 'none',
  rapp: { v: 1, role: 'link', record: `line:${from}:${to}`, rel: 'says', ...rapp },
})
// A and B side by side: the line runs straight across at y = 50, from x = 100 to x = 400.
const scene = (edge: CanvasEdge): Scene => ({ nodes: [seat('a', 0), seat('b', 400)], edges: [edge] })
const edgeEl = (id: string) => [...document.querySelectorAll<SVGGElement>('g.edge')].find((g) => g.dataset.edge === id)!

describe('a line fades', () => {
  it('as much as the app says is left; just sent, as it always was', () => {
    const { api } = mount()
    api.set(scene(says('a', 'b', { fade: 0.5 })))
    expect(edgeEl('rt/l/line:a:b').style.opacity).toBe('0.5')
    api.set(scene(says('a', 'b', { fade: 1 })))
    expect(edgeEl('rt/l/line:a:b').style.opacity).toBe('1')
    api.set(scene(says('a', 'b')))
    // None said: as it always was.
    expect(edgeEl('rt/l/line:a:b').style.opacity).toBe('')
  })

  it('a patch changes it in place', () => {
    const { api } = mount()
    api.set({ ...scene(says('a', 'b', { fade: 1 })), rapp: { v: 1, kind: 'scene', seq: 1 } })
    api.patch({ v: 1, seq: 2, upsert: { edges: [says('a', 'b', { fade: 0.2 })] } })
    expect(edgeEl('rt/l/line:a:b').style.opacity).toBe('0.2')
  })

  it('the one whose card is out is plain', () => {
    const { api } = mount()
    api.set(scene(says('a', 'b', { fade: 0.3, on: true })))
    const g = edgeEl('rt/l/line:a:b')
    expect(g.classList.contains('on')).toBe(true)
    expect(g.style.opacity).toBe('')
  })

  it('out of range is kept in range', () => {
    const { api } = mount()
    api.set(scene(says('a', 'b', { fade: 3 })))
    expect(edgeEl('rt/l/line:a:b').style.opacity).toBe('1')
  })
})

describe('finding the line tapped', () => {
  const nodes = new Map([['a', seat('a', 0)], ['b', seat('b', 400)]])
  it('how far a point is from the curve', () => {
    expect(distanceToEdge(says('a', 'b'), nodes.get('a')!, nodes.get('b')!, 250, 50)).toBeCloseTo(0, 5)
    expect(distanceToEdge(says('a', 'b'), nodes.get('a')!, nodes.get('b')!, 250, 60)).toBeCloseTo(10, 5)
  })
  it('the nearest within reach; only lines between Hosts', () => {
    const other: CanvasEdge = { id: 'x', fromNode: 'a', toNode: 'b' }
    expect(lineAt([other, says('a', 'b')], nodes, 250, 56, 8)).toBe('rt/l/line:a:b')
    expect(lineAt([other, says('a', 'b')], nodes, 250, 70, 8)).toBeNull()
    expect(lineAt([other], nodes, 250, 50, 8)).toBeNull()
  })
})

describe('a tap', () => {
  // The page fits the two seats in its 1000×800 window at 100 %: the world's (0, 0) is at (250, 350).
  const click = (target: EventTarget, x: number, y: number) =>
    target.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: x, clientY: y }))

  it('near the line: that line, and where, in the page window', () => {
    const { api, go, stage } = mount()
    api.set(scene(says('a', 'b')))
    click(stage, 500, 404)
    expect(go).toHaveBeenCalledWith(lineOpenUrl('rt/l/line:a:b', 500, 404))
    expect(go.mock.calls[0][0]).toBe('rapp-do:open?node=rt%2Fl%2Fline%3Aa%3Ab&x=500&y=404&width=0&height=0')
  })

  it('off it: nothing; a finger has more room', () => {
    const { api, go, stage } = mount()
    api.set(scene(says('a', 'b')))
    click(stage, 500, 412)
    expect(go).not.toHaveBeenCalled()
    api.set(scene(says('a', 'b')), { touch: true })
    click(stage, 500, 412)
    expect(go).toHaveBeenCalledTimes(1)
  })

  it('on a card: the card\'s, not the line\'s', () => {
    const { api, go } = mount()
    api.set(scene(says('a', 'b')))
    const card = document.querySelector<HTMLElement>('[data-node="a"]')!
    click(card, 340, 400)
    expect(go.mock.calls.every(([u]) => !String(u).includes('line'))).toBe(true)
  })
})
