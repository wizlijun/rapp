// Tests for /api/activate and the site's fetch handler (spec 2026-12-03 relay multi-user §21, 激活页).
//
//   node --test website/
//
// A fake relay on 127.0.0.1 covers the odd replies; the real relay (rust/target/debug/rapp-relay)
// and the probe device cover the whole path when they have been built.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import net from 'node:net';
import { Duplex } from 'node:stream';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { handleActivate, handle, parseRelay, PAGE_HEADERS } from './activate-api.mjs';
import { b32encode, b32decode, fromCode, hex, hkdf, sha256, proof } from './activate-crypto.mjs';

const ORIGIN = 'https://rapphub.com';
const ROOT = fileURLToPath(new URL('..', import.meta.url));
const RELAY_BIN = join(ROOT, 'rust/target/debug/rapp-relay');
const PROBE_BIN = join(ROOT, 'rust/target/debug/examples/probe');

function connect({ hostname, port }) {
  const s = net.connect(port, hostname);
  const { readable, writable } = Duplex.toWeb(s);
  return { readable, writable, close() { s.destroy(); } };
}

const allow = { limit: async () => ({ success: true }) };

function post(body, { origin = ORIGIN, type = 'application/json', method = 'POST', ip = '203.0.113.9' } = {}) {
  const headers = { 'CF-Connecting-IP': ip };
  if (origin) headers.Origin = origin;
  if (type) headers['Content-Type'] = type;
  return new Request(ORIGIN + '/api/activate', { method, headers, body: method === 'GET' ? undefined : typeof body === 'string' ? body : JSON.stringify(body) });
}

function link() {
  const code = crypto.getRandomValues(new Uint8Array(32));
  const fp = crypto.getRandomValues(new Uint8Array(32));
  return { code, fp, codeB32: b32encode(code), fp16B32: b32encode(fp.subarray(0, 16)) };
}

/** A relay that answers each connection with answers[i] (a function of the request line, or null
 * to hang up without a word, or 'hang' to say nothing). */
async function fakeRelay(answers) {
  const lines = [];
  let n = 0;
  const server = net.createServer(sock => {
    const which = answers[Math.min(n++, answers.length - 1)];
    let buf = '';
    sock.on('data', d => {
      buf += d;
      const i = buf.indexOf('\n');
      if (i < 0) return;
      const line = buf.slice(0, i);
      lines.push(line);
      if (which === 'hang') return;
      if (which === null) return sock.destroy();
      Promise.resolve(which(JSON.parse(line))).then(out => sock.end(out + '\n'));
    });
    sock.on('error', () => {});
  });
  await new Promise(r => server.listen(0, '127.0.0.1', r));
  return { addr: '127.0.0.1:' + server.address().port, lines, close: () => new Promise(r => { server.close(r); server.closeAllConnections?.(); }) };
}

async function call(body, opts = {}, env = { ACTIVATE_LIMIT: allow }) {
  const res = await handleActivate(post(body, opts), env, { connect, allowLocal: true, waitMs: opts.waitMs ?? 2000 });
  return { status: res.status, body: await res.json(), headers: res.headers };
}

test('relay addresses: domains and public addresses only', () => {
  for (const ok of ['relay.example.com:22026', 'a.b:1', '8.8.8.8:65535', '[2001:db8::1]:22026', 'RELAY.Example.COM:22026']) assert.ok(parseRelay(ok), ok);
  for (const bad of ['relay.example.com', 'localhost:22026', '127.0.0.1:1', '10.0.0.1:1', '192.168.1.1:1', '172.16.0.1:1', '169.254.1.1:1', '100.64.0.1:1', '0.0.0.0:1', '224.0.0.1:1', '[::1]:1', '[fe80::1]:1', '[fc00::1]:1', 'a.b:0', 'a.b:65536', 'a.b:01', 'single:22026', 'a b.c:1', '<img src=x>.com:1', '1.2.3.400:1', 'a.b:1:2'])
    assert.equal(parseRelay(bad), null, bad);
  assert.deepEqual(parseRelay('localhost:9', true), { hostname: 'localhost', port: 9 });
});

test('requests that are not ours are turned away before any work', async () => {
  const l = link();
  const body = { relay: 'relay.example.com:22026', code: l.codeB32, fp16: l.fp16B32 };
  const touched = [];
  const env = new Proxy({ ACTIVATE_LIMIT: allow }, { get: (t, k) => { touched.push(k); return t[k]; } });
  assert.equal((await call(body, { origin: 'https://evil.example' }, env)).status, 400);
  assert.equal((await call(body, { origin: null }, env)).status, 400);
  assert.equal((await call(body, { type: 'text/plain' }, env)).status, 400);
  assert.equal((await call(body, { method: 'GET' }, env)).status, 400);
  assert.deepEqual(touched, [], 'nothing read from env');
  const limited = await call(body, {}, { ACTIVATE_LIMIT: { limit: async ({ key }) => ({ success: key !== '203.0.113.9' }) } });
  assert.deepEqual([limited.status, limited.body], [429, { error: 'limit' }]);
  assert.equal((await call(body, {}, {})).status, 503, 'no limiter, no service');
  // Only the limiter is touched: no KV, D1 or anything else.
  await call({ ...body, relay: 'nope' }, {}, env);
  assert.deepEqual([...new Set(touched)], ['ACTIVATE_LIMIT']);
});

test('malformed bodies are 400', async () => {
  const l = link();
  const good = { relay: 'relay.example.com:22026', code: l.codeB32, fp16: l.fp16B32 };
  for (const bad of [
    'not json', '[]', '{}', JSON.stringify({ ...good, extra: 1 }), JSON.stringify({ relay: good.relay, code: good.code }),
    JSON.stringify({ ...good, code: good.code.slice(1) }), JSON.stringify({ ...good, code: good.code.replace(/^./, '1') }),
    JSON.stringify({ ...good, fp16: good.fp16 + 'a' }), JSON.stringify({ ...good, relay: '10.0.0.1:22026' }),
    JSON.stringify({ ...good, relay: 7 }), JSON.stringify({ ...good, pad: 'x'.repeat(2000) }),
  ]) {
    const r = await call(bad);
    assert.deepEqual([r.status, r.body], [400, { error: 'bad request' }], bad.slice(0, 60));
    assert.equal(r.headers.get('Cache-Control'), 'no-store');
  }
});

test('a good reply with the right proof gives the key; invalid gives none', async () => {
  const l = link();
  const { seal } = await fromCode(l.code);
  const relay = await fakeRelay([async req => JSON.stringify({ ok: true, proof: await proof(seal, req.id) })]);
  try {
    const r = await call({ relay: relay.addr, code: l.codeB32, fp16: l.fp16B32 });
    assert.equal(r.status, 200);
    assert.equal(r.body.endpoint, relay.addr);
    assert.match(r.body.key, /^rapp[a-z2-7]{52}$/);
    // The key carries the relay's fingerprint prefix, and its hash is what went into the box.
    const raw = b32decode(r.body.key.slice(4));
    assert.equal(hex(raw.subarray(0, 16)), hex(l.fp.subarray(0, 16)));
    const req = JSON.parse(relay.lines[0]);
    assert.deepEqual(Object.keys(req).sort(), ['box', 'id', 'op']);
    assert.equal(req.id, (await fromCode(l.code)).id);
  } finally {
    await relay.close();
  }
  const invalid = await fakeRelay([() => '{"ok":false,"error":"invalid"}']);
  try {
    const r = await call({ relay: invalid.addr, code: l.codeB32, fp16: l.fp16B32 });
    assert.deepEqual([r.status, r.body], [410, { error: 'invalid' }]);
  } finally {
    await invalid.close();
  }
});

test('whatever goes wrong with the relay, the page hears the same thing', async () => {
  const l = link();
  const body = addr => ({ relay: addr, code: l.codeB32, fp16: l.fp16B32 });
  const cases = {
    busy: [() => '{"ok":false,"error":"busy"}'],
    'bad request': [() => '{"ok":false,"error":"bad request"}'],
    'wrong proof': [() => JSON.stringify({ ok: true, proof: '00'.repeat(32) })],
    'no proof': [() => '{"ok":true}'],
    garbage: [() => 'HTTP/1.1 400 Bad Request'],
    'hangs up twice': [null, null],
    silent: ['hang', 'hang'],
  };
  const seen = new Set();
  for (const [name, answers] of Object.entries(cases)) {
    const relay = await fakeRelay(answers);
    try {
      const r = await call(body(relay.addr), { waitMs: 300 });
      assert.equal(r.status, 503, name);
      seen.add(JSON.stringify(r.body));
      assert.equal(r.body.key, undefined, name);
    } finally {
      await relay.close();
    }
  }
  // Nobody listening.
  const closed = net.createServer();
  await new Promise(r => closed.listen(0, '127.0.0.1', r));
  const port = closed.address().port;
  await new Promise(r => closed.close(r));
  const r = await call(body('127.0.0.1:' + port), { waitMs: 300 });
  seen.add(JSON.stringify(r.body));
  assert.deepEqual([...seen], ['{"error":"unavailable"}']);
});

test('a closed port, a silent port and a garbled reply all take the same time', async () => {
  const l = link();
  const socket = start => ({ readable: new ReadableStream({ start }), writable: new WritableStream(), close() {} });
  const connects = {
    closed: () => { throw new Error('refused'); },
    silent: () => socket(() => {}),
    garbled: () => socket(c => c.enqueue(new TextEncoder().encode('HTTP/1.1 400 Bad Request\n'))),
  };
  const took = {};
  const seen = new Set();
  for (const [name, fake] of Object.entries(connects)) {
    const t0 = performance.now();
    const res = await handleActivate(post({ relay: 'relay.example.com:22026', code: l.codeB32, fp16: l.fp16B32 }), { ACTIVATE_LIMIT: allow }, { connect: fake, waitMs: 100 });
    took[name] = performance.now() - t0;
    seen.add(res.status + ' ' + await res.text());
  }
  assert.deepEqual([...seen], ['503 {"error":"unavailable"}']);
  const times = Object.values(took);
  assert.ok(Math.min(...times) >= 200, JSON.stringify(took));
  assert.ok(Math.max(...times) - Math.min(...times) < 50, JSON.stringify(took));
});

test('a lost reply is asked again with the very same line', async () => {
  const l = link();
  const { seal } = await fromCode(l.code);
  const relay = await fakeRelay([null, async req => JSON.stringify({ ok: true, proof: await proof(seal, req.id) })]);
  try {
    const r = await call({ relay: relay.addr, code: l.codeB32, fp16: l.fp16B32 });
    assert.equal(r.status, 200);
    assert.equal(relay.lines.length, 2);
    assert.equal(relay.lines[0], relay.lines[1]);
  } finally {
    await relay.close();
  }
  // A silent relay is waited for, then asked once more, the same way.
  const silent = await fakeRelay(['hang', async req => JSON.stringify({ ok: true, proof: await proof(seal, req.id) })]);
  try {
    const t0 = Date.now();
    const r = await call({ relay: silent.addr, code: l.codeB32, fp16: l.fp16B32 }, { waitMs: 300 });
    assert.equal(r.status, 200);
    assert.ok(Date.now() - t0 >= 300);
    assert.equal(silent.lines[0], silent.lines[1]);
  } finally {
    await silent.close();
  }
});

test('the page gets its headers; other paths are left alone', async () => {
  const assets = { fetch: async req => new Response('<html>' + new URL(req.url).pathname, { headers: { 'Content-Type': 'text/html', 'Referrer-Policy': 'strict-origin-when-cross-origin' } }) };
  for (const p of ['/activate', '/activate.html']) {
    const res = await handle(new Request(ORIGIN + p + '?relay=a.b:1'), { ASSETS: assets }, { connect });
    for (const [k, v] of Object.entries(PAGE_HEADERS)) assert.equal(res.headers.get(k), v, p + ' ' + k);
    assert.match(res.headers.get('Content-Security-Policy'), /frame-ancestors 'none'/);
    assert.equal(await res.text(), '<html>' + p);
  }
  const home = await handle(new Request(ORIGIN + '/'), { ASSETS: assets }, { connect });
  assert.equal(home.headers.get('Referrer-Policy'), 'strict-origin-when-cross-origin');
  assert.equal(home.headers.get('Content-Security-Policy'), null);
  const api = await handle(new Request(ORIGIN + '/api/activate'), { ASSETS: assets, ACTIVATE_LIMIT: allow }, { connect });
  assert.equal(api.status, 400);
});

// ---------------------------------------------------------------- against the real relay

function relayApi(dir, reqs) {
  const out = spawnSync(RELAY_BIN, ['--data', dir, 'api'], { input: reqs.map(r => JSON.stringify(r) + '\n').join(''), encoding: 'utf8', timeout: 20000 });
  return out.stdout.trim().split('\n').map(l => JSON.parse(l));
}

async function startRelay() {
  const dir = mkdtempSync(join(tmpdir(), 'rapp-activate-test-'));
  const p = spawn(RELAY_BIN, ['--data', dir], { env: { ...process.env, RAPP_RELAY_LISTEN: '127.0.0.1:0', RAPP_RELAY_TCP: '127.0.0.1:0' }, stdio: 'ignore' });
  for (let i = 0; i < 200; i++) {
    if (existsSync(join(dir, 'admin.sock'))) {
      const [info] = relayApi(dir, [{ cmd: 'info' }]);
      if (info?.ok) {
        const exited = new Promise(res => p.once('exit', res));
        // Gone before its directory goes: a relay still writing its audit would refill it.
        const stop = async () => { p.kill(); await exited; rmSync(dir, { recursive: true, force: true, maxRetries: 5 }); };
        return { dir, info, stop };
      }
    }
    await new Promise(r => setTimeout(r, 100));
  }
  p.kill();
  throw new Error('relay did not start');
}

test('end to end: the real relay takes the key, and a device enrolls with it', { skip: !existsSync(RELAY_BIN) && 'no rapp-relay binary' }, async () => {
  const r = await startRelay();
  try {
    const code = crypto.getRandomValues(new Uint8Array(32));
    const { id, seal } = await fromCode(code);
    const tenant = hex(crypto.getRandomValues(new Uint8Array(32)));
    const [inv] = relayApi(r.dir, [{ cmd: 'tenant_invite', tenant, id, seal: hex(seal) }]);
    assert.equal(inv.ok, true, JSON.stringify(inv));
    const fp16 = b32encode(Uint8Array.from(Buffer.from(r.info.fp, 'hex')).subarray(0, 16));
    const res = await call({ relay: r.info.tcp, code: b32encode(code), fp16 });
    assert.equal(res.status, 200, JSON.stringify(res.body));
    const key = res.body.key;
    // The relay keeps the hash of this key, nothing else of it.
    const root = b32decode(key.slice(4)).subarray(16);
    const want = hex(await sha256(await hkdf(root, 'rapp join/1')));
    assert.equal(readFileSync(join(r.dir, 'users', tenant, 'join'), 'utf8').trim(), want);
    assert.equal(relayApi(r.dir, [{ cmd: 'tenant_get', tenant }])[0].state, 'active');
    // Used: the same link again is invalid (a new key, so not a repeat).
    const again = await call({ relay: r.info.tcp, code: b32encode(code), fp16 });
    assert.deepEqual([again.status, again.body], [410, { error: 'invalid' }]);
    // Nothing of the key or the code on the volume.
    const all = [];
    const walk = d => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else if (e.isFile()) all.push(readFileSync(p, 'latin1')); } };
    walk(r.dir);
    // (The activation record keeps the seal key, which only opens this one box and proves it, §8.6.)
    for (const [name, secret] of [['key', key], ['code', b32encode(code)], ['code hex', hex(code)], ['root', hex(root)]]) assert.ok(!all.some(t => t.includes(secret)), 'volume holds the ' + name);
    if (existsSync(PROBE_BIN)) {
      const dev = spawnSync(PROBE_BIN, [r.info.listen, key], { encoding: 'utf8', timeout: 20000 });
      assert.match(dev.stdout, /enrolled/, dev.stderr);
    }
  } finally {
    await r.stop();
  }
});
