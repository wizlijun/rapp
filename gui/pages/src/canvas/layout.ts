// Where things fall on a container's time axis (plan B, B4 and R3): the derivation's own geometry, so a tick sits where a card
// of that moment starts. The constants are the same as the ones of the same name in rust/canvas/src/derive.rs: change them
// together.
import type { CanvasNode } from './types'

/** The container's padding on the left, right and bottom. */
export const PAD = 20
/** The container's title bar: the inner box starts this far below its top. */
export const LABEL = 40
/** A lane head's height (lanes across, x). */
export const HEAD_H = 32
/** Between the lane heads and the cards. */
export const GAP = 12
/** A card's size. */
export const CARD_W = 200
export const CARD_H = 56

/** The stretch of a container a time axis runs along, in canvas coordinates: past the lanes of the other axis (if any) to
 *  the padding. lanes are the container's lanes; only those of the other axis count. */
export function timeSpan(frame: CanvasNode, lanes: CanvasNode[], axis: 'x' | 'y'): { lo: number; hi: number } {
  const across = lanes.filter((l) => l.rapp?.axis === (axis === 'x' ? 'y' : 'x'))
  if (axis === 'x') {
    const lo = across.length ? Math.max(...across.map((l) => l.x + l.width)) + GAP : frame.x + PAD
    return { lo, hi: frame.x + frame.width - PAD }
  }
  const lo = across.length ? Math.max(...across.map((l) => l.y + l.height)) + GAP : frame.y + LABEL
  return { lo, hi: frame.y + frame.height - PAD }
}

/** Where moment t falls between lo and hi when the axis runs from from to to; outside the range it sticks to the ends. */
export function pos(t: number, from: number, to: number, lo: number, hi: number): number {
  if (to <= from) return lo
  const c = Math.min(Math.max(t, from), to)
  return lo + Math.floor(((c - from) * (hi - lo)) / (to - from))
}
