// The canvas page (project canvas spec §10): it only draws. The shell gives it a scene and patches through window.rapp; the
// only ways back are two navigations, rapp-do:open (a card tapped) and rapp-do:place (a frame dragged or sized).
import { applyCanvasTheme } from '../theme'
import type { CanvasApi } from './types'

export interface CanvasDeps {
  /** Where the page tells the shell: a navigation. */
  go?: (url: string) => void
}

const SVG = 'http://www.w3.org/2000/svg'

export function createCanvas(document: Document, deps: CanvasDeps = {}): CanvasApi {
  // Used from Task 2 on (open, place).
  const go = deps.go ?? ((url: string) => document.defaultView!.location.assign(url))
  const el = <K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> = {}) =>
    Object.assign(document.createElement(tag), props)

  // body > #stage > .world (panned and zoomed by a transform) > frames, then the edges, then the nodes. Over the world: the
  // frames' names when zoomed far out, the zoom bar, and the line of help.
  const stage = el('div', { id: 'stage' })
  const world = el('div', { className: 'world' })
  const frames = el('div', { className: 'frames' })
  const edges = document.createElementNS(SVG, 'svg')
  edges.setAttribute('class', 'edges')
  const nodes = el('div', { className: 'nodes' })
  world.append(frames, edges, nodes)
  const labels = el('div', { className: 'labels' })
  const zoom = el('div', { className: 'zoom' })
  const hint = el('div', { className: 'hint', hidden: true })
  stage.append(world, labels, zoom, hint)
  document.body.append(stage)

  return {
    set() {},
    patch() {},
    theme(t) {
      applyCanvasTheme(document.documentElement.style, t)
    },
    fit() {},
    select() {},
  }
}
