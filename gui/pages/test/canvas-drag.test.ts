// Dragging and sizing a frame on a computer or a tablet (plan B, B13; spec §10, D17): the frame and what is in it follow the
// pointer, an outline stays where it was, and letting go tells the shell where it is now with rapp-do:place.
// On a 2000×2000 stage the example scene fits at 100%, panned to (360, 670).
import { describe, expect, it } from 'vitest'
import type { CanvasNode, Scene } from '../src/canvas/types'
import { el, exampleScene, mount, pointer, viewOf } from './canvas-helpers'

const BIG = { width: 2000, height: 2000 }
const CARD = 'c2/k/item:RAPP-261213-01'
const fh = (id = 'c2') => el(id)!.querySelector<HTMLElement>('.fh')!
const handle = (id = 'c2') => el(id)!.querySelector<HTMLElement>('.handle')!
const edgePath = () => document.querySelector('[data-edge] path')!.getAttribute('d')
const button = (text: string) => [...document.querySelectorAll<HTMLButtonElement>('.zoom button')].find((b) => b.textContent === text)!
const escape = () => document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))

/** Presses on target at (x, y), moves by (dx, dy) and, unless told to hold, lets go there. */
function drag(target: HTMLElement, x: number, y: number, dx: number, dy: number, hold = false) {
  pointer('pointerdown', target, { clientX: x, clientY: y })
  pointer('pointermove', target, { clientX: x + dx, clientY: y + dy })
  if (!hold) pointer('pointerup', target, { clientX: x + dx, clientY: y + dy })
}

describe('canvas drag', () => {
  it('drop sends place with integer world numbers', () => {
    const { go } = mount({ ...BIG, drag: true })
    expect(viewOf()).toEqual({ x: 360, y: 670, scale: 1 })
    const d = edgePath()
    drag(fh(), 460, 1020, 150, 40)
    expect(go).toHaveBeenCalledTimes(1)
    expect(go).toHaveBeenCalledWith('rapp-do:place?node=c2&x=150&y=380&width=960&height=320')
    // The frame and what is in it are where they were let go; nothing else moved, and the view did not pan.
    expect([el('c2')!.style.left, el('c2')!.style.top]).toEqual(['150px', '380px'])
    expect([el(CARD)!.style.left, el(CARD)!.style.top]).toEqual(['410px', '464px'])
    expect([el('c2/x/todo')!.style.left, el('c2/x/todo')!.style.top]).toEqual(['150px', '420px'])
    expect(el(CARD)!.style.transform).toBe('')
    expect(el('c2')!.style.transform).toBe('')
    expect(edgePath()).not.toBe(d)
    expect([el('c1')!.style.left, el('c1')!.style.top]).toEqual(['0px', '0px'])
    expect(el('c1/r/250068177-1797150000-01')!.style.left).toBe('420px')
    expect(el('t1')!.style.left).toBe('1000px')
    expect(document.querySelectorAll('.ghost')).toHaveLength(0)
    expect(document.querySelectorAll('.dragging')).toHaveLength(0)
    expect(document.querySelectorAll('.tip')).toHaveLength(0)
    expect(viewOf()).toEqual({ x: 360, y: 670, scale: 1 })
  })

  it('at 80% the numbers are world numbers', () => {
    const { go } = mount({ ...BIG, drag: true })
    button('−').click()
    expect(viewOf().scale).toBeCloseTo(0.8, 6)
    drag(fh(), 500, 900, 150, 40)
    expect(go).toHaveBeenCalledWith('rapp-do:place?node=c2&x=188&y=390&width=960&height=320')
    expect([el('c2')!.style.left, el('c2')!.style.top]).toEqual(['188px', '390px'])
  })

  it('while dragging there is an outline and a tip', () => {
    const { go } = mount({ ...BIG, drag: true })
    drag(fh(), 460, 1020, 150, 40, true)
    const ghosts = document.querySelectorAll<HTMLElement>('.ghost')
    expect(ghosts).toHaveLength(1)
    const g = ghosts[0].style
    expect([g.left, g.top, g.width, g.height]).toEqual(['0px', '340px', '960px', '320px'])
    expect(ghosts[0].parentElement!.classList.contains('frames')).toBe(true)
    expect(el('c2')!.classList.contains('dragging')).toBe(true)
    expect(el('c2')!.style.transform).toBe('translate(150px, 40px)')
    expect(el(CARD)!.style.transform).toBe('translate(150px, 40px)')
    expect((document.querySelector('[data-edge]') as SVGElement).style.transform).toBe('translate(150px, 40px)')
    expect(el('c1')!.style.transform).toBe('')
    const tip = document.querySelector<HTMLElement>('.tip')!
    expect(tip.textContent).toBe('松手就放在这里，别的不动')
    // Outside the frame's bottom right corner, on the screen.
    expect(parseFloat(tip.style.left)).toBeGreaterThan(360 + 150 + 960)
    expect(parseFloat(tip.style.top)).toBeGreaterThan(670 + 380 + 320)
    expect(go).not.toHaveBeenCalled()
  })

  it('the corner resizes, not below the least', () => {
    const { go } = mount({ ...BIG, drag: true })
    drag(handle(), 1320, 1330, 100, 50, true)
    expect([el('c2')!.style.width, el('c2')!.style.height]).toEqual(['1060px', '370px'])
    // Sizing moves nothing.
    expect(el(CARD)!.style.transform).toBe('')
    expect(el('c2')!.style.transform).toBe('')
    pointer('pointerup', handle(), { clientX: 1420, clientY: 1380 })
    expect(go).toHaveBeenCalledWith('rapp-do:place?node=c2&x=0&y=340&width=1060&height=370')
    expect([el('c2')!.style.width, el('c2')!.style.height]).toEqual(['1060px', '370px'])
    expect(el(CARD)!.style.left).toBe('260px')

    go.mockClear()
    drag(handle(), 1420, 1380, -900, -300)
    expect(go).toHaveBeenCalledWith('rapp-do:place?node=c2&x=0&y=340&width=200&height=120')
    expect([el('c2')!.style.width, el('c2')!.style.height]).toEqual(['200px', '120px'])
  })

  it('no move, no place; Escape cancels', () => {
    const { go } = mount({ ...BIG, drag: true })
    pointer('pointerdown', fh(), { clientX: 460, clientY: 1020 })
    pointer('pointerup', fh(), { clientX: 460, clientY: 1020 })
    expect(go).not.toHaveBeenCalled()

    drag(fh(), 460, 1020, 150, 40, true)
    escape()
    expect([el('c2')!.style.left, el('c2')!.style.top]).toEqual(['0px', '340px'])
    expect(el('c2')!.style.transform).toBe('')
    expect(el(CARD)!.style.transform).toBe('')
    expect(document.querySelectorAll('.ghost, .dragging, .tip')).toHaveLength(0)
    pointer('pointermove', fh(), { clientX: 700, clientY: 1100 })
    pointer('pointerup', fh(), { clientX: 700, clientY: 1100 })
    expect(go).not.toHaveBeenCalled()
    expect(el('c2')!.style.transform).toBe('')

    // A corner let go of by the system (pointercancel) goes back to its size.
    drag(handle(), 1320, 1330, 100, 50, true)
    pointer('pointercancel', handle(), { clientX: 1420, clientY: 1380 })
    expect([el('c2')!.style.width, el('c2')!.style.height]).toEqual(['960px', '320px'])
    expect(document.querySelectorAll('.ghost, .dragging, .tip')).toHaveLength(0)
    expect(go).not.toHaveBeenCalled()
  })

  it('a jittery tap on a title bar sends nothing', () => {
    const { go } = mount({ ...BIG, drag: true })
    // Within 6 screen pixels: no drag look, and letting go sends nothing.
    drag(fh(), 460, 1020, 4, 4, true)
    expect(document.querySelectorAll('.ghost, .dragging, .tip')).toHaveLength(0)
    expect(el('c2')!.style.transform).toBe('')
    pointer('pointerup', fh(), { clientX: 464, clientY: 1024 })
    expect(go).not.toHaveBeenCalled()
    expect(el('c2')!.style.left).toBe('0px')
    // At 51% the 6 pixels are still on the screen, not on the canvas.
    button('−').click()
    button('−').click()
    button('−').click()
    expect(viewOf().scale).toBeCloseTo(0.512, 6)
    drag(fh(), 460, 1020, 5, 0)
    expect(go).not.toHaveBeenCalled()
    // Past it, the drag starts and counts from where the pointer went down.
    drag(fh(), 460, 1020, 7, 0, true)
    expect(document.querySelectorAll('.ghost')).toHaveLength(1)
    pointer('pointerup', fh(), { clientX: 467, clientY: 1020 })
    expect(go).toHaveBeenCalledTimes(1)
    expect(go.mock.calls[0][0]).toMatch(/^rapp-do:place\?node=c2&x=14&y=340&width=960&height=320$/)
  })

  it('set without options keeps drag and touch; set with {} turns them off', () => {
    const { api } = mount({ ...BIG, drag: true, touch: true })
    const hint = () => document.querySelector<HTMLElement>('.hint')!
    api.set(exampleScene())
    expect(document.querySelectorAll('.handle').length).toBeGreaterThan(0)
    expect(hint().hidden).toBe(false)
    api.set(exampleScene(), {})
    expect(document.querySelectorAll('.handle')).toHaveLength(0)
    expect(hint().hidden).toBe(true)
  })

  it('drag disabled when the flag is off', () => {
    const { go } = mount(BIG)
    expect(document.querySelectorAll('.grip')).toHaveLength(0)
    expect(document.querySelectorAll('.handle')).toHaveLength(0)
    drag(fh(), 460, 1020, 150, 40)
    expect(go).not.toHaveBeenCalled()
    expect(el('c2')!.style.left).toBe('0px')
    expect(viewOf().x).toBe(510)
  })

  it('a patch during a drag does not drop the drag', () => {
    const { api, go } = mount({ ...BIG, drag: true })
    drag(fh(), 460, 1020, 150, 40, true)
    const frame = exampleScene().nodes.find((n) => n.id === 'c2')!
    const fresh: CanvasNode = {
      id: 'c2/k/new', type: 'text', x: 500, y: 424, width: 200, height: 64,
      rapp: { v: 1, role: 'card', frame: 'c2', record: 'r-new', data: { title: '新的' } },
    }
    const old = el('c2')
    api.patch({ v: 1, seq: 2, upsert: { nodes: [frame, fresh] } })
    expect(el('c2')).not.toBe(old)
    expect(el('c2')!.classList.contains('dragging')).toBe(true)
    expect(el('c2')!.style.transform).toBe('translate(150px, 40px)')
    expect(el('c2/k/new')!.style.transform).toBe(el(CARD)!.style.transform)
    expect(el('c2/k/new')!.style.transform).toBe('translate(150px, 40px)')
    expect(document.querySelectorAll('.ghost')).toHaveLength(1)
    pointer('pointerup', fh(), { clientX: 610, clientY: 1060 })
    expect(go).toHaveBeenCalledTimes(1)
    expect(go).toHaveBeenCalledWith('rapp-do:place?node=c2&x=150&y=380&width=960&height=320')
    expect(el('c2/k/new')!.style.left).toBe('650px')
    expect(el('c2/k/new')!.style.transform).toBe('')
  })

  it('a set during a drag ends it', () => {
    const { api, go } = mount({ ...BIG, drag: true })
    drag(fh(), 460, 1020, 150, 40, true)
    api.set(exampleScene(), { drag: true })
    expect(document.querySelectorAll('.ghost, .dragging, .tip')).toHaveLength(0)
    pointer('pointerup', fh(), { clientX: 610, clientY: 1060 })
    expect(go).not.toHaveBeenCalled()
    expect(el('c2')!.style.left).toBe('0px')
  })

  it('ids with a slash and 中文 are encoded', () => {
    const id = 'c/画布 1'
    const scene: Scene = exampleScene()
    for (const n of scene.nodes) {
      if (n.id === 'c2') n.id = id
      if (n.rapp?.frame === 'c2') n.rapp.frame = id
    }
    const { api, go } = mount({ ...BIG, drag: true })
    api.set(scene, { drag: true })
    drag(fh(id), 460, 1020, 150, 40)
    expect(go).toHaveBeenCalledTimes(1)
    expect(go.mock.calls[0][0].startsWith('rapp-do:place?node=c%2F%E7%94%BB%E5%B8%83%201&')).toBe(true)
    expect(el(CARD)!.style.left).toBe('410px')
  })
})
