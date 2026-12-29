// The round table on the canvas page (roundtable spec §5, §10, §13; rt-s4 contract §3, §4): seats, the summary, the faint
// lines between Hosts, and holding a seat down.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createCanvas } from '../src/canvas/canvas'
import { HOLD_MS } from '../src/canvas/hold'
import { cardOf, leashLine, TABLE } from '../src/canvas/seat'
import type { CanvasApi, CanvasEdge, CanvasNode, Scene, Seat, SeatBar } from '../src/canvas/types'
import { holdUrl, placeUrl, openUrl } from '../src/canvas/urls'
import { PAN_SLOP } from '../src/canvas/view'
import { el, NOW, pointer, viewOf } from './canvas-helpers'
import css from '../static/canvas.css?raw'

const W = 220, H = 216
const seatNode = (id: string, x: number, y: number, seat: Seat): CanvasNode => ({
  id, type: 'text', x, y, width: W, height: H, text: seat.name ?? '',
  rapp: { v: 1, role: 'card', frame: 'rt', key: id.slice(5), data: { title: seat.name }, seat },
})
const BARS: SeatBar[] = [{ abbr: 'LD', value: 90, level: 'ok' }, { abbr: 'TK', value: 8, level: 'danger' }]
const HOSTS: Record<string, Seat> = {
  'rt/k/seat:mac2': { kind: 'host', status: 'needs_you', initial: '森', name: '森·太一', device: 'mac2 的 MacBook', line: '要发版吗？', marks: ['上位'], bars: BARS },
  'rt/k/seat:win1': { kind: 'host', status: 'news', initial: '小', name: '小红B', line: '周报写好了。', strong: true, bars: BARS },
  'rt/k/seat:mac4': { kind: 'host', status: 'working', initial: '老', name: '老布', line: '在改登录页。', marks: ['接话'] },
  'rt/k/seat:nas1': { kind: 'host', status: 'idle', initial: '阿', name: '阿树' },
  'rt/k/seat:mac3': { kind: 'host', status: 'offline', initial: '远', name: '阿远', line: '旧的一句', note: '离线 · 3 小时前', bars: BARS },
}
const ME: Seat = { kind: 'me', initial: '东', name: '东家', bars: [{ abbr: 'HP', value: null, level: 'ok', words: '还没接入' }, { abbr: 'AT', value: null, level: 'ok' }] }

function tableScene(over: { summary?: Seat; edges?: CanvasEdge[] } = {}): Scene {
  const nodes: CanvasNode[] = [{ id: 'rt', type: 'group', x: 0, y: 0, width: 1200, height: 900, label: '圆桌', rapp: { v: 1, role: 'frame', template: 'roundtable' } }]
  Object.entries(HOSTS).forEach(([id, s], i) => nodes.push(seatNode(id, 40 + (i % 3) * 380, 60 + Math.floor(i / 3) * 280, s)))
  nodes.push(seatNode('rt/k/me', 490, 660, ME))
  const summary = over.summary ?? { kind: 'summary', text: '1 件等你 · 1 位有话说', enabled: true }
  nodes.push({ id: 'rt/k/summary', type: 'text', x: 400, y: 420, width: 400, height: 60, rapp: { v: 1, role: 'card', frame: 'rt', key: 'summary', seat: summary } })
  return { nodes, edges: over.edges ?? [], rapp: { v: 1, kind: 'scene', from: 'roundtable.canvas', at: NOW, seq: 1 } }
}

function mountTable(over: Parameters<typeof tableScene>[0] = {}): { api: CanvasApi; go: ReturnType<typeof vi.fn>; stage: HTMLElement } {
  document.body.replaceChildren()
  const go = vi.fn()
  const api = createCanvas(document, { go, now: () => NOW })
  const stage = document.getElementById('stage')!
  Object.defineProperty(stage, 'clientWidth', { configurable: true, get: () => 1200 })
  Object.defineProperty(stage, 'clientHeight', { configurable: true, get: () => 900 })
  api.set(tableScene(over), { drag: true })
  return { api, go, stage }
}

const q = (id: string, sel: string) => el(id)!.querySelector<HTMLElement>(sel)
const click = (target: Element) => {
  const e = new MouseEvent('click', { bubbles: true, cancelable: true })
  target.dispatchEvent(e)
  return e
}

describe('seats', () => {
  it('each status has its own mark in the middle of the avatar, and its class', () => {
    mountTable()
    const want: Record<string, string> = {
      'rt/k/seat:mac2': 'needs_you', 'rt/k/seat:win1': 'news', 'rt/k/seat:mac4': 'working', 'rt/k/seat:nas1': 'idle', 'rt/k/seat:mac3': 'offline',
    }
    for (const [id, st] of Object.entries(want)) {
      const e = el(id)!
      expect(e.matches(`a.node.seat.host.st-${st}`), id).toBe(true)
      expect(e.getAttribute('href')).toBe(openUrl(id))
      const marks = e.querySelectorAll('.av > .mark')
      expect(marks, id).toHaveLength(1)
      expect(marks[0].className).toBe(`mark ${st}`)
      expect(e.querySelector('.av > .ring')).not.toBeNull()
    }
    // Three dots for news, one shape for the others.
    expect(q('rt/k/seat:win1', '.mark')!.children).toHaveLength(3)
    expect(q('rt/k/seat:mac4', '.mark')!.children).toHaveLength(0)
    // A Host's avatar has its mark only, no initial.
    for (const id of Object.keys(want)) expect(q(id, '.ini'), id).toBeNull()
    expect(q('rt/k/seat:mac2', '.nm')!.textContent).toBe('森·太一')
    // The device under the name; none when the app gives none.
    expect(q('rt/k/seat:mac2', '.nm + .dv')!.textContent).toBe('mac2 的 MacBook')
    expect(q('rt/k/seat:win1', '.dv')).toBeNull()
    expect([...el('rt/k/seat:mac2')!.querySelectorAll('.tags .tag')].map((t) => t.textContent)).toEqual(['上位'])
    expect(el('rt/k/seat:mac2')!.getAttribute('aria-label')).toBe('森·太一，mac2 的 MacBook，等你，上位，要发版吗？，LD 90，TK 8')
  })

  it('your seat has the initial, no mark, and is tapped like any seat', () => {
    mountTable()
    const me = el('rt/k/me')!
    expect(me.matches('a.node.seat.me')).toBe(true)
    expect(me.className).not.toMatch(/st-/)
    expect(me.querySelector('.mark')).toBeNull()
    expect(me.querySelector('.ini')!.textContent).toBe('东')
    expect(me.getAttribute('href')).toBe(openUrl('rt/k/me'))
  })

  it('an unknown status draws no mark, and a status given to you is not drawn', () => {
    const { api } = mountTable()
    const odd = seatNode('rt/k/seat:x', 0, 0, { kind: 'host', status: 'zzz' as Seat['status'], initial: 'X', name: 'X' })
    const me = seatNode('rt/k/me', 490, 660, { ...ME, status: 'needs_you' })
    api.patch({ v: 1, seq: 2, upsert: { nodes: [odd, me] } })
    expect(el('rt/k/seat:x')!.querySelector('.mark')).toBeNull()
    expect(el('rt/k/me')!.querySelector('.mark')).toBeNull()
  })

  it('the last line: the text colour when it has something to say; a note takes its place; dim', () => {
    const { api } = mountTable()
    expect(el('rt/k/seat:win1')!.classList.contains('strong')).toBe(true)
    expect(q('rt/k/seat:win1', '.ln')!.textContent).toBe('周报写好了。')
    expect(el('rt/k/seat:mac4')!.classList.contains('strong')).toBe(false)
    expect(q('rt/k/seat:mac4', '.ln')!.textContent).toBe('在改登录页。')
    // A note instead of the line.
    const off = el('rt/k/seat:mac3')!
    expect(off.querySelectorAll('.ln')).toHaveLength(1)
    expect(q('rt/k/seat:mac3', '.ln.note')!.textContent).toBe('离线 · 3 小时前')
    expect(off.textContent).not.toContain('旧的一句')
    // No line: nothing under the name.
    expect(q('rt/k/seat:nas1', '.ln')).toBeNull()
    expect(el('rt/k/seat:nas1')!.classList.contains('dim')).toBe(false)
    const dimmed = seatNode('rt/k/seat:nas1', 420, 60, { ...HOSTS['rt/k/seat:nas1'], dim: true })
    api.patch({ v: 1, seq: 2, upsert: { nodes: [dimmed] } })
    expect(el('rt/k/seat:nas1')!.classList.contains('dim')).toBe(true)
  })

  it('behind the first ring: the avatar, the name, the roles and the mark; the line, device and bars when pointed at', () => {
    const { api } = mountTable()
    const folded = (id: string, extra: Partial<Seat> = {}) => seatNode(id, 40, 60, { ...HOSTS[id], roles: ['PM · rApp'], fold: true, ...extra })
    api.patch({ v: 1, seq: 2, upsert: { nodes: [folded('rt/k/seat:mac2'), folded('rt/k/seat:mac3')] } })
    const s = el('rt/k/seat:mac2')!
    expect(s.classList.contains('fold')).toBe(true)
    expect([q('rt/k/seat:mac2', '.nm')!.textContent, q('rt/k/seat:mac2', '.role')!.textContent]).toEqual(['森·太一', 'PM · rApp'])
    expect(s.querySelector('.av .mark')).not.toBeNull()
    expect([s.querySelector('.ln'), s.querySelector('.dv'), s.querySelector('.bars')]).toEqual([null, null, null])
    expect(s.title).toBe('要发版吗？')
    expect(s.classList.contains('st-needs_you')).toBe(true)
    // An offline one keeps its note for the pointer.
    expect([el('rt/k/seat:mac3')!.querySelector('.ln'), el('rt/k/seat:mac3')!.title]).toEqual([null, '离线 · 3 小时前'])
    // The first ring's are as they were.
    expect(q('rt/k/seat:win1', '.ln')!.textContent).toBe('周报写好了。')
  })

  it('what a seat says is text, not markup', () => {
    const { api } = mountTable()
    api.patch({ v: 1, seq: 2, upsert: { nodes: [seatNode('rt/k/seat:nas1', 420, 60, {
      kind: 'host', status: 'idle', initial: '<b>', name: '<img src=x onerror=alert(1)>', line: '**粗**', marks: ['<i>x</i>'],
    })] } })
    const e = el('rt/k/seat:nas1')!
    expect(e.querySelector('img, b, strong')).toBeNull()
    expect(q('rt/k/seat:nas1', '.nm')!.textContent).toBe('<img src=x onerror=alert(1)>')
    expect(q('rt/k/seat:nas1', '.ln')!.textContent).toBe('**粗**')
    expect(q('rt/k/seat:nas1', '.tag')!.textContent).toBe('<i>x</i>')
  })

  it('the bars: how much is left, red for danger, grey and words when old, an empty slot when not fed', () => {
    const { api } = mountTable()
    const bars = (id: string) => [...el(id)!.querySelectorAll<HTMLElement>('.bars > .bar')]
    const [ld, tk] = bars('rt/k/seat:win1')
    expect(ld.className).toBe('bar ok')
    expect(ld.querySelector('.ab')!.textContent).toBe('LD')
    expect(ld.querySelector<HTMLElement>('.tr > .fl')!.style.width).toBe('90%')
    expect(tk.className).toBe('bar danger')
    expect(tk.querySelector<HTMLElement>('.fl')!.style.width).toBe('8%')
    expect(ld.querySelector('.wd')).toBeNull()
    // Not fed: an empty slot and its words.
    const [hp, at] = bars('rt/k/me')
    expect(hp.classList.contains('none')).toBe(true)
    expect(hp.querySelector('.fl')).toBeNull()
    expect(hp.querySelector('.tr')).not.toBeNull()
    expect(hp.querySelector('.wd')!.textContent).toBe('还没接入')
    expect(at.querySelector('.wd')).toBeNull()
    // Old: grey, its words on the right, once for the two when they say the same; warn keeps the colour.
    api.patch({ v: 1, seq: 2, upsert: { nodes: [seatNode('rt/k/seat:win1', 420, 60, { ...HOSTS['rt/k/seat:win1'], bars: [
      { abbr: 'LD', value: 70, level: 'warn', stale: true, words: '2 小时前' }, { abbr: 'TK', value: 140, level: 'ok', stale: true, words: '2 小时前' },
    ] })] } })
    const [a, b] = bars('rt/k/seat:win1')
    expect(a.className).toBe('bar warn stale')
    expect(a.querySelector('.wd')!.textContent).toBe('2 小时前')
    expect(b.querySelector('.wd')).toBeNull()
    expect(b.querySelector<HTMLElement>('.fl')!.style.width).toBe('100%')
    // Offline: the bars are grey whatever they say.
    for (const bar of bars('rt/k/seat:mac3')) expect(bar.classList.contains('stale')).toBe(true)
    // No bars: none drawn.
    expect(el('rt/k/seat:nas1')!.querySelector('.bars')).toBeNull()
  })

  it('a bar is never shorter than a dot, and round at both ends', () => {
    expect(css).toMatch(/\.seat \.bar \.fl \{[^}]*min-width: 6px;[^}]*border-radius: 3px;/)
    expect(css).toMatch(/\.seat \.bar \.tr \{[^}]*border-radius: 3px;/)
    expect(css).toMatch(/\.seat \.bar\.danger \.fl \{ background: var\(--danger\)/)
    expect(css).toMatch(/\.seat \.bar\.stale \.fl \{ background: var\(--muted\)/)
    // A warning does not change the colour.
    expect(css).not.toMatch(/\.bar\.warn/)
  })

  it('waiting for you blinks once a second, never with less motion or on e-ink; the accent is only for it and offline', () => {
    expect(css).toMatch(/\.seat\.st-needs_you \.ring, \.seat\.st-needs_you \.mark \{ animation: seat-wait 1s /)
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\) \{ \.seat\.st-needs_you \.ring, \.seat\.st-needs_you \.mark \{ animation: none; \} \}/)
    expect(css).toMatch(/\.flat \.seat\.st-needs_you \.ring, \.flat \.seat\.st-needs_you \.mark \{ animation: none; \}/)
    const accent = css.split('\n').filter((l) => l.includes('var(--attention)') && /seat|mark\./.test(l))
    expect(accent.length).toBeGreaterThan(0)
    for (const l of accent) expect(l, l).toMatch(/needs_you|offline/)
    // Only waiting for you moves.
    const moving = css.split('\n').filter((l) => /seat/.test(l) && /animation: (?!none)/.test(l))
    expect(moving.every((l) => l.includes('needs_you'))).toBe(true)
  })

  it('the computed look: a dimmed seat, the line two lines at most, the strong line in the text colour', () => {
    mountTable()
    const style = document.createElement('style')
    style.textContent = css
    document.head.append(style)
    try {
      const ln = getComputedStyle(q('rt/k/seat:mac4', '.ln')!)
      expect(ln.overflow).toBe('hidden')
      expect(css).toMatch(/\.seat \.ln \{[^}]*-webkit-line-clamp: 2;/)
      // The page's defaults: --muted #a3a3a0, --text #f4f4f2.
      expect(ln.color).toBe('rgb(163, 163, 160)')
      expect(getComputedStyle(q('rt/k/seat:win1', '.ln')!).color).toBe('rgb(244, 244, 242)')
      expect(getComputedStyle(q('rt/k/seat:mac3', '.ln')!).color).toBe('rgb(163, 163, 160)')
      expect(css).toMatch(/\.seat\.dim \{ opacity: \.28; \}/)
    } finally {
      style.remove()
    }
  })
})

describe('waiting for you stands out on every theme', () => {
  it('its ring is thicker than news, with a second ring and a glow in the accent', () => {
    const width = (sel: string) => {
      const rule = css.split('\n').find((l) => l.startsWith(sel + ' {'))!
      return Number(/border-width: calc\(var\(--stroke\) \* ([\d.]+)\)/.exec(rule)![1])
    }
    expect(width('.seat.st-needs_you .ring')).toBeGreaterThan(width('.seat.st-news .ring'))
    expect(width('.seat.st-news .ring')).toBeGreaterThan(2)
    expect(css).toMatch(/^\.seat\.st-needs_you \.ring \{[^}]*box-shadow: 0 0 16px 3px var\(--attention\)/m)
    expect(css).toMatch(/^\.seat\.st-needs_you \.ring::after \{[^}]*border: var\(--stroke\) solid var\(--attention\)/m)
    // The second ring stays even on e-ink, where nothing glows.
    expect(css).toMatch(/^\.flat \.seat\.st-needs_you \.ring, \.flat \.mark\.needs_you \{ box-shadow: none; \}/m)
    expect(css).not.toMatch(/\.flat[^{]*needs_you \.ring::after/)
  })
})

describe('the table', () => {
  it('lies under the summary, one ring: 560×340, centred, under the seats, never tapped', () => {
    mountTable()
    const s = el('rt/k/summary')!
    const table = s.querySelector<HTMLElement>(':scope > .table')!
    expect(table.className).toBe('table r1')
    expect([table.style.width, table.style.height]).toEqual(['560px', '340px'])
    expect(table.getAttribute('aria-hidden')).toBe('true')
    // Drawn before the button, so the button is on it.
    expect(s.firstElementChild).toBe(table)
    expect(css).toMatch(/^\.summary \.table \{[^}]*left: 50%; top: 50%; z-index: -1; transform: translate\(-50%, -50%\);[^}]*border-radius: 50%; pointer-events: none;/m)
    expect(css).toMatch(/^\.summary \.table::after \{[^}]*border: var\(--stroke\) solid var\(--muted\)/m)
    expect(css).toMatch(/^\.flat \.summary \.table::before \{ content: none; \}/m)
    // A click on where the table is goes to what is under it: the table takes no pointer.
    const style = document.createElement('style')
    style.textContent = css
    document.head.append(style)
    try {
      expect(getComputedStyle(table).pointerEvents).toBe('none')
    } finally {
      style.remove()
    }
  })

  it('one table whatever sits behind the first ring: the summary\'s rings do not change it', () => {
    const { api } = mountTable({ summary: { kind: 'summary', text: '都没事', enabled: false, rings: 3 } })
    const t = () => el('rt/k/summary')!.querySelector<HTMLElement>('.table')!
    expect(t().className).toBe('table r1')
    expect([t().style.width, t().style.height]).toEqual(['560px', '340px'])
    const scene = tableScene({ summary: { kind: 'summary', text: 'x' } })
    scene.nodes[0].rapp!.data = { rings: 2 }
    api.set(scene)
    expect([t().className, t().style.width]).toEqual(['table r1', '560px'])
  })

  it('fits inside every seat of the first ring, 3 to 8 of them, without touching a card', () => {
    // rust/canvas/src/derive/ring.rs: the first ring's seat centres from the table's centre (left side and the top one;
    // the right is the mirror), and the owner's, for each size of the first ring.
    const layouts: Record<number, [number, number][]> = {
      3: [[480, 0], [0, -320], [0, 320]],
      4: [[457, 99], [282, -259], [0, 320]],
      5: [[416, 160], [416, -160], [0, -320], [0, 320]],
      6: [[375, 200], [468, -71], [208, -288], [0, 320]],
      7: [[348, 232], [492, 0], [348, -232], [0, -328], [0, 328]],
      8: [[378, 300], [579, 68], [509, -196], [201, -368], [0, 392]],
    }
    const rx = TABLE.width / 2, ry = TABLE.height / 2
    // The summary's button (at most its 400 px node) is on the table.
    expect(rx).toBeGreaterThan(200)
    for (const [first, places] of Object.entries(layouts)) {
      for (const [cx, cy] of places) {
        // The point of the card (220×216, 10 px round it) nearest the centre is outside the ellipse.
        const x = Math.min(Math.max(0, Math.abs(cx) - 110 - 10), Math.abs(cx) + 120)
        const y = Math.min(Math.max(0, cy - 108 - 10), cy + 118)
        const yy = cy < 0 ? Math.min(Math.max(0, -cy - 118), -cy + 118) : y
        expect((x / rx) ** 2 + (yy / ry) ** 2, `${first}: ${cx},${cy}`).toBeGreaterThanOrEqual(1)
      }
    }
  })

})

describe('the round table container', () => {
  it('has no box, no title bar, no template name, no count, nothing to drag it by', () => {
    const { api } = mountTable()
    const f = el('rt')!
    expect(f.classList.contains('round')).toBe(true)
    expect(f.querySelector('.fh, .handle, .chip, .corner, .grip')).toBeNull()
    expect(f.textContent).not.toMatch(/roundtable|圆桌|条/)
    expect(css).toMatch(/^\.frame\.round \{ border: 0; \}/m)
    expect(css).toMatch(/^\.frame\.round::before, \.solid \.frame\.round::before \{ content: none; \}/m)
    // Zoomed far out: no label over it either.
    const scene = tableScene()
    scene.nodes[0].rapp!.data = { count: 7 }
    api.set(scene)
    document.querySelector<HTMLButtonElement>('.zoom button[aria-label="缩小"]')!.click()
    for (let i = 0; i < 8; i++) document.querySelector<HTMLButtonElement>('.zoom button[aria-label="缩小"]')!.click()
    expect(document.getElementById('stage')!.classList.contains('lod')).toBe(true)
    expect(document.querySelectorAll('.flabel')).toHaveLength(0)
  })

  it('other containers keep their title bar', () => {
    const { api } = mountTable()
    const scene = tableScene()
    scene.nodes[0].rapp!.template = 'board'
    api.set(scene)
    expect(el('rt')!.querySelector('.fh .lb')!.textContent).toBe('圆桌')
    expect(el('rt')!.querySelector('.chip')!.textContent).toBe('看板')
  })
})

describe('the summary', () => {
  it('is a button that opens the next thing', () => {
    mountTable()
    const s = el('rt/k/summary')!
    expect(s.matches('a.node.summary')).toBe(true)
    expect(s.getAttribute('href')).toBe(openUrl('rt/k/summary'))
    expect(s.querySelector('.btn .tx')!.textContent).toBe('1 件等你 · 1 位有话说')
    expect(s.querySelector('.btn .go')!.textContent).toBe('›')
    expect(s.getAttribute('aria-disabled')).toBeNull()
  })

  it('with nothing to go to it looks pressed out and opens nothing', () => {
    const { go } = mountTable({ summary: { kind: 'summary', text: '都没事', enabled: false } })
    const s = el('rt/k/summary')!
    expect(s.matches('div.node.summary.off')).toBe(true)
    expect(s.hasAttribute('href')).toBe(false)
    expect(s.querySelector('a[href]')).toBeNull()
    expect(s.getAttribute('aria-disabled')).toBe('true')
    expect(s.querySelector('.go')).toBeNull()
    expect(s.querySelector('.tx')!.textContent).toBe('都没事')
    // A tap on it: no link anywhere under it to follow, and nothing told.
    expect(s.querySelector('.tx')!.closest('a')).toBeNull()
    click(s.querySelector('.tx')!)
    expect(go).not.toHaveBeenCalled()
  })
})

describe('the faint line between Hosts', () => {
  const says = (over: Partial<CanvasEdge> = {}): CanvasEdge => ({
    id: 'rt/l/line:mac2:win1', fromNode: 'rt/k/seat:mac2', toNode: 'rt/k/seat:win1', rapp: { v: 1, role: 'link', rel: 'says' }, ...over,
  })
  it('is the secondary colour, thin, solid, with no arrows', () => {
    mountTable({ edges: [says({ color: '1', fromEnd: 'arrow' })] })
    const g = document.querySelector<SVGGElement>('[data-edge="rt/l/line:mac2:win1"]')!
    expect(g.getAttribute('class')).toBe('edge says')
    expect(g.style.color).toBe('')
    const path = g.querySelector('path')!
    expect(path.hasAttribute('marker-end')).toBe(false)
    expect(path.hasAttribute('marker-start')).toBe(false)
    expect(css).toMatch(/\.edge\.says \{ color: var\(--muted\); \}/)
    expect(css).toMatch(/\.edge\.says path \{ stroke-width: var\(--stroke\);/)
    // Not dashed like other derived edges, and nothing moves.
    expect(css).not.toMatch(/\.edge\.says[^{]*\{[^}]*(dasharray|animation)/)
  })
  it('other links keep their arrows', () => {
    mountTable({ edges: [says({ id: 'e2', rapp: { v: 1, role: 'link', rel: 'blocks' } })] })
    const g = document.querySelector<SVGGElement>('[data-edge="e2"]')!
    expect(g.getAttribute('class')).toBe('edge derived')
    expect(g.querySelector('path')!.getAttribute('marker-end')).toBe('url(#arrow)')
  })
})

describe('holding a seat', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  const seatRect = (id: string) => {
    const v = viewOf()
    const n = tableScene().nodes.find((n) => n.id === id)!
    return { x: v.x + n.x * v.scale, y: v.y + n.y * v.scale, width: n.width * v.scale, height: n.height * v.scale }
  }

  it('450 ms on a seat tells the shell where it is, once; its click does not open', () => {
    const { go } = mountTable()
    const target = q('rt/k/seat:mac2', '.av')!
    pointer('pointerdown', target, { clientX: 100, clientY: 200 })
    vi.advanceTimersByTime(HOLD_MS - 1)
    expect(go).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(go).toHaveBeenCalledTimes(1)
    const url = go.mock.calls[0][0] as string
    expect(url).toBe(holdUrl('rt/k/seat:mac2', seatRect('rt/k/seat:mac2')))
    const p = new URL(url).searchParams
    expect(p.get('node')).toBe('rt/k/seat:mac2')
    for (const k of ['x', 'y', 'width', 'height']) expect(p.get(k)!, k).toMatch(/^-?\d+$/)
    vi.advanceTimersByTime(2000)
    expect(go).toHaveBeenCalledTimes(1)
    // Moving after the hold does not pan the canvas under the app's layer.
    const before = viewOf()
    pointer('pointermove', target, { clientX: 160, clientY: 260 })
    expect(viewOf()).toEqual(before)
    pointer('pointerup', target, { clientX: 160, clientY: 260 })
    expect(click(target).defaultPrevented).toBe(true)
    // The next tap is a tap again.
    pointer('pointerdown', target, { clientX: 100, clientY: 200 })
    pointer('pointerup', target, { clientX: 100, clientY: 200 })
    expect(click(target).defaultPrevented).toBe(false)
    vi.advanceTimersByTime(1000)
    expect(go).toHaveBeenCalledTimes(1)
  })

  it("held off a Host's avatar (its name, its line, its bars) the hold is for the seat's menu; your seat only talks", () => {
    const { go } = mountTable()
    for (const sel of ['.nm', '.ln', '.bars']) {
      const target = q('rt/k/seat:mac2', sel)!
      pointer('pointerdown', target, { pointerType: 'touch' })
      vi.advanceTimersByTime(HOLD_MS)
      expect(go, sel).toHaveBeenLastCalledWith(holdUrl('rt/k/seat:mac2', seatRect('rt/k/seat:mac2'), true))
      expect(new URL(go.mock.lastCall![0] as string).searchParams.get('menu'), sel).toBe('1')
      pointer('pointerup', target, { pointerType: 'touch' })
    }
    // On the avatar (its picture or its mark): to talk.
    pointer('pointerdown', q('rt/k/seat:mac2', '.mark')!, { pointerType: 'touch' })
    vi.advanceTimersByTime(HOLD_MS)
    expect(go).toHaveBeenLastCalledWith(holdUrl('rt/k/seat:mac2', seatRect('rt/k/seat:mac2')))
    pointer('pointerup', q('rt/k/seat:mac2', '.mark')!, { pointerType: 'touch' })
    // Yours, anywhere: to talk to everyone.
    pointer('pointerdown', q('rt/k/me', '.nm')!, { pointerType: 'touch' })
    vi.advanceTimersByTime(HOLD_MS)
    expect(go).toHaveBeenLastCalledWith(holdUrl('rt/k/me', seatRect('rt/k/me')))
  })

  it('your seat can be held too; a touch and a pen hold as a mouse does', () => {
    const { go } = mountTable()
    pointer('pointerdown', el('rt/k/me')!, { pointerType: 'touch', clientX: 10, clientY: 10 })
    vi.advanceTimersByTime(HOLD_MS)
    expect(go).toHaveBeenLastCalledWith(holdUrl('rt/k/me', seatRect('rt/k/me')))
    pointer('pointerup', el('rt/k/me')!, { pointerType: 'touch' })
    pointer('pointerdown', q('rt/k/seat:mac3', '.av')!, { pointerType: 'pen', pointerId: 2 })
    vi.advanceTimersByTime(HOLD_MS)
    expect(go).toHaveBeenLastCalledWith(holdUrl('rt/k/seat:mac3', seatRect('rt/k/seat:mac3')))
  })

  it('a press that moves past the slop pans and never holds (your seat: a Host\'s is dragged, see below)', () => {
    const { go } = mountTable()
    const target = el('rt/k/me')!
    const before = viewOf()
    pointer('pointerdown', target, { clientX: 100, clientY: 100 })
    pointer('pointermove', target, { clientX: 100 + PAN_SLOP + 1, clientY: 100 })
    vi.advanceTimersByTime(HOLD_MS * 2)
    expect(go).not.toHaveBeenCalled()
    expect(viewOf().x).toBeCloseTo(before.x + PAN_SLOP + 1, 2)
    pointer('pointerup', target)
    // Within the slop it still holds.
    pointer('pointerdown', target, { clientX: 100, clientY: 100 })
    pointer('pointermove', target, { clientX: 100 + PAN_SLOP, clientY: 100 })
    vi.advanceTimersByTime(HOLD_MS)
    expect(go).toHaveBeenCalledTimes(1)
  })

  it('letting go early, a second finger, a right click: no hold', () => {
    const { go } = mountTable()
    const target = el('rt/k/seat:win1')!
    pointer('pointerdown', target)
    vi.advanceTimersByTime(HOLD_MS - 50)
    pointer('pointerup', target)
    vi.advanceTimersByTime(HOLD_MS)
    expect(go).not.toHaveBeenCalled()
    // An ordinary tap opens.
    expect(click(target).defaultPrevented).toBe(false)

    pointer('pointerdown', target, { pointerType: 'touch', pointerId: 1 })
    pointer('pointerdown', target, { pointerType: 'touch', pointerId: 2, isPrimary: false })
    vi.advanceTimersByTime(HOLD_MS * 2)
    expect(go).not.toHaveBeenCalled()
    pointer('pointerup', target, { pointerType: 'touch', pointerId: 2, isPrimary: false })
    pointer('pointerup', target, { pointerType: 'touch', pointerId: 1 })

    pointer('pointerdown', target, { button: 2 })
    vi.advanceTimersByTime(HOLD_MS * 2)
    expect(go).not.toHaveBeenCalled()
    pointer('pointerup', target, { button: 2 })
  })

  it('the summary, a container and empty canvas never hold', () => {
    const { go, stage } = mountTable()
    for (const target of [el('rt/k/summary')!, el('rt')!, stage]) {
      pointer('pointerdown', target)
      vi.advanceTimersByTime(HOLD_MS * 2)
      pointer('pointerup', target)
    }
    expect(go).not.toHaveBeenCalled()
    expect(click(el('rt/k/summary')!).defaultPrevented).toBe(false)
  })

  it('a seat redrawn by a patch while held still holds; one taken away does not', () => {
    const { api, go } = mountTable()
    pointer('pointerdown', el('rt/k/seat:mac4')!)
    vi.advanceTimersByTime(200)
    api.patch({ v: 1, seq: 2, upsert: { nodes: [seatNode('rt/k/seat:mac4', 800, 60, { ...HOSTS['rt/k/seat:mac4'], status: 'news' })] } })
    vi.advanceTimersByTime(HOLD_MS - 200)
    expect(go).toHaveBeenCalledTimes(1)
    expect(new URL(go.mock.calls[0][0] as string).searchParams.get('node')).toBe('rt/k/seat:mac4')
    pointer('pointerup', document.getElementById('stage')!)

    pointer('pointerdown', el('rt/k/seat:nas1')!)
    api.patch({ v: 1, seq: 3, remove: { nodes: ['rt/k/seat:nas1'] } })
    vi.advanceTimersByTime(HOLD_MS)
    expect(go).toHaveBeenCalledTimes(1)
  })

  it('a long press brings up no menu on a seat', () => {
    mountTable()
    const e = new MouseEvent('contextmenu', { bubbles: true, cancelable: true })
    el('rt/k/seat:mac2')!.dispatchEvent(e)
    expect(e.defaultPrevented).toBe(true)
    const f = new MouseEvent('contextmenu', { bubbles: true, cancelable: true })
    el('rt/k/summary')!.dispatchEvent(f)
    expect(f.defaultPrevented).toBe(false)
  })
})

describe('avatars (U4)', () => {
  const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='
  const withAvatar = (id: string, over: Partial<Seat>) => {
    const i = Object.keys(HOSTS).indexOf(id)
    return seatNode(id, 40 + (i % 3) * 380, 60 + Math.floor(i / 3) * 280, { ...HOSTS[id], ...over })
  }

  it('a Host\'s picture goes inside the ring, its mark over it; the seat names it, the patch\'s images carry it', () => {
    const { api } = mountTable()
    expect(q('rt/k/seat:mac2', '.pic')).toBeNull()
    // The images first (as the app sends them before a set), then the seat that names one.
    api.patch({ v: 1, seq: 2, images: { 'avatar:mac2:p-t1': { type: 'image/png', data: PNG } } })
    api.patch({ v: 1, seq: 3, upsert: { nodes: [withAvatar('rt/k/seat:mac2', { avatar: 'avatar:mac2:p-t1', photo: true })] } })
    const e = el('rt/k/seat:mac2')!
    const kids = [...e.querySelector('.av')!.children].map((c) => c.className)
    expect(kids).toEqual(['ring', 'pic', 'mark needs_you'])
    expect(e.querySelector<HTMLImageElement>('.pic')!.getAttribute('src')).toBe(`data:image/png;base64,${PNG}`)
    expect(e.querySelector<HTMLImageElement>('.pic')!.alt).toBe('')
    expect(e.classList.contains('photo')).toBe(true)
    // Still no initial on a Host's seat.
    expect(e.querySelector('.ini')).toBeNull()
  })

  it('a seat that names a picture not come yet has the ring and the mark; the picture coming draws it', () => {
    const { api } = mountTable()
    api.patch({ v: 1, seq: 2, upsert: { nodes: [withAvatar('rt/k/seat:mac4', { avatar: 'avatar:mac4:m-x' })] } })
    expect(q('rt/k/seat:mac4', '.pic')).toBeNull()
    expect(q('rt/k/seat:mac4', '.mark.working')).not.toBeNull()
    // Only images in the patch: the seat that names it is drawn again with it. A maze is no photo: no well.
    api.patch({ v: 1, seq: 3, images: { 'avatar:mac4:m-x': { type: 'image/png', data: PNG } } })
    expect(q('rt/k/seat:mac4', '.pic')).not.toBeNull()
    expect(el('rt/k/seat:mac4')!.classList.contains('photo')).toBe(false)
    // The others are left alone.
    expect(q('rt/k/seat:nas1', '.pic')).toBeNull()
  })

  it('the pictures stay through a set of the same table; a broken one leaves the ring and the mark', () => {
    const { api } = mountTable()
    api.patch({ v: 1, seq: 2, images: { 'avatar:nas1:m-x': { type: 'image/png', data: PNG }, 'avatar:mac3:m-x': { error: 'decode' } } })
    const scene = tableScene()
    scene.nodes = scene.nodes.map((n) => n.id === 'rt/k/seat:nas1' ? withAvatar(n.id, { avatar: 'avatar:nas1:m-x' })
      : n.id === 'rt/k/seat:mac3' ? withAvatar(n.id, { avatar: 'avatar:mac3:m-x' }) : n)
    api.set(scene)
    expect(q('rt/k/seat:nas1', '.pic')).not.toBeNull()
    expect(q('rt/k/seat:mac3', '.pic')).toBeNull()
    expect(q('rt/k/seat:mac3', '.mark.offline')).not.toBeNull()
    // Bytes the web view cannot draw.
    q('rt/k/seat:nas1', '.pic')!.dispatchEvent(new Event('error'))
    expect(q('rt/k/seat:nas1', '.pic')).toBeNull()
    expect(q('rt/k/seat:nas1', '.mark.idle')).not.toBeNull()
  })

  it('your seat draws your picture (你的头像) in place of your initial; none, or not come yet, your initial', () => {
    const { api } = mountTable()
    // Named before it came: your initial.
    api.patch({ v: 1, seq: 2, upsert: { nodes: [seatNode('rt/k/me', 490, 660, { ...ME, avatar: 'avatar:me:x', photo: true })] } })
    expect(q('rt/k/me', '.pic')).toBeNull()
    expect(q('rt/k/me', '.ini')!.textContent).toBe('东')
    // It came: the picture inside the ring, no initial, no mark, no well (there is no mark to sit on it).
    api.patch({ v: 1, seq: 3, images: { 'avatar:me:x': { type: 'image/png', data: PNG } } })
    const me = el('rt/k/me')!
    expect([...me.querySelector('.av')!.children].map((c) => c.className)).toEqual(['ring', 'pic'])
    expect(me.querySelector<HTMLImageElement>('.pic')!.getAttribute('src')).toBe(`data:image/png;base64,${PNG}`)
    expect(me.classList.contains('photo')).toBe(false)
    // Bytes the web view cannot draw: your initial again.
    me.querySelector('.pic')!.dispatchEvent(new Event('error'))
    expect([...me.querySelector('.av')!.children].map((c) => c.className)).toEqual(['ring', 'ini'])
    expect(q('rt/k/me', '.ini')!.textContent).toBe('东')
    // Cleared: the seat names none, your initial.
    api.patch({ v: 1, seq: 4, upsert: { nodes: [seatNode('rt/k/me', 490, 660, ME)] } })
    expect(q('rt/k/me', '.pic')).toBeNull()
    expect(q('rt/k/me', '.ini')!.textContent).toBe('东')
  })

  it('the picture is as big on every seat, inside the ring: 76 px in the 88 px avatar', () => {
    expect(css).toMatch(/\.seat \.pic \{[^}]*left: 6px; top: 6px; width: 76px; height: 76px;/)
    expect(css).toMatch(/\.seat \.av \{[^}]*width: 88px; height: 88px;/)
    // The mark lies over the picture.
    expect(css).toMatch(/\.seat \.mark \{[^}]*z-index: 1;/)
  })
})

describe('a held avatar and the card leaning out of a seat (rt-desk)', () => {
  const withSeat = (scene: Scene, id: string, more: Partial<Seat>): Scene => ({
    ...scene,
    nodes: scene.nodes.map((n) => (n.id === id ? { ...n, rapp: { ...n.rapp!, seat: { ...n.rapp!.seat!, ...more } } } : n)),
  })

  it('the held avatar has three rings of sound; no other seat has any', () => {
    const { api } = mountTable()
    api.set(withSeat(tableScene(), 'rt/k/seat:mac4', { talk: true }))
    expect(el('rt/k/seat:mac4')!.classList.contains('talk')).toBe(true)
    expect(q('rt/k/seat:mac4', '.av .waves')!.querySelectorAll('i').length).toBe(3)
    expect(document.querySelectorAll('.waves').length).toBe(1)
    // Let go: the rings go with the next patch.
    api.patch({ v: 1, seq: 2, upsert: { nodes: [withSeat(tableScene(), 'rt/k/seat:mac4', {}).nodes.find((n) => n.id === 'rt/k/seat:mac4')!] } })
    expect(document.querySelectorAll('.waves').length).toBe(0)
  })

  it('the card the app put out is joined to its seat by one line; none without a card', () => {
    const { api } = mountTable()
    expect(document.querySelector('.leash')!.querySelectorAll('line').length).toBe(0)
    api.set(withSeat(tableScene(), 'rt/k/seat:mac2', { card: { x: 300, y: 40, width: 300, height: 200 } }))
    const lines = document.querySelector('.leash')!.querySelectorAll('line')
    expect(lines.length).toBe(1)
    // Never in the way of a tap.
    expect(css).toMatch(/\.leash \{[^}]*pointer-events: none;/)
    // The card taken back: the line goes.
    api.patch({ v: 1, seq: 2, upsert: { nodes: [tableScene().nodes.find((n) => n.id === 'rt/k/seat:mac2')!] } })
    expect(document.querySelector('.leash')!.querySelectorAll('line').length).toBe(0)
  })

  it('a card that is not four numbers is no card', () => {
    expect(cardOf({ kind: 'host', card: { x: 1, y: 2, width: 3, height: 4 } })).toEqual({ x: 1, y: 2, width: 3, height: 4 })
    for (const card of [undefined, null, 'x', { x: 1, y: 2, width: 0, height: 4 }, { x: NaN, y: 2, width: 3, height: 4 }, { x: '1', y: 2, width: 3, height: 4 }]) {
      expect(cardOf({ kind: 'host', card } as unknown as Seat)).toBeNull()
    }
  })

  it('the line runs level from the side of the avatar that faces the card to the card', () => {
    const av = { x: 100, y: 100, width: 88, height: 88 }
    // A card on the right, as high as the avatar.
    expect(leashLine(av, { x: 260, y: 90, width: 300, height: 200 })).toEqual({ x1: 188, y1: 144, x2: 260, y2: 144 })
    // On the left.
    expect(leashLine(av, { x: -250, y: 90, width: 300, height: 200 })).toEqual({ x1: 100, y1: 144, x2: 50, y2: 144 })
    // A card lower down: met near its top, never at its corner.
    expect(leashLine(av, { x: 260, y: 300, width: 300, height: 200 })).toEqual({ x1: 188, y1: 144, x2: 260, y2: 312 })
    // Over the avatar side to side: nothing to draw.
    expect(leashLine(av, { x: 150, y: 300, width: 300, height: 200 })).toBeNull()
  })
})

describe("dragging a Host's seat (rt-desk)", () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })
  const nodeOf = (id: string) => tableScene().nodes.find((n) => n.id === id)!

  it('moved before it holds: the seat moves, not the view; let go, the shell is told where it is, and its click does not open', () => {
    const { go } = mountTable()
    const v0 = viewOf()
    const target = q('rt/k/seat:mac2', '.nm')!
    pointer('pointerdown', target, { clientX: 100, clientY: 200 })
    pointer('pointermove', target, { clientX: 103, clientY: 202 })
    expect(el('rt/k/seat:mac2')!.classList.contains('dragging')).toBe(false)
    pointer('pointermove', target, { clientX: 100 + 40 * v0.scale, clientY: 200 + 30 * v0.scale })
    expect(el('rt/k/seat:mac2')!.classList.contains('dragging')).toBe(true)
    expect(viewOf()).toEqual(v0)
    // It never holds once moved.
    vi.advanceTimersByTime(HOLD_MS * 2)
    expect(go).not.toHaveBeenCalled()
    pointer('pointerup', target, { clientX: 100 + 40 * v0.scale, clientY: 200 + 30 * v0.scale })
    const n = nodeOf('rt/k/seat:mac2')
    expect(go).toHaveBeenCalledTimes(1)
    expect(go).toHaveBeenLastCalledWith(placeUrl('rt/k/seat:mac2', { x: n.x + 40, y: n.y + 30, width: n.width, height: n.height }))
    expect(el('rt/k/seat:mac2')!.style.left).toBe(`${n.x + 40}px`)
    expect(el('rt/k/seat:mac2')!.classList.contains('dragging')).toBe(false)
    expect(click(target).defaultPrevented).toBe(true)
    expect(go).toHaveBeenCalledTimes(1)
    expect(viewOf()).toEqual(v0)
  })

  it('held still it talks; moved after the hold it is not dragged; your own seat and the empty table pan as before', () => {
    const { go } = mountTable()
    const target = q('rt/k/seat:mac2', '.av')!
    pointer('pointerdown', target, { clientX: 100, clientY: 200 })
    vi.advanceTimersByTime(HOLD_MS)
    expect(go).toHaveBeenLastCalledWith(expect.stringMatching(/^rapp-do:hold\?/))
    pointer('pointermove', target, { clientX: 200, clientY: 300 })
    expect(el('rt/k/seat:mac2')!.classList.contains('dragging')).toBe(false)
    pointer('pointerup', target, { clientX: 200, clientY: 300 })
    expect(go).toHaveBeenCalledTimes(1)
    const v0 = viewOf()
    const me = q('rt/k/me', '.nm')!
    pointer('pointerdown', me, { clientX: 100, clientY: 200 })
    pointer('pointermove', me, { clientX: 150, clientY: 200 })
    pointer('pointerup', me, { clientX: 150, clientY: 200 })
    expect(el('rt/k/me')!.classList.contains('dragging')).toBe(false)
    expect(viewOf().x).toBe(v0.x + 50)
    expect(go).toHaveBeenCalledTimes(1)
  })

  it('Escape puts it back and tells nothing', () => {
    const { go } = mountTable()
    const target = q('rt/k/seat:mac2', '.nm')!
    pointer('pointerdown', target, { clientX: 100, clientY: 200 })
    pointer('pointermove', target, { clientX: 160, clientY: 260 })
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    expect(el('rt/k/seat:mac2')!.style.transform).toBe('')
    pointer('pointerup', target, { clientX: 160, clientY: 260 })
    expect(go).not.toHaveBeenCalled()
  })
})

describe("a Host's roles on its seat (东家 12-25)", () => {
  it('a filled tag each right under its name, before the device and the marks; its line one row', () => {
    const { api } = mountTable()
    const id = 'rt/k/seat:mac2'
    const n = tableScene().nodes.find((n) => n.id === id)!
    const scene = tableScene()
    const seat = { ...n.rapp!.seat!, roles: ['PM · rApp · wiz', '畅想家', ' '] }
    scene.nodes = scene.nodes.map((x) => (x.id === id ? { ...x, rapp: { ...x.rapp!, seat } } : x))
    api.set(scene, {})
    const e = el(id)!
    const tags = [...e.querySelectorAll('.roles .role')].map((r) => r.textContent)
    expect(tags).toEqual(['PM · rApp · wiz', '畅想家'])
    const kids = [...e.children].map((c) => c.className)
    expect(kids.indexOf('roles')).toBe(kids.indexOf('nm') + 1)
    expect(e.classList.contains('roled')).toBe(true)
    expect(e.getAttribute('aria-label')).toContain('PM · rApp · wiz、畅想家')
    // None: no row.
    expect(el('rt/k/seat:win1')!.querySelector('.roles')).toBeNull()
  })
})
