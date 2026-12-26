// rt-handle (东家 12-26): each line between two Hosts has a small handle in its middle, an arrow from who spoke to whom; it
// is easier to hit than the line, opens the same card, fades with the line but never below 40 %, and goes with it.
import { describe, expect, it } from 'vitest'
import css from '../static/canvas.css?raw'
import { edgeMiddle, HANDLE_BOX, HANDLE_BOX_TOUCH, HANDLE_DOT, HANDLE_MIN, handleOpacity } from '../src/canvas/lines'
import { lineOpenUrl } from '../src/canvas/urls'
import type { CanvasEdge, CanvasNode, Scene } from '../src/canvas/types'
import { mount, viewOf } from './canvas-helpers'

const seat = (id: string, x: number, y = 0): CanvasNode => ({ id, type: 'text', x, y, width: 100, height: 100, text: id })
const says = (from: string, to: string, rapp: Partial<NonNullable<CanvasEdge['rapp']>> = {}): CanvasEdge => ({
  id: `rt/l/line:${from}:${to}`, fromNode: from, toNode: to, toEnd: 'none',
  rapp: { v: 1, role: 'link', record: `line:${from}:${to}`, rel: 'says', ...rapp },
})
// A and B side by side: the line runs straight across at y = 50, from x = 100 to x = 400; its middle is (250, 50). The
// page fits the two in its 1000×800 window at 100 %: the world's (0, 0) is at (250, 350), so the middle is at (500, 400).
const scene = (...edges: CanvasEdge[]): Scene => ({ nodes: [seat('a', 0), seat('b', 400)], edges })
const handles = () => [...document.querySelectorAll<HTMLButtonElement>('.knobs > .knob')]
const handleOf = (id: string) => handles().find((h) => h.dataset.edge === id)
const px = (s: string) => Number(s.replace('px', ''))
const middleOf = (h: HTMLElement) => ({ x: px(h.style.left), y: px(h.style.top) })
const click = (target: EventTarget, x = 0, y = 0) =>
  target.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: x, clientY: y }))

describe('where the handle is', () => {
  const nodes = { a: seat('a', 0), b: seat('b', 400), c: seat('c', 0, 400) }
  it('in the middle of the curve, pointing from who spoke to whom', () => {
    const m = edgeMiddle(says('a', 'b'), nodes.a, nodes.b)
    expect(m.x).toBeCloseTo(250, 5)
    expect(m.y).toBeCloseTo(50, 5)
    expect(m.angle).toBeCloseTo(0, 5)
    // The other way round: to the left.
    expect(Math.abs(edgeMiddle(says('b', 'a'), nodes.b, nodes.a).angle)).toBeCloseTo(180, 5)
    // Down: a above c.
    expect(edgeMiddle(says('a', 'c'), nodes.a, nodes.c).angle).toBeCloseTo(90, 5)
    expect(edgeMiddle(says('c', 'a'), nodes.c, nodes.a).angle).toBeCloseTo(-90, 5)
  })

  it('on the page: one for each line between two Hosts, at its middle in the window', () => {
    mount().api.set({ ...scene(says('a', 'b')), edges: [says('a', 'b'), { id: 'x', fromNode: 'a', toNode: 'b' }] })
    expect(handles().map((h) => h.dataset.edge)).toEqual(['rt/l/line:a:b'])
    const h = handleOf('rt/l/line:a:b')!
    expect(middleOf(h)).toEqual({ x: 500, y: 400 })
    expect(h.querySelector<HTMLElement>('.dot svg')!.dataset.angle).toBe('0')
    expect(h.querySelector<HTMLElement>('.dot svg')!.style.transform).toBe('rotate(0deg)')
  })

  it('the arrow turns with the line', () => {
    mount().api.set(scene(says('b', 'a')))
    const svg = handleOf('rt/l/line:b:a')!.querySelector<HTMLElement>('.dot svg')!
    expect(Math.abs(Number(svg.dataset.angle))).toBe(180)
  })

  it('a seat moved: the handle with it', () => {
    const { api } = mount()
    api.set({ ...scene(says('a', 'b')), rapp: { v: 1, kind: 'scene', seq: 1 } })
    api.patch({ v: 1, seq: 2, upsert: { nodes: [seat('b', 400, 200)] } })
    const h = handleOf('rt/l/line:a:b')!
    expect(middleOf(h).y).toBeGreaterThan(400)
  })
})

describe('how big it is', () => {
  it('drawn 16 px across, hit in 32×32, whatever the zoom', () => {
    const { api } = mount()
    api.set(scene(says('a', 'b')))
    const h = handleOf('rt/l/line:a:b')!
    const dot = h.querySelector<HTMLElement>('.dot')!
    expect([HANDLE_DOT, HANDLE_BOX]).toEqual([16, 32])
    expect([dot.style.width, dot.style.height]).toEqual(['16px', '16px'])
    expect([h.style.width, h.style.height]).toEqual(['32px', '32px'])
    // Centred on the middle.
    expect([h.style.marginLeft, h.style.marginTop]).toEqual(['-16px', '-16px'])
    // Zoomed in: the middle moves with the world; the handle keeps its size on the screen.
    document.querySelector<HTMLButtonElement>('.zoom button[aria-label="放大"]')!.click()
    const v = viewOf()
    expect(v.scale).toBeGreaterThan(1)
    expect(middleOf(h).x).toBeCloseTo(v.x + 250 * v.scale, 5)
    expect(middleOf(h).y).toBeCloseTo(v.y + 50 * v.scale, 5)
    expect([h.style.width, dot.style.width]).toEqual(['32px', '16px'])
  })

  it('a finger: 44×44', () => {
    const { api } = mount()
    api.set(scene(says('a', 'b')), { touch: true })
    const h = handleOf('rt/l/line:a:b')!
    expect(HANDLE_BOX_TOUCH).toBe(44)
    expect([h.style.width, h.style.height, h.style.marginLeft]).toEqual(['44px', '44px', '-22px'])
  })
})

describe('a tap on it', () => {
  it('opens the line as a tap by it does, saying where the handle is', () => {
    const { api, go } = mount()
    api.set(scene(says('a', 'b')))
    click(handleOf('rt/l/line:a:b')!.querySelector('.dot')!, 503, 397)
    expect(go).toHaveBeenCalledTimes(1)
    expect(go).toHaveBeenCalledWith(lineOpenUrl('rt/l/line:a:b', 500, 400))
  })

  it('the card out: the handle is picked; tapped again it asks again (the app closes the card), then plain', () => {
    const { api, go } = mount()
    api.set(scene(says('a', 'b', { fade: 0.5 })))
    click(handleOf('rt/l/line:a:b')!)
    api.set(scene(says('a', 'b', { fade: 0.5, on: true })))
    const h = handleOf('rt/l/line:a:b')!
    expect(h.classList.contains('on')).toBe(true)
    expect(h.getAttribute('aria-pressed')).toBe('true')
    expect(h.style.opacity).toBe('')
    click(h)
    expect(go).toHaveBeenCalledTimes(2)
    expect(go.mock.calls[1][0]).toBe(go.mock.calls[0][0])
    api.set(scene(says('a', 'b', { fade: 0.5 })))
    expect(handleOf('rt/l/line:a:b')!.classList.contains('on')).toBe(false)
    expect(handleOf('rt/l/line:a:b')!.getAttribute('aria-pressed')).toBe('false')
  })

  it('after a pan: nothing', () => {
    const { api, go, stage } = mount()
    api.set(scene(says('a', 'b')))
    const h = handleOf('rt/l/line:a:b')!
    // A pan ends in a click the page swallows (the stage's capture): the handle never hears it.
    stage.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 1, button: 0, clientX: 100, clientY: 100, isPrimary: true }))
    stage.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerId: 1, clientX: 160, clientY: 100, isPrimary: true }))
    stage.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 1, clientX: 160, clientY: 100, isPrimary: true }))
    click(h)
    expect(go).not.toHaveBeenCalled()
  })

  it('a tap near the line still opens it, as before', () => {
    const { api, go, stage } = mount()
    api.set(scene(says('a', 'b')))
    click(stage, 350, 404)
    expect(go).toHaveBeenCalledWith(lineOpenUrl('rt/l/line:a:b', 350, 404))
  })
})

describe('it fades with the line', () => {
  it('as the line, never below 40 %; picked, plain', () => {
    expect(HANDLE_MIN).toBe(0.4)
    expect(handleOpacity(undefined, false)).toBe(1)
    expect(handleOpacity(1, false)).toBe(1)
    expect(handleOpacity(0.7, false)).toBe(0.7)
    expect(handleOpacity(0.1, false)).toBe(0.4)
    expect(handleOpacity(0.01, true)).toBe(1)
    expect(handleOpacity(3, false)).toBe(1)
  })

  it('on the page', () => {
    const { api } = mount()
    api.set(scene(says('a', 'b', { fade: 0.7 })))
    expect(handleOf('rt/l/line:a:b')!.style.opacity).toBe('0.7')
    api.set(scene(says('a', 'b', { fade: 0.05 })))
    expect(handleOf('rt/l/line:a:b')!.style.opacity).toBe('0.4')
    api.set(scene(says('a', 'b')))
    expect(handleOf('rt/l/line:a:b')!.style.opacity).toBe('')
  })

  it('the line gone (faded out, or taken away): the handle too', () => {
    expect(handleOpacity(0, false)).toBeNull()
    const { api } = mount()
    api.set({ ...scene(says('a', 'b', { fade: 0.5 })), rapp: { v: 1, kind: 'scene', seq: 1 } })
    const h = handleOf('rt/l/line:a:b')!
    api.patch({ v: 1, seq: 2, upsert: { edges: [says('a', 'b', { fade: 0 })] } })
    expect(handleOf('rt/l/line:a:b')).toBeUndefined()
    expect(h.isConnected).toBe(false)
    api.patch({ v: 1, seq: 3, upsert: { edges: [says('a', 'b', { fade: 0.9 })] } })
    expect(handleOf('rt/l/line:a:b')).toBeDefined()
    api.patch({ v: 1, seq: 4, remove: { edges: ['rt/l/line:a:b'] } })
    expect(handles()).toEqual([])
    // A seat taken away: its line, and so its handle, too.
    api.set(scene(says('a', 'b')))
    api.set({ nodes: [seat('a', 0)], edges: [says('a', 'b')] })
    expect(handles()).toEqual([])
  })

  it('a patch keeps the same element (the pointer stays over it)', () => {
    const { api } = mount()
    api.set({ ...scene(says('a', 'b', { fade: 0.9 })), rapp: { v: 1, kind: 'scene', seq: 1 } })
    const h = handleOf('rt/l/line:a:b')
    api.patch({ v: 1, seq: 2, upsert: { edges: [says('a', 'b', { fade: 0.8 })] } })
    expect(handleOf('rt/l/line:a:b')).toBe(h)
  })
})

describe('the pointer over it', () => {
  const rule = (sel: string) => {
    const at = css.indexOf(sel + ' {')
    expect(at, sel).toBeGreaterThanOrEqual(0)
    return css.slice(at, css.indexOf('}', at))
  }
  it('a hand, and the dot a little bigger', () => {
    expect(rule('.knob')).toContain('cursor: pointer')
    expect(rule('.knob:hover .dot, .knob:focus-visible .dot')).toMatch(/transform: scale\(1\.\d+\)/)
  })
  it('Paper and 减少动画: the hand only, nothing grows', () => {
    expect(rule('.flat .knob:hover .dot, .flat .knob:focus-visible .dot')).toContain('transform: none')
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\) \{[^\n]*\.knob:hover \.dot, \.knob:focus-visible \.dot \{ transform: none; \}/)
  })
  it('picked: filled, darker', () => {
    expect(rule('.knob.on .dot')).toContain('background: var(--text)')
  })
  it('a name for screen readers', () => {
    mount().api.set(scene(says('a', 'b')))
    expect(handleOf('rt/l/line:a:b')!.getAttribute('aria-label')).toBeTruthy()
    expect(handleOf('rt/l/line:a:b')!.type).toBe('button')
  })
})
