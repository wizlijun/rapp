// Dragging a Host's seat at the round table (rt-desk 12-25: 自由拖放, 记住每个人的位置). A press on a Host's seat that moves
// further than a pan needs (PAN_SLOP) before it holds (HOLD_MS) moves the seat, not the view; letting go tells the shell
// where the seat is now with rapp-do:place (the shells let a place through right after a drag), in the scene's units, once
// the scene has it there. The app keeps it (and moves it off the table's edge or another seat when it lands so). A press
// that holds still is still to talk (hold.ts); the owner's seat is never dragged. Escape, or the system taking the pointer,
// puts it back.
import type { CanvasNode } from './types'
import { placeUrl } from './urls'
import { PAN_SLOP, type View } from './view'

export interface SeatDragHost {
  stage: HTMLElement
  view(): View
  /** The Host's seat the press is on, if any. */
  seat(target: Element | null): CanvasNode | undefined
  element(id: string): HTMLElement | null
  /** A hold went off: the press is the app's, never a drag. */
  holding(): boolean
  /** Moves the node in the scene by (dx, dy) and draws it, and the lines at it, there. */
  shift(id: string, dx: number, dy: number): void
  go(url: string): void
}

export interface SeatDragger {
  dragging(): string | null
  cancel(): void
}

export function wireSeatDrag(host: SeatDragHost): SeatDragger {
  const { stage } = host
  const document = stage.ownerDocument
  let press: { id: string; pointer: number; from: { x: number; y: number }; scale: number; dx: number; dy: number; on: boolean } | null =
    null
  /** The click after a drag is not a tap. */
  let swallow = false

  const end = () => {
    const p = press
    press = null
    if (!p) return
    const e = host.element(p.id)
    if (e) {
      e.classList.remove('dragging')
      e.style.transform = ''
    }
    try {
      if (stage.hasPointerCapture?.(p.pointer)) stage.releasePointerCapture(p.pointer)
    } catch {
      // The pointer is gone already.
    }
  }

  stage.addEventListener('pointerdown', (e) => {
    if (press) end()
    swallow = false
    if (!e.isPrimary || (e.pointerType === 'mouse' && e.button !== 0)) return
    const n = host.seat(e.target instanceof Element ? e.target : null)
    if (!n) return
    press = { id: n.id, pointer: e.pointerId, from: { x: e.clientX, y: e.clientY }, scale: host.view().scale, dx: 0, dy: 0, on: false }
  }, true)

  stage.addEventListener('pointermove', (e) => {
    const p = press
    if (!p || e.pointerId !== p.pointer) return
    if (host.holding()) {
      end()
      return
    }
    const sx = e.clientX - p.from.x
    const sy = e.clientY - p.from.y
    if (!p.on && Math.hypot(sx, sy) <= PAN_SLOP) return
    // Moved before it held: a drag of the seat; the view does not pan under it.
    e.stopPropagation()
    if (!p.on) {
      p.on = true
      try {
        stage.setPointerCapture?.(e.pointerId)
      } catch {
        // A synthetic pointer: the stage still hears it.
      }
    }
    p.dx = sx / p.scale
    p.dy = sy / p.scale
    const el = host.element(p.id)
    if (el) {
      el.classList.add('dragging')
      el.style.transform = `translate(${p.dx}px, ${p.dy}px)`
    }
  }, true)

  stage.addEventListener('pointerup', (e) => {
    const p = press
    if (!p || e.pointerId !== p.pointer) return
    end()
    if (!p.on) return
    swallow = true
    const dx = Math.round(p.dx), dy = Math.round(p.dy)
    if (dx === 0 && dy === 0) return
    host.shift(p.id, dx, dy)
    const n = host.seat(host.element(p.id))
    if (!n) return
    // The scene has it there first; then the shell is told, in this handler (a navigation right after the drag).
    host.go(placeUrl(n.id, { x: n.x, y: n.y, width: n.width, height: n.height }))
  }, true)

  stage.addEventListener('pointercancel', (e) => {
    if (press && e.pointerId === press.pointer) end()
  }, true)

  stage.addEventListener('click', (e) => {
    if (!swallow) return
    swallow = false
    e.preventDefault()
    e.stopPropagation()
  }, true)

  document.defaultView?.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !press?.on) return
    e.preventDefault()
    end()
  })

  return { dragging: () => (press?.on ? press.id : null), cancel: end }
}
