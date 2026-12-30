// @vitest-environment node
// @ts-nocheck: Node's own modules, and no @types/node here (tsconfig.json leaves build.test.ts out for the same reason;
// changing it would change the pages' source digest)
// The Character table's page (iOS spec §5, §13; plan Task 8): rapp-roundtable's dist-ios/, vendored into
// gui/assets/pages/char-table/ by vendor-char-table.mjs. What is there must be what SOURCE.json says, with no pictures but
// the default theme's and the Recruit's (scripts/roundtable-art.json) and no Live2D Cubism Core, and Flutter must ship
// every folder of it.
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, relative, sep } from 'node:path'
import { afterAll, describe, expect, it } from 'vitest'
// @ts-expect-error: plain JavaScript
import { roundtableArt, vendor } from '../vendor-char-table.mjs'

const gui = join(__dirname, '../..')
const shipped = join(gui, 'assets/pages/char-table')
const PICTURE = /\.(png|jpe?g|webp|gif|avif|heic|tiff?|bmp)$/i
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

  it('no pictures but the listed ones, whole and with their licence', () => {
    const pictures = there().filter(f => PICTURE.test(f))
    // A bundle from before the Recruit came with it has none at all; vendor-char-table.mjs takes no such one any more.
    if (!('default/character.json' in source().files)) return expect(pictures).toEqual([])
    const art: Record<string, string> = JSON.parse(readFileSync(join(gui, '../scripts/roundtable-art.json'), 'utf8'))
    expect(pictures).toEqual(Object.keys(art).sort())
    for (const [f, want] of Object.entries(art)) expect(sha256(readFileSync(join(shipped, f))), f).toBe(want)
    expect(files(shipped)).toContain('LICENSE-PICTURES.md')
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

  /** The pictures a bundle has to have here, instead of the real ones. */
  const ART = { 'default/tint/idle.webp': sha256(Buffer.from('mask')), 'theme/table-bg.webp': sha256(Buffer.from('bg')) }

  /** A dist-ios/ with [extra] files on top (null: without that one), and a SOURCE.json listing them all, then [edit]ed. */
  function dist(extra: Record<string, string | null> = {}, edit: (s: any) => void = () => {}) {
    const dir = join(tmp, 'dist' + n++)
    const put: Record<string, string | null> = {
      'index.html': '<script src="./assets/a.js"></script>', 'assets/a.js': 'x', 'p2l/LICENSE': 'MIT License', 'LICENSE-PICTURES.md': 'Licence',
      'default/tint/idle.webp': 'mask', 'theme/table-bg.webp': 'bg', ...extra,
    }
    const list: Record<string, string> = {}
    for (const [f, text] of Object.entries(put)) {
      if (text === null) continue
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
    expect(vendor(dist(), out, ART)).toEqual({ files: 7, commit: COMMIT })
    expect(files(out)).toEqual([
      'LICENSE-PICTURES.md', 'SOURCE.json', 'assets/a.js', 'default/tint/idle.webp', 'index.html', 'p2l/LICENSE', 'theme/table-bg.webp',
    ])
    expect(readFileSync(join(out, 'theme/table-bg.webp'), 'utf8')).toBe('bg')
  })

  it('takes the pictures of scripts/roundtable-art.json when not told otherwise', () => {
    const art = JSON.parse(readFileSync(join(gui, '../scripts/roundtable-art.json'), 'utf8'))
    expect(roundtableArt()).toEqual(art)
    expect(Object.keys(art)).toContain('default/idle.webp')
    const out = target()
    expect(() => vendor(dist(), out)).toThrow(/picture changed: theme\/table-bg\.webp/)
    expect(files(out)).toEqual(['old.js'])
  })

  it.each([
    ['a picture not on the list', () => dist({ 'theme/table-bg.png': 'bg' }), /picture not on the list: theme\/table-bg\.png/],
    ['a listed picture somewhere else', () => dist({ 'assets/table-bg.webp': 'bg' }), /picture not on the list: assets\/table-bg\.webp/],
    ['a picture of a kind the list has not', () => dist({ 'default/idle.HEIC': 'x' }), /picture not on the list: default\/idle\.HEIC/],
    ['a changed picture', () => dist({ 'theme/table-bg.webp': 'bg2' }), /picture changed: theme\/table-bg\.webp/],
    ['a missing picture', () => dist({ 'default/tint/idle.webp': null }), /picture missing: default\/tint\/idle\.webp/],
    ['pictures without their licence', () => dist({ 'LICENSE-PICTURES.md': null }), /missing: LICENSE-PICTURES\.md/],
    ['the Cubism Core', () => dist({ 'live2dcubismcore.min.js': 'x' }), /cubism: live2dcubismcore\.min\.js/],
    ['a wrong sha256', () => dist({}, s => (s.files['assets/a.js'] = '0'.repeat(64))), /sha256: assets\/a\.js/],
    ['a file SOURCE.json does not name', () => dist({}, s => delete s.files['assets/a.js']), /not in SOURCE\.json: assets\/a\.js/],
    ['a file SOURCE.json names that is not there', () => dist({}, s => (s.files['assets/b.js'] = '0'.repeat(64))), /missing: assets\/b\.js/],
    ['a build from changed files', () => dist({}, s => (s.commit = COMMIT + '-dirty')), /commit/],
  ])('refuses %s and leaves the folder as it was', (_, make, why) => {
    const out = target()
    expect(() => vendor(make(), out, ART)).toThrow(why)
    expect(files(out)).toEqual(['old.js'])
  })
})
