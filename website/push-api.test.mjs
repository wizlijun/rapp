// Tests for the push gateway (spec 2026-12-27 push §6, §6.1): a local simulation. A P-256 key made
// here stands in for the APNs .p8 key, and a fake fetch stands in for Apple; nothing leaves the
// machine. Whether Workers really reach APNs is checked live, once the owner says so.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { registerHooks } from 'node:module';
import { handlePush, isPush } from './push-api.mjs';

const ORIGIN = 'https://rapphub.com';
const TOKEN = 'a1b2c3d4'.repeat(8); // 64 hex chars, like a real APNs device token
const T0 = Date.UTC(2026, 11, 27, 9, 0, 0);
const DAY = 86400 * 1000;
const enc = new TextEncoder();
const dec = new TextDecoder();

const b64 = bytes => btoa(String.fromCharCode(...new Uint8Array(bytes)));
const b64url = bytes => b64(bytes).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const unb64url = s => Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (s.length % 4)) % 4)), c => c.charCodeAt(0));

const pair = await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify']);
const der = await crypto.subtle.exportKey('pkcs8', pair.privateKey);
const PEM = '-----BEGIN PRIVATE KEY-----\n' + b64(der).match(/.{1,64}/g).join('\n') + '\n-----END PRIVATE KEY-----\n';
const SECRET = b64(crypto.getRandomValues(new Uint8Array(32)));

let kids = 0;
/** A fresh env; every test gets its own Key ID so the JWT cache of one cannot leak into another. */
function makeEnv(over = {}) {
  return { APNS_KEY_P8: PEM, APNS_KEY_ID: 'KID' + String(++kids).padStart(7, '0'), APNS_TEAM_ID: 'T5G56DH47L', PUSH_TICKET_SECRET: SECRET, ...over };
}

/** A fake Apple: answers each request with answer(req) (default 200), records what it got. */
function fakeApns(answer = () => new Response(null, { status: 200 })) {
  const calls = [];
  const fetch = async (url, init) => {
    calls.push({ url: String(url), method: init.method, headers: { ...init.headers }, body: init.body });
    return answer(calls.at(-1));
  };
  return { calls, fetch };
}

function post(path, body, { type = 'application/json', method = 'POST', ip = '203.0.113.9' } = {}) {
  const headers = { 'CF-Connecting-IP': ip };
  if (type) headers['Content-Type'] = type;
  const hasBody = method !== 'GET' && method !== 'HEAD';
  return new Request(ORIGIN + path, { method, headers, body: hasBody ? (typeof body === 'string' ? body : JSON.stringify(body)) : undefined });
}

async function ticketFor(env, { token = TOKEN, envName = 'prod', at = T0 } = {}) {
  const res = await handlePush(post('/api/push/v1/ticket', { token, env: envName, platform: 'ios' }), env, { fetch: fakeApns().fetch, now: () => at });
  assert.equal(res.status, 200);
  return (await res.json()).ticket;
}

async function send(env, body, { apns = fakeApns(), at = T0, limiter } = {}) {
  const e = limiter ? { ...env, PUSH_LIMIT: limiter } : env;
  const res = await handlePush(post('/api/push/v1/send', body), e, { fetch: apns.fetch, now: () => at });
  return { res, json: await res.json(), apns };
}

test('isPush covers /api/push/ and nothing else', () => {
  for (const p of ['/api/push/v1/ticket', '/api/push/v1/send', '/api/push/x']) assert.equal(isPush(p), true, p);
  for (const p of ['/api/push', '/api/pushy', '/api/activate', '/push/v1/send', '/']) assert.equal(isPush(p), false, p);
});

test('a ticket is AES-256-GCM under a key derived with HKDF-SHA256 from PUSH_TICKET_SECRET', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env, { envName: 'dev' });
  assert.match(ticket, /^[A-Za-z0-9_-]+$/);
  assert.doesNotMatch(ticket, new RegExp(TOKEN.slice(0, 16)), 'the device token is not readable in the ticket');
  // Decrypt it the documented way: HKDF-SHA256 (empty salt, info "rapp push ticket/1") → AES-256-GCM,
  // ticket = base64url(12-byte nonce || ciphertext).
  const raw = Uint8Array.from(atob(SECRET), c => c.charCodeAt(0));
  const ikm = await crypto.subtle.importKey('raw', raw, 'HKDF', false, ['deriveKey']);
  const key = await crypto.subtle.deriveKey({ name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(0), info: enc.encode('rapp push ticket/1') }, ikm, { name: 'AES-GCM', length: 256 }, false, ['decrypt']);
  const bytes = unb64url(ticket);
  const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: bytes.subarray(0, 12) }, key, bytes.subarray(12));
  assert.deepEqual(JSON.parse(dec.decode(plain)), { t: TOKEN, e: 'dev', i: T0 / 1000, v: 1 });
  // Two tickets for the same token differ (fresh nonce each time).
  assert.notEqual(await ticketFor(env, { envName: 'dev' }), ticket);
});

test('ticket round trip: send reaches the token inside the ticket', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env, { token: TOKEN.toUpperCase() });
  const { res, json, apns } = await send(env, { ticket, n: 1 });
  assert.equal(res.status, 200);
  assert.deepEqual(json, { ok: true });
  assert.equal(apns.calls.length, 1);
  assert.equal(apns.calls[0].url, 'https://api.push.apple.com/3/device/' + TOKEN, 'token lower-cased');
});

test('ticket requests are checked strictly', async () => {
  const env = makeEnv();
  const ok = { token: TOKEN, env: 'prod', platform: 'ios' };
  const cases = [
    { ...ok, token: 'a'.repeat(62) },
    { ...ok, token: 'a'.repeat(202) },
    { ...ok, token: 'a'.repeat(65) },
    { ...ok, token: 'g'.repeat(64) },
    { ...ok, token: 64 },
    { ...ok, env: 'staging' },
    { ...ok, platform: 'android' },
    { ...ok, extra: 1 },
    { token: TOKEN, env: 'prod' },
    [ok],
    '{"token":',
    'null',
  ];
  for (const body of cases) {
    const res = await handlePush(post('/api/push/v1/ticket', body), env, { fetch: fakeApns().fetch, now: () => T0 });
    assert.equal(res.status, 400, JSON.stringify(body));
    assert.deepEqual(await res.json(), { error: 'bad_request' });
  }
  for (const req of [
    post('/api/push/v1/ticket', ok, { type: 'text/plain' }),
    post('/api/push/v1/ticket', ok, { type: null }),
    post('/api/push/v1/ticket', JSON.stringify({ ...ok, pad: 'x'.repeat(4100) })),
  ]) {
    const res = await handlePush(req, env, { fetch: fakeApns().fetch, now: () => T0 });
    assert.equal(res.status, 400);
    assert.deepEqual(await res.json(), { error: 'bad_request' });
  }
  const longest = await handlePush(post('/api/push/v1/ticket', { ...ok, token: 'ab'.repeat(100) }), env, { fetch: fakeApns().fetch, now: () => T0 });
  assert.equal(longest.status, 200, '200 hex chars is still fine');
});

test('a tampered, foreign or garbled ticket is bad_ticket and reaches nobody', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const i = 20;
  const flipped = ticket.slice(0, i) + (ticket[i] === 'A' ? 'B' : 'A') + ticket.slice(i + 1);
  const other = await ticketFor(makeEnv({ PUSH_TICKET_SECRET: b64(crypto.getRandomValues(new Uint8Array(32))) }));
  for (const t of [flipped, ticket.slice(0, -2), other, 'AAAA', '!!!!not-base64!!!!', 'A'.repeat(40)]) {
    const { res, json, apns } = await send(env, { ticket: t, n: 1 });
    assert.equal(res.status, 400, t);
    assert.deepEqual(json, { error: 'bad_ticket' });
    assert.equal(apns.calls.length, 0);
  }
  for (const t of ['', 5, null, 'A'.repeat(1025)]) {
    const { res, json } = await send(env, { ticket: t, n: 1 });
    assert.equal(res.status, 400);
    assert.deepEqual(json, { error: 'bad_request' }, 'not even ticket-shaped');
  }
});

test('a ticket older than 30 days is gone without asking Apple', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env, { at: T0 });
  const late = await send(env, { ticket, n: 2 }, { at: T0 + 30 * DAY + 1000 });
  assert.equal(late.res.status, 200);
  assert.deepEqual(late.json, { gone: true });
  assert.equal(late.apns.calls.length, 0);
  const inTime = await send(env, { ticket, n: 2 }, { at: T0 + 29 * DAY });
  assert.deepEqual(inTime.json, { ok: true });
});

test('the JWT is ES256 with the key id, team and time, and verifies with the public key', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const { apns } = await send(env, { ticket, n: 1 }, { at: T0 + 5500 });
  const auth = apns.calls[0].headers.authorization;
  assert.match(auth, /^bearer [A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$/);
  const [h, c, s] = auth.slice(7).split('.');
  assert.deepEqual(JSON.parse(dec.decode(unb64url(h))), { alg: 'ES256', kid: env.APNS_KEY_ID });
  assert.deepEqual(JSON.parse(dec.decode(unb64url(c))), { iss: 'T5G56DH47L', iat: Math.floor((T0 + 5500) / 1000) });
  const sig = unb64url(s);
  assert.equal(sig.length, 64, 'raw r||s, as JWS wants');
  const good = await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, pair.publicKey, sig, enc.encode(h + '.' + c));
  assert.equal(good, true);
});

test('the JWT is reused for 50 minutes, then made anew; Apple refusing it drops it at once', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const auth = async (at, apns) => (await send(env, { ticket, n: 1 }, { at, apns })).apns.calls.at(-1).headers.authorization;
  const first = await auth(T0);
  assert.equal(await auth(T0 + 49 * 60 * 1000), first);
  const later = await auth(T0 + 51 * 60 * 1000);
  assert.notEqual(later, first);
  const refused = fakeApns(() => new Response('{"reason":"ExpiredProviderToken"}', { status: 403 }));
  const r = await send(env, { ticket, n: 1 }, { at: T0 + 52 * 60 * 1000, apns: refused });
  assert.equal(r.res.status, 502);
  assert.notEqual(await auth(T0 + 53 * 60 * 1000), later, 'a 403 forgets the cached JWT');
});

test('the APNs request: URL per environment, headers, and the fixed body', async () => {
  const env = makeEnv();
  const r = 'cGF5bG9hZC1vbmx5LXRoZS1waG9uZS1jYW4tcmVhZA';
  for (const [envName, host] of [['prod', 'api.push.apple.com'], ['dev', 'api.sandbox.push.apple.com']]) {
    const ticket = await ticketFor(env, { envName });
    const { json, apns } = await send(env, { ticket, n: 3, r, c: 'host_7f3a-9' }, { at: T0 + 1234 });
    assert.deepEqual(json, { ok: true });
    const call = apns.calls[0];
    assert.equal(call.method, 'POST');
    assert.equal(call.url, 'https://' + host + '/3/device/' + TOKEN);
    const { authorization, ...rest } = call.headers;
    assert.ok(authorization);
    assert.deepEqual(rest, {
      'apns-topic': 'com.rapphub.rapp',
      'apns-push-type': 'alert',
      'apns-priority': '10',
      'apns-collapse-id': 'host_7f3a-9',
      'apns-expiration': String(Math.floor((T0 + 1234) / 1000) + 3600),
      'content-type': 'application/json',
    });
    assert.equal(call.body, '{"aps":{"alert":{"title-loc-key":"PUSH_TITLE","loc-key":"PUSH_NEEDS","loc-args":["3"]},"sound":"default","thread-id":"needs"},"r":"' + r + '"}');
  }
});

test('without r or c the body has no "r" and there is no collapse id', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const { apns } = await send(env, { ticket, n: 99 });
  assert.equal(apns.calls[0].body, '{"aps":{"alert":{"title-loc-key":"PUSH_TITLE","loc-key":"PUSH_NEEDS","loc-args":["99"]},"sound":"default","thread-id":"needs"}}');
  assert.equal('apns-collapse-id' in apns.calls[0].headers, false);
});

test('one need has its own words and no count', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const { apns } = await send(env, { ticket, n: 1 });
  assert.equal(apns.calls[0].body, '{"aps":{"alert":{"title-loc-key":"PUSH_TITLE","loc-key":"PUSH_NEEDS_ONE"},"sound":"default","thread-id":"needs"}}');
});

test('k=sec 用安全巡检那句', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const one = await send(env, { ticket, n: 1, k: 'sec', c: 'host_7f3a-9-sec' });
  assert.deepEqual(one.json, { ok: true });
  assert.equal(one.apns.calls[0].body, '{"aps":{"alert":{"title-loc-key":"PUSH_TITLE","loc-key":"PUSH_SEC_ONE"},"sound":"default","thread-id":"sec"}}');
  assert.equal(one.apns.calls[0].headers['apns-collapse-id'], 'host_7f3a-9-sec');
  const more = await send(env, { ticket, n: 3, k: 'sec' });
  assert.equal(more.apns.calls[0].body, '{"aps":{"alert":{"title-loc-key":"PUSH_TITLE","loc-key":"PUSH_SEC","loc-args":["3"]},"sound":"default","thread-id":"sec"}}');
});

test('k 是别的值回 400', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  for (const k of ['needs', 'SEC', '', 7, null, ['sec']]) {
    const { res, json, apns } = await send(env, { ticket, n: 1, k });
    assert.equal(res.status, 400, JSON.stringify(k));
    assert.deepEqual(json, { error: 'bad_request' });
    assert.equal(apns.calls.length, 0);
  }
});

test('n, r and c outside their shapes are bad_request', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const cases = [
    { ticket, n: 0 }, { ticket, n: 100 }, { ticket, n: 1.5 }, { ticket, n: '3' }, { ticket }, { ticket, n: -1 },
    { ticket, n: 1, r: 'x'.repeat(257) }, { ticket, n: 1, r: 'a+b/c=' }, { ticket, n: 1, r: '' }, { ticket, n: 1, r: 7 },
    { ticket, n: 1, c: 'x'.repeat(65) }, { ticket, n: 1, c: 'a b' }, { ticket, n: 1, c: '' },
    { ticket, n: 1, extra: true }, { n: 1 },
  ];
  for (const body of cases) {
    const { res, json, apns } = await send(env, body);
    assert.equal(res.status, 400, JSON.stringify(body));
    assert.deepEqual(json, { error: 'bad_request' });
    assert.equal(apns.calls.length, 0);
  }
  const edge = await send(env, { ticket, n: 1, r: 'x'.repeat(256), c: 'x'.repeat(64) });
  assert.deepEqual(edge.json, { ok: true });
});

test('Apple saying the token is dead is gone', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  for (const answer of [
    () => new Response('{"reason":"Unregistered","timestamp":1}', { status: 410 }),
    () => new Response('{"reason":"BadDeviceToken"}', { status: 400 }),
    () => new Response('{"reason":"DeviceTokenNotForTopic"}', { status: 400 }),
  ]) {
    const { res, json } = await send(env, { ticket, n: 1 }, { apns: fakeApns(answer) });
    assert.equal(res.status, 200);
    assert.deepEqual(json, { gone: true });
  }
});

test('other Apple failures are 502 apns, busy is 429, and nothing of Apple or the token leaks', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const cases = [
    [() => new Response('{"reason":"InternalServerError","secret":"' + TOKEN + '"}', { status: 500 }), 502, { error: 'apns' }],
    [() => new Response('{"reason":"BadCollapseId"}', { status: 400 }), 502, { error: 'apns' }],
    [() => new Response('not json', { status: 400 }), 502, { error: 'apns' }],
    [() => new Response('{"reason":"ServiceUnavailable"}', { status: 503 }), 502, { error: 'apns' }],
    [() => new Response('{"reason":"TooManyRequests"}', { status: 429 }), 429, { error: 'busy' }],
    [() => { throw new TypeError('network down ' + TOKEN); }, 502, { error: 'apns' }],
  ];
  for (const [answer, status, want] of cases) {
    const res = await handlePush(post('/api/push/v1/send', { ticket, n: 1 }), env, { fetch: fakeApns(answer).fetch, now: () => T0 });
    assert.equal(res.status, status);
    const text = await res.text();
    assert.deepEqual(JSON.parse(text), want);
    assert.doesNotMatch(text, /reason|a1b2c3d4|network/);
  }
});

test('without all four secrets every /api/push/* path is 503 push_not_set_up', async () => {
  const full = makeEnv();
  const ticket = await ticketFor(full);
  for (const name of ['APNS_KEY_P8', 'APNS_KEY_ID', 'APNS_TEAM_ID', 'PUSH_TICKET_SECRET']) {
    const env = { ...full };
    delete env[name];
    const apns = fakeApns();
    for (const req of [
      post('/api/push/v1/ticket', { token: TOKEN, env: 'prod', platform: 'ios' }),
      post('/api/push/v1/send', { ticket, n: 1 }),
      post('/api/push/v9/other', {}),
      post('/api/push/v1/send', null, { method: 'GET' }),
    ]) {
      const res = await handlePush(req, env, { fetch: apns.fetch, now: () => T0 });
      assert.equal(res.status, 503, name + ' ' + req.url);
      assert.deepEqual(await res.json(), { error: 'push_not_set_up' });
    }
    assert.equal(apns.calls.length, 0);
  }
  const short = await handlePush(post('/api/push/v1/ticket', { token: TOKEN, env: 'prod', platform: 'ios' }), makeEnv({ PUSH_TICKET_SECRET: b64(new Uint8Array(16)) }), { fetch: fakeApns().fetch, now: () => T0 });
  assert.equal(short.status, 503, 'a ticket secret shorter than 32 bytes counts as not set up');
  const ticket2 = await ticketFor(full);
  const badKey = await send(makeEnv({ APNS_KEY_P8: '-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----' }), { ticket: ticket2, n: 1 });
  assert.equal(badKey.res.status, 503, 'a key that does not import is not set up either');
  assert.deepEqual(badKey.json, { error: 'push_not_set_up' });
});

test('the rate limit binding: tickets by address, sends by the ticket hash; over is 429 busy', async () => {
  const env = makeEnv();
  const ticket = await ticketFor(env);
  const keys = [];
  let allow = true;
  const limiter = { limit: async ({ key }) => { keys.push(key); return { success: allow }; } };
  const e = { ...env, PUSH_LIMIT: limiter };
  const t = await handlePush(post('/api/push/v1/ticket', { token: TOKEN, env: 'prod', platform: 'ios' }, { ip: '198.51.100.7' }), e, { fetch: fakeApns().fetch, now: () => T0 });
  assert.equal(t.status, 200);
  const ok = await send(env, { ticket, n: 1 }, { limiter });
  assert.deepEqual(ok.json, { ok: true });
  const hash = [...new Uint8Array(await crypto.subtle.digest('SHA-256', enc.encode(ticket)))].map(b => b.toString(16).padStart(2, '0')).join('');
  assert.equal(keys.length, 2);
  assert.match(keys[0], /198\.51\.100\.7$/);
  assert.match(keys[1], new RegExp(hash + '$'));
  assert.ok(!keys.some(k => k.includes(ticket)), 'the ticket itself is not the key');
  allow = false;
  const over = await send(env, { ticket, n: 1 }, { limiter });
  assert.equal(over.res.status, 429);
  assert.deepEqual(over.json, { error: 'busy' });
  assert.equal(over.apns.calls.length, 0);
  const overT = await handlePush(post('/api/push/v1/ticket', { token: TOKEN, env: 'prod', platform: 'ios' }), e, { fetch: fakeApns().fetch, now: () => T0 });
  assert.equal(overT.status, 429);
  assert.deepEqual(await overT.json(), { error: 'busy' });
});

test('only POST on the two paths; anything else under /api/push is 404; replies are never cached', async () => {
  const env = makeEnv();
  for (const method of ['GET', 'PUT', 'DELETE']) {
    const res = await handlePush(post('/api/push/v1/send', '{}', { method }), env, { fetch: fakeApns().fetch, now: () => T0 });
    assert.equal(res.status, 405, method);
    assert.equal(res.headers.get('Allow'), 'POST');
    assert.deepEqual(await res.json(), { error: 'method' });
  }
  for (const path of ['/api/push/v1', '/api/push/v2/send', '/api/push/v1/ticket/x']) {
    const res = await handlePush(post(path, {}), env, { fetch: fakeApns().fetch, now: () => T0 });
    assert.equal(res.status, 404, path);
    assert.equal(res.headers.get('Cache-Control'), 'no-store');
    assert.match(res.headers.get('Content-Type'), /^application\/json/);
  }
  const ticket = await ticketFor(env);
  const res = await handlePush(post('/api/push/v1/send', { ticket, n: 1 }), env, { fetch: fakeApns().fetch, now: () => T0 });
  assert.equal(res.headers.get('Cache-Control'), 'no-store');
});

test('nothing is logged and nothing is stored (§6.1)', async () => {
  const src = await readFile(new URL('./push-api.mjs', import.meta.url), 'utf8');
  assert.doesNotMatch(src, /console\./);
  assert.doesNotMatch(src, /\.storage\b|\bKV\b|\bD1\b|caches\./);
  const config = await readFile(new URL('./cloudflare.config.ts', import.meta.url), 'utf8');
  assert.doesNotMatch(config, /observability|logpush/i);
  // 东家配好推送 secret 并加回 cloudflare.config.ts 的 4 行 bindings.secret() 后恢复此断言（见 §12）
  assert.doesNotMatch(config, /APNS_KEY_P8:\s*["']|PUSH_TICKET_SECRET:\s*["']/);
  assert.match(config, /PUSH_LIMIT: bindings\.rateLimit\(/);
});

test('the prebuilt deploy (build.mjs) ships the gateway module and the same bindings', async () => {
  const build = await readFile(new URL('./build.mjs', import.meta.url), 'utf8');
  const list = JSON.parse(build.match(/const workerModules = (\[[^\]]*\]);/)[1].replace(/'/g, '"'));
  // Every module worker.mjs reaches with a relative import is in the bundle.
  const seen = new Set();
  const walk = async name => {
    if (seen.has(name)) return;
    seen.add(name);
    const text = await readFile(new URL('./' + name, import.meta.url), 'utf8');
    for (const [, dep] of text.matchAll(/from '\.\/([^']+)'/g)) await walk(dep);
  };
  await walk('worker.mjs');
  assert.deepEqual([...seen].filter(m => !list.includes(m)), []);
  assert.ok(list.includes('push-api.mjs'));
  // 东家配好推送 secret 并加回 build.mjs 的 4 行 secret 绑定后恢复此断言（见 §12）
  assert.doesNotMatch(build, /APNS_KEY_P8:\s*["']|PUSH_TICKET_SECRET:\s*["']/);
  assert.match(build, /PUSH_LIMIT: \{\s*type: 'rate-limit',\s*namespace: '2026122701',\s*simple: \{ limit: 6, period: 60 \}/);
  assert.doesNotMatch(build, /observability|logpush/i);
});

test('the site Worker sends /api/push/* to the gateway', async () => {
  // worker.mjs imports cloudflare:sockets, which node has not: stand in an empty module for it.
  registerHooks({
    resolve(specifier, context, next) {
      if (specifier === 'cloudflare:sockets') return { url: 'data:text/javascript,export const connect = () => { throw new Error("no sockets here"); };', shortCircuit: true };
      return next(specifier, context);
    },
  });
  const { default: worker } = await import('./worker.mjs');
  const assets = { fetch: async () => new Response('asset', { status: 200 }) };
  const res = await worker.fetch(post('/api/push/v1/ticket', { token: TOKEN, env: 'prod', platform: 'ios' }), { ASSETS: assets });
  assert.equal(res.status, 503, 'reaches the gateway, which has no secrets in this env');
  assert.deepEqual(await res.json(), { error: 'push_not_set_up' });
  const ok = await worker.fetch(post('/api/push/v1/ticket', { token: TOKEN, env: 'prod', platform: 'ios' }), { ASSETS: assets, ...makeEnv() });
  assert.equal(ok.status, 200);
  assert.match((await ok.json()).ticket, /^[A-Za-z0-9_-]+$/);
  const page = await worker.fetch(new Request(ORIGIN + '/index.html'), { ASSETS: assets });
  assert.equal(await page.text(), 'asset');
});
