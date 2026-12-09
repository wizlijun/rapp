import { describe, expect, it } from 'vitest'
import { joinSoftBreaks, renderMarkdown, renderText, sanitize, splitFrontmatter } from '../src/render'

function dom(html: string) {
  const div = document.createElement('div')
  div.innerHTML = html
  return div
}

describe('renderMarkdown cleans what the document wrote', () => {
  it.each([
    ['<script>alert(1)</script>', /<script|alert\(1\)<\/script/],
    ['<img src=x onerror=alert(1)>', /onerror/],
    ['<a href="javascript:alert(1)">x</a>', /javascript:/],
    ['<iframe src="https://e.test"></iframe>', /iframe|e\.test/],
    ['<div style="background:url(https://e.test/x)">x</div>', /e\.test/],
    ['<svg><image href="https://e.test/a"/></svg>', /e\.test/],
    ['<link rel=stylesheet href="https://e.test/a.css">', /e\.test|<link/],
    ['<img srcset="https://e.test/a.png 2x" src="a.png">', /e\.test/],
    ['<video poster="https://e.test/p.png"></video>', /e\.test|<video/],
    ['<form action="https://e.test"><button>x</button></form>', /e\.test|<form/],
    ['<meta http-equiv="refresh" content="0;url=https://e.test">', /e\.test|<meta/],
    ['<base href="https://e.test/">', /e\.test|<base/],
  ])('%s', (md, bad) => {
    expect(renderMarkdown(md)).not.toMatch(bad)
  })
  it('keeps plain raw HTML that is harmless', () => {
    expect(renderMarkdown('<kbd>Ctrl</kbd>')).toContain('<kbd>Ctrl</kbd>')
  })
})

describe('renderMarkdown draws what note.md draws', () => {
  it('math', () => expect(dom(renderMarkdown('$E=mc^2$')).querySelector('.katex')).not.toBeNull())
  it('highlighted code', () => expect(renderMarkdown('```rust\nfn main() {}\n```')).toContain('hljs-keyword'))
  it('a table', () => expect(dom(renderMarkdown('| a | b |\n| - | - |\n| 1 | 2 |')).querySelector('table')).not.toBeNull())
  it('a task list, with no input in the page', () => {
    const d = dom(renderMarkdown('- [x] done\n- [ ] todo'))
    expect([...d.querySelectorAll('[role=checkbox]')].map(b => b.getAttribute('aria-checked'))).toEqual(['true', 'false'])
    expect(d.querySelector('input')).toBeNull()
  })
  it('footnotes', () => {
    const d = dom(renderMarkdown('正文[^1]\n\n[^1]: 注释'))
    expect(d.querySelector('section.footnotes li')?.textContent).toContain('注释')
    expect(d.querySelector('sup a')?.getAttribute('href')).toBe('#footnote-1')
  })
  it('mermaid stays its source, for pele', () => {
    const d = dom(renderMarkdown('```mermaid\nflowchart LR\n A[开始] --> B\n```'))
    const pre = d.querySelector('pre.diagram-src')
    expect(pre?.textContent).toBe('flowchart LR\n A[开始] --> B')
    expect(pre?.querySelector('span')).toBeNull()
  })
  it('highlight marks of note.md', () => expect(renderMarkdown('a ==b== c')).toContain('<mark>b</mark>'))
})

describe('renderText', () => {
  it('colours by the extension and reads no Markdown', () => {
    const html = renderText('# x\nfn main() {}', 'rs')
    expect(html).toContain('hljs-keyword')
    expect(dom(html).textContent).toContain('# x')
    expect(dom(html).querySelector('h1')).toBeNull()
  })
  it('an unknown extension is plain', () => {
    expect(dom(renderText('<b>x</b>', 'zzz')).textContent).toBe('<b>x</b>')
  })
  it('a big text is not coloured', () => {
    const big = 'fn x() {}\n'.repeat(30_000)
    expect(renderText(big, 'rs')).not.toContain('hljs-keyword')
  })
})

describe('splitFrontmatter', () => {
  it('takes the YAML at the top', () => {
    expect(splitFrontmatter('---\na: 1\n---\n# T')).toEqual({ yaml: 'a: 1', body: '# T' })
  })
  it('a document without a closing line has none', () => {
    expect(splitFrontmatter('---\na: 1\n# T')).toEqual({ yaml: null, body: '---\na: 1\n# T' })
  })
  it('one that does not start the document is none', () => {
    expect(splitFrontmatter('x\n---\na: 1\n---\n').yaml).toBeNull()
  })
})

describe('joinSoftBreaks', () => {
  function joined(html: string) {
    const d = dom(html)
    joinSoftBreaks(d)
    return d.innerHTML
  }
  it('no blank between two Chinese lines', () => expect(joined('<p>中文\n中文</p>')).toBe('<p>中文中文</p>'))
  it('a blank between English lines', () => expect(joined('<p>a\nb</p>')).toBe('<p>a b</p>'))
  it('a blank between Chinese and English', () => expect(joined('<p>中文\nabc</p>')).toBe('<p>中文 abc</p>'))
  it('full-width punctuation counts as Chinese', () => expect(joined('<p>好，\n走</p>')).toBe('<p>好，走</p>'))
  it('code keeps its lines', () => expect(joined('<pre><code>中\n文</code></pre>')).toBe('<pre><code>中\n文</code></pre>'))
  it('across elements', () => expect(joined('<p><b>中</b>\n文</p>')).toBe('<p><b>中</b>文</p>'))
})

describe('sanitize', () => {
  it('keeps the inline style KaTeX needs', () => {
    expect(sanitize('<span style="height:1em">x</span>')).toContain('style="height:1em"')
  })
  it('drops a style that loads something', () => {
    expect(sanitize('<span style="background:image-set(\'a.png\' 1x)">x</span>')).not.toContain('a.png')
  })
})
