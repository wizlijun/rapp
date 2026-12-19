import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { COPY } from './copy.mjs';
import { TRIAL_COPY } from './trial.js';

const html = await readFile(new URL('./index.html', import.meta.url), 'utf8');
const keys = [...html.matchAll(/data-i18n="([A-Za-z0-9_]+)"/g)].map(m => m[1]);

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
  const headline = COPY.en.headline1 + ' ' + COPY.en.headline2;
  assert.ok(headline.split(/\s+/).length <= 12, headline);
  assert.ok(html.includes(COPY.en.headline1) && html.includes(COPY.en.headline2));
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
