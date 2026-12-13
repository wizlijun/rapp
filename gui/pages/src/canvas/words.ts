// The words on a container's title bar (plan B, B6, B7 and R2).
import { localTime } from './time'
import type { CanvasNode } from './types'

const NAMES: Record<string, string> = {
  lanes: '时间线',
  board: '看板',
  release: '发布就绪',
  incident: '事故时间线',
  risk: '风险矩阵',
  metrics: '数值',
  mermaid: '文本图',
}

/** A template's name for people: the built-in ones in Chinese, a template file by its name without .yaml. */
export function templateName(t: string): string {
  return NAMES[t] ?? (t.split('/').pop() ?? t).replace(/\.yaml$/, '')
}

/** A container drawn from a text diagram file (rapp.source.file), whatever its template says. */
export function isDiagramFrame(frame: CanvasNode): boolean {
  const source = frame.rapp?.source as { file?: unknown } | undefined
  return typeof source?.file === 'string'
}

/** The words in the container's corner: nothing when it could not be drawn; for a text diagram when it was changed (or its
 *  path); else how many records and when the latest was. Nothing when it has no count. */
export function cornerText(frame: CanvasNode, diagram: CanvasNode | undefined, ref: number): string {
  const data = frame.rapp?.data ?? {}
  if (data.error) return ''
  if (isDiagramFrame(frame)) {
    const d = diagram?.rapp?.data ?? {}
    if (typeof d.modified === 'number') return `改于 ${localTime(d.modified, ref)}`
    return typeof d.path === 'string' ? d.path : ''
  }
  if (typeof data.count !== 'number') return ''
  const latest = typeof data.latest === 'number' ? `，最新 ${localTime(data.latest, ref)}` : ''
  return `${data.count} 条${latest}`
}
