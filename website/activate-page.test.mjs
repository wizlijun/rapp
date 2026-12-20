// Tests for the activation page (spec 2026-12-03 relay multi-user §21, 激活页): its script against a
// small fake DOM, and the page's HTML.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { boot, parseLink } from './activate.js';
import { ACTIVATE_COPY, HTML_LANG, pickLanguage } from './activate-copy.mjs';

const MESSAGES = ACTIVATE_COPY.en;
const HTML = await readFile(new URL('./activate.html', import.meta.url), 'utf8');
const LANGS = ['en', 'ja', 'zh'];

const CODE = 'a'.repeat(52);
const FP = 'b'.repeat(26);

/** A small fake DOM built from activate.html's own tags: ids, data-i18n, data-language, hidden. */
function page() {
  const els = {};
  const all = [];
  for (const [, attrs] of HTML.matchAll(/<[a-z][a-z0-9]*\b([^>]*)>/g)) {
    const attr = name => new RegExp('\\s' + name + '="([^"]*)"').exec(attrs)?.[1];
    const id = attr('id');
    const dataset = {};
    if (attr('data-i18n')) dataset.i18n = attr('data-i18n');
    if (attr('data-language')) dataset.language = attr('data-language');
    if (!id && !dataset.i18n && !dataset.language) continue;
    const el = {
      id, dataset, hidden: /\shidden\b/.test(attrs), disabled: false, textContent: '', listeners: {}, attrs: {},
      addEventListener(type, f) { this.listeners[type] = f; },
      setAttribute(k, v) { this.attrs[k] = v; }, removeAttribute(k) { delete this.attrs[k]; },
    };
    all.push(el);
    if (id) els[id] = el;
  }
  const doc = {
    title: '',
    documentElement: { lang: '' },
    getElementById: id => els[id],
    querySelectorAll(sel) {
      const key = { '[data-i18n]': 'i18n', '[data-language]': 'language' }[sel];
      assert.ok(key, sel);
      return all.filter(e => e.dataset[key] !== undefined);
    },
  };
  return { doc, els, all };
}

function run(search, hash, reply) {
  const { doc, els, all } = page();
  const calls = [];
  const replaced = [];
  const copied = [];
  const fetchFn = async (url, init) => { calls.push({ url, init }); if (reply instanceof Error) throw reply; return reply; };
  boot(doc, { search, hash, pathname: '/activate' }, fetchFn, { writeText: async t => copied.push(t) }, { replaceState: (s, t, u) => replaced.push(u) });
  return { doc, els, all, calls, replaced, copied, click: () => els.go.listeners.click() };
}

const json = (status, body) => ({ status, json: async () => body });

test('links: what counts as complete', () => {
  assert.deepEqual(parseLink('?relay=relay.example.com:22026', '#' + CODE + '.' + FP), { relay: 'relay.example.com:22026', code: CODE, fp16: FP });
  assert.deepEqual(parseLink('?relay=relay.example.com:22026', '#' + CODE.toUpperCase() + '.' + FP), { relay: 'relay.example.com:22026', code: CODE, fp16: FP });
  for (const [s, h] of [
    ['', '#' + CODE + '.' + FP], ['?relay=relay.example.com', '#' + CODE + '.' + FP], ['?relay=relay.example.com:22026', ''],
    ['?relay=relay.example.com:22026', '#' + CODE], ['?relay=relay.example.com:22026', '#' + CODE.slice(10) + '.' + FP],
    ['?relay=relay.example.com:22026', '#' + CODE + '.' + FP + '.x'], ['?relay=relay.example.com:22026', '#' + CODE + '.' + FP.slice(1)],
  ]) assert.equal(parseLink(s, h), null, s + h);
});

test('an incomplete link says so and offers nothing', () => {
  const p = run('?relay=relay.example.com:22026', '#' + CODE.slice(0, 30), null);
  assert.equal(p.els.error.textContent, MESSAGES.incomplete);
  assert.equal(p.els.error.hidden, false);
  assert.equal(p.els.ready.hidden, true);
  assert.equal(p.calls.length, 0);
});

test('nothing is sent until the button is pressed, and the code never goes in a URL', async () => {
  const p = run('?relay=relay.example.com:22026', '#' + CODE + '.' + FP, json(200, { endpoint: 'relay.example.com:22026', key: 'rapp' + 'c'.repeat(52) }));
  assert.equal(p.els.ready.hidden, false);
  assert.equal(p.els['ready-endpoint'].textContent, 'relay.example.com:22026');
  assert.equal(p.calls.length, 0);
  await p.click();
  assert.equal(p.calls.length, 1);
  const { url, init } = p.calls[0];
  assert.equal(url, '/api/activate');
  assert.ok(!url.includes(CODE) && !url.includes('#'));
  assert.equal(init.method, 'POST');
  assert.equal(init.referrerPolicy, 'no-referrer');
  assert.deepEqual(JSON.parse(init.body), { relay: 'relay.example.com:22026', code: CODE, fp16: FP });
  // Shown once, and the spent link leaves the address bar.
  assert.equal(p.els.done.hidden, false);
  assert.equal(p.els.ready.hidden, true);
  assert.equal(p.els['done-key'].textContent, 'rapp' + 'c'.repeat(52));
  assert.deepEqual(p.replaced, ['/activate']);
  await p.els['copy-key'].listeners.click();
  assert.deepEqual(p.copied, ['rapp' + 'c'.repeat(52)]);
});

test('invalid: the expired-or-used message, and the button stays off', async () => {
  const p = run('?relay=relay.example.com:22026', '#' + CODE + '.' + FP, json(410, { error: 'invalid' }));
  await p.click();
  assert.equal(p.els.error.textContent, MESSAGES.invalid);
  assert.match(ACTIVATE_COPY.zh.invalid, /别人可能用了/);
  assert.match(MESSAGES.invalid, /someone else may have/);
  assert.equal(p.els.go.disabled, true);
  assert.equal(p.els.done.hidden, true);
});

test('unreachable, busy, odd replies and network errors: one message, and the button comes back', async () => {
  for (const reply of [json(503, { error: 'unavailable' }), json(429, { error: 'limit' }), json(200, { nope: 1 }), json(502, null), new Error('offline')]) {
    const p = run('?relay=relay.example.com:22026', '#' + CODE + '.' + FP, reply);
    await p.click();
    assert.equal(p.els.error.textContent, MESSAGES.unavailable);
    assert.match(ACTIVATE_COPY.zh.unavailable, /还没有用掉/);
    assert.match(MESSAGES.unavailable, /has not been used yet/);
    assert.equal(p.els.go.disabled, false);
    assert.equal(p.els.done.hidden, true);
  }
});

test('markup in the address is never markup on the page', async () => {
  const evil = '?relay=' + encodeURIComponent('<img src=x onerror=alert(1)>:1');
  const p = run(evil, '#' + CODE + '.' + FP, null);
  assert.equal(p.els.error.textContent, MESSAGES.incomplete);
  const src = await readFile(new URL('./activate.js', import.meta.url), 'utf8') + await readFile(new URL('./activate-copy.mjs', import.meta.url), 'utf8');
  assert.doesNotMatch(src, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|eval\(|localStorage|sessionStorage|indexedDB|document\.cookie/);
});

test('the page: no inline script or style, nothing from other sites, not frameable', async () => {
  const html = await readFile(new URL('./activate.html', import.meta.url), 'utf8');
  assert.doesNotMatch(html, /<script(?![^>]*\bsrc=)/);
  assert.doesNotMatch(html, /<style|\sstyle=|\son[a-z]+=/i);
  assert.doesNotMatch(html, /(src|href)="(https?:)?\/\//);
  assert.match(html, /<meta name="referrer" content="no-referrer">/);
  for (const id of ['ready', 'ready-endpoint', 'go', 'busy', 'done', 'done-endpoint', 'done-key', 'copy-endpoint', 'copy-key', 'error']) assert.match(html, new RegExp('id="' + id + '"'), id);
  const headers = await readFile(new URL('./_headers', import.meta.url), 'utf8');
  const block = headers.split(/\n(?=\/)/).find(b => b.startsWith('/activate\n'));
  assert.ok(block, '_headers has /activate');
  assert.match(block, /Content-Security-Policy: default-src 'self'; frame-ancestors 'none'/);
  assert.match(block, /Cache-Control: no-store/);
});

// ---------------------------------------------------------------- languages

const CJK = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\u{3000}-\u{303f}\u{ff00}-\u{ffef}]/u;
// The app's screens are Chinese only, so English names a place in the app by its Chinese words.
const APP_WORDS = ['设备 → 本机', '接入点'];
const withoutAppWords = s => APP_WORDS.reduce((acc, w) => acc.split(w).join(''), s);
const hrefLink = '?relay=relay.example.com:22026';
const goodHash = '#' + CODE + '.' + FP;

test('languages: every key is there in all three, and nothing is empty', () => {
  const en = Object.keys(ACTIVATE_COPY.en).sort();
  assert.ok(en.length >= 15);
  for (const lang of LANGS) {
    assert.deepEqual(Object.keys(ACTIVATE_COPY[lang]).sort(), en, lang);
    for (const [k, v] of Object.entries(ACTIVATE_COPY[lang])) assert.ok(typeof v === 'string' && v.trim(), lang + '.' + k);
  }
});

test('languages: every key the page and the script use has words', async () => {
  const src = await readFile(new URL('./activate.js', import.meta.url), 'utf8');
  const used = new Set([
    ...[...HTML.matchAll(/data-i18n="([A-Za-z0-9_]+)"/g)].map(m => m[1]),
    ...[...src.matchAll(/(?:say\([^,]+,\s*|fail\(|error: )'([A-Za-z0-9_]+)'/g)].map(m => m[1]),
  ]);
  for (const k of ['title', 'go', 'busy', 'once', 'copy', 'copied', 'copyFailed', 'incomplete', 'invalid', 'unavailable']) assert.ok(used.has(k), k);
  for (const lang of LANGS) for (const k of used) assert.equal(typeof ACTIVATE_COPY[lang][k], 'string', lang + '.' + k);
});

test('languages: English by default and for anything unknown; ?lang=ja and ?lang=zh switch', () => {
  for (const [search, lang] of [['', 'en'], ['?lang=en', 'en'], ['?lang=fr', 'en'], ['?lang=', 'en'], ['?lang=JA', 'en'], ['?lang=ja', 'ja'], ['?lang=zh', 'zh'], ['?relay=a.b:1&lang=zh', 'zh']]) {
    assert.equal(pickLanguage(search), lang, search);
  }
  for (const [search, lang] of [['', 'en'], ['&lang=xx', 'en'], ['&lang=ja', 'ja'], ['&lang=zh', 'zh']]) {
    const p = run(hrefLink + search, goodHash, null);
    assert.equal(p.doc.documentElement.lang, HTML_LANG[lang], search);
    assert.equal(p.doc.title, ACTIVATE_COPY[lang].title);
    for (const el of p.all.filter(e => e.dataset.i18n)) assert.equal(el.textContent, ACTIVATE_COPY[lang][el.dataset.i18n], search + ' ' + el.dataset.i18n);
    assert.equal(p.els.go.textContent, ACTIVATE_COPY[lang].go);
    const current = p.all.filter(e => e.attrs['aria-current'] === 'page').map(e => e.dataset.language);
    assert.deepEqual(current, [lang]);
  }
  assert.equal(HTML_LANG.zh, 'zh-Hans');
  assert.equal(ACTIVATE_COPY.en.go, 'Generate my key');
  assert.equal(ACTIVATE_COPY.ja.go, 'キーを生成');
  assert.equal(ACTIVATE_COPY.en.relayLabel, 'Relay address');
  assert.equal(ACTIVATE_COPY.ja.relayLabel, '中継サーバーのアドレス');
});

test('languages: the messages written later follow the language too', async () => {
  const bad = run(hrefLink + '&lang=ja', '#' + CODE.slice(0, 30), null);
  assert.equal(bad.els.error.textContent, ACTIVATE_COPY.ja.incomplete);
  const p = run(hrefLink + '&lang=zh', goodHash, json(200, { endpoint: 'relay.example.com:22026', key: 'rapp' + 'c'.repeat(52) }));
  await p.click();
  assert.deepEqual(p.replaced, ['/activate?lang=zh']);
  await p.els['copy-key'].listeners.click();
  assert.equal(p.els['copy-key'].textContent, ACTIVATE_COPY.zh.copied);
  assert.equal(p.els['copy-endpoint'].textContent, ACTIVATE_COPY.zh.copy);
  const off = run(hrefLink + '&lang=ja', goodHash, json(410, { error: 'invalid' }));
  await off.click();
  assert.equal(off.els.error.textContent, ACTIVATE_COPY.ja.invalid);
});

test('languages: switching keeps the link, and rewrites what is already on the page', async () => {
  const p = run(hrefLink, goodHash, json(503, { error: 'unavailable' }));
  await p.click();
  assert.equal(p.els.error.textContent, ACTIVATE_COPY.en.unavailable);
  const ja = p.all.find(e => e.dataset.language === 'ja');
  let prevented = false;
  ja.listeners.click({ preventDefault() { prevented = true; } });
  assert.ok(prevented);
  assert.equal(p.doc.documentElement.lang, 'ja');
  assert.equal(p.els.error.textContent, ACTIVATE_COPY.ja.unavailable);
  assert.equal(p.els.go.textContent, ACTIVATE_COPY.ja.go);
  assert.equal(p.replaced.at(-1), '/activate?relay=relay.example.com%3A22026&lang=ja' + goodHash);
  // After the key is shown, switching never puts the spent link back.
  const done = run(hrefLink, goodHash, json(200, { endpoint: 'relay.example.com:22026', key: 'rapp' + 'c'.repeat(52) }));
  await done.click();
  await done.els['copy-endpoint'].listeners.click();
  done.all.find(e => e.dataset.language === 'zh').listeners.click({ preventDefault() {} });
  assert.deepEqual(done.replaced, ['/activate', '/activate?lang=zh']);
  assert.equal(done.doc.documentElement.lang, 'zh-Hans');
  assert.equal(done.els['copy-endpoint'].textContent, ACTIVATE_COPY.zh.copied);
  assert.equal(done.els['copy-key'].textContent, ACTIVATE_COPY.zh.copy);
});

test('languages: the switch at the top reads EN · 日本語 (Beta) · 中文, English first', () => {
  const nav = /<nav aria-label="Language">([\s\S]*?)<\/nav>/.exec(HTML)?.[1];
  assert.ok(nav, 'nav');
  const links = [...nav.matchAll(/<a href="\?lang=([a-z]+)" lang="([A-Za-z-]+)" data-language="([a-z]+)"[^>]*>([^<]+)<\/a>/g)].map(m => [m[1], m[2], m[3], m[4]]);
  assert.deepEqual(links, [['en', 'en', 'en', 'EN'], ['ja', 'ja', 'ja', '日本語 (Beta)'], ['zh', 'zh-Hans', 'zh', '中文']]);
  assert.match(HTML, /<html lang="en"/);
});

test('languages: no Chinese or Japanese is written into the page or the script', async () => {
  const src = await readFile(new URL('./activate.js', import.meta.url), 'utf8');
  assert.doesNotMatch(src, CJK);
  const page = withoutAppWords(HTML.replace(/<nav aria-label="Language">[\s\S]*?<\/nav>/, ''));
  assert.doesNotMatch(page, CJK);
  // The static page is the English copy, so it reads right before the script runs.
  for (const [, key, text] of HTML.matchAll(/data-i18n="([A-Za-z0-9_]+)"[^>]*>([^<]*)</g)) assert.equal(text, ACTIVATE_COPY.en[key], key);
  assert.ok(HTML.includes('<title>' + ACTIVATE_COPY.en.title + '</title>'));
  for (const [k, v] of Object.entries(ACTIVATE_COPY.en)) assert.doesNotMatch(withoutAppWords(v), CJK, 'en.' + k);
});
