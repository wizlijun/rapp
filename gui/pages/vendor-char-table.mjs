// Puts the Character table's page into gui/assets/pages/char-table/, which is committed (iOS spec §3, §5, §13; plan
// Task 8): rapp-roundtable's dist-ios/, from `npm run build-ios` there. Checks the bundle first and changes nothing when
// it is wrong: SOURCE.json (which commit, every file with its SHA-256) must name every file there and nothing else, the
// build must be of a commit (no changed files), no pictures (the art never ships in rApp), no Live2D Cubism Core. Then
// it empties the folder and fills it, SOURCE.json too (it says which commit the app carries).
// Run: node gui/pages/vendor-char-table.mjs <rapp-roundtable>/dist-ios
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs'
import { dirname, join, relative, resolve, sep } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const gui = resolve(dirname(fileURLToPath(import.meta.url)), '..')
export const TARGET = join(gui, 'assets/pages/char-table')
const PICTURE = /\.(png|jpe?g|webp|gif|avif)$/i
const TEXT = /\.(html?|m?js|css|json)$/i
// The Core itself (its licence, or its module body); the player only reads globalThis.Live2DCubismCore.
const CORE = /Live2D Proprietary Software|\(function\s*\(\s*Live2DCubismCore\s*\)/

const sha256 = buf => createHash('sha256').update(buf).digest('hex')

/** Every file under dir, as /-separated paths relative to it, sorted. */
export function files(dir) {
  const out = []
  const walk = d => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name)
      if (e.isDirectory()) walk(p)
      else out.push(relative(dir, p).split(sep).join('/'))
    }
  }
  walk(dir)
  return out.sort()
}

/** What is wrong with the bundle at dir; [] when nothing. */
export function problems(dir) {
  if (!existsSync(join(dir, 'SOURCE.json'))) return ['missing: SOURCE.json']
  let source
  try {
    source = JSON.parse(readFileSync(join(dir, 'SOURCE.json'), 'utf8'))
  } catch (e) {
    return ['SOURCE.json: ' + e.message]
  }
  const out = []
  if (source.repo !== 'rapp-roundtable') out.push('repo: ' + source.repo)
  if (!/^[0-9a-f]{40}$/.test(source.commit ?? '')) out.push('commit: ' + source.commit + ' (build it from a commit, with no changed files)')
  const listed = source.files ?? {}
  const all = files(dir).filter(f => f !== 'SOURCE.json')
  for (const f of all) {
    if (PICTURE.test(f)) out.push('picture: ' + f)
    if (/live2dcubismcore/i.test(f)) out.push('cubism: ' + f)
    else if (TEXT.test(f) && CORE.test(readFileSync(join(dir, f), 'utf8'))) out.push('cubism: ' + f)
    if (!(f in listed)) out.push('not in SOURCE.json: ' + f)
    else if (sha256(readFileSync(join(dir, f))) !== listed[f]) out.push('sha256: ' + f)
  }
  for (const f of Object.keys(listed)) if (!all.includes(f)) out.push('missing: ' + f)
  return out
}

/** Checks the bundle at from, then empties to and copies it in; throws (to untouched) when the bundle is wrong. */
export function vendor(from, to = TARGET) {
  const wrong = problems(from)
  if (wrong.length) throw new Error(wrong.join('\n'))
  const all = files(from)
  rmSync(to, { recursive: true, force: true })
  for (const f of all) {
    mkdirSync(dirname(join(to, f)), { recursive: true })
    copyFileSync(join(from, f), join(to, f))
  }
  return { files: all.length, commit: JSON.parse(readFileSync(join(from, 'SOURCE.json'), 'utf8')).commit }
}

/** The folders under assets/pages/char-table/ that hold files but gui/pubspec.yaml does not list (Flutter's asset
 * folders are not recursive). */
export function unlisted(to = TARGET, pubspec = join(gui, 'pubspec.yaml')) {
  const text = readFileSync(pubspec, 'utf8')
  const folders = [...new Set(files(to).map(f => (dirname(f) === '.' ? '' : dirname(f) + '/')))]
  return folders.map(d => 'assets/pages/char-table/' + d).filter(d => !text.split('\n').some(l => l.trim() === '- ' + d))
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const from = process.argv[2] && resolve(process.argv[2])
  if (!from || !existsSync(from) || !statSync(from).isDirectory()) {
    console.error('usage: node gui/pages/vendor-char-table.mjs <rapp-roundtable>/dist-ios (npm run build-ios there first)')
    process.exit(1)
  }
  let done
  try {
    done = vendor(from)
  } catch (e) {
    console.error(e.message)
    process.exit(1)
  }
  console.log(`char-table: ${done.files} files from rapp-roundtable ${done.commit}`)
  for (const d of unlisted()) console.error('add to gui/pubspec.yaml under assets: - ' + d)
}
