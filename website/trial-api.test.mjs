// Tests for the public relay trial list (spec 2026-12-11 public trial queue): the Worker API with
// its Durable Object over node:sqlite, and the homepage block against a small fake DOM.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { handleTrial, checkEmail, MAX_LINES } from './trial-api.mjs';
import { fakeTrialLog } from './trial-log-fake.mjs';
import { mountTrial, showTrial, TRIAL_COPY, TRIAL_OPEN } from './trial.js';

const KEY = 'k'.repeat(40);
const ORIGIN = 'https://rapphub.com';
const at = new Date('2026-12-11T09:30:00.000Z');

function setup(over = {}) {
  const log = fakeTrialLog();
  const hits = [];
  const env = {
    TRIAL_LOG: log.binding,
    ACTIVATE_LIMIT: { limit: async ({ key }) => { hits.push(key); return { success: true }; } },
    TRIAL_ADMIN_KEY: KEY,
    ...over,
  };
  return { env, log, hits };
}

const post = (body, headers = {}) => new Request(ORIGIN + '/api/trial', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json', Origin: ORIGIN, 'CF-Connecting-IP': '203.0.113.9', ...headers },
  body: typeof body === 'string' ? body : JSON.stringify(body),
});
const read = key => new Request(ORIGIN + '/api/trial/file', { headers: key ? { Authorization: 'Bearer ' + key } : {} });
const run = (req, env) => handleTrial(req, env, { now: () => at });

test('emails follow the cases shared with rapprelay-admin', async () => {
  const cases = JSON.parse(await readFile(new URL('./trial-email-cases.json', import.meta.url), 'utf8'));
  for (const [given, want] of cases.ok) assert.equal(checkEmail(given), want, given);
  for (const bad of cases.bad) assert.equal(checkEmail(bad), null, JSON.stringify(bad));
});

test('each request appends one "time email" line; the admin key reads them back in order', async () => {
  const { env, hits } = setup();
  for (const email of ['Bob@Example.com', 'amy@example.org', 'bob@example.com']) {
    const res = await run(post({ email }), env);
    assert.equal(res.status, 200);
    assert.deepEqual(await res.json(), { ok: true });
  }
  assert.deepEqual(hits, ['trial:203.0.113.9', 'trial:203.0.113.9', 'trial:203.0.113.9'], 'own keys on the shared limiter');
  const res = await run(read(KEY), env);
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('Cache-Control'), 'no-store');
  assert.equal(await res.text(), [
    '2026-12-11T09:30:00.000Z bob@example.com',
    '2026-12-11T09:30:00.000Z amy@example.org',
    '2026-12-11T09:30:00.000Z bob@example.com',
  ].join('\n') + '\n');
});

test('without the right key the list stays closed', async () => {
  const { env } = setup();
  await run(post({ email: 'bob@example.com' }), env);
  for (const req of [read(null), read('wrong'), read(KEY + 'x'), new Request(ORIGIN + '/api/trial/file', { headers: { Authorization: KEY } })]) {
    const res = await run(req, env);
    assert.equal(res.status, 401);
    assert.doesNotMatch(await res.text(), /bob/);
  }
  for (const k of [undefined, '', 'short']) {
    const res = await run(read(k || 'x'), setup({ TRIAL_ADMIN_KEY: k }).env);
    assert.equal(res.status, 401, 'no key set, or one too short: nobody reads');
  }
});

test('bad requests append nothing', async () => {
  const { env, log } = setup();
  const cases = [
    [post({ email: 'not-an-email' }), 400],
    [post({ email: 'bob@example.com\nmallory@example.com' }), 400],
    [post({ email: 'bob@example.com', extra: 1 }), 400],
    [post('{"email":'), 400],
    [post({ email: 'bob@example.com' }, { Origin: 'https://evil.example' }), 400],
    [post({ email: 'bob@example.com' }, { 'Content-Type': 'text/plain' }), 400],
    [post({ email: 'b'.repeat(2000) + '@example.com' }), 400],
    [new Request(ORIGIN + '/api/trial', { method: 'GET' }), 404],
    [new Request(ORIGIN + '/api/trial/file', { method: 'POST', headers: { Authorization: 'Bearer ' + KEY } }), 404],
  ];
  for (const [req, status] of cases) assert.equal((await run(req, env)).status, status);
  assert.equal(log.db.prepare('SELECT count(*) AS c FROM lines').get().c, 0);
});

test('rate limited, missing bindings and a full list are turned away', async () => {
  const limited = setup({ ACTIVATE_LIMIT: { limit: async () => ({ success: false }) } });
  assert.equal((await run(post({ email: 'bob@example.com' }), limited.env)).status, 429);
  assert.equal((await run(post({ email: 'bob@example.com' }), setup({ ACTIVATE_LIMIT: undefined }).env)).status, 503);
  assert.equal((await run(post({ email: 'bob@example.com' }), setup({ TRIAL_LOG: undefined }).env)).status, 503);
  const full = setup();
  const ins = full.log.db.prepare('INSERT INTO lines (line) VALUES (?)');
  full.log.db.exec('BEGIN');
  for (let i = 0; i < MAX_LINES; i++) ins.run('x');
  full.log.db.exec('COMMIT');
  assert.equal((await run(post({ email: 'bob@example.com' }), full.env)).status, 503);
});

test('the list object only appends one plain line at a time', async () => {
  const { env } = setup();
  const stub = env.TRIAL_LOG.get(env.TRIAL_LOG.idFromName('requests'));
  assert.equal((await stub.fetch('https://trial-log/append', { method: 'POST', body: 'a\nb' })).status, 400);
  assert.equal((await stub.fetch('https://trial-log/delete', { method: 'POST' })).status, 404);
  assert.equal(await (await stub.fetch('https://trial-log/read')).text(), '');
});

// ---- the homepage block

function page() {
  const els = {};
  const el = id => (els[id] ??= { id, hidden: false, disabled: false, textContent: '', value: '', dataset: {}, listeners: {}, addEventListener(t, f) { this.listeners[t] = f; } });
  for (const id of ['trial-form', 'trial-email', 'trial-submit', 'trial-status']) el(id);
  els['trial-status'].hidden = true;
  return { doc: { getElementById: el }, els };
}

async function submit(email, reply) {
  const { doc, els } = page();
  const calls = [];
  const fetchFn = async (url, init) => { calls.push({ url, init }); if (reply instanceof Error) throw reply; return reply; };
  const lang = { t: TRIAL_COPY.zh };
  const ui = mountTrial(doc, fetchFn, () => lang.t);
  ui.render();
  els['trial-email'].value = email;
  await els['trial-form'].listeners.submit({ preventDefault() {} });
  return { els, calls, ui, lang };
}

const json = (status, body) => ({ status, json: async () => body });

test('page: a good email is sent once and the form gives way to the thank-you line', async () => {
  const p = await submit(' bob@example.com ', json(200, { ok: true }));
  assert.equal(p.calls.length, 1);
  assert.equal(p.calls[0].url, '/api/trial');
  assert.deepEqual(JSON.parse(p.calls[0].init.body), { email: 'bob@example.com' });
  assert.equal(p.els['trial-form'].hidden, true);
  assert.equal(p.els['trial-status'].textContent, TRIAL_COPY.zh.trialDone);
  p.lang.t = TRIAL_COPY.en;
  p.ui.render();
  assert.equal(p.els['trial-status'].textContent, TRIAL_COPY.en.trialDone, 'follows the language switch');
});

test('page: nothing is sent for a malformed email; server refusals and network errors keep the form', async () => {
  const bad = await submit('bob', json(200, { ok: true }));
  assert.equal(bad.calls.length, 0);
  assert.equal(bad.els['trial-status'].textContent, TRIAL_COPY.zh.trialInvalid);
  const refused = await submit('bob@example.com', json(400, { error: 'email' }));
  assert.equal(refused.els['trial-status'].textContent, TRIAL_COPY.zh.trialInvalid);
  for (const reply of [json(429, { error: 'limit' }), json(503, {}), new Error('offline')]) {
    const p = await submit('bob@example.com', reply);
    assert.equal(p.els['trial-form'].hidden, false);
    assert.equal(p.els['trial-submit'].disabled, false);
    assert.equal(p.els['trial-status'].textContent, TRIAL_COPY.zh.trialFailed);
  }
});

test('page: the block is static: no count, and every language has every line', async () => {
  const html = await readFile(new URL('./index.html', import.meta.url), 'utf8');
  assert.match(html, /<section class="trial"/);
  assert.doesNotMatch(html, /trial-left/);
  const keys = Object.keys(TRIAL_COPY.en).sort();
  for (const l of ['ja', 'zh']) assert.deepEqual(Object.keys(TRIAL_COPY[l]).sort(), keys);
});

// ---- the switch that opens the block (spec 2026-12-27 public relay §3.3)

function switchPage() {
  const block = { hidden: true };
  const jump = { hidden: true };
  const doc = { getElementById: id => (id === 'trial' ? block : null), querySelector: sel => (sel === '.trial-jump' ? jump : null) };
  return { doc, block, jump };
}

test('switch: closed, the block and its link stay hidden; open, both show', () => {
  const closed = switchPage();
  showTrial(closed.doc, false);
  assert.equal(closed.block.hidden, true);
  assert.equal(closed.jump.hidden, true);
  const open = switchPage();
  showTrial(open.doc, true);
  assert.equal(open.block.hidden, false);
  assert.equal(open.jump.hidden, false);
});

test('switch: off until the public relay runs, and hidden in the HTML so nothing flashes', async () => {
  assert.equal(TRIAL_OPEN, false);
  const html = await readFile(new URL('./index.html', import.meta.url), 'utf8');
  assert.match(html, /<a class="trial-jump"[^>]*\shidden>/);
  assert.match(html, /<section class="trial" id="trial"[^>]*\shidden>/);
  const app = await readFile(new URL('./app.js', import.meta.url), 'utf8');
  assert.match(app, /showTrial\(document\)/);
});
