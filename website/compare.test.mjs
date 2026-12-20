import test from 'node:test';
import assert from 'node:assert/strict';
import { cp, mkdtemp, readFile, rm, access } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { GUIDES } from './seo.mjs';

// The comparison and question pages (compare/, guides/, ja/…): built into dist, right language, linked to each other,
// every competitor row with a source, no logos, no scripts.
const here = fileURLToPath(new URL('./', import.meta.url));
const SITE = 'https://rapphub.com';
const PAIRS = GUIDES;
const PAGES = PAIRS.flatMap(path => [{ path, lang: 'en', pair: path }, { path: '/ja' + path, lang: 'ja', pair: path }]);
const COMPETITORS = /Remote Control|Happy|Moshi|tmux/;

// Build in a copy of the site, so the other tests that build into ./dist cannot clear it under us.
async function build(domain = '') {
  const dir = await mkdtemp(join(tmpdir(), 'rapp-compare-'));
  await cp(here, dir, { recursive: true, filter: src => !/[\\/](dist|node_modules|\.cloudflare|\.wrangler)$/.test(src) });
  execFileSync(process.execPath, ['build.mjs'], { cwd: dir, env: { ...process.env, PLAUSIBLE_DOMAIN: domain }, stdio: 'pipe' });
  return dir;
}
const read = (dir, path) => readFile(join(dir, 'dist', path.replace(/^\//, '') + '.html'), 'utf8');
const attr = (tag, name) => new RegExp(name + '="([^"]*)"').exec(tag)?.[1];

test('compare pages: all twelve are in dist, with lang, title, description, canonical and en↔ja hreflang', async () => {
  const dir = await build();
  try {
    for (const page of PAGES) {
      const html = await read(dir, page.path);
      assert.match(html, new RegExp('<html lang="' + page.lang + '"'), page.path);
      assert.match(html, /<title>[^<]{10,}<\/title>/, page.path);
      assert.match(html, /<meta name="description" content="[^"]{40,}">/, page.path);
      assert.ok(html.includes('<link rel="canonical" href="' + SITE + page.path + '">'), page.path + ' canonical');
      assert.ok(html.includes('<link rel="alternate" hreflang="en" href="' + SITE + page.pair + '">'), page.path + ' hreflang en');
      assert.ok(html.includes('<link rel="alternate" hreflang="ja" href="' + SITE + '/ja' + page.pair + '">'), page.path + ' hreflang ja');
      assert.match(html, /class="asof">[^<]*2026-12-\d\d/, page.path + ' says when the facts were checked');
      assert.match(html, /href="\/style\.css\?v=[0-9a-f]{12}"/, page.path + ' versioned style.css');
      assert.match(html, /href="\/compare\.css\?v=[0-9a-f]{12}"/, page.path + ' versioned compare.css');
    }
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('compare pages: every table row that names a competitor links a source, and there are no images or scripts', async () => {
  const dir = await build();
  try {
    for (const page of PAGES) {
      const html = await read(dir, page.path);
      const rows = [...html.matchAll(/<tr[\s>][\s\S]*?<\/tr>/g)].map(m => m[0]).filter(row => !/<th scope="col">/.test(row));
      const named = rows.filter(row => COMPETITORS.test(row.replace(/<[^>]+>/g, ' ')));
      assert.ok(named.length >= 3, page.path + ' compares at least three others');
      for (const row of named) assert.match(row, /href="https?:\/\//, page.path + ': ' + row.replace(/<[^>]+>/g, ' ').slice(0, 80));
      assert.doesNotMatch(html, /<img/i, page.path + ' has no logos');
      assert.doesNotMatch(html.replace(/<script type="application\/ld\+json">[^<]*<\/script>/g, ''), /<script|<iframe|<svg/i, page.path + ' has no scripts or embedded marks (JSON-LD data aside)');
      for (const m of html.matchAll(/<link [^>]*rel="stylesheet"[^>]*>/g)) assert.match(attr(m[0], 'href'), /^\//, page.path + ' local styles only');
    }
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('compare pages: links inside the site lead to pages that exist', async () => {
  const dir = await build();
  try {
    for (const page of PAGES) {
      const html = await read(dir, page.path);
      for (const m of html.matchAll(/href="(\/[^"#?]*)/g)) {
        const path = m[1];
        const file = path === '/' ? 'index.html' : /\.[a-z]+$/.test(path) ? path.slice(1) : path.slice(1) + '.html';
        await access(join(dir, 'dist', file)).catch(() => assert.fail(page.path + ' links to missing ' + path));
      }
    }
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('compare pages: Plausible is the only script, and only when PLAUSIBLE_DOMAIN is set', async () => {
  const dir = await build('rapphub.com');
  try {
    for (const page of PAGES) {
      const scripts = [...(await read(dir, page.path)).matchAll(/<script[^>]*>/g)].map(m => m[0]).filter(s => !s.includes('application/ld+json'));
      assert.deepEqual(scripts, ['<script defer data-domain="rapphub.com" src="https://plausible.io/js/script.js">'], page.path);
    }
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('compare pages: Japanese pages go back to the Japanese home page', async () => {
  const dir = await build();
  try {
    for (const page of PAGES) {
      const html = await read(dir, page.path);
      const home = [...html.matchAll(/href="(\/(?:\?[^"#]*)?(?:#[^"]*)?)"/g)].map(m => m[1]);
      assert.ok(home.length >= 2, page.path + ' has home links');
      for (const href of home) {
        if (page.lang === 'ja') assert.match(href, /^\/\?lang=ja(#|$)/, page.path + ' ' + href);
        else assert.doesNotMatch(href, /lang=ja/, page.path + ' ' + href);
      }
    }
  } finally { await rm(dir, { recursive: true, force: true }); }
});
