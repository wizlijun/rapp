// Pictures in file nodes (WIZ-261224-76): a file node whose path ends in .svg, .png, .jpg, .jpeg or .webp shows the picture
// itself, fitted into its box. The app reads the file from the project's repo, the same way it reads the canvas, and hands
// the page its bytes in a patch's `images`. The page shows them only through <img>, so an SVG's scripts never run and what
// it links to never loads, and only once the node is in sight. A path the page will not show, or a picture the app could
// not read, leaves the file's bar with why.

/** The endings of the files shown as pictures, as the type each is sent with. */
const TYPES: Record<string, string> = { svg: 'image/svg+xml', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp' }

/** What the page will not show, by word: an address, a path from the root of a disk, one that leaves the repo, one written
 *  wrong (empty parts, ".", a backslash). */
export type Refused = 'url' | 'absolute' | 'outside' | 'bad'

/** A file node's path as a picture's: the path itself to ask the app for, or why the page will not show it; null when the
 *  path is not a picture's at all (it stays a file's bar). Only a path relative to the repo, staying inside it. */
export function picturePath(file: unknown): { path: string } | { refused: Refused } | null {
  if (typeof file !== 'string') return null
  const ext = /\.([A-Za-z]+)$/.exec(file)?.[1]?.toLowerCase()
  if (!ext || !(ext in TYPES)) return null
  if (/^[A-Za-z]:[\\/]/.test(file) || file.startsWith('/') || file.startsWith('\\') || file.startsWith('~')) return { refused: 'absolute' }
  if (/^[A-Za-z][A-Za-z0-9+.-]*:/.test(file)) return { refused: 'url' }
  if (file.includes('\\')) return { refused: 'bad' }
  const parts = file.split('/')
  if (parts.includes('..')) return { refused: 'outside' }
  if (parts.some((p) => p === '' || p === '.')) return { refused: 'bad' }
  return { path: file }
}

/** What the app says of one picture: its type and bytes (base64), or the word for why it could not read it (the repo
 *  device's: not_found, too_big, outside…; or offline). */
export type PictureAnswer = { type: string; data: string } | { error: string }

/** Why a picture is not shown, in words, by the page's word or the app's. */
export function whyWords(why: string): string {
  switch (why) {
    case 'url': return '不支持网址，只显示仓库里的图片'
    case 'absolute': return '不支持绝对路径，要写相对仓库的路径'
    case 'outside': return '路径跳出了仓库'
    case 'bad': return '路径写法不对'
    case 'not_found': return '文件不存在'
    case 'too_big': return '图片太大，超过 768 KB'
    case 'offline': case 'no_link': case 'slow': return '读不到：存仓库的设备连不上'
    case 'unsupported': return '读不到：存仓库的设备上 rApp 太旧'
    case 'decode': return '格式不认识'
    default: return '读不到这个文件'
  }
}

/** The bar's words while the picture is on its way. */
export const LOADING = '正在读图…'

const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/

/** Each picture the app has answered for, by path: a data: address for <img>, or why there is none. Kept across sets of
 *  the same canvas: the app sends each again after a set, and an answer the same as the one kept changes nothing. */
export class Pictures {
  private got = new Map<string, { data?: string; src?: string; error?: string }>()

  /** Takes the app's answers; the paths whose answer changed. An answer that is neither (a type not one of the five, bytes
   *  that are not base64) is "not a format the page knows". */
  put(answers: Record<string, PictureAnswer> | undefined): string[] {
    const changed: string[] = []
    if (!answers || typeof answers !== 'object') return changed
    for (const [path, a] of Object.entries(answers)) {
      const was = this.got.get(path)
      let next: { data?: string; src?: string; error?: string }
      if (a && typeof a === 'object' && 'error' in a && typeof a.error === 'string') next = { error: a.error }
      else if (a && typeof a === 'object' && 'data' in a && typeof a.data === 'string' && Object.values(TYPES).includes(a.type)
        && BASE64.test(a.data)) {
        if (was?.data === a.data && was.src?.startsWith(`data:${a.type};`)) continue
        next = { data: a.data, src: `data:${a.type};base64,${a.data}` }
      } else next = { error: 'decode' }
      if (was && was.error !== undefined && was.error === next.error) continue
      this.got.set(path, next)
      changed.push(path)
    }
    return changed
  }

  /** The picture at path: its address, why there is none, or nothing yet. */
  of(path: string): { src: string } | { error: string } | undefined {
    const g = this.got.get(path)
    if (!g) return undefined
    return g.src !== undefined ? { src: g.src } : { error: g.error ?? 'decode' }
  }

  /** The page could not draw the bytes it was given: they stay what they are until the app sends others. */
  failed(path: string): void {
    const g = this.got.get(path)
    if (g) this.got.set(path, { data: g.data, error: 'decode' })
  }

  clear(): void {
    this.got.clear()
  }
}
