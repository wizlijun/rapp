// @vitest-environment jsdom
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { renderPeleSvg } from '../src/pele-renderer'
import type { CanvasNode, Scene } from '../src/canvas/types'
import type { CanvasTheme } from '../src/theme'
import { el, exampleScene, mount, pointer } from './canvas-helpers'

vi.mock('../src/pele-renderer', { spy: true })
// jsdom has no canvas; Pele measures text without one (as in pele-renderer.test.ts).
beforeAll(() => { vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null) })
beforeEach(() => { vi.mocked(renderPeleSvg).mockClear() })

const T: CanvasTheme = { bg: '#101010', text: '#f0f0f0', muted: '#909090', line: '#303030', raise: '#202020', link: '#4080ff', warn: '#ff8000' }
const SOURCE = 'flowchart LR\n A[源系统] --> B[Host]'
const CARD = 'c2/k/item:RAPP-261213-01'

const frame = (): CanvasNode => ({ id: 'd1', type: 'group', x: 2000, y: 0, width: 340, height: 680, label: '数据怎么走',
  rapp: { v: 1, role: 'frame', template: 'mermaid', source: { file: 'docs/arch.mmd' } } })
const diagram = (source = SOURCE): CanvasNode => ({ id: 'd1/d', type: 'text', x: 2020, y: 40, width: 300, height: 600,
  text: '```mermaid\n' + source + '\n```',
  rapp: { v: 1, role: 'diagram', frame: 'd1', data: { format: 'mermaid', path: 'docs/arch.mmd', source } } })

/** The example scene with the text diagram container d1 and its drawing d1/d, set in the theme T. */
function mountDiagram() {
  const m = mount()
  const scene: Scene = exampleScene()
  scene.nodes.push(frame(), diagram())
  m.api.set(scene, { theme: T })
  return m
}
const lastOptions = () => vi.mocked(renderPeleSvg).mock.lastCall?.[1]

describe('text diagrams', () => {
  it('a diagram frame shows the drawing', () => {
    mountDiagram()
    const d = el('d1/d')!
    expect(d.matches('div.diagram')).toBe(true)
    expect(d.querySelector('svg')).not.toBeNull()
    expect(d.querySelector('svg')!.textContent).toContain('源系统')
    expect(vi.mocked(renderPeleSvg)).toHaveBeenLastCalledWith(SOURCE, expect.anything())
    expect(lastOptions()?.maxWidth).toBe(300)
    expect(lastOptions()?.appearance?.themeVariables.background).toBe(T.bg)
    expect(el('d1')!.querySelector('.chip')!.textContent).toBe('文本图')
    expect(el('d1')!.querySelector('.corner')!.textContent).toBe('docs/arch.mmd')
  })

  it('takes the source from the text, without the fence, when data has none', () => {
    const { api } = mount()
    const d = diagram()
    delete d.rapp!.data!.source
    api.set({ nodes: [frame(), d], edges: [] })
    expect(vi.mocked(renderPeleSvg)).toHaveBeenLastCalledWith(SOURCE, expect.anything())
  })

  it('diagram falls back to source text on render error', () => {
    vi.mocked(renderPeleSvg).mockImplementationOnce(() => { throw new Error('坏了') })
    mountDiagram()
    const d = el('d1/d')!
    expect(d.querySelector('svg')).toBeNull()
    expect(d.querySelector('pre code')!.textContent).toBe(SOURCE)
    expect(d.querySelector('.diagram-error')!.textContent).toBe('图画不出来：坏了')
  })

  it('a patch with new source redraws only the diagram', () => {
    const { api } = mountDiagram()
    const card = el(CARD)
    const calls = vi.mocked(renderPeleSvg).mock.calls.length
    const next = 'flowchart LR\n A[新的] --> B[Host]'
    api.patch({ v: 1, seq: 2, upsert: { nodes: [diagram(next)] } })
    expect(vi.mocked(renderPeleSvg).mock.calls.length).toBe(calls + 1)
    expect(vi.mocked(renderPeleSvg).mock.lastCall?.[0]).toBe(next)
    expect(el('d1/d')!.querySelector('svg')!.textContent).toContain('新的')
    expect(el(CARD)).toBe(card)
  })

  it('theme changes colours and redraws diagrams', () => {
    const { api } = mountDiagram()
    const card = el(CARD)
    const old = el('d1/d')
    api.theme({ ...T, bg: '#000001' })
    expect(document.documentElement.style.getPropertyValue('--bg')).toBe('#000001')
    expect(lastOptions()?.appearance?.themeVariables.background).toBe('#000001')
    const d = el('d1/d')!
    expect(d).not.toBe(old)
    expect(d.querySelector('svg')).not.toBeNull()
    expect([d.style.left, d.style.top, d.style.width, d.style.height]).toEqual(['2020px', '40px', '300px', '600px'])
    expect(el(CARD)).toBe(card)
  })

  it('a theme change while its container is dragged keeps the drag look', () => {
    const { api } = mount()
    const scene: Scene = exampleScene()
    scene.nodes.push(frame(), diagram())
    api.set(scene, { theme: T, drag: true })
    const fh = el('d1')!.querySelector<HTMLElement>('.fh')!
    pointer('pointerdown', fh, { clientX: 100, clientY: 100 })
    pointer('pointermove', fh, { clientX: 150, clientY: 100 })
    const t = el('d1/d')!.style.transform
    expect(t).toMatch(/^translate\(/)
    const old = el('d1/d')
    api.theme({ ...T, text: '#ffffff' })
    expect(el('d1/d')).not.toBe(old)
    expect(el('d1/d')!.style.transform).toBe(t)
    pointer('pointerup', fh, { clientX: 150, clientY: 100 })
    expect(el('d1/d')!.style.transform).toBe('')
  })

  it('a later set keeps the last theme for its diagrams', () => {
    const { api } = mountDiagram()
    api.theme({ ...T, bg: '#000002' })
    const scene = exampleScene()
    scene.nodes.push(frame(), diagram())
    api.set(scene)
    expect(lastOptions()?.appearance?.themeVariables.background).toBe('#000002')
  })
})
