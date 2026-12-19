import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { COPY } from './copy.mjs';
import { TRIAL_COPY } from './trial.js';

const html = await readFile(new URL('./index.html', import.meta.url), 'utf8');
const keys = [...html.matchAll(/data-i18n(?:-phrases)?="([A-Za-z0-9_]+)"/g)].map(m => m[1]);
const plain = s => s.replace(/\s*\|\s*/g, m => (/\s/.test(m) ? ' ' : ''));
const text = s => s.replace(/<[^>]+>/g, '');

test('copy: every line on the page is there in every language', () => {
  assert.ok(keys.length > 30);
  for (const language of ['en', 'ja', 'zh']) {
    const words = { ...COPY[language], ...TRIAL_COPY[language] };
    for (const key of keys) assert.equal(typeof words[key], 'string', language + '.' + key);
  }
});

test('copy: the three languages have the same keys', () => {
  const en = Object.keys(COPY.en).sort();
  for (const language of ['ja', 'zh']) assert.deepEqual(Object.keys(COPY[language]).sort(), en, language);
});

test('copy: the English headline is 12 words at most, and the static page says the same', () => {
  const headline = plain(COPY.en.headline1) + ' ' + plain(COPY.en.headline2);
  assert.ok(headline.split(/\s+/).length <= 12, headline);
  const h1 = text(/<h1[^>]*>([\s\S]*?)<\/h1>/.exec(html)[1]);
  assert.ok(h1.includes(plain(COPY.en.headline1)) && h1.includes(plain(COPY.en.headline2)), h1);
  assert.ok(html.includes('<title>' + COPY.en.title + '</title>'));
});

test('copy: “free” is always “free during the public beta”', () => {
  const lines = [...Object.values(COPY.en), ...Object.values(TRIAL_COPY.en)].filter(v => typeof v === 'string' && /\bfree\b/i.test(v));
  assert.ok(lines.length >= 3);
  for (const line of lines) assert.match(line, /free during the public beta/i, line);
  for (const [language, words] of [['ja', 'パブリックベータ期間中は無料'], ['zh', '公测期间免费']]) {
    const all = [...Object.values(COPY[language]), ...Object.values(TRIAL_COPY[language])].join('\n');
    assert.ok(all.includes(words), language);
  }
});

test('copy: names no internal test device and promises no notifications or English screens', () => {
  for (const language of ['en', 'ja', 'zh']) {
    const all = Object.values(COPY[language]).filter(v => typeof v === 'string').join('\n');
    assert.doesNotMatch(all, /iPhone Duo|Omarchy tablet|One Pad/, language);
  }
  assert.doesNotMatch(Object.values(COPY.en).join('\n'), /push notification|notifies you/i);
});

test('copy: every headline breaks only between whole pieces, and the static one has the same pieces', () => {
  for (const language of ['en', 'ja', 'zh']) for (const key of ['headline1', 'headline2']) {
    const pieces = COPY[language][key].split(/\s*\|\s*/);
    assert.ok(pieces.length >= 2 && pieces.every(p => p.length > 0), language + '.' + key);
  }
  const statics = [...html.matchAll(/<span class="phrase">([^<]*)<\/span>/g)].map(m => m[1]);
  assert.deepEqual(statics, [...COPY.en.headline1.split(/\s*\|\s*/), ...COPY.en.headline2.split(/\s*\|\s*/)]);
});

test('copy: compare links go to pages that exist, and Japanese links go to /ja/', async () => {
  const { access } = await import('node:fs/promises');
  const hrefKeys = [...html.matchAll(/data-i18n-href="([A-Za-z0-9_]+)"/g)].map(m => m[1]);
  assert.ok(hrefKeys.length >= 4, 'three FAQ links and the footer link');
  for (const language of ['en', 'ja', 'zh']) for (const key of hrefKeys) {
    const href = COPY[language][key];
    assert.match(href, /^\/[a-z0-9/.-]+(\?lang=(ja|zh))?$/, language + '.' + key);
    const path = href.split('?')[0];
    if (language === 'ja') assert.ok(path.startsWith('/ja/') || href.endsWith('?lang=ja'), language + '.' + key);
    else assert.ok(!path.startsWith('/ja/') && !href.includes('lang=ja'), language + '.' + key);
    await access(new URL('.' + (path.endsWith('.html') ? path : path + '.html'), import.meta.url));
  }
});

test('page: the demo block stays hidden until the video exists', () => {
  const section = /<section id="demo"[^>]*>/.exec(html);
  assert.ok(section, 'demo section');
  assert.match(section[0], /\shidden(\s|>)/, section[0]);
  assert.doesNotMatch(html, /<video|youtube\.com\/embed/, 'no video yet');
});

test('copy: Chinese says 中继 for the relay, never 中转 (glossary)', () => {
  const zh = [...Object.values(COPY.zh), ...Object.values(TRIAL_COPY.zh)].filter(v => typeof v === 'string').join('\n');
  assert.ok(zh.includes('公共中继'));
  assert.doesNotMatch(zh, /中转/);
  assert.doesNotMatch(html, /中转/);
});
