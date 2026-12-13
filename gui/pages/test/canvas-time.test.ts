import { describe, expect, it } from 'vitest'
import derivedText from './fixtures/progress.scene.canvas?raw'
import { CARD_W, pos, timeSpan } from '../src/canvas/layout'
import { localTime, ticks } from '../src/canvas/time'
import type { CanvasNode, Scene } from '../src/canvas/types'
import { cornerText, templateName } from '../src/canvas/words'
import { exampleScene } from './canvas-helpers'

const REF = 1797164000 // 2026-12-13 20:13 in Shanghai
const DAY = 86400
const node = (id: string) => exampleScene().nodes.find((n) => n.id === id)!
const frame = (rapp: Record<string, unknown>): CanvasNode =>
  ({ id: 'f', type: 'group', x: 0, y: 0, width: 400, height: 300, rapp: { v: 1, role: 'frame', ...rapp } })
const diagram = (data: Record<string, unknown>): CanvasNode =>
  ({ id: 'f/d', type: 'text', x: 20, y: 40, width: 360, height: 240, rapp: { v: 1, role: 'diagram', frame: 'f', data } })

describe('time', () => {
  it("local times against the scene's day", () => {
    expect(localTime(1797157200, REF)).toBe('18:20')
    expect(localTime(1797120000 - DAY, REF)).toBe('12-12 08:00')
    expect(localTime(1765000000, REF).startsWith('2025-')).toBe(true)
    expect(localTime(1765000000, REF)).toMatch(/^2025-\d\d-\d\d \d\d:\d\d$/)
  })

  it('ticks of a day', () => {
    const t = ticks(1797120000, 1797206400)
    expect(t.map((x) => x.label)).toEqual(['12-13 09:00', '12:00', '15:00', '18:00', '21:00', '12-14 00:00', '03:00', '06:00'])
    expect(t[0].at).toBe(1797123600)
    expect(t[1].at - t[0].at).toBe(3 * 3600)
  })

  it('ticks of longer spans', () => {
    const month = ticks(1797120000 - 30 * DAY, 1797120000)
    expect(month.length).toBeGreaterThanOrEqual(4)
    expect(month.length).toBeLessThanOrEqual(8)
    for (const { at, label } of month) {
      const d = new Date(at * 1000)
      expect([d.getDay(), d.getHours(), d.getMinutes()]).toEqual([1, 0, 0])
      expect(label).toMatch(/^\d\d-\d\d$/)
    }
    for (let i = 1; i < month.length; i++) expect(month[i].at - month[i - 1].at).toBe(7 * DAY)

    const long = ticks(1797120000 - 400 * DAY, 1797120000)
    expect(long.length).toBeLessThanOrEqual(8)
    for (const { at, label } of long) {
      const d = new Date(at * 1000)
      expect([d.getDate(), d.getHours(), d.getMonth() % 3]).toEqual([1, 0, 0])
      expect(label).toMatch(/^\d{4}-(01|04|07|10)$/)
    }
    expect(long.map((x) => x.label)).toContain('2026-04')
  })

  it('never more than 8 ticks', () => {
    // From midnight to midnight: every 3 hours would be 9, so it steps 6 hours.
    const start = new Date(2026, 11, 13).getTime() / 1000
    expect(ticks(start, start + DAY).map((x) => x.label)).toEqual(['12-13 00:00', '06:00', '12:00', '18:00', '12-14 00:00'])
    expect(ticks(start, start)).toHaveLength(1)
    expect(ticks(start + 1, start)).toEqual([])
  })

  it('pos', () => {
    expect(pos(1797123600, 1797120000, 1797206400, 152, 940)).toBe(184)
    expect(pos(1797000000, 1797120000, 1797206400, 152, 940)).toBe(152)
    expect(pos(1797300000, 1797120000, 1797206400, 152, 940)).toBe(940)
    expect(pos(5, 10, 10, 152, 940)).toBe(152)
  })

  it('timeSpan and pos put the cards where the derivation does', () => {
    const scene = JSON.parse(derivedText) as Scene
    const c1 = scene.nodes.find((n) => n.id === 'c1')!
    const lanes = scene.nodes.filter((n) => n.rapp?.frame === 'c1' && n.rapp.role === 'lane')
    const { lo, hi } = timeSpan(c1, lanes, 'x')
    expect([lo, hi]).toEqual([20 + 140 + 12, 940])
    const x = c1.rapp!.data!.x as { from: number; to: number }
    const cards = scene.nodes.filter((n) => n.rapp?.frame === 'c1' && n.rapp.role === 'card' && n.rapp.record !== '')
    expect(cards.length).toBeGreaterThan(0)
    for (const c of cards) expect(pos(c.rapp!.data!.at as number, x.from, x.to, lo, hi - CARD_W)).toBe(c.x)
  })

  it('the span of an axis without lanes across it', () => {
    const f = { ...frame({}), x: 100, y: 50 }
    expect(timeSpan(f, [], 'x')).toEqual({ lo: 120, hi: 480 })
    expect(timeSpan(f, [], 'y')).toEqual({ lo: 90, hi: 330 })
    const head: CanvasNode = { id: 'f/x/a', type: 'text', x: 120, y: 90, width: 180, height: 32, rapp: { v: 1, role: 'lane', axis: 'x' } }
    expect(timeSpan(f, [head], 'y')).toEqual({ lo: 134, hi: 330 })
    expect(timeSpan(f, [head], 'x')).toEqual({ lo: 120, hi: 480 })
  })
})

describe('words', () => {
  it('corner texts', () => {
    expect(cornerText(node('c1'), undefined, REF)).toBe('3 条，最新 18:20')
    expect(cornerText(node('c2'), undefined, REF)).toBe('2 条，最新 20:06')
    expect(cornerText(frame({ data: { count: 0 } }), undefined, REF)).toBe('0 条')
    const file = frame({ template: 'mermaid', source: { file: 'docs/arch.mmd' } })
    expect(cornerText(file, diagram({ path: 'docs/arch.mmd' }), REF)).toBe('docs/arch.mmd')
    expect(cornerText(file, diagram({ path: 'docs/arch.mmd', modified: 1797150000 }), REF)).toBe('改于 16:20')
    expect(cornerText(frame({ data: { count: 0, error: '没有叫 nope 的模板' } }), undefined, REF)).toBe('')
  })

  it('a text diagram is known by its source, not its template', () => {
    const file = frame({ template: 'board', source: { file: 'docs/arch.mmd' } })
    expect(cornerText(file, diagram({ path: 'docs/arch.mmd', modified: 1797150000 }), REF)).toBe('改于 16:20')
    expect(cornerText(file, undefined, REF)).toBe('')
    // A container without a count says nothing, never "undefined 条".
    expect(cornerText(frame({ template: 'mermaid' }), undefined, REF)).toBe('')
    expect(cornerText(frame({}), undefined, REF)).toBe('')
  })

  it('template names', () => {
    expect(templateName('lanes')).toBe('时间线')
    expect(templateName('board')).toBe('看板')
    expect(templateName('release')).toBe('发布就绪')
    expect(templateName('incident')).toBe('事故时间线')
    expect(templateName('risk')).toBe('风险矩阵')
    expect(templateName('metrics')).toBe('数值')
    expect(templateName('mermaid')).toBe('文本图')
    expect(templateName('templates/my-board.yaml')).toBe('my-board')
    expect(templateName('weird')).toBe('weird')
  })
})
