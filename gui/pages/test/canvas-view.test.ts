// The canvas page's view (plan B, B10–B12): pan and zoom, fitting the window, the frames' names when zoomed far out, the line
// of help on a touch screen, and the card the app marks.
// jsdom keeps 3 decimals of a length in a style (154.5625px reads back 154.563px), so what is read from the page is compared
// to 2 decimals; the view's own sums (fitView, zoomAt) to more.
import { describe, expect, it } from 'vitest'
import { fitView, MAX_SCALE, MIN_SCALE, zoomAt } from '../src/canvas/view'
import { el, examplePatch, exampleScene, mount, pointer, viewOf } from './canvas-helpers'

const stageOf = () => document.getElementById('stage')!
const percent = () => document.querySelectorAll<HTMLButtonElement>('.zoom button')[1].textContent
const button = (text: string) => [...document.querySelectorAll<HTMLButtonElement>('.zoom button')].find((b) => b.textContent === text)!

function wheel(init: WheelEventInit): WheelEvent {
  const e = new WheelEvent('wheel', { bubbles: true, cancelable: true, ...init })
  stageOf().dispatchEvent(e)
  return e
}

function gesture(type: string, init: { scale: number; clientX: number; clientY: number }): Event {
  const e = Object.assign(new Event(type, { bubbles: true, cancelable: true }), init)
  stageOf().dispatchEvent(e)
  return e
}

function resizeTo(stage: HTMLElement, width: number, height: number) {
  Object.defineProperty(stage, 'clientWidth', { configurable: true, get: () => width })
  Object.defineProperty(stage, 'clientHeight', { configurable: true, get: () => height })
  window.dispatchEvent(new Event('resize'))
}

/** The world point under the screen point (sx, sy). */
const under = (sx: number, sy: number) => {
  const v = viewOf()
  return [(sx - v.x) / v.scale, (sy - v.y) / v.scale]
}

describe('canvas view', () => {
  it('set fits the whole canvas', () => {
    mount()
    const v = viewOf()
    expect(v.scale).toBeCloseTo(0.74375, 2)
    expect(v.x).toBeCloseTo(24, 2)
    expect(v.y).toBeCloseTo(154.5625, 2)
    expect(percent()).toBe('74%')
    expect(stageOf().classList.contains('lod')).toBe(false)
    expect(document.querySelectorAll('.flabel')).toHaveLength(0)
    expect(document.querySelector<HTMLElement>('.hint')!.hidden).toBe(true)
  })

  it('a phone sees labels over a small canvas', () => {
    mount({ width: 390, height: 700, touch: true })
    expect(viewOf().scale).toBeCloseTo(0.2671875, 2)
    expect(stageOf().classList.contains('lod')).toBe(true)
    const labels = document.querySelectorAll<HTMLElement>('.labels .flabel')
    expect(labels).toHaveLength(2)
    expect(labels[1].querySelector('.a')!.textContent).toBe('0.16 的工作项')
    expect(labels[1].querySelector('.b')!.textContent).toBe('2 条，最新 20:06')
    expect(parseFloat(labels[1].style.top)).toBeCloseTo(352.671875, 2)
    expect(labels[1].style.left).toBe('24px')
    expect(parseFloat(labels[1].style.maxWidth)).toBeCloseTo(960 * 0.2671875, 2)
    const hint = document.querySelector<HTMLElement>('.hint')!
    expect(hint.hidden).toBe(false)
    expect(hint.textContent).toContain('两指张开放大')
    expect(hint.textContent).toContain('点卡片看汇报；正在干活的卡片点了进终端')
  })

  it('the labels follow a pan and go when zoomed in', () => {
    mount({ width: 390, height: 700 })
    wheel({ deltaX: 10, deltaY: 20 })
    const label = document.querySelectorAll<HTMLElement>('.flabel')[1]
    expect(label.style.left).toBe('14px')
    expect(parseFloat(label.style.top)).toBeCloseTo(332.671875, 2)
    for (let i = 0; i < 3; i++) wheel({ deltaY: -200, ctrlKey: true, clientX: 100, clientY: 100 })
    expect(viewOf().scale).toBeGreaterThan(0.5)
    expect(stageOf().classList.contains('lod')).toBe(false)
    expect(document.querySelectorAll('.flabel')).toHaveLength(0)
  })

  it('wheel pans, ctrl-wheel zooms about the pointer', () => {
    mount()
    const before = viewOf()
    const pan = wheel({ deltaX: 30, deltaY: 50 })
    expect(pan.defaultPrevented).toBe(true)
    const after = viewOf()
    expect(after.x).toBeCloseTo(before.x - 30, 2)
    expect(after.y).toBeCloseTo(before.y - 50, 2)
    expect(after.scale).toBe(before.scale)

    // Lines, not pixels: 16 pixels a line.
    wheel({ deltaY: 2, deltaMode: 1 })
    expect(viewOf().y).toBeCloseTo(after.y - 32, 2)

    // R10: (640, 330) is under (500, 400) on a freshly fitted page.
    mount()
    expect(under(500, 400)[0]).toBeCloseTo(640, 2)
    expect(under(500, 400)[1]).toBeCloseTo(330, 2)
    const zoom = wheel({ deltaY: -100, ctrlKey: true, clientX: 500, clientY: 400 })
    expect(zoom.defaultPrevented).toBe(true)
    expect(viewOf().scale).toBeGreaterThan(0.74375)
    expect(under(500, 400)[0]).toBeCloseTo(640, 2)
    expect(under(500, 400)[1]).toBeCloseTo(330, 2)
    // ⌘ zooms as well.
    const s = viewOf().scale
    wheel({ deltaY: 100, metaKey: true, clientX: 500, clientY: 400 })
    expect(viewOf().scale).toBeLessThan(s)
    expect(under(500, 400)[0]).toBeCloseTo(640, 2)
  })

  it('a mouse notch zooms by about a step, a trackpad smoothly', () => {
    mount()
    const ratio = (init: WheelEventInit) => {
      const s = viewOf().scale
      wheel({ ctrlKey: true, clientX: 500, clientY: 400, ...init })
      return viewOf().scale / s
    }
    // A mouse wheel's notch (100 pixels, or 3 lines) is not a 2.7× jump.
    const notch = ratio({ deltaY: -100 })
    expect(notch).toBeGreaterThan(1.2)
    expect(notch).toBeLessThanOrEqual(1.3)
    expect(ratio({ deltaY: -3, deltaMode: 1 })).toBeLessThanOrEqual(1.3)
    expect(1 / ratio({ deltaY: 100 })).toBeLessThanOrEqual(1.3)
    // A trackpad's small steps still zoom by small amounts.
    expect(ratio({ deltaY: -4 })).toBeCloseTo(Math.exp(0.04), 6)
    expect(ratio({ deltaY: 4 })).toBeCloseTo(Math.exp(-0.04), 6)
  })

  it('Safari pinch zooms', () => {
    mount()
    const s = viewOf().scale
    gesture('gesturestart', { scale: 1, clientX: 500, clientY: 400 })
    const e = gesture('gesturechange', { scale: 2, clientX: 500, clientY: 400 })
    expect(e.defaultPrevented).toBe(true)
    expect(viewOf().scale).toBeCloseTo(s * 2, 6)
    expect(under(500, 400)[0]).toBeCloseTo(640, 2)
    gesture('gestureend', { scale: 2, clientX: 500, clientY: 400 })
  })

  it('two fingers pinch', () => {
    mount({ touch: true })
    const stage = stageOf()
    const s = viewOf().scale
    pointer('pointerdown', stage, { pointerId: 1, pointerType: 'touch', clientX: 450, clientY: 400 })
    pointer('pointerdown', stage, { pointerId: 2, pointerType: 'touch', clientX: 550, clientY: 400, isPrimary: false })
    expect(document.querySelector<HTMLElement>('.hint')!.hidden).toBe(false)
    pointer('pointermove', stage, { pointerId: 2, pointerType: 'touch', clientX: 650, clientY: 400, isPrimary: false })
    expect(viewOf().scale).toBeCloseTo(s * 2, 6)
    pointer('pointerup', stage, { pointerId: 2, pointerType: 'touch', clientX: 650, clientY: 400, isPrimary: false })
    pointer('pointerup', stage, { pointerId: 1, pointerType: 'touch', clientX: 450, clientY: 400 })
    expect(document.querySelector<HTMLElement>('.hint')!.hidden).toBe(true)
  })

  it('one finger pans past the slop', () => {
    mount()
    const stage = stageOf()
    const before = viewOf()
    pointer('pointerdown', stage, { clientX: 100, clientY: 100 })
    pointer('pointermove', stage, { clientX: 103, clientY: 103 })
    expect(viewOf()).toEqual(before)
    pointer('pointermove', stage, { clientX: 140, clientY: 120 })
    expect(viewOf().x).toBeCloseTo(before.x + 40, 2)
    expect(viewOf().y).toBeCloseTo(before.y + 20, 2)
    pointer('pointerup', stage, { clientX: 140, clientY: 120 })
    pointer('pointermove', stage, { clientX: 300, clientY: 300 })
    expect(viewOf().x).toBeCloseTo(before.x + 40, 2)
    // A card held and moved pans; the browser does not drag the link away.
    const drag = new Event('dragstart', { bubbles: true, cancelable: true })
    el('c1/r/250068177-1797150000-01')!.dispatchEvent(drag)
    expect(drag.defaultPrevented).toBe(true)
  })

  it('zoom buttons', () => {
    mount()
    button('+').click()
    expect(percent()).toBe('93%')
    button('−').click()
    expect(percent()).toBe('74%')
    button('+').click()
    button('适合').click()
    expect(percent()).toBe('74%')
    const v = viewOf()
    button('74%').click()
    expect(viewOf()).toEqual(v)
    for (let i = 0; i < 20; i++) button('+').click()
    expect(viewOf().scale).toBe(MAX_SCALE)
    expect(percent()).toBe('400%')
    for (let i = 0; i < 40; i++) button('−').click()
    expect(viewOf().scale).toBe(MIN_SCALE)
    expect([...document.querySelectorAll('.zoom button')].map((b) => b.textContent)).toEqual(['−', '5%', '+', '适合'])
  })

  it('a pan that starts on a card does not open it', () => {
    mount()
    const card = el('c2/k/item:RAPP-261213-01')!
    const click = () => {
      const e = new MouseEvent('click', { bubbles: true, cancelable: true })
      card.dispatchEvent(e)
      return e
    }
    pointer('pointerdown', card, { clientX: 10, clientY: 10 })
    pointer('pointermove', card, { clientX: 40, clientY: 40 })
    pointer('pointerup', card, { clientX: 40, clientY: 40 })
    expect(click().defaultPrevented).toBe(true)
    // One click a press: a click with no press after it (VoiceOver, a switch) opens the card.
    expect(click().defaultPrevented).toBe(false)

    pointer('pointerdown', card, { clientX: 10, clientY: 10 })
    pointer('pointerup', card, { clientX: 10, clientY: 10 })
    expect(click().defaultPrevented).toBe(false)

    pointer('pointerdown', card, { pointerId: 1, pointerType: 'touch', clientX: 10, clientY: 10 })
    pointer('pointerdown', card, { pointerId: 2, pointerType: 'touch', clientX: 60, clientY: 10, isPrimary: false })
    pointer('pointermove', card, { pointerId: 2, pointerType: 'touch', clientX: 90, clientY: 10, isPrimary: false })
    pointer('pointerup', card, { pointerId: 2, pointerType: 'touch', clientX: 90, clientY: 10, isPrimary: false })
    pointer('pointerup', card, { pointerId: 1, pointerType: 'touch', clientX: 10, clientY: 10 })
    expect(click().defaultPrevented).toBe(true)

    // A key pressed on the card after a pan opens it: the pan is over.
    pointer('pointerdown', card, { clientX: 10, clientY: 10 })
    pointer('pointermove', card, { clientX: 40, clientY: 40 })
    pointer('pointerup', card, { clientX: 40, clientY: 40 })
    card.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    expect(click().defaultPrevented).toBe(false)
  })

  it('resize refits until the person moves', () => {
    const { stage } = mount()
    resizeTo(stage, 2000, 800)
    expect(viewOf().scale).toBe(1)
    wheel({ deltaX: 10 })
    const v = viewOf()
    resizeTo(stage, 1000, 800)
    expect(viewOf()).toEqual(v)
  })

  it('set again keeps the view for the same canvas', () => {
    const { api } = mount()
    wheel({ deltaX: 10, deltaY: 10 })
    const v = viewOf()
    api.set(exampleScene())
    expect(viewOf()).toEqual(v)
    const other = exampleScene()
    other.rapp!.from = 'canvas/other.canvas'
    api.set(other)
    expect(viewOf().scale).toBeCloseTo(0.74375, 2)
    expect(viewOf().x).toBeCloseTo(24, 2)
  })

  it('fit puts the whole canvas back in the window', () => {
    const { api } = mount()
    wheel({ deltaY: -100, ctrlKey: true, clientX: 0, clientY: 0 })
    api.fit()
    expect(viewOf().scale).toBeCloseTo(0.74375, 2)
    expect(viewOf().y).toBeCloseTo(154.5625, 2)
  })

  it('the help line stays away once the person has moved', () => {
    const { api } = mount({ touch: true })
    wheel({ deltaX: 5 })
    expect(document.querySelector<HTMLElement>('.hint')!.hidden).toBe(true)
    api.set(exampleScene(), { touch: true })
    expect(document.querySelector<HTMLElement>('.hint')!.hidden).toBe(true)
  })

  it('select marks one card and survives a patch', () => {
    const { api } = mount()
    const id = 'c2/k/item:RAPP-261213-01'
    api.select(id)
    expect(el(id)!.classList.contains('picked')).toBe(true)
    expect(document.querySelectorAll('.picked')).toHaveLength(1)
    api.select('c2/k/item:RAPP-261213-02')
    expect(document.querySelectorAll('.picked')).toHaveLength(1)
    api.select(id)
    const old = el(id)
    api.patch(examplePatch())
    expect(el(id)).not.toBe(old)
    expect(el(id)!.classList.contains('picked')).toBe(true)
    api.select(null)
    expect(document.querySelectorAll('.picked')).toHaveLength(0)
  })

  it('a selection is kept by set (R5) and by theme', () => {
    const scene = exampleScene()
    scene.nodes.push({
      id: 'd1', type: 'group', x: 0, y: 700, width: 400, height: 300, label: '图',
      rapp: { v: 1, role: 'frame', template: 'mermaid', source: { file: 'a.mmd' }, data: {} },
    }, {
      id: 'd1/d', type: 'text', x: 20, y: 740, width: 360, height: 240, text: 'graph TD\n  A --> B',
      rapp: { v: 1, role: 'diagram', frame: 'd1', data: { source: 'graph TD\n  A --> B', path: 'a.mmd' } },
    })
    const { api } = mount()
    api.set(scene)
    api.select('d1/d')
    const before = el('d1/d')
    api.theme({ bg: '#000000', text: '#ffffff', muted: '#999999', line: '#333333', raise: '#111111', link: '#00ff00', warn: '#ff9900' })
    expect(el('d1/d')).not.toBe(before)
    expect(el('d1/d')!.classList.contains('picked')).toBe(true)
    api.select('c1/r/250068177-1797157200-01')
    api.set(exampleScene())
    expect(el('c1/r/250068177-1797157200-01')!.classList.contains('picked')).toBe(true)
  })

  it('an empty canvas is fitted once something comes, until the person moves', () => {
    const { api } = mount()
    const empty = { nodes: [], edges: [], rapp: { v: 1 as const, kind: 'scene', from: 'canvas/empty.canvas' } }
    api.set(empty)
    expect(viewOf()).toEqual({ x: 0, y: 0, scale: 1 })
    const s = exampleScene()
    api.patch({ v: 1, seq: 2, upsert: { nodes: s.nodes, edges: s.edges } })
    expect(viewOf().scale).toBeCloseTo(0.74375, 2)
    expect(viewOf().x).toBeCloseTo(24, 2)
    expect(viewOf().y).toBeCloseTo(154.5625, 2)

    // The same by a set of the same canvas.
    api.set(empty)
    api.set({ ...exampleScene(), rapp: empty.rapp })
    expect(viewOf().scale).toBeCloseTo(0.74375, 2)

    // Moved by the person: it stays where they put it.
    api.set({ ...empty, rapp: { ...empty.rapp, from: 'canvas/other.canvas' } })
    wheel({ deltaX: 10 })
    const v = viewOf()
    api.patch({ v: 1, seq: 3, upsert: { nodes: exampleScene().nodes } })
    expect(viewOf()).toEqual(v)
  })

  it('a press on the zoom bar does not pan', () => {
    mount()
    const stage = stageOf()
    // A pan first: the press after it on a button is still the button's.
    pointer('pointerdown', stage, { clientX: 100, clientY: 100 })
    pointer('pointermove', stage, { clientX: 140, clientY: 120 })
    pointer('pointerup', stage, { clientX: 140, clientY: 120 })
    const before = viewOf()
    const plus = button('+')
    pointer('pointerdown', plus, { clientX: 900, clientY: 770 })
    pointer('pointermove', stage, { clientX: 950, clientY: 700 })
    expect(viewOf()).toEqual(before)
    pointer('pointerup', plus, { clientX: 950, clientY: 700 })
    const click = new MouseEvent('click', { bubbles: true, cancelable: true })
    plus.dispatchEvent(click)
    expect(click.defaultPrevented).toBe(false)
    expect(percent()).toBe('93%')
  })

  it('fitView and zoomAt', () => {
    expect(fitView({ x: 0, y: 0, width: 0, height: 0 }, 100, 100)).toEqual({ x: 0, y: 0, scale: 1 })
    expect(fitView({ x: 10, y: 20, width: 52, height: 52 }, 100, 100)).toEqual({ x: 14, y: 4, scale: 1 })
    expect(zoomAt({ x: 0, y: 0, scale: 1 }, 100, 0, 0).scale).toBe(MAX_SCALE)
    expect(zoomAt({ x: 0, y: 0, scale: 1 }, 0.001, 0, 0).scale).toBe(MIN_SCALE)
    const v = zoomAt({ x: 10, y: 20, scale: 0.5 }, 2, 110, 70)
    expect(v.scale).toBe(1)
    expect((110 - v.x) / v.scale).toBeCloseTo(200, 6)
    expect((70 - v.y) / v.scale).toBeCloseTo(100, 6)
  })
})
