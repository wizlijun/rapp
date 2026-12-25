// The words on a container's title bar (plan B, B6, B7 and R2), and a session card's status word and lamp (§10.1).
import { localTime } from './time'
import type { CanvasNode, Live } from './types'

const NAMES: Record<string, string> = {
  lanes: '时间线',
  board: '看板',
  release: '发布就绪',
  incident: '事故时间线',
  risk: '风险矩阵',
  metrics: '数值',
  mermaid: '文本图',
  roundtable: '圆桌',
}

/** A template's name for people: the built-in ones in Chinese, a template file by its name without .yaml. */
export function templateName(t: string): string {
  return NAMES[t] ?? (t.split('/').pop() ?? t).replace(/\.yaml$/, '')
}

/** The round table's container (template roundtable): drawn without its box, title bar or count; only the table and the
 *  seats show. */
export function isRoundTable(frame: CanvasNode): boolean {
  return frame.rapp?.template === 'roundtable'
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

/** A session card's status word: the app's (the overview card's) when it gave one, else from the state alone (R11). */
export function liveWord(l: Live): string {
  if (typeof l.word === 'string' && l.word) return l.word
  switch (l.state) {
    case 'blocked':
      switch (l.kind) {
        case 'permission': return '等确认'
        case 'question': return '在提问'
        case 'auth': return '要登录'
        default: return '在等你'
      }
    case 'error': return '出错'
    case 'done': return '完成'
    case 'idle': return '空闲'
    default: return '在干活'
  }
}

/** A session card's lamp: lit at work, a diamond when it waits for you, red on an error, else a ring. */
export function lampOf(state: string): 'on' | 'wait' | 'idle' | 'err' {
  return state === 'working' ? 'on' : state === 'blocked' ? 'wait' : state === 'error' ? 'err' : 'idle'
}
