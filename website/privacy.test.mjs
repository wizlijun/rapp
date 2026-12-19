import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

// The privacy page is English first: English is the main version, then Chinese, then Japanese,
// each in its own section with the same contact details and effective date.
const html = await readFile(new URL('./privacy.html', import.meta.url), 'utf8');
const LANGS = [
  { id: 'en', lang: 'en', date: 'Effective December 11, 2026' },
  { id: 'zh', lang: 'zh-Hans', date: '生效日期：2026 年 12 月 11 日' },
  { id: 'ja', lang: 'ja', date: '施行日：2026年12月11日' },
];
const section = id => {
  const m = new RegExp('<section id="' + id + '" lang="([^"]+)">([\\s\\S]*?)</section>').exec(html);
  assert.ok(m, 'no section #' + id);
  return { lang: m[1], body: m[2], at: m.index };
};

test('privacy page is English by default', () => {
  assert.match(html, /<html lang="en"[ >]/);
  assert.match(html, /<title>rApp Privacy Policy/);
});

test('privacy page has English, Chinese and Japanese, in that order', () => {
  const found = LANGS.map(({ id, lang }) => {
    const s = section(id);
    assert.equal(s.lang, lang, '#' + id + ' lang');
    return s.at;
  });
  assert.deepEqual([...found].sort((a, b) => a - b), found, 'sections out of order');
  // Nothing in Chinese or Japanese comes before the English section, except the language links.
  const before = html.slice(html.indexOf('<body>'), found[0]).replace(/<nav[\s\S]*?<\/nav>/, '');
  assert.doesNotMatch(before, /[\u{3040}-\u{30ff}\u{4e00}-\u{9fff}]/u);
});

test('privacy page links to each language, English first', () => {
  const nav = /<nav[^>]*>([\s\S]*?)<\/nav>/.exec(html)?.[1] ?? '';
  const hrefs = [...nav.matchAll(/href="#(\w+)"/g)].map(m => m[1]);
  assert.deepEqual(hrefs, ['en', 'zh', 'ja']);
  assert.match(nav, /English[\s\S]*中文[\s\S]*日本語/);
});

test('every language has the same contact details and effective date', () => {
  for (const { id, date } of LANGS) {
    const { body } = section(id);
    assert.match(body, /href="mailto:support@rapphub\.com">support@rapphub\.com</, '#' + id + ' email');
    assert.ok(body.includes('href="https://github.com/wizlijun/rapp/issues"'), '#' + id + ' GitHub');
    assert.ok(body.includes('Wuhan Fulin Technology Co., Ltd.'), '#' + id + ' developer');
    assert.ok(body.includes(date), '#' + id + ' effective date');
  }
});

test('privacy: a revision note at the bottom, English first, says the content did not change', async () => {
  const { readFile } = await import('node:fs/promises');
  const page = await readFile(new URL('./privacy.html', import.meta.url), 'utf8');
  const foot = /<div class="revision"[\s\S]*?<\/div>/.exec(page);
  assert.ok(foot, 'revision footer');
  assert.ok(page.indexOf(foot[0]) > page.lastIndexOf('</section>'), 'after the last language section');
  const notes = [...foot[0].matchAll(/<p [^>]*lang="([^"]+)"[^>]*>([^<]*)<\/p>/g)].map(m => [m[1], m[2]]);
  assert.deepEqual(notes.map(n => n[0]), ['en', 'zh-Hans', 'ja']);
  assert.match(notes[0][1], /did not change/);
  assert.match(notes[1][1], /没有变/);
  assert.match(notes[2][1], /変わっていません/);
  for (const date of ['Effective December 11, 2026', '生效日期：2026 年 12 月 11 日', '施行日：2026年12月11日']) assert.ok(page.includes(date), date);
});
