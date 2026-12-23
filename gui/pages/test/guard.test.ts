// @vitest-environment node
// The anti-goals of the built-in browser spec §3 that a reading of the source can hold: no script channel into the app, no
// third-party web view, androidx.webkit only for the web pages' own store (profiles), no @moraya/core, and a page that loads
// nothing from the network.
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

const gui = join(__dirname, '../..')

function walk(dir: string, keep: (name: string) => boolean): string[] {
  return readdirSync(dir).flatMap(name => {
    const path = join(dir, name)
    if (['build', '.gradle', 'Pods', 'node_modules', '.dart_tool'].includes(name)) return []
    return statSync(path).isDirectory() ? walk(path, keep) : keep(name) ? [path] : []
  })
}

/** What [files] say in code, not in comments, of the [words]. */
function grep(files: string[], words: string[]) {
  return files.flatMap(f => {
    const text = readFileSync(f, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '')
    return words.filter(w => text.includes(w)).map(w => `${f}: ${w}`)
  })
}

describe('no script channel into the app', () => {
  it('iOS and macOS add no script message handler', () => {
    // gui/darwin: the canvas's web view, which both Runners build.
    const swift = ['ios', 'darwin', 'macos'].flatMap(d => walk(join(gui, d), n => n.endsWith('.swift')))
    expect(swift.some(f => f.endsWith('darwin/CanvasWeb.swift'))).toBe(true)
    expect(swift.length).toBeGreaterThan(0)
    expect(grep(swift, ['WKScriptMessageHandler', 'addScriptMessageHandler', 'messageHandlers'])).toEqual([])
  })
  it('Android adds no JavaScript interface nor message port', () => {
    const kotlin = walk(join(gui, 'android'), n => n.endsWith('.kt') || n.endsWith('.java'))
    expect(kotlin.length).toBeGreaterThan(0)
    expect(grep(kotlin, ['addJavascriptInterface', 'addWebMessageListener', 'createWebMessageChannel', 'postWebMessage'])).toEqual([])
  })
  it('Windows and Linux shells add no script channel', () => {
    // gui/desktop: the rules both canvas shells share (canvas plan D).
    const cpp = ['windows/runner', 'linux/runner', 'desktop'].flatMap(d =>
      walk(join(gui, d), n => n.endsWith('.cpp') || n.endsWith('.cc') || n.endsWith('.h')))
    expect(cpp.some(f => f.endsWith(join('desktop', 'canvas_rules.h')))).toBe(true)
    expect(grep(cpp, ['add_WebMessageReceived', 'PostWebMessageAsJson', 'PostWebMessageAsString', 'AddHostObjectToScript',
      'register_script_message_handler', 'script-message-received'])).toEqual([])
  })
})

describe('no borrowed web views or editors', () => {
  it('Android uses androidx.webkit only for profiles', () => {
    const app = join(gui, 'android/app/build.gradle.kts')
    const gradle = walk(join(gui, 'android'), n => n.startsWith('build.gradle') || n.endsWith('.toml'))
    expect(grep(gradle, ['androidx.webkit'])).toEqual([`${app}: androidx.webkit`])
    const lines = readFileSync(app, 'utf8').split('\n').filter(l => l.includes('androidx.webkit'))
    expect(lines.length).toBe(1)
    expect(lines[0]).toMatch(/"androidx\.webkit:webkit:\d+\.\d+\.\d+"/)
    const kotlin = walk(join(gui, 'android'), n => n.endsWith('.kt') || n.endsWith('.java'))
    const used = kotlin.flatMap(f => [...readFileSync(f, 'utf8').matchAll(/^import androidx\.webkit\.(\S+)/gm)].map(m => m[1]))
    for (const name of used) expect(['WebViewCompat', 'WebViewFeature', 'ProfileStore', 'Profile']).toContain(name)
  })
  it('Flutter has no web view plugin', () => {
    const pubspec = readFileSync(join(gui, 'pubspec.yaml'), 'utf8')
    expect(pubspec).not.toMatch(/webview|inappwebview/i)
  })
  it('the pages do not use @moraya/core', () => {
    expect(readFileSync(join(gui, 'pages/package.json'), 'utf8')).not.toContain('@moraya')
    expect(readFileSync(join(gui, 'pages/package-lock.json'), 'utf8')).not.toContain('@moraya')
  })
})

describe('the shipped reader loads nothing from the network', () => {
  const html = readFileSync(join(gui, 'assets/pages/reader/index.html'), 'utf8')
  const csp = /http-equiv="Content-Security-Policy" content="([^"]+)"/.exec(html)?.[1] ?? ''
  it('has the policy of the plan', () => {
    expect(csp).toBe("default-src 'none'; script-src rapp-app: file:; style-src rapp-app: file: 'unsafe-inline'; font-src rapp-app: file:; img-src rapp-copy: file: data:; base-uri 'none'; form-action 'none'")
  })
  it('no source in it names the web', () => {
    for (const part of csp.split(';')) expect(part, part).not.toMatch(/https?:|\*|'unsafe-eval'/)
  })
  it('no inline script', () => {
    expect(html).not.toMatch(/<script(?![^>]*\ssrc=)/)
  })
  it('the bundle names no web address it could load', () => {
    const css = readFileSync(join(gui, 'assets/pages/reader/reader.css'), 'utf8')
    expect(css).not.toMatch(/url\(\s*["']?(https?:)?\/\//)
    expect(css).not.toMatch(/@import/)
    expect(css).not.toContain('url()')
  })
})

describe('the shipped canvas loads nothing from the network', () => {
  const dir = join(gui, 'assets/pages/canvas')
  const html = readFileSync(join(dir, 'index.html'), 'utf8')
  const csp = /http-equiv="Content-Security-Policy" content="([^"]+)"/.exec(html)?.[1] ?? ''
  it('has the policy of the plan', () => {
    expect(csp).toBe("default-src 'none'; script-src rapp-app: file:; style-src rapp-app: file: 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'")
  })
  it('no source in it names the web', () => {
    for (const part of csp.split(';')) expect(part, part).not.toMatch(/https?:|\*|'unsafe-eval'/)
  })
  it('no inline script', () => {
    expect(html).not.toMatch(/<script(?![^>]*\ssrc=)/)
  })
  it('its style loads nothing', () => {
    const css = readFileSync(join(dir, 'canvas.css'), 'utf8')
    expect(css).not.toMatch(/url\(/)
    expect(css).not.toMatch(/@import/)
  })
  it('has no fonts of its own', () => {
    expect(existsSync(join(dir, 'fonts'))).toBe(false)
  })
})
