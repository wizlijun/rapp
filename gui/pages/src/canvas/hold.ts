// Holding a seat down (roundtable spec §5.6, §13; rt-s4 contract §4). A Host's seat or yours, pressed and held HOLD_MS without
// moving further than a pan needs and without a second finger, tells the shell once with rapp-do:hold, where the seat is in
// the window now. On a Host's avatar it is to talk; on the rest of that seat (its name, its line) the hold says menu=1, and
// the app offers what can be done with the seat (设为上位, rt-desk 12-25): the shells let a hold through, never a right click. From there the app's own layer takes the press (talking, letting go, sliding off); the page only keeps the
// press from also being a tap (its click does not open) or a pan. A pan, a pinch and dragging a container are as before;
// a mouse's other buttons never hold.
import type { CanvasNode } from './types'
import { holdUrl } from './urls'
import { PAN_SLOP } from './view'

export const HOLD_MS = 450

export interface HoldHost {
  stage: HTMLElement
  /** The seat the press is on that can be held, if any. */
  seat(target: Element | null): CanvasNode | undefined
  /** Whether a hold of node n pressed at target is for the seat's menu (a Host's seat off its avatar), not to talk. */
  menu?(n: CanvasNode, target: Element | null): boolean
  /** The seat again, from the scene as it is now (a patch may have redrawn or taken it away). */
  again(id: string): CanvasNode | undefined
  /** Where the node is in the page's window now, in CSS pixels. */
  rect(n: CanvasNode): { x: number; y: number; width: number; height: number }
  go(url: string): void
}

export interface Holder {
  /** Whether a hold went off and its press is still down. */
  holding(): boolean
  /** A whole new scene: a press waiting to hold waits no more. */
  cancel(): void
}

export function wireHold(host: HoldHost): Holder {
  const { stage } = host
  /** A press on a seat, waiting for HOLD_MS. */
  let press: { pointer: number; x: number; y: number; id: string; menu: boolean; timer: number } | null = null
  /** The pointer of the hold that went off, until it is up. */
  let held: number | null = null
  /** The click after a hold is not a tap. */
  let swallow = false
  /** How many pointers are down on the stage. */
  const down = new Set<number>()

  const wait = () => {
    if (press) clearTimeout(press.timer)
    press = null
  }

  const fire = () => {
    const p = press
    press = null
    if (!p) return
    const n = host.again(p.id)
    if (!n) return
    held = p.pointer
    swallow = true
    host.go(holdUrl(n.id, host.rect(n), p.menu))
  }

  // In the capture phase: before the view pans and before the press reaches what it is on.
  stage.addEventListener('pointerdown', (e) => {
    down.delete(e.pointerId)
    if (down.size === 0 && held === null) swallow = false
    down.add(e.pointerId)
    // A second finger: a pinch, never a hold.
    if (down.size > 1) {
      wait()
      return
    }
    held = null
    wait()
    if (!e.isPrimary || (e.pointerType === 'mouse' && e.button !== 0)) return
    const target = e.target instanceof Element ? e.target : null
    const n = host.seat(target)
    if (!n) return
    const menu = host.menu?.(n, target) ?? false
    press = { pointer: e.pointerId, x: e.clientX, y: e.clientY, id: n.id, menu, timer: setTimeout(fire, HOLD_MS) as unknown as number }
  }, true)

  stage.addEventListener('pointermove', (e) => {
    if (held === e.pointerId) {
      // The app has the press now: the canvas does not pan under it.
      e.stopPropagation()
      return
    }
    if (press && e.pointerId === press.pointer && Math.hypot(e.clientX - press.x, e.clientY - press.y) > PAN_SLOP) wait()
  }, true)

  const up = (e: PointerEvent) => {
    down.delete(e.pointerId)
    if (press && e.pointerId === press.pointer) wait()
    if (held === e.pointerId) held = null
  }
  stage.addEventListener('pointerup', up, true)
  stage.addEventListener('pointercancel', up, true)

  stage.addEventListener('click', (e) => {
    if (!swallow) return
    swallow = false
    e.preventDefault()
    e.stopPropagation()
  }, true)

  // A long press on a link would bring up the system's menu for it (Android), and take the press away.
  stage.addEventListener('contextmenu', (e) => {
    if (press || held !== null || host.seat(e.target instanceof Element ? e.target : null)) e.preventDefault()
  }, true)

  return {
    holding: () => held !== null,
    cancel: wait,
  }
}
