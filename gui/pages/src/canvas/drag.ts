// Dragging and sizing a container on a computer or a tablet (project canvas spec §10, D17; plan B, B13). Held by its title
// bar it moves, with everything in it; held by its bottom right corner it is sized. An outline stays where it was. Letting go
// tells the shell where it is now with rapp-do:place, once the scene has it there (the shell writes it back, or sets the old
// scene again when it cannot). Escape, or the system taking the pointer (pointercancel), puts everything back.
import type { CanvasNode } from './types'
import { placeUrl } from './urls'
import { PAN_SLOP, type View } from './view'

/** The least a container is sized to, in canvas units: what the shell accepts. */
export const MIN_W = 200, MIN_H = 120

export const TIP = '松手就放在这里，别的不动'

export interface DragHost {
  stage: HTMLElement
  view(): View
  /** Containers can be dragged now (a computer, a tablet). */
  allowed(): boolean
  frame(id: string): CanvasNode | undefined
  element(id: string): HTMLElement | null
  members(id: string): string[]
  /** The edges drawn between two of these nodes: they move with them. */
  lines(ids: string[]): SVGElement[]
  /** Moves the nodes in the scene by (dx, dy) and draws them, and the edges at them, there. */
  shift(ids: string[], dx: number, dy: number): void
  /** Sizes the container in the scene and draws it so. */
  resize(id: string, w: number, h: number): void
  go(url: string): void
  /** The line by the pointer while dragging, at (sx, sy) on the stage; null takes it away. */
  tip(text: string | null, sx?: number, sy?: number): void
}

export interface Dragger {
  /** The container being dragged or sized. */
  dragging(): string | null
  /** A patch drew some elements again: the drag's look goes back on them (or the drag ends, its container gone). */
  again(): void
  /** Puts everything back, as Escape does. */
  cancel(): void
}

interface Rect {
  x: number
  y: number
  width: number
  height: number
}

interface Drag {
  id: string
  pointer: number
  /** By the corner (sized), else by the title bar (moved). */
  corner: boolean
  /** Where the pointer went down on the screen, and the zoom then. */
  from: { x: number; y: number }
  scale: number
  /** The container when it was pressed. */
  start: Rect
  /** How far the pointer has gone, in canvas units. */
  dx: number
  dy: number
  /** The outline where it was: there once the pointer has moved. */
  ghost: HTMLElement | null
  /** The elements that move with the container: its members and the edges between them. */
  moving: (HTMLElement | SVGElement)[]
}

export function wireDrag(host: DragHost): Dragger {
  const { stage } = host
  const document = stage.ownerDocument
  let drag: Drag | null = null

  const collect = (d: Drag) => {
    if (d.corner) return []
    const ids = [d.id, ...host.members(d.id)]
    const els: (HTMLElement | SVGElement)[] = []
    for (const id of ids.slice(1)) {
      const e = host.element(id)
      if (e) els.push(e)
    }
    return els.concat(host.lines(ids))
  }

  /** The size the corner gives, whole and not below the least. */
  const size = (d: Drag) => ({
    width: Math.max(MIN_W, Math.round(d.start.width + d.dx)),
    height: Math.max(MIN_H, Math.round(d.start.height + d.dy)),
  })
  /** Where the container is let go: whole canvas numbers. */
  const dropped = (d: Drag): Rect =>
    d.corner
      ? { x: d.start.x, y: d.start.y, ...size(d) }
      : { x: Math.round(d.start.x + d.dx), y: Math.round(d.start.y + d.dy), width: d.start.width, height: d.start.height }

  /** The drag's look on the elements drawn now. */
  const look = (d: Drag) => {
    const f = host.element(d.id)
    if (!f) return
    f.classList.add('dragging')
    let r: Rect
    if (d.corner) {
      const s = size(d)
      f.style.width = `${s.width}px`
      f.style.height = `${s.height}px`
      r = { ...d.start, ...s }
    } else {
      const t = `translate(${d.dx}px, ${d.dy}px)`
      f.style.transform = t
      for (const e of d.moving) e.style.transform = t
      r = { ...d.start, x: d.start.x + d.dx, y: d.start.y + d.dy }
    }
    if (!d.ghost) {
      const g = document.createElement('div')
      g.className = 'ghost'
      Object.assign(g.style, { left: `${d.start.x}px`, top: `${d.start.y}px`, width: `${d.start.width}px`, height: `${d.start.height}px` })
      d.ghost = g
    }
    // Under the container, in its layer (a patch may have drawn the container again).
    if (d.ghost.nextSibling !== f) f.before(d.ghost)
    const v = host.view()
    host.tip(TIP, v.x + (r.x + r.width) * v.scale + 10, v.y + (r.y + r.height) * v.scale + 8)
  }

  /** The look taken off; the container at the size the scene has. */
  const end = (d: Drag) => {
    drag = null
    const f = host.element(d.id)
    const n = host.frame(d.id)
    if (f) {
      f.classList.remove('dragging')
      f.style.transform = ''
      if (n) {
        f.style.width = `${n.width}px`
        f.style.height = `${n.height}px`
      }
    }
    for (const e of d.moving) e.style.transform = ''
    d.ghost?.remove()
    host.tip(null)
    try {
      if (stage.hasPointerCapture?.(d.pointer)) stage.releasePointerCapture(d.pointer)
    } catch {
      // The pointer is gone already.
    }
  }

  const cancel = () => {
    if (drag) end(drag)
  }

  const drop = (d: Drag) => {
    end(d)
    if (!d.ghost) return
    const r = dropped(d)
    if (r.x === d.start.x && r.y === d.start.y && r.width === d.start.width && r.height === d.start.height) return
    const n = host.frame(d.id)
    if (!n) return
    // The scene has it there first; then the shell is told, in this handler (a navigation the page starts itself).
    if (d.corner) host.resize(d.id, r.width, r.height)
    else host.shift([d.id, ...host.members(d.id)], r.x - n.x, r.y - n.y)
    host.go(placeUrl(d.id, r))
  }

  // In the capture phase on the stage: a press on a title bar or a corner never reaches the view, which would pan.
  stage.addEventListener('pointerdown', (e) => {
    if (drag) {
      // The same pointer again: its up never came. Another one while dragging does nothing else.
      if (e.pointerId === drag.pointer) cancel()
      else {
        e.stopPropagation()
        return
      }
    }
    if (!e.isPrimary || (e.pointerType === 'mouse' && e.button !== 0) || !host.allowed()) return
    const t = e.target instanceof Element ? e.target : null
    const part = t?.closest('.handle') ?? t?.closest('.fh')
    const frameEl = part?.closest<HTMLElement>('.frame')
    const id = frameEl?.dataset.node
    const n = id === undefined ? undefined : host.frame(id)
    if (!n || id === undefined) return
    e.stopPropagation()
    drag = {
      id, pointer: e.pointerId, corner: part!.classList.contains('handle'),
      from: { x: e.clientX, y: e.clientY }, scale: host.view().scale,
      start: { x: n.x, y: n.y, width: n.width, height: n.height },
      dx: 0, dy: 0, ghost: null, moving: [],
    }
    drag.moving = collect(drag)
    try {
      stage.setPointerCapture?.(e.pointerId)
    } catch {
      // Not a pointer the browser knows (a synthetic event): the stage still hears it.
    }
  }, true)

  stage.addEventListener('pointermove', (e) => {
    const d = drag
    if (!d || e.pointerId !== d.pointer) return
    e.stopPropagation()
    const sx = e.clientX - d.from.x
    const sy = e.clientY - d.from.y
    // Not a drag until the pointer has gone as far as the view's pan needs: a jittery tap on a title bar does nothing.
    if (!d.ghost && Math.hypot(sx, sy) <= PAN_SLOP) return
    d.dx = sx / d.scale
    d.dy = sy / d.scale
    look(d)
  }, true)

  stage.addEventListener('pointerup', (e) => {
    const d = drag
    if (!d || e.pointerId !== d.pointer) return
    e.stopPropagation()
    drop(d)
  }, true)

  stage.addEventListener('pointercancel', (e) => {
    const d = drag
    if (!d || e.pointerId !== d.pointer) return
    e.stopPropagation()
    end(d)
  }, true)

  document.defaultView?.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !drag) return
    e.preventDefault()
    cancel()
  })

  return {
    dragging: () => drag?.id ?? null,
    again() {
      const d = drag
      if (!d) return
      if (!host.frame(d.id)) {
        cancel()
        return
      }
      d.moving = collect(d)
      if (d.ghost) look(d)
    },
    cancel,
  }
}
