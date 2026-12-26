// The page's ways back to the shell (project canvas spec §10; hold: roundtable spec §13, rt-s4 contract §4): navigations the shell stops and reads. The node's
// id goes through encodeURIComponent, so a standard query decoder gives it back as it was (slashes, spaces, 中文, ? & # + %).

/** A card tapped: rapp-do:open?node=<id>. */
export function openUrl(id: string): string {
  return 'rapp-do:open?node=' + encodeURIComponent(id)
}

/** A line between two Hosts tapped (the round table, rt-line): an open of it that says where, in the page's window, whole:
 *  rapp-do:open?node=<id>&x=&y=&width=0&height=0. */
export function lineOpenUrl(id: string, x: number, y: number): string {
  return withRect('open', id, { x, y, width: 0, height: 0 })
}

interface Rect {
  x: number
  y: number
  width: number
  height: number
}

/** A node and four whole numbers, in this order: the query of place and hold. */
const withRect = (action: string, id: string, r: Rect) => {
  const n = (v: number) => String(Number.isFinite(v) ? Math.round(v) || 0 : 0)
  return `rapp-do:${action}?node=${encodeURIComponent(id)}&x=${n(r.x)}&y=${n(r.y)}&width=${n(r.width)}&height=${n(r.height)}`
}

/** A frame dragged or sized: rapp-do:place?node=<id>&x=&y=&width=&height=, the four numbers whole, in this order. */
export function placeUrl(id: string, r: Rect): string {
  return withRect('place', id, r)
}

/** A seat held down (the round table): rapp-do:hold?node=<id>&x=&y=&width=&height=, where the seat is in the page's window
 *  now, in CSS pixels, whole; [menu]: held off its avatar (its name, its line), `&menu=1` after them: the app offers what
 *  can be done with the seat instead of listening. What the hold does from there on is the app's. */
export function holdUrl(id: string, r: Rect, menu = false): string {
  return withRect('hold', id, r) + (menu ? '&menu=1' : '')
}
