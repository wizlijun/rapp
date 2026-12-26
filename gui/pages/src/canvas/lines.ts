// A tap on a line between two Hosts (round table, rt-line): the lines have no box to be tapped in (the edges' svg takes
// no pointer), so the page finds the nearest one to where a tap fell, along the curve it is drawn as.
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
