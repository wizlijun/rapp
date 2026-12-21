// 来自 note.md（~/git/note.md，提交 060974be8）src/lib/plugins/host-render-html.ts，Apache-2.0。
// 搬了 marked + KaTeX + highlight.js 的管线和 note.md 的三个行内扩展（^^、==、CriticMarkup 批注）；
// 去掉了 note.md 专用的 blockCitationExtension、toDisplayMarkdown，以及把图片转成 data: 的部分（阅读页只认副本目录里的图）。
// rApp 加的：脚注（marked-footnote）、mermaid 留给 pele、整段输出过 DOMPurify、frontmatter 和段内折行的处理。
import DOMPurify, { type DOMPurify as Purifier } from 'dompurify'
import hljs from 'highlight.js/lib/common'
import dart from 'highlight.js/lib/languages/dart'
import dockerfile from 'highlight.js/lib/languages/dockerfile'
import nginx from 'highlight.js/lib/languages/nginx'
import powershell from 'highlight.js/lib/languages/powershell'
import protobuf from 'highlight.js/lib/languages/protobuf'
import { Marked, type Tokens, type TokenizerAndRendererExtension } from 'marked'
import markedFootnote from 'marked-footnote'
import { markedHighlight } from 'marked-highlight'
import markedKatex from 'marked-katex-extension'

// highlight.js 的「常用」一组，再加 rApp 用户常见的几种（§13：包体）。
for (const [name, lang] of Object.entries({ dart, dockerfile, nginx, powershell, protobuf })) hljs.registerLanguage(name, lang)

export function htmlEscape(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

const highlightCaretExtension: TokenizerAndRendererExtension = {
  name: 'highlightCaret',
  level: 'inline',
  start(src: string) { return src.indexOf('^^') },
  tokenizer(src: string) {
    const m = /^\^\^([^^]+)\^\^/.exec(src)
    if (!m) return undefined
    return { type: 'highlightCaret', raw: m[0], text: m[1] } as any
  },
  renderer(token: any) {
    return `<mark>${htmlEscape(String(token.text))}</mark>`
  },
}

const highlightEqExtension: TokenizerAndRendererExtension = {
  name: 'highlightEq',
  level: 'inline',
  start(src: string) { return src.indexOf('==') },
  tokenizer(src: string) {
    const m = /^==([^=\n]+)==/.exec(src)
    if (!m) return undefined
    return { type: 'highlightEq', raw: m[0], text: m[1] } as any
  },
  renderer(token: any) {
    return `<mark>${htmlEscape(String(token.text))}</mark>`
  },
}

// CriticMarkup annotations: {==text==}{>>note<<} and standalone {>>note<<}.
// Must win over highlightEq: its start() points at the `{`, which precedes
// the inner `==`, so the lexer tries this extension first.
const criticAnnotationExtension: TokenizerAndRendererExtension = {
  name: 'criticAnnotation',
  level: 'inline',
  start(src: string) {
    const a = src.indexOf('{==')
    const b = src.indexOf('{>>')
    if (a < 0) return b
    if (b < 0) return a
    return Math.min(a, b)
  },
  tokenizer(src: string) {
    let m = /^\{==([^\n]+?)==\}\{>>([^\n]*?)<<\}/.exec(src)
    if (m) {
      const token = { type: 'criticAnnotation', raw: m[0], note: m[2], tokens: [] } as any
      this.lexer.inline(m[1], token.tokens)
      return token
    }
    m = /^\{>>([^\n]*?)<<\}/.exec(src)
    if (m) return { type: 'criticAnnotation', raw: m[0], note: m[1], tokens: [] } as any
    return undefined
  },
  renderer(token: any) {
    const note = String(token.note)
    // 批注含半角/全角问号 = 向 agent 提问,徽标用 ⁇(U+2047),与编辑器一致
    // (isQuestionText 约定,spec 2026-07-27-annotation-qa-loop)。
    const glyph = /[?？]/.test(note) ? '⁇' : '※'
    const badge = `<sup class="crit-badge" title="${htmlEscape(note)}">${glyph}</sup>`
    if (!token.tokens?.length) return badge
    return `<mark class="crit-anno">${this.parser.parseInline(token.tokens)}</mark>${badge}`
  },
}

/** 超过这么多字的纯文本不上色：上色要的时间和内存跟着长度涨。 */
export const MAX_COLOURED = 256 * 1024

function highlight(code: string, lang: string): string {
  const language = lang && hljs.getLanguage(lang) ? lang : 'plaintext'
  return hljs.highlight(code, { language }).value
}

/** mermaid 的源码，原样留着，阅读页再交给 pele。任务列表的勾不用 input：页面里不放能填的东西。 */
const diagramRenderer = {
  checkbox({ checked }: Tokens.Checkbox): string {
    return `<span class="task" role="checkbox" aria-checked="${checked}" aria-disabled="true"></span> `
  },
  code(token: Tokens.Code): string | false {
    if (token.lang?.trim().split(/\s+/)[0]?.toLowerCase() !== 'mermaid') return false
    return `<pre class="diagram-src"><code>${htmlEscape(token.text)}</code></pre>\n`
  },
}

/** [breaks]：每一行都留着（卡片，和 md_blocks.dart 的 parseCard 一样）。 */
export function createMarked(breaks = false): Marked {
  const parser = new Marked(
    // 平常软换行不变成 <br>：段内折行由 joinSoftBreaks 处理，和 md_blocks.dart 一样。
    { gfm: true, breaks },
    markedHighlight({
      langPrefix: 'hljs language-',
      highlight(code: string, lang: string): string {
        return lang.toLowerCase() === 'mermaid' ? code : highlight(code, lang)
      },
    }),
    markedKatex({ throwOnError: false }),
    markedFootnote({ description: '脚注', backRefLabel: '回到引用 {0}' }),
  )
  parser.use({ extensions: [criticAnnotationExtension, highlightCaretExtension, highlightEqExtension] })
  parser.use({ renderer: diagramRenderer })
  // Markdown 自己的标题做个记号：大纲按 headings.ts 的序号找它们，HTML 写的标题不算数。
  parser.use({
    renderer: {
      heading({ tokens, depth }: Tokens.Heading): string {
        return `<h${depth} data-md="">${this.parser.parseInline(tokens)}</h${depth}>\n`
      },
    },
  })
  return parser
}

// ---- 清洗 -------------------------------------------------------------------

const FORBID_TAGS = [
  'script', 'style', 'iframe', 'frame', 'frameset', 'object', 'embed', 'applet', 'form', 'link', 'meta', 'base', 'video',
  'audio', 'source', 'track', 'picture', 'input', 'button', 'textarea', 'select', 'option', 'image', 'feImage', 'portal',
  'noscript', 'template', 'foreignObject', 'animate', 'animateMotion', 'animateTransform', 'set',
]
const FORBID_ATTR = ['srcset', 'background', 'poster', 'action', 'formaction', 'ping', 'lowsrc', 'dynsrc', 'longdesc', 'manifest']

/**
 * 样式里能取东西的写法，和能盖到页面别处的写法（一个透明的整屏链接会把「生成卡片」的点按变成打开它的网址）。
 * KaTeX 要用行内样式，所以样式不能一律去掉；它的定位靠 class。
 */
const LOADS = /url\s*\(|image-set|image\s*\(|@import|expression\s*\(|\\|position|z-index|inset/i

let purifier: Purifier | null = null

/** 一个单独的 DOMPurify：钩子不碰 pele-renderer 用的那一个。 */
function purify(): Purifier {
  if (purifier) return purifier
  const p = DOMPurify(window)
  p.addHook('uponSanitizeAttribute', (node, data) => {
    const name = data.attrName.toLowerCase()
    if (name === 'style' && LOADS.test(data.attrValue)) data.keepAttr = false
    // 只有链接的 href 留着；别的元素上的 href（SVG 的 use 之类）只能指向本页。
    if ((name === 'href' || name === 'xlink:href') && node.nodeName.toLowerCase() !== 'a' && !data.attrValue.startsWith('#')) {
      data.keepAttr = false
    }
  })
  return (purifier = p)
}

/** 文档的内容不可信：marked 的整段输出都过一遍。 */
export function sanitize(html: string): string {
  // 文档里的 id 都加上 user-content- 前缀，碰不到页面自己的元素。
  return purify().sanitize(html, { FORBID_TAGS, FORBID_ATTR, SANITIZE_NAMED_PROPS: true }) as string
}

// ---- 入口 -------------------------------------------------------------------

let shared: Marked | null = null

/** Markdown 变成清洗过的 HTML 片段。 */
export function renderMarkdown(md: string): string {
  shared ??= createMarked()
  return sanitize(shared.parse(md, { async: false }) as string)
}

/** 纯文本和代码：不解析 Markdown，按后缀上色。 */
export function renderText(text: string, ext: string): string {
  const lang = text.length <= MAX_COLOURED && hljs.getLanguage(ext) ? ext : null
  const body = lang ? hljs.highlight(text, { language: lang }).value : htmlEscape(text)
  return `<pre class="plain"><code class="hljs">${body}</code></pre>`
}

/** 开头的 YAML。第一行是 `---`，并且后面有一行 `---` 或 `...` 收尾，才算。 */
export function splitFrontmatter(md: string): { yaml: string | null; body: string } {
  const lines = md.split('\n')
  if (!/^---[ \t]*$/.test(lines[0] ?? '')) return { yaml: null, body: md }
  const end = lines.findIndex((line, i) => i > 0 && /^(?:---|\.\.\.)[ \t]*$/.test(line))
  if (end < 0) return { yaml: null, body: md }
  return { yaml: lines.slice(1, end).join('\n'), body: lines.slice(end + 1).join('\n') }
}

/** 和 md_blocks.dart 的 `_chinese` 一样。 */
const CHINESE = /[\u{2E80}-\u{9FFF}\u{F900}-\u{FAFF}\u{FF00}-\u{FF60}]/u
const KEEPS_LINES = 'pre, code, svg, math, .katex, script, style, textarea'

/** [root] 里 joinSoftBreaks 会看的文字，按先后。 */
export function softTexts(root: Element): Text[] {
  const texts: Text[] = []
  const walker = root.ownerDocument.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (!n.parentElement?.closest(KEEPS_LINES)) texts.push(n as Text)
  }
  return texts
}

/** [text] 里的折行收掉以后的样子；[before]、[after] 是它前后紧挨着的那个字，没有就是空的。 */
export function joinLines(text: string, before: string, after: string): string {
  return text.replace(/[ \t]*\n[ \t]*/g, (match, at: number) => {
    const left = at > 0 ? text[at - 1] : before
    const right = at + match.length < text.length ? text[at + match.length] : after
    return CHINESE.test(left) && CHINESE.test(right) ? '' : ' '
  })
}

/**
 * 段内的折行：两边都是中文就什么都不留，否则留一个空格，和 md_blocks.dart 一样。
 * 折行前后的字可能在相邻的元素里（`**中**\n文`），所以按文字的先后看。
 */
export function joinSoftBreaks(root: Element, texts = softTexts(root)): void {
  texts.forEach((node, i) => {
    if (node.data.includes('\n')) {
      node.data = joinLines(node.data, texts[i - 1]?.data.slice(-1) ?? '', texts[i + 1]?.data[0] ?? '')
    }
  })
}
