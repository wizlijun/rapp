// What a link or a picture in a document means to the reader. By its text only: the shell checks the disk again.

export type Ref =
  | { kind: 'anchor'; name: string }
  | { kind: 'web'; url: string }
  | { kind: 'in'; url: string }
  | { kind: 'out' }
  | { kind: 'other' }

function decode(s: string): string {
  try {
    return decodeURIComponent(s)
  } catch {
    return s // a stray % is part of the name
  }
}

/**
 * [ref] as written in a document whose directory is [base] (a URL that ends with `/`). A path is made plain here, `..`
 * and all: under `rapp-copy://page/` a `..` past the top would quietly stay at the top and name another file.
 */
export function resolveRef(ref: string, base: string): Ref {
  if (ref.startsWith('#')) return { kind: 'anchor', name: decode(ref.slice(1)) }
  const scheme = /^([A-Za-z][A-Za-z0-9+.-]*):/.exec(ref)?.[1]?.toLowerCase()
  if (scheme) {
    if (scheme !== 'http' && scheme !== 'https') return { kind: 'other' }
    try {
      return { kind: 'web', url: new URL(ref).href }
    } catch {
      return { kind: 'other' }
    }
  }
  const path = decode(ref.split(/[#?]/)[0])
  if (path.startsWith('/') || path.includes('\0')) return { kind: 'out' }
  const at: string[] = []
  for (const part of path.split('/')) {
    if (part === '..') {
      if (at.pop() === undefined) return { kind: 'out' }
    } else if (part !== '' && part !== '.') {
      at.push(part)
    }
  }
  if (at.length === 0) return { kind: 'out' }
  return { kind: 'in', url: base + at.map(encodeURIComponent).join('/') }
}

/**
 * What a link calls a heading (`#name`), as `headingNames` in gui/lib/view/md_blocks.dart does: small letters, `-` for a blank,
 * no other signs, and `-1`, `-2` after a name that was there before. [seen] holds the names given so far.
 */
export function headingName(title: string, seen: Map<string, number>): string {
  const name = title.toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, '').replaceAll(' ', '-')
  let free = name
  while (seen.has(free)) {
    const n = (seen.get(name) ?? 0) + 1
    seen.set(name, n)
    free = `${name}-${n}`
  }
  seen.set(free, seen.get(free) ?? 0)
  return free
}
