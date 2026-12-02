// Tests for the activation page (spec 2026-12-03 relay multi-user §21, 激活页): its script against a
// small fake DOM, and the page's HTML.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { boot, parseLink, MESSAGES } from './activate.js';

const CODE = 'a'.repeat(52);
const FP = 'b'.repeat(26);

function page() {
  const els = {};
  const el = id => (els[id] ??= { id, hidden: true, disabled: false, textContent: '', listeners: {}, addEventListener(t, f) { this.listeners[t] = f; } });
  for (const id of ['ready', 'ready-endpoint', 'go', 'busy', 'done', 'done-endpoint', 'done-key', 'copy-endpoint', 'copy-key', 'error']) el(id);
  els.go.hidden = false;
  return { doc: { getElementById: el }, els };
}

function run(search, hash, reply) {
  const { doc, els } = page();
  const calls = [];
  const replaced = [];
  const copied = [];
  const fetchFn = async (url, init) => { calls.push({ url, init }); if (reply instanceof Error) throw reply; return reply; };
  boot(doc, { search, hash, pathname: '/activate' }, fetchFn, { writeText: async t => copied.push(t) }, { replaceState: (s, t, u) => replaced.push(u) });
  return { els, calls, replaced, copied, click: () => els.go.listeners.click() };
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
  assert.match(MESSAGES.invalid, /别人可能用了/);
  assert.equal(p.els.go.disabled, true);
  assert.equal(p.els.done.hidden, true);
});

test('unreachable, busy, odd replies and network errors: one message, and the button comes back', async () => {
  for (const reply of [json(503, { error: 'unavailable' }), json(429, { error: 'limit' }), json(200, { nope: 1 }), json(502, null), new Error('offline')]) {
    const p = run('?relay=relay.example.com:22026', '#' + CODE + '.' + FP, reply);
    await p.click();
    assert.equal(p.els.error.textContent, MESSAGES.unavailable);
    assert.match(MESSAGES.unavailable, /还没有用掉/);
    assert.equal(p.els.go.disabled, false);
    assert.equal(p.els.done.hidden, true);
  }
});

test('markup in the address is never markup on the page', async () => {
  const evil = '?relay=' + encodeURIComponent('<img src=x onerror=alert(1)>:1');
  const p = run(evil, '#' + CODE + '.' + FP, null);
  assert.equal(p.els.error.textContent, MESSAGES.incomplete);
  const src = await readFile(new URL('./activate.js', import.meta.url), 'utf8');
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
