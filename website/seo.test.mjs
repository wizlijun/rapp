import test from 'node:test';
import assert from 'node:assert/strict';
import { cp, mkdtemp, readFile, readdir, rm, access } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { PAGES, PRIVATE, AI_BOTS, SITE, latestReleases, changelogHtml } from './seo.mjs';
import { COPY } from './copy.mjs';
import { TESTFLIGHT } from './releases.mjs';

// What search engines and AI assistants read (seo.mjs), checked in a fresh build: robots.txt, sitemap.xml,
// llms.txt / llms-full.txt, JSON-LD, the head tags of every public page, the changelog, and what may not be on
// the pages at launch (the public relay request, TestFlight spot counts).
const here = fileURLToPath(new URL('./', import.meta.url));
let dir;
test.before(async () => {
  dir = await mkdtemp(join(tmpdir(), 'rapp-seo-'));
  await cp(here, dir, { recursive: true, filter: src => !/[\\/](dist|node_modules|\.cloudflare|\.wrangler)$/.test(src) });
  execFileSync(process.execPath, ['build.mjs'], { cwd: dir, env: { ...process.env, PLAUSIBLE_DOMAIN: '' }, stdio: 'pipe' });
});
test.after(() => rm(dir, { recursive: true, force: true }));
const dist = path => readFile(join(dir, 'dist', path), 'utf8');

// Written here on its own, not taken from seo.mjs, so the FAQ check does not just repeat the build.
const ENT = { amp: '&', lt: '<', gt: '>', quot: '"', nbsp: ' ' };
const decode = s => s.replace(/&(#\d+|[a-z]+);/g, (m, e) => (e[0] === '#' ? String.fromCodePoint(Number(e.slice(1))) : ENT[e] ?? m));
const BLOCKS = 'p|li|ul|ol|br|div|td|th|tr|table|section|details|summary|h[1-6]';
const shown = html => decode(html
  .replace(/<a class="src"[^>]*>[\s\S]*?<\/a>/g, '')
  .replace(new RegExp('</?(' + BLOCKS + ')(\\s[^>]*)?>', 'gi'), ' ')
  .replace(/<[^>]+>/g, ''))
  .split(String.fromCharCode(0x2060)).join('')
  .replace(/\s+/g, ' ').trim();
const jsonLd = html => [...html.matchAll(/<script type="application\/ld\+json">([^<]*)<\/script>/g)].map(m => JSON.parse(m[1]));

async function htmlFiles(base, sub = '') {
  const out = [];
  for (const entry of await readdir(join(base, sub), { withFileTypes: true })) {
    const path = join(sub, entry.name);
    if (entry.isDirectory()) out.push(...await htmlFiles(base, path));
    else if (entry.name.endsWith('.html')) out.push(path);
  }
  return out;
}
const urlOf = file => SITE + (file === 'index.html' ? '/' : '/' + file.replace(/\.html$/, ''));

test('robots.txt: the whole site is open, the named AI crawlers too; /activate is closed; the sitemap is named', async () => {
  const robots = await dist('robots.txt');
  const groups = robots.split(/\n\s*\n/).filter(g => /User-agent:/.test(g));
  const agents = groups.map(g => /User-agent: (\S+)/.exec(g)[1]);
  assert.deepEqual(agents, ['*', ...AI_BOTS]);
  for (const bot of ['GPTBot', 'OAI-SearchBot', 'ChatGPT-User', 'ClaudeBot', 'Claude-SearchBot', 'PerplexityBot', 'Google-Extended', 'Applebot-Extended']) assert.ok(agents.includes(bot), bot);
  for (const g of groups) {
    assert.match(g, /^Allow: \/$/m, g);
    assert.match(g, /^Disallow: \/activate$/m, g);
    assert.doesNotMatch(g, /^Disallow: \/$/m, g);
  }
  assert.match(robots, /^Sitemap: https:\/\/rapphub\.com\/sitemap\.xml$/m);
});

test('sitemap.xml: every public page in dist is listed, with hreflang that points both ways; activate is not', async () => {
  const xml = await dist('sitemap.xml');
  const locs = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map(m => decode(m[1]));
  const files = (await htmlFiles(join(dir, 'dist'))).map(f => relative('.', f).split('\\').join('/'));
  const publicFiles = files.filter(f => !PRIVATE.includes(f));
  assert.ok(publicFiles.length >= 15, publicFiles.join(' '));
  for (const f of publicFiles) assert.ok(locs.includes(urlOf(f)), f + ' is in the sitemap');
  assert.doesNotMatch(xml, /activate/);
  assert.equal(new Set(locs).size, locs.length, 'no URL twice');
  for (const entry of xml.split('<url>').slice(1)) {
    const loc = decode(/<loc>([^<]+)/.exec(entry)[1]);
    const links = [...entry.matchAll(/hreflang="([^"]+)" href="([^"]+)"/g)].map(m => [m[1], decode(m[2])]);
    assert.ok(links.some(([, href]) => href === loc), loc + ' lists itself');
    assert.ok(links.some(([lang]) => lang === 'x-default'), loc + ' has x-default');
    for (const [, href] of links) assert.ok(locs.includes(href), loc + ' → ' + href + ' is listed too');
  }
});

test('llms.txt and llms-full.txt: made by the build from the pages, with every public page', async () => {
  const llms = await dist('llms.txt');
  const full = await dist('llms-full.txt');
  const home = await dist('index.html');
  const description = decode(/<meta name="description" content="([^"]*)">/.exec(home)[1]);
  assert.match(llms, /^# rApp\n\n> /);
  assert.ok(llms.includes('> ' + description), 'the summary is the home page description');
  for (const m of home.matchAll(/<li class="feature"><h3[^>]*>([^<]*)<\/h3>/g)) assert.ok(llms.includes('- ' + m[1] + ': '), m[1]);
  for (const page of PAGES) {
    assert.ok(llms.includes('](' + SITE + page.path + ')'), 'llms.txt links ' + page.path);
    assert.ok(full.includes('\nURL: ' + SITE + page.path + '\n'), 'llms-full.txt has ' + page.path);
  }
  assert.ok(full.indexOf('Language: ja') > full.lastIndexOf('Language: en'), 'English first, then Japanese');
  assert.doesNotMatch(full, /<(p|div|li|a|svg|script)[\s>]/, 'Markdown, not HTML');
  // The privacy policy still describes the trial requests (its wording is a policy change of its own); no other page offers them.
  for (const section of full.split('\n\n---\n\n').filter(s => !s.includes('\nURL: ' + SITE + '/privacy\n'))) {
    assert.doesNotMatch(section, /Request access|public relay|公開中継|公共中继/i, 'nothing from the hidden relay request: ' + section.slice(0, 80));
  }
});

test('JSON-LD: every block parses; the home page is a free SoftwareApplication with its source code; articles carry their date', async () => {
  for (const page of PAGES) {
    const html = await dist(page.file);
    const blocks = jsonLd(html);
    if (page.kind === 'home') {
      const graph = blocks.find(b => b['@graph'])['@graph'];
      const app = graph.find(n => n['@type'] === 'SoftwareApplication');
      assert.equal(app.name, 'rApp');
      assert.equal(app.offers.price, '0');
      for (const os of ['macOS', 'Windows', 'Linux', 'iOS', 'Android']) assert.ok(app.operatingSystem.includes(os), os);
      assert.ok(app.downloadUrl.includes('https://github.com/wizlijun/rapp/releases'));
      assert.equal(graph.find(n => n['@type'] === 'SoftwareSourceCode').codeRepository, 'https://github.com/wizlijun/rapp');
    }
    if (page.kind === 'article') {
      const article = blocks.find(b => b['@type'] === 'TechArticle');
      assert.ok(article, page.file + ' has an article');
      assert.equal(article.url, SITE + page.path);
      assert.equal(article.inLanguage, page.lang);
      assert.match(html, new RegExp('class="asof">[^<]*' + article.dateModified), page.file + ' date as on the page');
    }
    for (const b of blocks) assert.equal(b['@context'], 'https://schema.org', page.file);
  }
});

test('JSON-LD: FAQPage questions and answers are word for word what the page shows', async () => {
  let checked = 0;
  for (const page of PAGES) {
    const html = await dist(page.file);
    const faq = jsonLd(html).find(b => b['@type'] === 'FAQPage');
    const onPage = [];
    for (const m of html.matchAll(/<details>\s*<summary[^>]*>([\s\S]*?)<\/summary>([\s\S]*?)<\/details>/g)) onPage.push([shown(m[1]), shown(m[2])]);
    const article = /<article>([\s\S]*?)<\/article>/.exec(html)?.[1] ?? '';
    const parts = article.split(/(?=<h2[\s>]|<section[\s>]|<nav[\s>])/);
    for (const part of parts) {
      const h = /^<h2>([\s\S]*?)<\/h2>([\s\S]*)$/.exec(part);
      if (h && /[?？]$/.test(shown(h[1])) && !/<table/.test(h[2])) onPage.push([shown(h[1]), shown(h[2])]);
    }
    if (!onPage.length) { assert.equal(faq, undefined, page.file + ' has no questions, so no FAQPage'); continue; }
    assert.ok(faq, page.file + ' has a FAQPage');
    assert.deepEqual(faq.mainEntity.map(q => [q.name, q.acceptedAnswer.text]), onPage, page.file);
    checked += onPage.length;
  }
  assert.ok(checked >= 60, checked + ' questions checked');
});

test('head: every public page has description, canonical, hreflang, Open Graph and a Twitter card', async () => {
  for (const page of PAGES) {
    const html = await dist(page.file);
    const head = /<head>([\s\S]*?)<\/head>/.exec(html)[1];
    const meta = (attr, name) => new RegExp('<meta ' + attr + '="' + name + '" content="([^"]+)">').exec(head)?.[1];
    assert.ok((meta('name', 'description') ?? '').length >= 40, page.file + ' description');
    assert.ok(head.includes('<link rel="canonical" href="' + SITE + page.path + '">'), page.file + ' canonical');
    for (const [lang, path] of Object.entries(page.alternates)) assert.ok(head.includes('<link rel="alternate" hreflang="' + lang + '" href="' + SITE + path + '">'), page.file + ' hreflang ' + lang);
    assert.ok(head.includes('<link rel="alternate" hreflang="x-default" href="' + SITE + page.alternates.en + '">'), page.file + ' x-default');
    assert.equal(decode(meta('property', 'og:title')), decode(/<title>([^<]*)<\/title>/.exec(head)[1]), page.file + ' og:title');
    assert.equal(meta('property', 'og:description'), meta('name', 'description'), page.file + ' og:description');
    assert.equal(meta('property', 'og:url'), SITE + page.path, page.file + ' og:url');
    assert.equal(meta('property', 'og:image'), SITE + '/og.png', page.file + ' og:image');
    assert.equal(meta('name', 'twitter:card'), 'summary_large_image', page.file + ' twitter:card');
  }
  // The pages that have Japanese: en, ja and x-default.
  for (const page of PAGES.filter(p => p.alternates.ja)) assert.ok(page.alternates.en && page.alternates.ja, page.file);
  const activate = await dist('activate.html');
  assert.match(activate, /<meta name="robots" content="noindex">/);
  assert.doesNotMatch(activate, /og:|ld\+json/);
});

test('og.png: the card is in dist and is 1200 × 630', async () => {
  const png = await readFile(join(dir, 'dist', 'og.png'));
  assert.equal(png.subarray(1, 4).toString('latin1'), 'PNG');
  assert.deepEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [1200, 630]);
});

test('changelog: the last 20 releases from releases.json, newest first; notes.en first, then notes.zh', async () => {
  const html = await dist('changelog.html');
  const releases = JSON.parse(await readFile(join(here, 'releases.json'), 'utf8'));
  const latest = latestReleases(releases, 20);
  const sections = [...html.matchAll(/<section class="release" id="(v[\d.]+)"[\s\S]*?<\/section>/g)];
  assert.deepEqual(sections.map(m => m[1]), latest.map(r => r.tag_name));
  assert.equal(sections.length, 20);
  for (const [i, r] of latest.entries()) {
    const s = sections[i][0];
    const en = s.indexOf('<div class="notes" lang="en">');
    const zh = s.indexOf('<div class="notes" lang="zh-Hans">');
    assert.equal(en >= 0, Boolean(r.notes?.en?.trim()), r.tag_name + ' English notes when there are some');
    assert.equal(zh >= 0, Boolean(r.notes?.zh?.trim()), r.tag_name + ' Chinese notes when there are some');
    if (en >= 0 && zh >= 0) assert.ok(en < zh, r.tag_name + ' English first');
    if (r.notes?.en?.trim()) assert.ok(s.includes('<h3>' + r.notes.en.split('\n')[0].replace(/&/g, '&amp;').replace(/</g, '&lt;') + '</h3>'), r.tag_name + ' English title');
  }
  assert.ok(latest.some(r => r.notes?.en && r.notes?.zh), 'at least one release has both (0.15.248)');
  assert.ok(html.indexOf('English first, then Chinese') < html.indexOf('先英文，后中文'), 'the page says so, English first');
});

test('changelog: both languages, Chinese only, or nothing but the version and the date', () => {
  const at = '2026-12-01T00:00:00Z';
  const page = changelogHtml([
    { tag_name: 'v9.0.3', published_at: '2026-12-03T00:00:00Z', html_url: 'https://example.com/3', notes: { en: 'Title\n- One <b>\n- Two', zh: '标题\n- 一' } },
    { tag_name: 'v9.0.2', published_at: '2026-12-02T00:00:00Z', html_url: 'https://example.com/2', notes: { en: '', zh: '只有中文\n- 一条' } },
    { tag_name: 'v9.0.1', published_at: at, html_url: 'https://example.com/1', notes: { en: '', zh: '' } },
    { tag_name: 'v9.0.0', published_at: '2026-11-30T00:00:00Z', html_url: 'https://example.com/0' },
  ]);
  const section = tag => new RegExp('<section class="release" id="' + tag.replace(/\./g, '\\.') + '"[\\s\\S]*?</section>').exec(page)[0];
  const both = section('v9.0.3');
  assert.ok(both.indexOf('lang="en"><h3>Title</h3><ul><li>One &lt;b&gt;</li><li>Two</li></ul>') < both.indexOf('lang="zh-Hans"><h3>标题</h3><ul><li>一</li></ul>'));
  const zhOnly = section('v9.0.2');
  assert.doesNotMatch(zhOnly, /lang="en"/);
  assert.match(zhOnly, /lang="zh-Hans"><h3>只有中文<\/h3><ul><li>一条<\/li><\/ul>/);
  for (const tag of ['v9.0.1', 'v9.0.0']) {
    const bare = section(tag);
    assert.doesNotMatch(bare, /class="notes"|<a /, tag + ' has only the version and the date');
    assert.match(bare, /<h2[^>]*>rApp 9\.0\.[01]<\/h2>/);
    assert.match(bare, /<time datetime="\d{4}-\d{2}-\d{2}">/);
  }
});

test('launch: the public relay request is hidden on the home page, and no page offers it', async () => {
  const home = await dist('index.html');
  assert.match(/<section class="trial"[^>]*>/.exec(home)[0], /\shidden[\s>]/, 'request form hidden');
  assert.match(/<a class="trial-jump"[^>]*>/.exec(home)[0], /\shidden[\s>]/, 'jump link hidden');
  const visible = home.replace(/<section class="trial"[\s\S]*?<\/section>/, '').replace(/<a class="trial-jump"[^>]*>[^<]*<\/a>/, '');
  assert.doesNotMatch(shown(visible), /public relay|request a spot/i, 'home page');
  for (const language of ['en', 'ja', 'zh']) for (const key of ['f5Body', 'a3']) {
    assert.doesNotMatch(COPY[language][key], /public relay|request a spot|\bours\b|公開中継|公共中继|申请我们的/i, language + '.' + key);
  }
  for (const page of PAGES.filter(p => p.kind === 'article')) {
    assert.doesNotMatch(shown(await dist(page.file)), /public relay|request a spot|公開中継|公共中继/i, page.file);
  }
  assert.match(home, /data-i18n="relayTitle"/, 'the run-your-own relay block stays');
  // style.css gives .trial-jump a display of its own, which would beat the hidden attribute.
  const style = await dist('style.css');
  assert.match(style, /\.trial-jump\[hidden\],\.trial\[hidden\]\{display:none\}/, 'hidden really hides them');
});

test('launch: TestFlight goes to a public join link and names no number of spots', () => {
  assert.match(TESTFLIGHT, /^https:\/\/testflight\.apple\.com\/join\/[A-Za-z0-9]+$/);
  for (const language of ['en', 'ja', 'zh']) assert.doesNotMatch(COPY[language].testflightSpots, /\d/, language);
});

test('launch: every language switch marks Japanese as Beta, like the app', async () => {
  const pages = [...PAGES.map(p => p.file).filter(f => f !== 'changelog.html'), 'activate.html'];
  for (const f of pages) {
    const html = await dist(f);
    const nav = /<nav [^>]*aria-label="(?:Language|言語)"[^>]*>([\s\S]*?)<\/nav>/.exec(html)?.[1];
    assert.ok(nav, f + ' has a language switch');
    assert.match(nav, />日本語 \(Beta\)<\/a>/, f);
  }
});
