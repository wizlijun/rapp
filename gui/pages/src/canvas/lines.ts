// A tap on a line between two Hosts (round table, rt-line): the lines have no box to be tapped in (the edges' svg takes
// no pointer), so the page finds the nearest one to where a tap fell, along the curve it is drawn as. Each line also has
// a handle in its middle (rt-handle, 东家 12-26), an arrow from who spoke to whom, easier to hit than the line.
import { edgeCurve } from './draw'
import type { CanvasEdge, CanvasNode } from './types'

/** Points along each curve: enough that a straight piece is never far off it. */
const STEPS = 24

const at = (t: number, p0: number, p1: number, p2: number, p3: number) => {
  const u = 1 - t
  return u * u * u * p0 + 3 * u * u * t * p1 + 3 * u * t * t * p2 + t * t * t * p3
}

/** How far (x, y) is from the segment p–q. */
function toSegment(x: number, y: number, px: number, py: number, qx: number, qy: number): number {
  const dx = qx - px
  const dy = qy - py
  const len = dx * dx + dy * dy
  const t = len === 0 ? 0 : Math.max(0, Math.min(1, ((x - px) * dx + (y - py) * dy) / len))
  return Math.hypot(x - (px + t * dx), y - (py + t * dy))
}

/** How far the world point (x, y) is from edge e drawn between from and to. */
export function distanceToEdge(e: CanvasEdge, from: CanvasNode, to: CanvasNode, x: number, y: number): number {
  const { a, c1, c2, b } = edgeCurve(e, from, to)
  let best = Infinity
  let px = a.x
  let py = a.y
  for (let i = 1; i <= STEPS; i++) {
    const t = i / STEPS
    const qx = at(t, a.x, c1[0], c2[0], b.x)
    const qy = at(t, a.y, c1[1], c2[1], b.y)
    best = Math.min(best, toSegment(x, y, px, py, qx, qy))
    px = qx
    py = qy
  }
  return best
}

/** How wide the handle is drawn, in the window's pixels whatever the zoom; the box a tap on it falls in, with a pointer
 *  and with a finger; the least it fades to while its line is there. */
export const HANDLE_DOT = 16
export const HANDLE_BOX = 32
export const HANDLE_BOX_TOUCH = 44
export const HANDLE_MIN = 0.4

/** The middle of edge e's curve (t = ½), in the world, and which way the curve runs there: degrees, 0 to the right, 90
 *  down, from the edge's from (who spoke) to its to. */
export function edgeMiddle(e: CanvasEdge, from: CanvasNode, to: CanvasNode): { x: number; y: number; angle: number } {
  const { a, c1, c2, b } = edgeCurve(e, from, to)
  const x = (a.x + 3 * c1[0] + 3 * c2[0] + b.x) / 8
  const y = (a.y + 3 * c1[1] + 3 * c2[1] + b.y) / 8
  // The curve's way at t = ½ is along b + c2 − c1 − a.
  const dx = b.x + c2[0] - c1[0] - a.x
  const dy = b.y + c2[1] - c1[1] - a.y
  const angle = Math.atan2(dy, dx) * 180 / Math.PI
  return { x, y, angle: Object.is(angle, -0) ? 0 : angle }
}

/** How opaque a line's handle is: as the line (fade, what the app says is left), never below HANDLE_MIN so a line about to
 *  go can still be hit; plain when its card is out (on) or nothing is said. Null when the line has faded out: no handle. */
export function handleOpacity(fade: number | undefined, on: boolean): number | null {
  if (on || typeof fade !== 'number' || !Number.isFinite(fade)) return 1
  if (fade <= 0) return null
  return Math.max(HANDLE_MIN, Math.min(1, fade))
}

/** The line between two Hosts (rel says) nearest the world point (x, y), when it is within max of it; null for none. */
export function lineAt(edges: Iterable<CanvasEdge>, nodes: Map<string, CanvasNode>, x: number, y: number, max: number): string | null {
  let best: string | null = null
  let near = max
  for (const e of edges) {
    if (e.rapp?.rel !== 'says') continue
    const from = nodes.get(e.fromNode)
    const to = nodes.get(e.toNode)
    if (!from || !to) continue
    const d = distanceToEdge(e, from, to, x, y)
    if (d <= near) {
      near = d
      best = e.id
    }
  }
  return best
}
