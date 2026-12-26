// The bubbles on the round table's desk (rt-feed, round-table spec §5.8): the summary's button on the table's top edge, the
// last few lines under it inside the table, a Host's a way into its chat, the owner's not; a new one slides in from below
// and the top one fades, at once with still (减少动画, Paper).
import { describe, expect, it, vi } from 'vitest'
import { createCanvas } from '../src/canvas/canvas'
import { DESK, FEED_ROWS, TABLE } from '../src/canvas/seat'
import type { CanvasApi, CanvasNode, FeedRow, Scene, Seat } from '../src/canvas/types'
import { openUrl } from '../src/canvas/urls'
import { el, NOW } from './canvas-helpers'
import css from '../static/canvas.css?raw'

const summaryNode = (seat: Seat): CanvasNode => ({
  id: 'rt/k/summary', type: 'text', x: 400, y: 420, width: 400, height: 60, rapp: { v: 1, role: 'card', frame: 'rt', key: 'summary', seat },
})
const host = (id: string, name: string, text: string, extra: Partial<FeedRow> = {}): FeedRow =>
  ({ id, name, initial: name.slice(0, 1), open: 'feed:' + id.split('/')[0], text, ...extra })
const owner = (id: string, text: string, name = '你'): FeedRow => ({ id, me: true, name, text })
const ROLL: FeedRow[] = [
  owner('m4/1/o', '报到'),
  host('m4/1/a', '小布', '一'),
  host('mac2/2/a', '森·太一', '二'),
  host('mini/3/a', '老布', '三'),
  host('m5/4/a', '高桥·健二', '四'),
  host('m6/5/a', '小红B', '五'),
]
const sum = (rows?: FeedRow[], still = false): Seat => ({ kind: 'summary', text: '1 件等你', enabled: true, ...(rows ? { feed: { still, rows } } : {}) })

function mount(seat: Seat): CanvasApi {
  document.body.replaceChildren()
  const api = createCanvas(document, { go: vi.fn(), now: () => NOW })
  const stage = document.getElementById('stage')!
  Object.defineProperty(stage, 'clientWidth', { configurable: true, get: () => 1200 })
  Object.defineProperty(stage, 'clientHeight', { configurable: true, get: () => 900 })
  const scene: Scene = {
    nodes: [{ id: 'rt', type: 'group', x: 0, y: 0, width: 1200, height: 900, rapp: { v: 1, role: 'frame', template: 'roundtable' } }, summaryNode(seat)],
    edges: [],
    rapp: { v: 1, kind: 'scene', from: 'roundtable.canvas', at: NOW, seq: 1 },
  }
  api.set(scene)
  return api
}

const feed = () => el('rt/k/summary')!.querySelector<HTMLElement>(':scope > .feed')
const rows = () => [...feed()!.querySelectorAll<HTMLElement>('.rows > .fr')]
const words = (rs: HTMLElement[]) => rs.map((r) => `${r.querySelector('.nm')!.textContent}:${r.querySelector('.tx')!.textContent}`)

/** Whether (x, y) from the table's centre is inside its ellipse. */
const inTable = (x: number, y: number) => (x / (TABLE.width / 2)) ** 2 + (y / (TABLE.height / 2)) ** 2 <= 1

describe('the desk', () => {
  it('the summary\'s button sits on the table\'s top edge; the rows under it, all inside the table', () => {
    mount(sum(ROLL))
    const b = el('rt/k/summary')!.querySelector<HTMLElement>('.btn')!
    expect(b.style.transform).toBe(`translateY(${DESK.button}px)`)
    // The button (48 high, up to 320 wide) and the rows' box stay inside the ellipse.
    const top = DESK.button - 24, bottom = DESK.button + 24
    expect(inTable(160, top) && inTable(160, bottom)).toBe(true)
    expect(bottom).toBeLessThan(DESK.top)
    for (const [x, y] of [[-DESK.width / 2, DESK.top], [DESK.width / 2, DESK.top], [-DESK.width / 2, DESK.bottom], [DESK.width / 2, DESK.bottom]]) {
      expect(inTable(x, y), `${x},${y}`).toBe(true)
    }
    // As many rows as the desk is high: about 4 to 6.
    expect(FEED_ROWS).toBe(Math.floor((DESK.bottom - DESK.top) / DESK.row))
    expect(FEED_ROWS).toBeGreaterThanOrEqual(4)
    expect(FEED_ROWS).toBeLessThanOrEqual(6)
    const f = feed()!
    expect([f.style.width, f.style.height]).toEqual([`${DESK.width}px`, `${DESK.bottom - DESK.top}px`])
    expect(f.style.top).toBe(`calc(50% - ${-DESK.top}px)`)
    // The table is still drawn first, the button on it.
    expect(el('rt/k/summary')!.firstElementChild!.className).toBe('table r1')
  })

  it('no rows, no feed: the desk is just empty', () => {
    mount(sum())
    expect(feed()).toBeNull()
    mount(sum([]))
    expect(feed()).toBeNull()
  })

  it('the last rows only, newest at the bottom: a Host\'s with its avatar, name and words, a way into its chat; the owner\'s on the right, not a link', () => {
    mount(sum(ROLL))
    expect(rows()).toHaveLength(FEED_ROWS)
    expect(words(rows())).toEqual(['小布:一', '森·太一:二', '老布:三', '高桥·健二:四', '小红B:五'].slice(-FEED_ROWS))
    const last = rows().at(-1)!
    expect(last.matches('a.fr.host')).toBe(true)
    expect(last.getAttribute('href')).toBe(openUrl('feed:m6'))
    expect(last.querySelector('.av')!.textContent).toBe('小', )
    expect(last.getAttribute('aria-label')).toBe('小红B：五')
    mount(sum([owner('m4/1/o', '报到'), owner('mac2/2/o', '你呢', '你 → 森·太一')]))
    const [a, b] = rows()
    expect(a.matches('div.fr.me')).toBe(true)
    expect(a.hasAttribute('href')).toBe(false)
    expect(a.querySelector('.av')).toBeNull()
    expect(words([a, b])).toEqual(['你:报到', '你 → 森·太一:你呢'])
  })

  it('a Host\'s avatar is the picture its seat has', () => {
    const api = mount(sum([host('m4/1/a', '小布', '一', { avatar: 'av-m4' })]))
    api.patch({ v: 1, seq: 2, images: { 'av-m4': { type: 'image/png', data: 'iVBORw0KGgo=' } }, upsert: { nodes: [summaryNode(sum([host('m4/1/a', '小布', '一', { avatar: 'av-m4' })]))] } })
    const img = rows()[0].querySelector<HTMLImageElement>('.av img')!
    expect(img.src).toBe('data:image/png;base64,iVBORw0KGgo=')
  })

  it('a new one slides in from below and the top one fades; drawn the first time, or again the same, nothing moves', () => {
    const api = mount(sum(ROLL.slice(0, 5)))
    expect(feed()!.querySelector('.rows')!.classList.contains('step')).toBe(false)
    expect(feed()!.querySelector('.in, .out')).toBeNull()
    api.patch({ v: 1, seq: 2, upsert: { nodes: [summaryNode(sum(ROLL))] } })
    const list = feed()!.querySelector<HTMLElement>('.rows')!
    expect(list.classList.contains('step')).toBe(true)
    expect(list.style.getPropertyValue('--n')).toBe('1')
    const all = [...list.children] as HTMLElement[]
    // The one that leaves stays on top while it fades, not a link any more.
    expect(all[0].classList.contains('out')).toBe(true)
    expect(all[0].hasAttribute('href')).toBe(false)
    expect(all[0].getAttribute('aria-hidden')).toBe('true')
    expect(words([all[0]])).toEqual(['你:报到'])
    expect(all.at(-1)!.classList.contains('in')).toBe(true)
    expect(words(rows().filter((r) => !r.classList.contains('out')))).toEqual(['小布:一', '森·太一:二', '老布:三', '高桥·健二:四', '小红B:五'])
    // Drawn again with the same rows (another patch of the summary): still.
    api.patch({ v: 1, seq: 3, upsert: { nodes: [summaryNode({ ...sum(ROLL), text: '都没事', enabled: false })] } })
    expect(feed()!.querySelector('.rows')!.classList.contains('step')).toBe(false)
    expect(feed()!.querySelector('.in, .out')).toBeNull()
  })

  it('still: the new one is simply there', () => {
    const api = mount(sum(ROLL.slice(0, 5), true))
    api.patch({ v: 1, seq: 2, upsert: { nodes: [summaryNode(sum(ROLL, true))] } })
    expect(feed()!.querySelector('.rows')!.classList.contains('step')).toBe(false)
    expect(feed()!.querySelector('.in, .out')).toBeNull()
    expect(words(rows()).at(-1)).toBe('小红B:五')
  })

  it('takes no pointer but on a Host\'s row; nothing moves on e-ink or with reduced motion; bold on e-ink', () => {
    expect(css).toMatch(/^\.summary \.feed \{[^}]*position: absolute;[^}]*overflow: hidden;[^}]*pointer-events: none;/m)
    expect(css).toMatch(/^\.feed a\.fr \{[^}]*pointer-events: auto;/m)
    expect(css).toMatch(/^\.feed \.fr \{[^}]*height: 36px;/m)
    expect(css).toMatch(/^\.feed \.tx \{[^}]*white-space: nowrap;[^}]*text-overflow: ellipsis;/m)
    expect(css).toMatch(/^\.flat \.feed \.rows\.step, \.flat \.feed \.fr\.in, \.flat \.feed \.fr\.out \{ animation: none; \}/m)
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\) \{ \.feed \.rows\.step, \.feed \.fr\.in, \.feed \.fr\.out \{ animation: none; \} \}/)
    expect(css).toMatch(/^\.flat \.feed \.fr \{[^}]*font-weight: 700;/m)
    expect(String(DESK.row)).toBe('36')
  })
})
