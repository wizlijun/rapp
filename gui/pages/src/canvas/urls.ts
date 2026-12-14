// The page's only two ways back to the shell (project canvas spec §10): navigations the shell stops and reads. The node's
// id goes through encodeURIComponent, so a standard query decoder gives it back as it was (slashes, spaces, 中文, ? & # + %).

/** A card tapped: rapp-do:open?node=<id>. */
export function openUrl(id: string): string {
  return 'rapp-do:open?node=' + encodeURIComponent(id)
}

/** A frame dragged or sized: rapp-do:place?node=<id>&x=&y=&width=&height=, the four numbers whole, in this order. */
export function placeUrl(id: string, r: { x: number; y: number; width: number; height: number }): string {
  const n = (v: number) => String(Number.isFinite(v) ? Math.round(v) || 0 : 0)
  return `rapp-do:place?node=${encodeURIComponent(id)}&x=${n(r.x)}&y=${n(r.y)}&width=${n(r.width)}&height=${n(r.height)}`
}
