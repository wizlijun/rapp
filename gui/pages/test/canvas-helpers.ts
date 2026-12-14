// What the canvas page's tests share: the spec's example scene and patch, a mounted page, a big scene, and small readers.
import { vi, type Mock } from 'vitest'
import sceneText from '../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.scene.canvas?raw'
import patchText from '../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/patch.json?raw'
import { createCanvas } from '../src/canvas/canvas'
import type { CanvasApi, CanvasNode, Patch, Scene, SetOptions } from '../src/canvas/types'

/** The page's "now" in tests: the example scene's moment, 2026-12-13 20:13 in Shanghai. */
export const NOW = 1797164000

/** The spec's example scene (15 nodes, 1 edge), a fresh copy each time. */
export function exampleScene(): Scene {
  return JSON.parse(sceneText) as Scene
}

/** The spec's example patch: one card moved, two lane heads recounted. */
export function examplePatch(): Patch {
  return JSON.parse(patchText) as Patch
}

/** A fresh page in an empty body, its stage sized (1000×800 unless told), its now NOW, with the example scene set. */
export function mount(opts: SetOptions & { width?: number; height?: number } = {}): { api: CanvasApi; go: Mock; stage: HTMLElement } {
  const { width = 1000, height = 800, ...setOpts } = opts
  document.body.replaceChildren()
  const go = vi.fn()
  const api = createCanvas(document, { go, now: () => NOW })
  const stage = document.getElementById('stage')!
  Object.defineProperty(stage, 'clientWidth', { configurable: true, get: () => width })
  Object.defineProperty(stage, 'clientHeight', { configurable: true, get: () => height })
  api.set(exampleScene(), setOpts)
  return { api, go, stage }
}

/** frames frames of 1000×800 stacked downwards, each with cards cards <f>/r/<i> of 200×56. */
export function bigScene(frames: number, cards: number): Scene {
  const nodes: CanvasNode[] = []
  for (let f = 0; f < frames; f++) {
    const id = `f${f}`
    const y = f * 840
    nodes.push({ id, type: 'group', x: 0, y, width: 1000, height: 800, label: `容器 ${f}`, rapp: { v: 1, role: 'frame', template: 'lanes' } })
    for (let i = 0; i < cards; i++) {
      nodes.push({
        id: `${id}/r/${i}`, type: 'text', x: 20 + (i % 4) * 240, y: y + 40 + Math.floor(i / 4) * 15, width: 200, height: 56,
        text: `第 ${i} 条`,
        rapp: { v: 1, role: 'card', frame: id, record: `r-${f}-${i}`, data: { title: `第 ${i} 条` } },
      })
    }
  }
  return { nodes, edges: [], rapp: { v: 1, kind: 'scene', from: 'big.canvas', at: 1797164000, seq: 1 } }
}

/** The element drawn for the node. */
export function el(id: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-node="${CSS.escape(id)}"]`)
}

/** Dispatches a pointer event (bubbling, cancelable, pointer 1, a mouse's primary button unless told) on target and returns
 *  it; where there is no PointerEvent, a MouseEvent with the pointer's keys. */
export function pointer(type: string, target: EventTarget, init: PointerEventInit = {}): Event {
  const all = { bubbles: true, cancelable: true, pointerId: 1, pointerType: 'mouse', isPrimary: true, button: 0, ...init }
  const e = typeof PointerEvent === 'function'
    ? new PointerEvent(type, all)
    : Object.assign(new MouseEvent(type, all), { pointerId: all.pointerId, pointerType: all.pointerType, isPrimary: all.isPrimary })
  target.dispatchEvent(e)
  return e
}

/** The world's pan and zoom, read back from its transform: translate(<x>px, <y>px) scale(<s>). */
export function viewOf(): { x: number; y: number; scale: number } {
  const t = document.querySelector<HTMLElement>('.world')?.style.transform ?? ''
  const m = /translate\(\s*(-?[\d.e+-]+)px,\s*(-?[\d.e+-]+)px\)\s*scale\(\s*(-?[\d.e+-]+)\)/.exec(t)
  return m ? { x: Number(m[1]), y: Number(m[2]), scale: Number(m[3]) } : { x: 0, y: 0, scale: 1 }
}
