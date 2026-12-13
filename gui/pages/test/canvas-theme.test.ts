import { beforeEach, describe, expect, it } from 'vitest'
import { createCanvas } from '../src/canvas/canvas'
import { applyCanvasTheme, applyTheme, DEFAULT_THEME, type CanvasTheme } from '../src/theme'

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
})
