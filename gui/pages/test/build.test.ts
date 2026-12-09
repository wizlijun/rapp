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
const shipped = join(pages, '../assets/pages/reader')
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
  it('the digest of the source is the one shipped', () => {
    expect(readFileSync(join(shipped, 'source.sha256'), 'utf8').trim()).toBe(sourceDigest(pages))
  })
  it('a build now gives the same bytes', async () => {
    await build(out)
    expect(files(out)).toEqual(files(shipped))
    for (const f of files(out)) expect(readFileSync(join(out, f)).equals(readFileSync(join(shipped, f))), f).toBe(true)
  }, 60_000)
})
