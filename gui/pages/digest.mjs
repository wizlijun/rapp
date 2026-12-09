// The digest of the source of the pages, kept beside what it builds (source.sha256). gui/test/pages_digest_test.dart makes it
// the same way: change both together.
import { createHash } from 'node:crypto'
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative, sep } from 'node:path'

const TOP = ['package.json', 'package-lock.json', 'build.mjs', 'digest.mjs', 'tsconfig.json']

function walk(dir) {
  return readdirSync(dir).flatMap(name => {
    const path = join(dir, name)
    return statSync(path).isDirectory() ? walk(path) : [path]
  })
}

/** The files of [pages] that the build reads, by their path from there with `/`, sorted. */
export function sources(pages) {
  const out = TOP.filter(f => existsSync(join(pages, f)))
  for (const dir of ['src', 'static']) {
    if (existsSync(join(pages, dir))) out.push(...walk(join(pages, dir)).map(p => relative(pages, p).split(sep).join('/')))
  }
  // Sorted by UTF-16 code units, as Dart's List.sort of strings.
  return out.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0))
}

export function sourceDigest(pages) {
  const sha = data => createHash('sha256').update(data).digest('hex')
  return sha(sources(pages).map(p => `${p}\0${sha(readFileSync(join(pages, p)))}\n`).join(''))
}
