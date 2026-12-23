// What the app gives the canvas page and what it calls (project canvas spec §10; plan B's contract): a scene in JSON Canvas
// with rApp's keys under `rapp`, as rust/canvas derives it, and a patch of it.
import type { CanvasTheme } from '../theme'
import type { PictureAnswer } from './images'

export type Tone = 'ok' | 'warn' | 'bad' | 'idle'

/** A card at work (§10.1): what the app knows of its session. word, app and device are the app's, not the spec's. */
export interface Live {
  state: 'working' | 'blocked' | 'done' | 'error' | 'idle'
  kind?: string
  name?: string
  msg?: string
  /** The status word of the overview's card (programPart), as 「等确认」. */
  word?: string
  /** The program, as claude. */
  app?: string
  /** The device's display name. */
  device?: string
}

export interface NodeExt {
  v: 1
  role: string
  frame?: string
  template?: string
  record?: string
  key?: string
  axis?: 'x' | 'y'
  value?: string | number
  data?: Record<string, unknown>
  style?: { tone?: Tone; personal?: boolean; fresh?: boolean }
  ref?: { session?: string; url?: string; file?: string; commit?: string }
  live?: Live
  [k: string]: unknown
}

export interface CanvasNode {
  id: string
  type: string
  x: number
  y: number
  width: number
  height: number
  color?: string
  text?: string
  file?: string
  url?: string
  label?: string
  rapp?: NodeExt
  [k: string]: unknown
}

export type Side = 'top' | 'right' | 'bottom' | 'left'

export interface CanvasEdge {
  id: string
  fromNode: string
  toNode: string
  fromSide?: Side
  toSide?: Side
  fromEnd?: 'none' | 'arrow'
  toEnd?: 'none' | 'arrow'
  color?: string
  label?: string
  rapp?: { v: 1; role: 'link'; record?: string; rel?: string }
}

export interface Scene {
  nodes: CanvasNode[]
  edges: CanvasEdge[]
  rapp?: { v: 1; kind: string; from?: string; at?: number; seq?: number }
}

/** What changed since the scene: remove first, then upsert; what it does not name stays. */
export interface Patch {
  v: 1
  seq: number
  upsert?: { nodes?: CanvasNode[]; edges?: CanvasEdge[] }
  remove?: { nodes?: string[]; edges?: string[] }
  /** The pictures of file nodes (images.ts), by path: what the app read from the repo, or why it could not. Not part of the
   *  scene: kept by the page across patches and the sets of the same canvas. */
  images?: Record<string, PictureAnswer>
}

export interface SetOptions {
  theme?: CanvasTheme
  /** Frames can be dragged and sized (a computer, a tablet); without it the page is only looked at and tapped (a phone). */
  drag?: boolean
  /** A touch screen: a line of help until the first gesture. */
  touch?: boolean
}

/** window.rapp on the canvas page. */
export interface CanvasApi {
  set(scene: Scene, opts?: SetOptions): void
  patch(p: Patch): void
  theme(t: CanvasTheme): void
  fit(): void
  select(id: string | null): void
}
