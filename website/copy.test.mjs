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

test('copy: names no internal test device and promises no notifications', () => {
  for (const language of ['en', 'ja', 'zh']) {
    const all = Object.values(COPY[language]).filter(v => typeof v === 'string').join('\n');
    assert.doesNotMatch(all, /iPhone Duo|Omarchy tablet|One Pad/, language);
  }
  assert.doesNotMatch(Object.values(COPY.en).join('\n'), /push notification|notifies you/i);
});

// The app's languages as they are (0.15.248, Host 12-20): English, 中文 and 日本語 (Beta) on macOS and Android, iPhone and
// iPad from TestFlight build 0.15.248; the CLI and the older Windows and Linux desktop versions are still Chinese.
test('copy: the app’s languages are told as they are, the same in every language and on every page', async () => {
  const facts = { en: [/0\.15\.248/, /日本語 \(Beta\)/, /follows your system/, /command line/, /Windows/, /Linux desktop/],
    ja: [/0\.15\.248/, /日本語 \(Beta\)/, /システムの言語/, /コマンドライン/, /Windows/, /Linux デスクトップ/],
    zh: [/0\.15\.248/, /日本語 \(Beta\)/, /跟系统语言/, /命令行/, /Windows/, /Linux 桌面版/] };
  for (const [language, res] of Object.entries(facts)) for (const re of res) assert.match(COPY[language].a6, re, language + '.a6 ' + re);
  assert.ok(html.includes('<p data-i18n="a6">' + COPY.en.a6 + '</p>'), 'the static page says the same');
  // Nothing says the screens are Chinese only, and the phone's words are the ones it shows now.
  const old = /in Chinese for now|中国語だけ|只有中文|「终端」 \(|「需要你」 \(|（ターミナル）|（あなた待ち）/;
  for (const language of ['en', 'ja']) assert.doesNotMatch(Object.values(COPY[language]).filter(v => typeof v === 'string').join('\n'), old, language);
  const { readdir } = await import('node:fs/promises');
  for (const dir of ['guides', 'compare', 'ja/guides', 'ja/compare']) {
    for (const name of await readdir(new URL('./' + dir + '/', import.meta.url))) {
      const page = await readFile(new URL('./' + dir + '/' + name, import.meta.url), 'utf8');
      assert.doesNotMatch(page, old, dir + '/' + name);
      assert.doesNotMatch(page, /「需要你」|「终端」|「新建」/, dir + '/' + name + ' uses the words on the English and Japanese screens');
    }
  }
});

// The picture shows a Linux desktop, not a server in the cloud (rApp has no download for headless servers yet).
test('copy: the picture does not suggest a cloud server', () => {
  assert.deepEqual([COPY.en.sceneCloud, COPY.ja.sceneCloud, COPY.zh.sceneCloud], ['LINUX DESKTOP', 'LINUX デスクトップ', 'Linux 台式机']);
  for (const language of ['en', 'ja', 'zh']) {
    const words = [COPY[language].sceneCloud, COPY[language].sceneCloudTab, COPY[language].sceneDescription].join(' ');
    assert.doesNotMatch(words, /cloud|クラウド|云端/i, language);
  }
  assert.doesNotMatch(html, /IN THE CLOUD|in the cloud/i);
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
