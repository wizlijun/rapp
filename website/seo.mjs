// What search engines and AI assistants read about rapphub.com, all made at build time from the pages themselves:
// the page list, canonical and hreflang links, Open Graph and Twitter tags, JSON-LD, robots.txt, sitemap.xml,
// llms.txt and llms-full.txt, and the changelog page (from releases.json). seo.test.mjs checks the results in dist/.

export const SITE = 'https://rapphub.com';
export const OG_IMAGE = SITE + '/og.png';
export const REPO = 'https://github.com/wizlijun/rapp';

// The comparison and question pages: one English page and its Japanese twin under /ja.
export const GUIDES = [
  '/compare/claude-code-remote-control-vs-rapp',
  '/guides/approve-agent-prompts-from-phone',
  '/guides/coding-agents-on-several-computers',
  '/guides/approve-claude-code-prompts-from-iphone',
  '/guides/opencode-deepseek-on-remote-linux',
  '/guides/reach-agents-away-from-wifi',
];

// Every public page: its file in dist/, its URL path, its language and the URL of the same page in each language.
// The home page and the privacy page switch language with ?lang=; the changelog is English with Chinese after it.
export const PAGES = [
  { file: 'index.html', path: '/', lang: 'en', kind: 'home', alternates: { en: '/', ja: '/?lang=ja', 'zh-Hans': '/?lang=zh' } },
  ...GUIDES.flatMap(path => ['en', 'ja'].map(lang => ({
    file: (lang === 'ja' ? 'ja' + path : path.slice(1)) + '.html',
    path: (lang === 'ja' ? '/ja' : '') + path,
    lang,
    kind: 'article',
    alternates: { en: path, ja: '/ja' + path },
  }))),
  { file: 'privacy.html', path: '/privacy', lang: 'en', kind: 'page', alternates: { en: '/privacy', ja: '/privacy?lang=ja', 'zh-Hans': '/privacy?lang=zh' } },
  { file: 'changelog.html', path: '/changelog', lang: 'en', kind: 'page', alternates: { en: '/changelog' } },
];
// Built and served, but never listed or indexed: a one-time activation link lands here.
export const PRIVATE = ['activate.html'];

// AI crawlers named in robots.txt, each allowed the whole public site.
export const AI_BOTS = ['GPTBot', 'OAI-SearchBot', 'ChatGPT-User', 'ClaudeBot', 'Claude-SearchBot', 'PerplexityBot', 'Google-Extended', 'Applebot-Extended'];

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u{a0}' };
export const decode = s => s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e) =>
  e[0] === '#' ? String.fromCodePoint(e[1].toLowerCase() === 'x' ? parseInt(e.slice(2), 16) : Number(e.slice(1))) : (ENTITIES[e.toLowerCase()] ?? m));
const escapeAttr = s => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
const escapeXml = s => escapeAttr(s).replace(/>/g, '&gt;');
const BLOCK = /^(p|li|ul|ol|br|div|td|th|tr|table|section|details|summary|h[1-6])$/i;
const clean = s => s.replace(/\u{2060}/gu, '').replace(/[\s\u{a0}]+/gu, ' ');

// What a reader sees of a piece of a page, as one line: citation marks ("source 3", "出典 3") left out, tags gone,
// word joiners dropped, spaces collapsed. FAQPage answers are exactly this text of the answer on the page.
export function visibleText(html) {
  return clean(decode(html
    .replace(/<a class="src"[^>]*>[\s\S]*?<\/a>/g, '')
    .replace(/<\/?([a-zA-Z0-9]+)[^>]*>/g, (m, tag) => (BLOCK.test(tag) ? ' ' : ''))))
    .trim();
}

export const pageUrl = path => SITE + path;
export const titleOf = html => decode(/<title>([^<]*)<\/title>/.exec(html)?.[1] ?? '').trim();
export const descriptionOf = html => decode(/<meta name="description" content="([^"]*)">/.exec(html)?.[1] ?? '').trim();
export const h1Of = html => visibleText(/<h1[^>]*>([\s\S]*?)<\/h1>/.exec(html)?.[1] ?? '');
export const asOfDate = html => /class="asof"[^>]*>[^<]*?(\d{4}-\d{2}-\d{2})/.exec(html)?.[1] ?? null;

// The <link> tags every public page carries in its <head>: canonical, one alternate per language, and x-default (English).
export function headLinks(page) {
  return [
    '<link rel="canonical" href="' + pageUrl(page.path) + '">',
    ...Object.entries(page.alternates).map(([lang, path]) => '<link rel="alternate" hreflang="' + lang + '" href="' + pageUrl(path) + '">'),
    '<link rel="alternate" hreflang="x-default" href="' + pageUrl(page.alternates.en) + '">',
  ];
}

// Questions answered right on the page. The home page asks in <details><summary>; the question pages ask in an
// <h2> that ends with a question mark, answered by the paragraphs and lists under it (sections with a table are left
// out: a table does not read as one answer).
export function faqOf(html) {
  const out = [];
  for (const m of html.matchAll(/<details>\s*<summary[^>]*>([\s\S]*?)<\/summary>([\s\S]*?)<\/details>/g)) {
    out.push({ q: visibleText(m[1]), a: visibleText(m[2]) });
  }
  const article = /<article>([\s\S]*?)<\/article>/.exec(html)?.[1];
  if (article) {
    for (const h of article.matchAll(/<h2>([\s\S]*?)<\/h2>/g)) {
      const q = visibleText(h[1]);
      if (!/[?？]$/.test(q)) continue;
      const rest = article.slice(h.index + h[0].length);
      const end = rest.search(/<h2[\s>]|<section[\s>]|<nav[\s>]/);
      const answer = end < 0 ? rest : rest.slice(0, end);
      if (/<table/.test(answer)) continue;
      const a = visibleText(answer);
      if (a) out.push({ q, a });
    }
  }
  return out;
}

// JSON inside <script>: a "<" is written as its escape so the text can never close the tag.
const LT = '\\' + 'u003c';
const ld = data => '<script type="application/ld+json">' + JSON.stringify(data).replace(/</g, LT) + '</script>';
const ORG = { '@type': 'Organization', name: 'rApp', url: SITE + '/' };

export function softwareLd({ description, version }) {
  const app = {
    '@type': 'SoftwareApplication',
    '@id': SITE + '/#app',
    name: 'rApp',
    url: SITE + '/',
    description,
    applicationCategory: 'DeveloperApplication',
    operatingSystem: 'macOS, Windows, Linux, iOS, Android',
    offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD', description: 'Free during the public beta' },
    isAccessibleForFree: true,
    downloadUrl: [SITE + '/#downloads', REPO + '/releases'],
    license: 'https://www.gnu.org/licenses/gpl-3.0.html',
    sameAs: [REPO],
    image: OG_IMAGE,
    publisher: ORG,
  };
  if (version) app.softwareVersion = version;
  const code = {
    '@type': 'SoftwareSourceCode',
    name: 'rApp source code',
    codeRepository: REPO,
    license: 'https://www.gnu.org/licenses/gpl-3.0.html',
    programmingLanguage: ['Rust', 'Dart', 'Swift'],
    targetProduct: { '@id': SITE + '/#app' },
  };
  return { '@context': 'https://schema.org', '@graph': [app, code] };
}

export function faqLd(page, qas) {
  return {
    '@context': 'https://schema.org',
    '@type': 'FAQPage',
    url: pageUrl(page.path),
    inLanguage: page.lang,
    mainEntity: qas.map(({ q, a }) => ({ '@type': 'Question', name: q, acceptedAnswer: { '@type': 'Answer', text: a } })),
  };
}

// Question and comparison pages are articles, not HowTo: Google no longer shows HowTo results, and these pages
// answer several questions rather than walk through one procedure. An article carries the date the facts were
// checked, the language and who wrote it, which is what answer engines quote.
export function articleLd(page, { headline, description, date }) {
  return {
    '@context': 'https://schema.org',
    '@type': 'TechArticle',
    headline,
    description,
    inLanguage: page.lang,
    url: pageUrl(page.path),
    mainEntityOfPage: pageUrl(page.path),
    datePublished: date,
    dateModified: date,
    image: OG_IMAGE,
    author: ORG,
    publisher: ORG,
    about: { '@type': 'SoftwareApplication', name: 'rApp', url: SITE + '/' },
  };
}

// The JSON-LD blocks one page gets.
export function structuredData(page, html, { version } = {}) {
  const blocks = [];
  if (page.kind === 'home') blocks.push(softwareLd({ description: descriptionOf(html), version }));
  if (page.kind === 'article') {
    const date = asOfDate(html);
    if (!date) throw new Error(page.file + ': an article needs its "Information as of" date');
    blocks.push(articleLd(page, { headline: h1Of(html), description: descriptionOf(html), date }));
  }
  const qas = faqOf(html);
  if (qas.length) blocks.push(faqLd(page, qas));
  return blocks;
}

// Adds Open Graph, Twitter and JSON-LD to a public page, after checking that the page has its title, description,
// canonical and hreflang links (those are written in the page itself, so the page reads the same before the build).
export function withMeta(html, page, options = {}) {
  const title = titleOf(html);
  const description = descriptionOf(html);
  if (!title || description.length < 40) throw new Error(page.file + ': needs a <title> and a description of 40+ characters');
  for (const link of headLinks(page)) if (!html.includes(link)) throw new Error(page.file + ': missing ' + link);
  const tags = [
    '<meta property="og:type" content="' + (page.kind === 'article' ? 'article' : 'website') + '">',
    '<meta property="og:site_name" content="rApp">',
    '<meta property="og:title" content="' + escapeAttr(title) + '">',
    '<meta property="og:description" content="' + escapeAttr(description) + '">',
    '<meta property="og:url" content="' + pageUrl(page.path) + '">',
    '<meta property="og:image" content="' + OG_IMAGE + '">',
    '<meta property="og:image:width" content="1200">',
    '<meta property="og:image:height" content="630">',
    '<meta property="og:image:alt" content="rApp: five coding agents on one screen, approved from your phone">',
    '<meta property="og:locale" content="' + (page.lang === 'ja' ? 'ja_JP' : 'en_US') + '">',
    '<meta name="twitter:card" content="summary_large_image">',
    ...structuredData(page, html, options).map(ld),
  ];
  return html.replace('</head>', tags.map(t => '  ' + t + '\n').join('') + '</head>');
}

export function robotsTxt() {
  const rules = ['Allow: /', 'Disallow: /activate'];
  return [
    '# rapphub.com: every public page may be crawled and quoted, by search engines and by AI assistants.',
    '# /activate is a one-time activation link from an email: keep it out of every index.',
    '',
    'User-agent: *',
    ...rules,
    '',
    ...AI_BOTS.flatMap(bot => ['User-agent: ' + bot, ...rules, '']),
    'Sitemap: ' + SITE + '/sitemap.xml',
    '',
  ].join('\n');
}

// One <url> for each public URL, including the ?lang= versions of the home and privacy pages, each listing all of
// its language versions (hreflang needs them to point at each other).
export function sitemapXml(pages, lastmod = {}) {
  const own = new Set(pages.map(p => p.path));
  const entries = [];
  const seen = new Set();
  for (const page of pages) {
    const locs = [page.path, ...Object.values(page.alternates).filter(path => !own.has(path))];
    for (const loc of locs) {
      if (seen.has(loc)) continue;
      seen.add(loc);
      const links = [...Object.entries(page.alternates), ['x-default', page.alternates.en]]
        .map(([lang, path]) => '    <xhtml:link rel="alternate" hreflang="' + lang + '" href="' + escapeXml(pageUrl(path)) + '"/>');
      entries.push(['  <url>', '    <loc>' + escapeXml(pageUrl(loc)) + '</loc>', ...(lastmod[page.path] ? ['    <lastmod>' + lastmod[page.path] + '</lastmod>'] : []), ...links, '  </url>'].join('\n'));
    }
  }
  return '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n' + entries.join('\n') + '\n</urlset>\n';
}

// ---- Markdown of a page's <main>, for llms-full.txt ----
const DROP = /^(svg|script|style|form|button|template|noscript|select|input)$/i;
const absolute = href => (href.startsWith('/') ? SITE + href : href);

export function toMarkdown(html) {
  const main = /<main[^>]*>([\s\S]*?)<\/main>/.exec(html)?.[1] ?? '';
  const tokens = main.match(/<!--[\s\S]*?-->|<\/?[a-zA-Z0-9]+[^>]*>|[^<]+/g) ?? [];
  const sinks = [[]];
  const out = s => sinks[sinks.length - 1].push(s);
  const lists = [];
  const links = [];
  let table = null;
  let row = null;
  for (let i = 0; i < tokens.length; i++) {
    const tok = tokens[i];
    if (tok.startsWith('<!--')) continue;
    const m = /^<(\/?)([a-zA-Z0-9]+)([^>]*)>$/.exec(tok);
    if (!m) { out(clean(decode(tok))); continue; }
    const [, close, rawTag, attrs] = m;
    const tag = rawTag.toLowerCase();
    if (!close && (DROP.test(tag) || /\shidden(\s|=|$)/.test(attrs) || /aria-hidden="true"/.test(attrs) || /class="url"/.test(attrs))) {
      if (/\/$/.test(attrs) || /^(input|br|img)$/.test(tag)) continue;
      let depth = 1;
      while (depth && ++i < tokens.length) {
        const t = /^<(\/?)([a-zA-Z0-9]+)[^>]*?(\/?)>$/.exec(tokens[i]);
        if (t && t[2].toLowerCase() === tag && !t[3]) depth += t[1] ? -1 : 1;
      }
      continue;
    }
    if (/^h[1-6]$/.test(tag) && lists.length) out('**');
    else if (/^h[1-6]$/.test(tag)) out(close ? '\n\n' : '\n\n' + '#'.repeat(Number(tag[1])) + ' ');
    else if (tag === 'summary') out(close ? '\n\n' : '\n\n### ');
    else if (tag === 'p' && lists.length) out(' ');
    else if (/^(p|div|section|article|header|figure|details|nav|aside)$/.test(tag)) out('\n\n');
    else if (tag === 'ul' || tag === 'ol') { if (close) { lists.pop(); out('\n\n'); } else { lists.push({ ordered: tag === 'ol', n: 0 }); out('\n'); } }
    else if (tag === 'li') { if (!close) { const l = lists[lists.length - 1] ?? { ordered: false, n: 0 }; out('\n' + (l.ordered ? ++l.n + '. ' : '- ')); } }
    else if (tag === 'br') out(' ');
    else if (tag === 'code') out('`');
    else if (tag === 'strong' || tag === 'b') out('**');
    else if (tag === 'a') {
      if (!close) { const href = /href="([^"]*)"/.exec(attrs)?.[1] ?? ''; links.push(href); if (href && !href.startsWith('#')) out('['); }
      else { const href = links.pop() ?? ''; if (href && !href.startsWith('#')) out('](' + absolute(decode(href)) + ')'); }
    }
    else if (tag === 'table') { if (!close) table = []; else { out('\n\n' + renderTable(table) + '\n\n'); table = null; } }
    else if (tag === 'tr') { if (!close) row = []; else { table?.push(row); row = null; } }
    else if (tag === 'th' || tag === 'td') {
      if (!close) sinks.push([]);
      else row?.push(sinks.pop().join('').replace(/\s+/g, ' ').trim().replace(/\|/g, '\\|'));
    }
  }
  return sinks[0].join('')
    .split('\n').map(line => line.replace(/[ \t]+/g, ' ').trim()).join('\n')
    .replace(/\[\s+/g, '[').replace(/\s+\]\(/g, '](')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

function renderTable(rows) {
  if (!rows.length) return '';
  const width = Math.max(...rows.map(r => r.length));
  const pad = r => [...r, ...Array(width - r.length).fill('')];
  const line = r => '| ' + pad(r).join(' | ') + ' |';
  return [line(rows[0]), '| ' + Array(width).fill('---').join(' | ') + ' |', ...rows.slice(1).map(line)].join('\n');
}

// llms.txt (llmstxt.org): the name, a one-line summary, the key points, then a link to every page. The summary is
// the home page's description and the points are its "What you get" list, so nothing here is written twice.
export function llmsTxt(built) {
  const home = built.find(b => b.page.kind === 'home');
  const points = [...home.html.matchAll(/<li class="feature"><h3[^>]*>([\s\S]*?)<\/h3><p[^>]*>([\s\S]*?)<\/p><\/li>/g)]
    .map(m => '- ' + visibleText(m[1]) + ': ' + visibleText(m[2]));
  const item = b => '- [' + titleOf(b.html).replace(/ — rApp$/, '') + '](' + pageUrl(b.page.path) + '): ' + descriptionOf(b.html);
  const pick = test => built.filter(test).map(item);
  return [
    '# rApp',
    '',
    '> ' + descriptionOf(home.html),
    '',
    ...points,
    '',
    '## Guides',
    '',
    ...pick(b => b.page.lang === 'en' && b.page.path.startsWith('/guides/')),
    '',
    '## Comparisons',
    '',
    ...pick(b => b.page.lang === 'en' && b.page.path.startsWith('/compare/')),
    '',
    '## Project',
    '',
    '- [Home page and downloads](' + SITE + '/): ' + titleOf(home.html),
    ...pick(b => b.page.path === '/changelog' || b.page.path === '/privacy'),
    '- [Source code on GitHub](' + REPO + '): GPL-3.0',
    '- [Full text of every page](' + SITE + '/llms-full.txt): these pages as Markdown, English first, then Japanese',
    '',
    '## Optional',
    '',
    ...pick(b => b.page.lang === 'ja'),
    '',
  ].join('\n');
}

export function llmsFullTxt(built) {
  const order = [...built.filter(b => b.page.lang === 'en'), ...built.filter(b => b.page.lang !== 'en')];
  return order.map(b => [
    '# ' + titleOf(b.html),
    '',
    'URL: ' + pageUrl(b.page.path),
    'Language: ' + b.page.lang,
    '',
    toMarkdown(b.html),
  ].join('\n')).join('\n\n---\n\n') + '\n';
}

// ---- The changelog page, from releases.json ----
const langOf = text => (/[\u{3040}-\u{30ff}]/u.test(text) ? 'ja' : /[\u{4e00}-\u{9fff}]/u.test(text) ? 'zh-Hans' : 'en');
const escapeHtml = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

// Release notes are a title line and "- " points, English first and Chinese after. The snapshot in releases.json
// keeps no notes today; then a release shows its date and a link to its notes on GitHub only.
function notesHtml(body) {
  const blocks = String(body ?? '').replace(/\r/g, '').split(/\n\s*\n/).map(b => b.trim()).filter(Boolean);
  const english = blocks.filter(b => langOf(b) === 'en');
  return [...english, ...blocks.filter(b => !english.includes(b))].map(block => {
    const lines = block.split('\n').map(l => l.trim()).filter(Boolean);
    const lang = langOf(block);
    const head = lines[0].startsWith('- ') ? [] : [lines.shift()];
    return '<div class="notes" lang="' + lang + '">' +
      head.map(h => '<h3>' + escapeHtml(h) + '</h3>').join('') +
      (lines.length ? '<ul>' + lines.map(l => '<li>' + escapeHtml(l.replace(/^- /, '')) + '</li>').join('') + '</ul>' : '') +
      '</div>';
  }).join('\n          ');
}

export function latestReleases(releases, count = 20) {
  return releases.filter(r => !r.draft && !r.prerelease && /^v\d+\.\d+\.\d+$/.test(r.tag_name))
    .sort((a, b) => b.published_at.localeCompare(a.published_at)).slice(0, count);
}

export function changelogHtml(releases, count = 20) {
  const list = latestReleases(releases, count);
  const page = PAGES.find(p => p.path === '/changelog');
  const entries = list.map(r => {
    const version = r.tag_name.slice(1);
    const day = r.published_at.slice(0, 10);
    const notes = notesHtml(r.body);
    return [
      '        <section class="release" id="' + r.tag_name + '" aria-labelledby="' + r.tag_name + '-title">',
      '          <h2 id="' + r.tag_name + '-title">rApp ' + version + '</h2>',
      '          <p class="asof"><time datetime="' + day + '">' + day + '</time> · <a href="' + escapeAttr(r.html_url) + '">Downloads and notes on GitHub ↗</a></p>',
      ...(notes ? ['          ' + notes] : []),
      '        </section>',
    ].join('\n');
  });
  return [
    '<!doctype html>',
    '<html lang="en" data-theme="avatar">',
    '<head>',
    '  <meta charset="utf-8">',
    '  <meta name="viewport" content="width=device-width, initial-scale=1">',
    '  <meta name="theme-color" content="#0c1418">',
    '  <title>rApp changelog: the last ' + count + ' releases</title>',
    '  <meta name="description" content="What is new in each of the last ' + count + ' rApp releases, newest first, with a link to each release’s downloads and full notes on GitHub.">',
    ...headLinks(page).map(l => '  ' + l),
    '  <link rel="stylesheet" href="/style.css">',
    '  <link rel="stylesheet" href="/compare.css">',
    '</head>',
    '<body>',
    '  <div class="shell">',
    '    <header>',
    '      <a class="wordmark" href="/" aria-label="rApp home"><span class="brand-mark" aria-hidden="true">r</span>rApp<span class="cursor" aria-hidden="true">_</span></a>',
    '    </header>',
    '    <main class="doc">',
    '      <article>',
    '        <h1>Changelog</h1>',
    '        <p class="lead">The last ' + count + ' releases, newest first. Each one links to its downloads and full notes on GitHub.</p>',
    '        <p class="lead" lang="zh-Hans">最近 ' + count + ' 个版本，新的在前。每个版本都链到 GitHub 上的下载和完整说明。</p>',
    ...entries,
    '        <p><a href="' + REPO + '/releases">All releases on GitHub ↗</a></p>',
    '      </article>',
    '    </main>',
    '    <footer><span>rapphub.com</span><div class="footer-links"><a href="/">rApp home</a><a href="' + REPO + '">GitHub ↗</a><a href="/privacy.html">Privacy ↗</a><span>GPL-3.0</span></div></footer>',
    '  </div>',
    '</body>',
    '</html>',
    '',
  ].join('\n');
}
