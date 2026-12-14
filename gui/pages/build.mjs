// Builds the built-in pages (the reader, the canvas) into gui/assets/pages/<name>, which is committed: no platform's build
// needs Node. Run `npm run build` after any change here; the tests in test/build.test.ts and gui/test/pages_digest_test.dart
// fail until then.
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as esbuild from 'esbuild'
import { sourceDigest } from './digest.mjs'

const pages = dirname(fileURLToPath(import.meta.url))

/** Each page: its script, its style and its HTML, built into a folder of its name. Only the reader has fonts (KaTeX's). */
const PAGES = [
  { name: 'reader', js: 'src/main.ts', css: 'static/reader.css', html: 'static/index.html', fonts: true },
  { name: 'canvas', js: 'src/canvas/main.ts', css: 'static/canvas.css', html: 'static/canvas.html', fonts: false },
]

const target = ['safari16', 'chrome100']

async function buildPage(page, out, digest) {
  rmSync(out, { recursive: true, force: true })
  mkdirSync(out, { recursive: true })
  const common = { bundle: true, minify: true, legalComments: 'none', logLevel: 'warning', absWorkingDir: pages, target }
  await esbuild.build({
    ...common,
    entryPoints: [join(pages, page.js)],
    outfile: join(out, `${page.name}.js`),
    format: 'iife',
  })
  const css = join(out, `${page.name}.css`)
  await esbuild.build({
    ...common,
    entryPoints: [join(pages, page.css)],
    outfile: css,
    // KaTeX's fonts, as woff2 only: every web view this ships to reads it.
    ...(page.fonts ? { loader: { '.woff2': 'file', '.woff': 'empty', '.ttf': 'empty' }, assetNames: 'fonts/[name]' } : {}),
  })
  // What the empty loader left of the woff and ttf sources: an empty url() is not to be asked for at all.
  if (page.fonts) writeFileSync(css, readFileSync(css, 'utf8').replace(/,url\(\) format\("[^"]*"\)/g, ''))
  copyFileSync(join(pages, page.html), join(out, 'index.html'))
  writeFileSync(join(out, 'source.sha256'), digest + '\n')
}

/** Every page into [root]/<name>: each page's folder is emptied first, and nothing else in [root]. */
export async function build(root = join(pages, '../assets/pages')) {
  const digest = sourceDigest(pages)
  for (const page of PAGES) await buildPage(page, join(root, page.name), digest)
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await build()
