import { beforeEach, describe, expect, it } from 'vitest'
import { createCanvas } from '../src/canvas/canvas'
import { applyCanvasTheme, applyTheme, appearance, DEFAULT_THEME, type CanvasTheme } from '../src/theme'
import css from '../static/canvas.css?raw'

const READER = { bg: '#000001', text: '#000002', muted: '#000003', line: '#000004', raise: '#000005', link: '#000006', warn: '#000007' }
const FULL: CanvasTheme = {
  ...READER, on: '#000008', panel: '#000009', ok: '#00000a', attention: '#00000b', danger: '#00000c', tint: 'rgba(1, 2, 3, 0.5)',
}

const style = () => document.createElement('div').style

describe('the canvas theme', () => {
  it('takes all 13 colours it is given', () => {
    const s = style()
    applyCanvasTheme(s, FULL)
    expect(s.getPropertyValue('--ok')).toBe('#00000a')
    expect(s.getPropertyValue('--on')).toBe('#000008')
    expect(s.getPropertyValue('--panel')).toBe('#000009')
    expect(s.getPropertyValue('--attention')).toBe('#00000b')
    expect(s.getPropertyValue('--danger')).toBe('#00000c')
    expect(s.getPropertyValue('--tint')).toBe('rgba(1, 2, 3, 0.5)')
    expect(s.getPropertyValue('--bg')).toBe('#000001')
  })
  it("falls back on the reader's 7 for the ones it is not given", () => {
    const s = style()
    applyCanvasTheme(s, READER)
    expect(s.getPropertyValue('--on')).toBe(READER.text)
    expect(s.getPropertyValue('--panel')).toBe(READER.raise)
    expect(s.getPropertyValue('--ok')).toBe(READER.link)
    expect(s.getPropertyValue('--attention')).toBe(READER.text)
    expect(s.getPropertyValue('--danger')).toBe(READER.warn)
    expect(s.getPropertyValue('--tint')).toBe(READER.raise)
  })
  it("the reader's theme writes its 7 only", () => {
    const s = style()
    applyTheme(s, FULL)
    for (const [k, v] of Object.entries(READER)) expect(s.getPropertyValue(`--${k}`)).toBe(v)
    expect(s.getPropertyValue('--ok')).toBe('')
    expect(s.getPropertyValue('--panel')).toBe('')
  })
  it('takes the look it is given (U22)', () => {
    const s = style()
    applyCanvasTheme(s, {
      ...FULL, scheme: 'light', font: '"Inter", sans-serif', mono: 'Menlo, monospace', radius: '8', stroke: '2',
      glow: 'rgba(1, 2, 3, 0.6)', textGlow: '0 0 6px #00ff00', shadow: '0 1px 2px rgba(0, 0, 0, 0.1)',
      panelFill: 'linear-gradient(#000010, #000011)', raiseFill: '#000012', info: '#000013', fault: '#000014', select: '#000015',
      attentionInk: '#000016', heading: '#000017', attentionText: '#000018', warnText: '#000019',
    })
    const v = (k: string) => s.getPropertyValue(`--${k}`)
    expect(v('scheme')).toBe('light')
    expect(v('font')).toBe('"Inter", sans-serif')
    expect(v('mono')).toBe('Menlo, monospace')
    expect(v('r')).toBe('8px')
    expect(v('stroke')).toBe('2px')
    expect(v('glow')).toBe('rgba(1, 2, 3, 0.6)')
    expect(v('text-glow')).toBe('0 0 6px #00ff00')
    expect(v('shadow')).toBe('0 1px 2px rgba(0, 0, 0, 0.1)')
    expect(v('panel-fill')).toBe('linear-gradient(#000010, #000011)')
    expect(v('raise-fill')).toBe('#000012')
    expect(v('info')).toBe('#000013')
    expect(v('fault')).toBe('#000014')
    expect(v('select')).toBe('#000015')
    expect(v('attention-ink')).toBe('#000016')
    expect(v('heading')).toBe('#000017')
    expect(v('attention-text')).toBe('#000018')
    expect(v('warn-text')).toBe('#000019')
    expect(v('lift')).toBe('rgba(0, 0, 0, .22)')
    expect(v('veil')).toBe('.82')
    expect(v('motion')).toBe('running')
  })
  it('a map without the look keeps the look the page had (old apps)', () => {
    const s = style()
    applyCanvasTheme(s, FULL)
    const v = (k: string) => s.getPropertyValue(`--${k}`)
    expect(v('scheme')).toBe('dark')
    expect(v('font')).toContain('system-ui')
    expect(v('mono')).toContain('monospace')
    expect(v('r')).toBe('0px')
    expect(v('stroke')).toBe('1px')
    expect(v('glow')).toBe(FULL.on)
    expect(v('text-glow')).toBe('none')
    expect(v('shadow')).toBe('none')
    expect(v('panel-fill')).toBe(FULL.panel)
    expect(v('raise-fill')).toBe(FULL.raise)
    expect(v('info')).toBe(FULL.link)
    expect(v('fault')).toBe(FULL.danger)
    expect(v('select')).toBe(FULL.text)
    expect(v('attention-ink')).toBe(FULL.bg)
    expect(v('heading')).toBe(FULL.on)
    expect(v('attention-text')).toBe(FULL.attention)
    expect(v('warn-text')).toBe(FULL.warn)
    expect(v('lift')).toBe('rgba(0, 0, 0, .85)')
    // The reader's 7 alone: the 6 fall back as before, and so does the look.
    const r = style()
    applyCanvasTheme(r, READER)
    expect(r.getPropertyValue('--panel-fill')).toBe(READER.raise)
    expect(r.getPropertyValue('--fault')).toBe(READER.warn)
    expect(r.getPropertyValue('--glow')).toBe(READER.text)
  })
  it('a radius or a stroke that is not a number is the default', () => {
    for (const bad of ['', ' ', 'x', '-3', 'NaN']) {
      const s = style()
      applyCanvasTheme(s, { ...FULL, radius: bad, stroke: bad })
      expect(s.getPropertyValue('--r'), bad).toBe('0px')
      expect(s.getPropertyValue('--stroke'), bad).toBe('1px')
    }
  })
  it('flat (e-ink) draws nothing see-through, no shadow, no glow, nothing moving', () => {
    const s = style()
    applyCanvasTheme(s, {
      ...FULL, flat: 'true', glow: '#00ff00', textGlow: '0 0 6px #00ff00', shadow: '0 1px 2px #000000',
      panelFill: 'linear-gradient(#000010, #000011)', raiseFill: 'linear-gradient(#000012, #000013)',
    })
    const v = (k: string) => s.getPropertyValue(`--${k}`)
    expect(v('glow')).toBe('transparent')
    expect(v('text-glow')).toBe('none')
    expect(v('shadow')).toBe('none')
    expect(v('lift')).toBe('transparent')
    expect(v('panel-fill')).toBe(FULL.panel)
    expect(v('raise-fill')).toBe(FULL.raise)
    expect(v('veil')).toBe('1')
    expect(v('faint')).toBe('1')
    expect(v('ghost')).toBe('0')
    expect(v('motion')).toBe('paused')
  })
  it("glow 'none' is no halo", () => {
    const s = style()
    applyCanvasTheme(s, { ...FULL, glow: 'none' })
    expect(s.getPropertyValue('--glow')).toBe('transparent')
  })
  it('text diagrams are drawn light on a light page', () => {
    expect(appearance({ ...READER, scheme: 'light' } as CanvasTheme).theme).toBe('default')
    expect(appearance(READER).theme).toBe('dark')
  })
  it('the stylesheet writes no colour of its own outside the defaults', () => {
    const body = css.replace(/:root\s*\{[^}]*\}/, '').replace(/\/\*[\s\S]*?\*\//g, '')
    expect(body.match(/#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(/g)).toBeNull()
    expect(body).not.toMatch(/color-scheme:\s*(dark|light)/)
    expect(body).not.toMatch(/\b1px solid\b|\b1px dashed\b/)
  })
  it('words in a warning colour use the text keys; flat rules are the stroke, solid', () => {
    expect(css).toMatch(/\.card\.live \.att \{[^}]*color: var\(--attention-text\)/)
    expect(css).toMatch(/\.lane\.over \{[^}]*color: var\(--warn-text\)/)
    expect(css).toMatch(/\.diagram-error \{[^}]*color: var\(--warn-text\)/)
    expect(css).toMatch(/\.flat \.tickline\.x \{ border-left-width: var\(--stroke\)/)
    expect(css).toMatch(/\.flat \.rowline \{ border-top: var\(--stroke\) solid/)
    const s = style()
    applyCanvasTheme(s, READER)
    expect(s.getPropertyValue('--attention-text')).toBe(READER.text)
  })
  it('the default is the dark one the reader had', () => {
    expect(DEFAULT_THEME.bg).toBe('#121212')
  })
})

describe('the canvas page', () => {
  beforeEach(() => {
    document.body.replaceChildren()
    document.documentElement.removeAttribute('style')
  })
  it('builds its layers', () => {
    createCanvas(document)
    for (const sel of ['#stage .world .frames', '#stage .world svg.edges', '#stage .world .nodes', '#stage .labels', '#stage .zoom']) {
      expect(document.querySelector(sel), sel).not.toBeNull()
    }
    expect(document.querySelector<HTMLElement>('#stage .hint')?.hidden).toBe(true)
  })
  it('theme() colours the page', () => {
    createCanvas(document).theme(READER)
    expect(document.documentElement.style.getPropertyValue('--danger')).toBe(READER.warn)
  })
  it('a flat theme marks the root, and the next one that is not takes the mark off', () => {
    const api = createCanvas(document)
    api.theme({ ...READER, flat: 'true' })
    expect(document.documentElement.classList.contains('flat')).toBe(true)
    expect(document.documentElement.style.getPropertyValue('--stroke')).toBe('1px')
    api.set({ nodes: [], edges: [] }, { theme: { ...READER, scheme: 'light', radius: '8' } })
    expect(document.documentElement.classList.contains('flat')).toBe(false)
    expect(document.documentElement.style.getPropertyValue('--scheme')).toBe('light')
    expect(document.documentElement.style.getPropertyValue('--r')).toBe('8px')
  })
  it('solid boxes (浅色, 深色) mark the root; the rApp look (glass, or no word) takes the mark off', () => {
    const api = createCanvas(document)
    api.theme({ ...READER, boxes: 'solid' })
    expect(document.documentElement.classList.contains('solid')).toBe(true)
    api.theme({ ...READER, boxes: 'glass' })
    expect(document.documentElement.classList.contains('solid')).toBe(false)
    api.set({ nodes: [], edges: [] }, { theme: { ...READER, boxes: 'solid' } })
    expect(document.documentElement.classList.contains('solid')).toBe(true)
    api.theme(READER)
    expect(document.documentElement.classList.contains('solid')).toBe(false)
  })
  it('the boxes are see-through unless the root is .solid, where they are filled', () => {
    for (const s of ['.card', '.card.live', '.card.live.blocked', '.tnode', '.lane.x', '.fnode, .lnode']) {
      const rule = new RegExp(`^${s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')} \\{([^}]*)\\}`, 'm').exec(css)
      expect(rule, s).not.toBeNull()
      expect(rule![1], s).not.toMatch(/background/)
    }
    expect(css).toMatch(/^\.solid \.card, \.solid \.tnode, \.solid \.fnode, \.solid \.lnode, \.solid \.lane\.x \{ background: var\(--panel-fill\); \}/m)
    expect(css).toMatch(/^\.solid \.card\.live \{ background: var\(--raise-fill\); \}/m)
  })
})
