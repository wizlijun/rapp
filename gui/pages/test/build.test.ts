// @vitest-environment node
import { mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, relative } from 'node:path'
import { afterAll, describe, expect, it } from 'vitest'
// @ts-expect-error: plain JavaScript
import { build } from '../build.mjs'
// @ts-expect-error: plain JavaScript
import { sourceDigest } from '../digest.mjs'

const pages = join(__dirname, '..')
const shipped = join(pages, '../assets/pages')
const out = mkdtempSync(join(tmpdir(), 'rapp-pages-'))
afterAll(() => rmSync(out, { recursive: true, force: true }))

function all(dir: string): string[] {
  return readdirSync(dir).flatMap(name => {
    const path = join(dir, name)
    return statSync(path).isDirectory() ? all(path) : [path]
  })
}

const files = (dir: string) => all(dir).map(p => relative(dir, p)).sort()

describe('the shipped pages are what the source builds', () => {
  it.each(['reader', 'canvas'])('the digest of the source is the one shipped in %s', page => {
    expect(readFileSync(join(shipped, page, 'source.sha256'), 'utf8').trim()).toBe(sourceDigest(pages))
  })
  it('a build now gives the same bytes', async () => {
    await build(out)
    for (const page of ['reader', 'canvas']) {
      const built = join(out, page), there = join(shipped, page)
      expect(files(built), page).toEqual(files(there))
      for (const f of files(built)) expect(readFileSync(join(built, f)).equals(readFileSync(join(there, f))), `${page}/${f}`).toBe(true)
    }
  }, 60_000)
})
