import { describe, expect, it } from 'vitest'
import { openUrl } from '../src/canvas/urls'
import { lampOf, liveWord } from '../src/canvas/words'
import { localTime } from '../src/canvas/time'
import type { CanvasNode, Live } from '../src/canvas/types'
import { el, exampleScene, mount } from './canvas-helpers'
import css from '../static/canvas.css?raw'

const ID = 'c2/k/item:RAPP-261213-01'
const node = (id: string) => exampleScene().nodes.find((n) => n.id === id)!
const q = (sel: string) => el(ID)!.querySelector<HTMLElement>(sel)
const text = (sel: string) => q(sel)?.textContent
const box = (e: HTMLElement) => [e.style.left, e.style.top, e.style.width, e.style.height]
/** The card with live, or without it when live is undefined; extra changes the node too. */
const withLive = (live: Live | undefined, extra: (n: CanvasNode) => void = () => {}): CanvasNode => {
  const n = node(ID)
  if (live) n.rapp!.live = live
  extra(n)
  return n
}
const upsert = (n: CanvasNode) => ({ v: 1 as const, seq: 2, upsert: { nodes: [n] } })

const BLOCKED: Live = { state: 'blocked', kind: 'permission', name: 'canvas-derive', msg: '在跑 cargo test，过了 212 条', app: 'claude', device: 'mini-mac' }
const WORKING: Live = { state: 'working', name: 'canvas-derive', msg: '在跑 cargo test，过了 212 条', app: 'claude', device: 'mini-mac', word: '在干活 40%' }

describe('live cards', () => {
  it('a working card looks like the overview card', () => {
    const { api } = mount()
    const before = box(el(ID)!)
    api.patch(upsert(withLive(WORKING)))
    const e = el(ID)! as HTMLAnchorElement
    expect(e.matches('a.card.live')).toBe(true)
    expect(box(e)).toEqual(before)
    // R4: the title small, lamp + name + status; the latest message only while it waits for you (§10.1.1 behaviour 5).
    expect([...e.children].map((c) => c.className)).toEqual(['lt', 't', 'flow'])
    expect(q('.lt')!.lastChild!.textContent).toBe('中心服务加 gather')
    expect(q('.t .lamp.on')).not.toBeNull()
    // The status word comes before the name, so a narrow card never cuts it (§10.1).
    expect([...q('.t')!.children].map((c) => c.className)).toEqual(['lamp on', 'w', 'nm', 's', 'go'])
    expect(text('.t .w')).toBe('在干活 40%')
    expect(text('.t .nm')).toBe('canvas-derive')
    expect(text('.t .s')).toBe('>_ claude · mini-mac')
    expect(text('.t .go')).toBe('›')
    expect(q('.m')).toBeNull()
    expect(e.hasAttribute('title')).toBe(false)
    expect(e.classList.contains('blocked')).toBe(false)
    expect(e.getAttribute('href')).toBe(openUrl(ID))
    expect(e.getAttribute('aria-label')).toBe('进入终端：canvas-derive，在干活 40%，claude · mini-mac')
    expect(q('.tone')).toBeNull()
    expect(q('.bd')).toBeNull()
  })

  it('a live card in a card of the usual height still shows the message', () => {
    const { api } = mount()
    api.patch(upsert(withLive(BLOCKED, (n) => { n.height = 56 })))
    expect(el(ID)!.style.height).toBe('56px')
    expect(text('.m')).toBe('在跑 cargo test，过了 212 条')
  })

  it('a blocked card asks for you', () => {
    const { api } = mount()
    const blocked: Live = { state: 'blocked', kind: 'permission', name: 'canvas-page', app: 'codex', device: 'MacBook' }
    api.patch(upsert(withLive(blocked)))
    expect(el(ID)!.classList.contains('blocked')).toBe(true)
    expect(q('.lamp.wait')).not.toBeNull()
    expect(text('.t .w.att')).toBe('等确认')
    expect(text('.s')).toBe('>_ codex · MacBook')
    expect(q('.flow')).toBeNull()
    expect(el(ID)!.getAttribute('aria-label')).toBe('进入终端：canvas-page，等确认，codex · MacBook')
    for (const [kind, word] of [['question', '在提问'], ['auth', '要登录'], [undefined, '在等你']] as const) {
      api.patch(upsert(withLive({ ...blocked, kind })))
      expect(text('.t .w.att')).toBe(word)
    }
  })

  it('state words without word', () => {
    expect(['working', 'error', 'done', 'idle', 'zzz'].map((state) => liveWord({ state } as Live)))
      .toEqual(['在干活', '出错', '完成', '空闲', '在干活'])
    expect(liveWord({ state: 'working', word: '' })).toBe('在干活')
    expect(liveWord({ state: 'blocked', word: '等确认 2' })).toBe('等确认 2')
    expect(['working', 'blocked', 'error', 'done', 'idle', 'zzz'].map(lampOf)).toEqual(['on', 'wait', 'err', 'idle', 'idle', 'idle'])
  })

  it('a live card with only a state', () => {
    const { api } = mount()
    api.patch(upsert(withLive({ state: 'idle' })))
    const e = el(ID)!
    expect(text('.nm')).toBe('中心服务加 gather')
    expect(text('.w')).toBe('空闲')
    expect(q('.w.att')).toBeNull()
    // No program and no device: no 「>_」 part at all.
    expect(q('.s')).toBeNull()
    expect(q('.lamp.idle')).not.toBeNull()
    expect(q('.m')).toBeNull()
    expect(e.hasAttribute('title')).toBe(false)
    expect(e.getAttribute('aria-label')).toBe('进入终端：中心服务加 gather，空闲')
    for (const bad of ['undefined', 'null', '· ·']) expect(e.textContent).not.toContain(bad)
  })

  it('what a session says is text, not markup', () => {
    const { api } = mount()
    api.patch(upsert(withLive({ state: 'blocked', name: '<img src=x onerror=alert(1)>', msg: '**粗**' })))
    expect(q('img')).toBeNull()
    expect(q('strong')).toBeNull()
    expect(text('.nm')).toBe('<img src=x onerror=alert(1)>')
    expect(text('.m')).toBe('**粗**')
    expect(q('.lamp.wait')).not.toBeNull()
  })

  it('only a card that waits for you shows what the program said (§10.1.1 behaviour 5)', () => {
    const { api } = mount()
    for (const state of ['working', 'done', 'idle', 'error'] as const) {
      api.patch(upsert(withLive({ ...WORKING, state, msg: '这一句只在等确认时显示' })))
      expect(q('.m'), state).toBeNull()
      expect(el(ID)!.textContent, state).not.toContain('这一句只在等确认时显示')
      expect(el(ID)!.getAttribute('aria-label'), state).not.toContain('这一句')
      expect(el(ID)!.hasAttribute('title'), state).toBe(false)
    }
    api.patch(upsert(withLive({ ...BLOCKED, msg: 'Claude needs your permission to use Bash' })))
    expect(text('.m')).toBe('Claude needs your permission to use Bash')
    expect(el(ID)!.title).toBe('Claude needs your permission to use Bash')
  })

  it("a live card shows when its record last changed, against today (§10.1.1 behaviour 6)", () => {
    const { api } = mount()
    // The page writes times against its "today": in these tests the example scene's own time.
    const ref = exampleScene().rapp!.at!
    api.patch(upsert(withLive(WORKING, (n) => { n.rapp!.data = { ...n.rapp!.data, at: ref - 3600 } })))
    expect(text('.lt .at')).toBe(localTime(ref - 3600, ref))
    api.patch(upsert(withLive(WORKING, (n) => { n.rapp!.data = { ...n.rapp!.data, at: undefined } })))
    expect(q('.lt .at')).toBeNull()
  })

  it("a session's idle card that is not at work is grey; others are not", () => {
    const { api } = mount()
    const ended = (n: CanvasNode) => { n.rapp!.style = { tone: 'idle' }; n.rapp!.ref = { session: '1/term:pty:1' }; n.rapp!.data = { ...n.rapp!.data, badge: '已结束' } }
    api.patch(upsert(withLive(undefined, ended)))
    expect(el(ID)!.classList.contains('past')).toBe(true)
    expect(text('.bd')).toBe('已结束')
    api.patch(upsert(withLive(WORKING, ended)))
    expect(el(ID)!.classList.contains('past')).toBe(false)
    api.patch(upsert(withLive(undefined, (n) => { n.rapp!.style = { tone: 'idle' }; delete n.rapp!.ref })))
    expect(el(ID)!.classList.contains('past')).toBe(false)
    api.patch(upsert(withLive(undefined, (n) => { n.rapp!.style = { tone: 'ok' }; n.rapp!.ref = { session: '1/term:pty:1' } })))
    expect(el(ID)!.classList.contains('past')).toBe(false)
  })

  it('live comes and goes without moving', () => {
    const { api } = mount()
    const other = el('c2/k/item:RAPP-261213-02')!
    const before = box(el(ID)!)
    api.patch(upsert(withLive(WORKING)))
    expect(el(ID)!.classList.contains('live')).toBe(true)
    expect(box(el(ID)!)).toEqual(before)
    // The session ended (acceptance 13): the patch takes live away and it is a record's card again.
    api.patch(upsert(withLive(undefined)))
    const e = el(ID)!
    expect(e.classList.contains('live')).toBe(false)
    expect(e.hasAttribute('title')).toBe(false)
    expect(text('.bd')).toBe('High')
    expect(box(e)).toEqual(before)
    expect(el('c2/k/item:RAPP-261213-02')).toBe(other)
  })

  it('parts that are not words are left out of the status line', () => {
    const { api } = mount()
    // Truthy, but not text: no empty part, no doubled 「 · 」.
    api.patch(upsert(withLive({ state: 'working', app: 42, device: {} } as unknown as Live)))
    expect(text('.w')).toBe('在干活')
    expect(q('.s')).toBeNull()
    api.patch(upsert(withLive({ state: 'working', device: 'mini-mac' })))
    expect(text('.s')).toBe('>_ mini-mac')
  })

  it("the status line is one line cut with an ellipsis, not the record card's row", () => {
    const { api } = mount()
    const style = document.createElement('style')
    style.textContent = css
    document.head.append(style)
    try {
      api.patch(upsert(withLive(WORKING)))
      const s = getComputedStyle(q('.t .s')!)
      expect([s.display, s.whiteSpace, s.overflow, s.textOverflow]).toEqual(['block', 'nowrap', 'hidden', 'ellipsis'])
      // The status word is never squeezed; the name is cut instead.
      expect(getComputedStyle(q('.t .w')!).flexShrink).toBe('0')
      expect(getComputedStyle(q('.t .nm')!).textOverflow).toBe('ellipsis')
      // The record card's second line is still its row.
      expect(getComputedStyle(el('c2/k/item:RAPP-261213-02')!.querySelector('.s')!).display).toBe('flex')
    } finally {
      style.remove()
    }
  })

  it('personal live card keeps its mark', () => {
    const { api } = mount()
    api.patch(upsert(withLive(WORKING, (n) => { n.rapp!.style = { personal: true } })))
    const e = el(ID)!
    expect(e.classList.contains('personal')).toBe(true)
    expect(q('.ear')).not.toBeNull()
    expect(text('.pc')).toBe('个人')
  })
})
