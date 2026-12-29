// @vitest-environment node
// @ts-nocheck: Node's own modules, and no @types/node here (tsconfig.json leaves build.test.ts out for the same reason;
// changing it would change the pages' source digest)
// The Character table's page (iOS spec §5, §13; plan Task 8): rapp-roundtable's dist-ios/, vendored into
// gui/assets/pages/char-table/ by vendor-char-table.mjs. What is there must be what SOURCE.json says, with no pictures
// and no Live2D Cubism Core, and Flutter must ship every folder of it.
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, relative, sep } from 'node:path'
import { afterAll, describe, expect, it } from 'vitest'
// @ts-expect-error: plain JavaScript
import { vendor } from '../vendor-char-table.mjs'

const gui = join(__dirname, '../..')
const shipped = join(gui, 'assets/pages/char-table')
const PICTURE = /\.(png|jpe?g|webp|gif|avif)$/i
const sha256 = (b: Buffer) => createHash('sha256').update(b).digest('hex')

function files(dir: string): string[] {
  const out: string[] = []
  const walk = (d: string) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      if (e.isDirectory()) walk(join(d, e.name))
      else out.push(relative(dir, join(d, e.name)).split(sep).join('/'))
    }
  }
  walk(dir)
  return out.sort()
}

const there = () => (expect(existsSync(shipped), 'gui/assets/pages/char-table: run vendor-char-table.mjs').toBe(true), files(shipped))
const source = () => JSON.parse(readFileSync(join(shipped, 'SOURCE.json'), 'utf8'))

describe('the vendored Character table bundle', () => {
  it('every folder with files is listed in gui/pubspec.yaml', () => {
    const folders = [...new Set(there().map(f => (dirname(f) === '.' ? '' : dirname(f) + '/')))].sort()
    const pubspec = readFileSync(join(gui, 'pubspec.yaml'), 'utf8')
    const listed = [...pubspec.matchAll(/^\s*- assets\/pages\/char-table\/(.*?)\s*$/gm)].map(m => m[1]).sort()
    // Flutter's asset folders are not recursive: a deeper folder in a later dist-ios/ is missed at run time otherwise.
    expect(listed).toEqual(folders)
  })

  it('every file in SOURCE.json is there with its sha256', () => {
    const all = there()
    const s = source()
    expect(s.repo).toBe('rapp-roundtable')
    expect(s.commit).toMatch(/^[0-9a-f]{40}$/)
    expect(all.filter(f => f !== 'SOURCE.json')).toEqual(Object.keys(s.files).sort())
    for (const [f, want] of Object.entries(s.files)) expect(sha256(readFileSync(join(shipped, f))), f).toBe(want)
  })

  it('no picture files', () => {
    expect(there().filter(f => PICTURE.test(f))).toEqual([])
  })

  it('no live2dcubismcore', () => {
    const all = there()
    expect(all.filter(f => /live2dcubismcore/i.test(f))).toEqual([])
    for (const f of all.filter(f => /\.(html?|m?js|css|json)$/i.test(f))) {
      const t = readFileSync(join(shipped, f), 'utf8')
      expect(/Live2D Proprietary Software|\(function\s*\(\s*Live2DCubismCore\s*\)/.test(t), f).toBe(false)
    }
  })

  it('index.html uses relative paths only', () => {
    there()
    const html = readFileSync(join(shipped, 'index.html'), 'utf8')
    const refs = [...html.matchAll(/\b(?:src|href)\s*=\s*["']?([^"'\s>]+)/gi)].map(m => m[1])
    expect(refs.length).toBeGreaterThan(0)
    for (const r of refs) expect(r, r).toMatch(/^\.\.?\//)
  })

  it('both MIT licenses are there', () => {
    there()
    const mine = readFileSync(join(shipped, 'LICENSE'), 'utf8'), player = readFileSync(join(shipped, 'p2l/LICENSE'), 'utf8')
    expect(mine).toMatch(/^MIT License/)
    expect(mine).toContain('rapp-roundtable')
    expect(player).toMatch(/^MIT License/)
    expect(player).toContain('PSD2Live')
  })
})

describe('vendor-char-table.mjs', () => {
  const tmp = mkdtempSync(join(tmpdir(), 'rapp-char-table-'))
  afterAll(() => rmSync(tmp, { recursive: true, force: true }))
  let n = 0
  const COMMIT = 'bd98f71dc534ebb9f747957b8bf711340234cdd4'

  /** A dist-ios/ with [extra] files on top, and a SOURCE.json listing [listed] (all of them by default). */
  function dist(extra: Record<string, string> = {}, edit: (s: any) => void = () => {}) {
    const dir = join(tmp, 'dist' + n++)
    const put: Record<string, string> = { 'index.html': '<script src="./assets/a.js"></script>', 'assets/a.js': 'x', 'p2l/LICENSE': 'MIT License', ...extra }
    const list: Record<string, string> = {}
    for (const [f, text] of Object.entries(put)) {
      mkdirSync(dirname(join(dir, f)), { recursive: true })
      writeFileSync(join(dir, f), text)
      list[f] = sha256(Buffer.from(text))
    }
    const s = { repo: 'rapp-roundtable', commit: COMMIT, built_at: '2026-12-29T00:00:00Z', files: list }
    edit(s)
    writeFileSync(join(dir, 'SOURCE.json'), JSON.stringify(s))
    return dir
  }

  /** A target folder holding an old file. */
  function target() {
    const dir = join(tmp, 'out' + n++)
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'old.js'), 'old')
    return dir
  }

  it('empties the folder and fills it with the bundle and its SOURCE.json', () => {
    const out = target()
    expect(vendor(dist(), out)).toEqual({ files: 4, commit: COMMIT })
    expect(files(out)).toEqual(['SOURCE.json', 'assets/a.js', 'index.html', 'p2l/LICENSE'])
  })

  it.each([
    ['a picture', () => dist({ 'theme/table-bg.png': 'png' }), /picture: theme\/table-bg\.png/],
    ['the Cubism Core', () => dist({ 'live2dcubismcore.min.js': 'x' }), /cubism: live2dcubismcore\.min\.js/],
    ['a wrong sha256', () => dist({}, s => (s.files['assets/a.js'] = '0'.repeat(64))), /sha256: assets\/a\.js/],
    ['a file SOURCE.json does not name', () => dist({}, s => delete s.files['assets/a.js']), /not in SOURCE\.json: assets\/a\.js/],
    ['a file SOURCE.json names that is not there', () => dist({}, s => (s.files['assets/b.js'] = '0'.repeat(64))), /missing: assets\/b\.js/],
    ['a build from changed files', () => dist({}, s => (s.commit = COMMIT + '-dirty')), /commit/],
  ])('refuses %s and leaves the folder as it was', (_, make, why) => {
    const out = target()
    expect(() => vendor(make(), out)).toThrow(why)
    expect(files(out)).toEqual(['old.js'])
  })
})
