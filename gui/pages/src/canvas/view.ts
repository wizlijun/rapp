// The canvas page's pan and zoom (plan B, B10 and B11): the world is moved by a CSS transform, screen = x + world × scale.
// The wheel (two fingers on a trackpad) pans; ctrl/⌘ with the wheel, Safari's trackpad pinch and two fingers on a touch screen
// zoom, keeping the point under the pointer or between the fingers where it is; one finger or the mouse held down pans once it
// has moved further than PAN_SLOP. Dragging a frame (Task 7) takes its pointer before it gets here.

export const MIN_SCALE = 0.05, MAX_SCALE = 4, STEP = 1.25, LOD_BELOW = 0.5, PAN_SLOP = 6, FIT_MARGIN = 24
/** The most one wheel event zooms by, in wheel pixels (×0.01 in the exponent): a mouse's notch (100 px, or 3 lines) is about
 *  one STEP (e^0.25 ≈ 1.28), a trackpad's small steps zoom by small amounts. */
export const WHEEL_ZOOM_MAX = 25

export interface View {
  x: number
  y: number
  scale: number
}

export interface Bounds {
  x: number
  y: number
  width: number
  height: number
}

const clamp = (s: number) => Math.min(Math.max(s, MIN_SCALE), MAX_SCALE)

/** The whole of bounds in a w×h window with FIT_MARGIN around it, never above 100%, in the middle. */
export function fitView(bounds: Bounds, w: number, h: number): View {
  if (!(bounds.width > 0) || !(bounds.height > 0)) return { x: 0, y: 0, scale: 1 }
  const m = FIT_MARGIN * 2
  const scale = clamp(Math.min((w - m) / bounds.width, (h - m) / bounds.height, 1))
  return {
    x: (w - bounds.width * scale) / 2 - bounds.x * scale,
    y: (h - bounds.height * scale) / 2 - bounds.y * scale,
    scale,
  }
}

/** v zoomed by factor (the scale kept in range), the world point under the screen point (sx, sy) staying there. */
export function zoomAt(v: View, factor: number, sx: number, sy: number): View {
  const scale = clamp(v.scale * factor)
  const k = scale / v.scale
  return { x: sx - (sx - v.x) * k, y: sy - (sy - v.y) * k, scale }
}

export interface ViewControl {
  get(): View
  /** The person set the view (the zoom bar's buttons): as a pan or a zoom of theirs. */
  set(v: View): void
  /** Whether the person has panned or zoomed since the view was last fitted. */
  touched(): boolean
  /** Whether this press (still down, or the last one) panned or pinched: its click is not a tap. */
  moved(): boolean
  /** The click after a moved press has been stopped: the next click (one with no press, from VoiceOver) is a tap again. */
  clearMoved(): void
  /** The whole of bounds in the stage; the person has not moved it since. */
  fitTo(bounds: Bounds): void
}

interface Point {
  x: number
  y: number
}

const dist = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y)
const mid = (a: Point, b: Point): Point => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 })

export function createView(stage: HTMLElement, world: HTMLElement, onChange: (v: View) => void): ViewControl {
  let view: View = { x: 0, y: 0, scale: 1 }
  let touched = false
  let moved = false

  const show = (v: View) => {
    view = v
    world.style.transform = `translate(${v.x}px, ${v.y}px) scale(${v.scale})`
    stage.classList.toggle('lod', v.scale < LOD_BELOW)
    onChange(v)
  }
  const byPerson = (v: View) => {
    touched = true
    show(v)
  }
  /** A point of an event in the stage's coordinates. */
  const at = (e: { clientX: number; clientY: number }): Point => {
    const r = stage.getBoundingClientRect()
    return { x: e.clientX - r.left, y: e.clientY - r.top }
  }
  const busy = (on: boolean) => {
    world.style.willChange = on ? 'transform' : ''
  }

  stage.addEventListener('wheel', (e) => {
    e.preventDefault()
    const k = e.deltaMode === 1 ? 16 : 1
    if (e.ctrlKey || e.metaKey) {
      const p = at(e)
      const d = Math.min(Math.max(e.deltaY * k, -WHEEL_ZOOM_MAX), WHEEL_ZOOM_MAX)
      byPerson(zoomAt(view, Math.exp(-d * 0.01), p.x, p.y))
    } else byPerson({ ...view, x: view.x - e.deltaX * k, y: view.y - e.deltaY * k })
  }, { passive: false })

  // The pointers down on the stage, where each is now.
  const down = new Map<number, Point>()
  /** One pointer: where it went down and the view then; panning once it has gone past the slop. */
  let pan: { from: Point; view: View; on: boolean } | null = null
  /** Two pointers: how far apart and where between them they started, and the view then. */
  let pinch: { dist: number; mid: Point; view: View } | null = null

  const startPan = (p: Point, on: boolean) => {
    pan = { from: p, view, on }
  }
  const startPinch = () => {
    const [a, b] = [...down.values()]
    pinch = { dist: Math.max(dist(a, b), 1), mid: mid(a, b), view }
    pan = null
  }

  stage.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'mouse' && e.button !== 0 && e.button !== 1) return
    // A pointer whose up never came (released outside the window) starts again.
    down.delete(e.pointerId)
    if (down.size === 0) moved = false
    down.set(e.pointerId, at(e))
    if (down.size === 1) startPan(at(e), false)
    else if (down.size === 2) {
      // Two fingers are a pinch from the start: never a tap on what is under them.
      moved = true
      busy(true)
      for (const id of down.keys()) stage.setPointerCapture?.(id)
      startPinch()
    }
  })

  stage.addEventListener('pointermove', (e) => {
    if (!down.has(e.pointerId)) return
    const p = at(e)
    down.set(e.pointerId, p)
    if (pinch && down.size >= 2) {
      const [a, b] = [...down.values()]
      const m = mid(a, b)
      const z = zoomAt(pinch.view, dist(a, b) / pinch.dist, pinch.mid.x, pinch.mid.y)
      byPerson({ ...z, x: z.x + m.x - pinch.mid.x, y: z.y + m.y - pinch.mid.y })
    } else if (pan) {
      const dx = p.x - pan.from.x
      const dy = p.y - pan.from.y
      if (!pan.on && Math.hypot(dx, dy) <= PAN_SLOP) return
      if (!pan.on) {
        // Captured only now: a tap that does not move keeps its click on what was tapped.
        pan.on = true
        moved = true
        busy(true)
        stage.setPointerCapture?.(e.pointerId)
      }
      byPerson({ ...pan.view, x: pan.view.x + dx, y: pan.view.y + dy })
    }
  })

  const up = (e: PointerEvent) => {
    if (!down.delete(e.pointerId)) return
    pinch = null
    if (down.size === 1) {
      // One finger of a pinch lifted: the other pans on from where it is.
      startPan([...down.values()][0], true)
    } else if (down.size === 0) {
      pan = null
      busy(false)
    } else startPinch()
  }
  stage.addEventListener('pointerup', up)
  stage.addEventListener('pointercancel', up)

  // A link held and moved pans; it is not dragged away.
  stage.addEventListener('dragstart', (e) => e.preventDefault())

  // A key pressed after a pan (Enter on a card) is not the pan's click.
  stage.addEventListener('keydown', () => {
    moved = false
  })

  // Safari's trackpad pinch (and iOS's two fingers, which the pointers already zoom). e.scale is since the gesture's start.
  let gestureScale = 1
  type Gesture = Event & { scale: number; clientX: number; clientY: number }
  stage.addEventListener('gesturestart', (e) => {
    e.preventDefault()
    gestureScale = (e as Gesture).scale || 1
    busy(true)
  })
  stage.addEventListener('gesturechange', (e) => {
    e.preventDefault()
    const g = e as Gesture
    const factor = g.scale / gestureScale
    gestureScale = g.scale
    if (pinch || !Number.isFinite(factor) || factor <= 0) return
    const p = at(g)
    byPerson(zoomAt(view, factor, p.x, p.y))
  })
  stage.addEventListener('gestureend', (e) => {
    e.preventDefault()
    if (down.size === 0) busy(false)
  })

  return {
    get: () => view,
    set: byPerson,
    touched: () => touched,
    moved: () => moved,
    clearMoved() {
      moved = false
    },
    fitTo(bounds) {
      touched = false
      show(fitView(bounds, stage.clientWidth, stage.clientHeight))
    },
  }
}
