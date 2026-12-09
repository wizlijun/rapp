// Builds the reader into gui/assets/pages/reader, which is committed: no platform's build needs Node. Run `npm run build`
// after any change here; the tests in test/build.test.ts and gui/test/pages_digest_test.dart fail until then.
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as esbuild from 'esbuild'
import { sourceDigest } from './digest.mjs'

const pages = dirname(fileURLToPath(import.meta.url))

export async function build(out = join(pages, '../assets/pages/reader')) {
  rmSync(out, { recursive: true, force: true })
  mkdirSync(out, { recursive: true })
  const common = { bundle: true, minify: true, legalComments: 'none', logLevel: 'warning', absWorkingDir: pages }
  await esbuild.build({
    ...common,
    entryPoints: [join(pages, 'src/main.ts')],
    outfile: join(out, 'reader.js'),
    format: 'iife',
    target: ['safari16', 'chrome100'],
  })
  await esbuild.build({
    ...common,
    entryPoints: [join(pages, 'static/reader.css')],
    outfile: join(out, 'reader.css'),
    target: ['safari16', 'chrome100'],
    // KaTeX's fonts, as woff2 only: every web view this ships to reads it.
    loader: { '.woff2': 'file', '.woff': 'empty', '.ttf': 'empty' },
    assetNames: 'fonts/[name]',
  })
  // What the empty loader left of the woff and ttf sources: an empty url() is not to be asked for at all.
  const css = join(out, 'reader.css')
  writeFileSync(css, readFileSync(css, 'utf8').replace(/,url\(\) format\("[^"]*"\)/g, ''))
  copyFileSync(join(pages, 'static/index.html'), join(out, 'index.html'))
  writeFileSync(join(out, 'source.sha256'), sourceDigest(pages) + '\n')
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await build()
