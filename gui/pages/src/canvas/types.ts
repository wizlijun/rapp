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

/** A bar over a seat's avatar (roundtable spec §10): how much is left, 0–100; null when nothing feeds it yet. The level is the
 *  source's, never worked out here. */
export interface SeatBar {
  abbr: string
  value: number | null
  level: 'ok' | 'warn' | 'danger'
  /** The number is old: the bar is grey and words says how old. */
  stale?: boolean
  words?: string
}

/** The bubbles on the round table's desk (rt-feed): the last lines the Hosts said back to the owner and the owner's own,
 *  oldest first, each already short (the app cuts them); [still]: put in place without sliding (减少动画, Paper). */
export interface SeatFeed {
  still?: boolean
  rows?: FeedRow[]
}

/** One bubble: a Host's (its name, initial, the avatar its seat has, what a tap opens) or the owner's ([me]: 「你」 or
 *  「你 → 小布」 as its name, never a link). */
export interface FeedRow {
  id: string
  text: string
  name?: string
  me?: boolean
  initial?: string
  avatar?: string
  open?: string
}

/** A seat at the round table (roundtable spec §5; rt-s4 contract §3): what the app puts on the node; the page only draws it. */
export interface Seat {
  kind: 'host' | 'me' | 'summary'
  status?: 'needs_you' | 'news' | 'working' | 'idle' | 'offline'
  initial?: string
  /** A Host's avatar: the key of its picture among the patches' images (the app draws it: the Host's own picture, or its
   *  maze). Without it, or before its picture came, the ring and the mark only. Yours: your picture (你的头像); without
   *  it, or before it came, your initial. */
  avatar?: string
  /** The avatar is the Host's own picture (not the maze): a small well goes under the mark so it reads on any picture. */
  photo?: boolean
  name?: string
  /** What the Host is for (PM · rApp · wiz, 畅想家), the app's words: a tag each under its name, plainer than the marks. */
  roles?: string[]
  line?: string
  strong?: boolean
  note?: string
  marks?: string[]
  bars?: SeatBar[]
  dim?: boolean
  /** The device's display name, under the seat's name. */
  device?: string
  /** The summary's words and whether it can be tapped. */
  text?: string
  enabled?: boolean
  /** The summary: how many rings of seats are round the table (the table is drawn one size whatever it says). */
  rings?: number
  /** The summary: the bubbles on the desk under it (rt-feed, round-table spec §5.8), the app's; none, the desk is empty. */
  feed?: SeatFeed
  /** It sits behind the first ring (rt-ring): avatar, name, roles and mark only; its line, note, device and bars are left
   *  out (its title keeps the line). */
  fold?: boolean
  /** The avatar is held and listened to (roundtable spec §5.6): rings of sound round it. */
  talk?: boolean
  /** Where the app put the card of what this Host asks (spec §5.4), in the page's window, CSS pixels: a line runs from the
   *  avatar to it. The card itself is the app's; the page only draws the line. */
  card?: { x: number; y: number; width: number; height: number }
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
  seat?: Seat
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
  /** fade: how much of a line between two Hosts is left (1 just sent, 0 at ten minutes; rt-line); on: its card is out. */
  rapp?: { v: 1; role: 'link'; record?: string; rel?: string; fade?: number; on?: boolean }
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
