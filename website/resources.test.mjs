import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { RESOURCES, handleResource, isResource, sourcesFor, forgetChecks } from './resources.mjs';

const NAME = 'x-asr-zh-en-480ms-int8-2026-06-05.tar.bz2';
const R = RESOURCES[NAME];

function get(path, { country, method = 'GET' } = {}) {
  const r = new Request('https://rapphub.com' + path, { method });
  if (country) Object.defineProperty(r, 'cf', { value: { country } });
  return r;
}
const answer = (status, tag) => new Response(null, { status, headers: tag ? { 'X-Linked-Etag': tag } : {} });
const up = async () => answer(200);
const where = res => res.headers.get('Location');

beforeEach(forgetChecks);

test('mainland China goes to a copy there, everyone else to the makers', async () => {
  const cn = await handleResource(get('/dl/' + NAME, { country: 'CN' }), { fetch: up });
  assert.equal(cn.status, 302);
  assert.equal(where(cn), R.cn[0]);
  assert.equal(cn.headers.get('Cache-Control'), 'no-store');
  for (const country of ['US', 'DE', undefined]) assert.equal(where(await handleResource(get('/dl/' + NAME, { country }), { fetch: up })), R.home[0]);
});

test('a device on China time goes there too, whatever address its proxy has', async () => {
  for (const country of ['JP', 'US', undefined]) assert.equal(where(await handleResource(get(`/dl/${NAME}?cn=1`, { country }), { fetch: up })), R.cn[0]);
  assert.equal(where(await handleResource(get(`/dl/${NAME}?cn=1&n=1`, { country: 'JP' }), { fetch: up })), R.cn[1]);
  for (const cn of ['0', '', 'x']) assert.equal(where(await handleResource(get(`/dl/${NAME}?cn=${cn}`, { country: 'JP' }), { fetch: up })), R.home[0]);
});

test('a source that says the file is gone, or has another file, is skipped', async () => {
  for (const bad of [async () => answer(404), async () => answer(410), async () => answer(200, 'f'.repeat(64))]) {
    forgetChecks();
    const fetch = async u => (u === R.cn[0] ? bad() : answer(200, R.sha256));
    assert.equal(where(await handleResource(get('/dl/' + NAME, { country: 'CN' }), { fetch })), R.cn[1]);
  }
});

test('a check without an answer keeps the order: slow from here is not slow for the visitor', async () => {
  for (const bad of [async () => { throw new Error('timeout'); }, async () => answer(500), async () => answer(403)]) {
    forgetChecks();
    const fetch = async u => (u === R.cn[0] ? bad() : answer(200, R.sha256));
    assert.equal(where(await handleResource(get('/dl/' + NAME, { country: 'CN' }), { fetch })), R.cn[0]);
  }
});

test('with every source gone it still sends the app somewhere', async () => {
  const fetch = async () => answer(404);
  assert.equal(where(await handleResource(get('/dl/' + NAME, { country: 'CN' }), { fetch })), R.cn[0]);
});

test('each retry starts from the next source', async () => {
  const list = sourcesFor(R, 'CN');
  for (let n = 0; n < 5; n++) assert.equal(where(await handleResource(get(`/dl/${NAME}?n=${n}`, { country: 'CN' }), { fetch: up })), list[n % list.length]);
  for (const n of ['-1', 'x', '99999', '']) assert.equal(where(await handleResource(get(`/dl/${NAME}?n=${n}`, { country: 'CN' }), { fetch: up })), list[0]);
});

test('a check is kept for ten minutes', async () => {
  let calls = 0, t = 0;
  const deps = { fetch: async () => (calls++, answer(200)), now: () => t };
  await handleResource(get('/dl/' + NAME), deps);
  t = 9 * 60 * 1000;
  await handleResource(get('/dl/' + NAME), deps);
  assert.equal(calls, 1);
  t = 11 * 60 * 1000;
  await handleResource(get('/dl/' + NAME), deps);
  assert.equal(calls, 2);
});

test('nothing but the table redirects', async () => {
  for (const p of ['/dl/', '/dl/other', '/dl/constructor', '/dl/https://example.com/', '/dl/../' + NAME + 'x']) {
    const res = await handleResource(get(p), { fetch: up });
    assert.equal(res.status, 404, p);
    assert.equal(where(res), null);
  }
  assert.equal((await handleResource(get('/dl/' + NAME, { method: 'POST' }), { fetch: up })).status, 405);
  assert.ok(isResource('/dl/x') && !isResource('/dlx') && !isResource('/'));
});

test('the table is https, and is what the apps ask for', async () => {
  for (const r of Object.values(RESOURCES)) {
    assert.match(r.sha256, /^[0-9a-f]{64}$/);
    for (const u of [...r.home, ...r.cn]) assert.equal(new URL(u).protocol, 'https:');
  }
  const src = async p => readFile(new URL('../' + p, import.meta.url), 'utf8');
  for (const p of ['rust/speech-xasr/src/pack.rs', 'gui/lib/embed/linux_speech.dart']) {
    const text = await src(p);
    const name = /https:\/\/rapphub\.com\/dl\/([\w.-]+)/.exec(text)[1];
    assert.ok(text.includes(RESOURCES[name].sha256), p);
  }
});

test('the site is built with it', async () => {
  for (const p of ['build.mjs', 'cloudflare.config.ts']) assert.match(await readFile(new URL(p, import.meta.url), 'utf8'), /['"]\/dl\/\*['"]/);
  assert.match(await readFile(new URL('build.mjs', import.meta.url), 'utf8'), /'resources\.mjs'/);
});
