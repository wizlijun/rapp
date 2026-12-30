// The push gateway (spec 2026-12-27 push §6, §6.1): the only holder of the APNs key.
//
// POST /api/push/v1/ticket {token, env, platform}: the phone trades its APNs device token for a
//   ticket, which it hands to its own computers. A ticket is the token sealed by this gateway, so a
//   computer holding one never sees the token.
// POST /api/push/v1/send {ticket, n, r?, c?, k?}: a computer asks for "n things need you" on that phone.
//   The gateway writes the notification itself; callers fill in only the count n, an opaque r
//   (passed through, only the phone can read it), a collapse id c and the kind k: none for things
//   that wait, "sec" for the security check ("Security check: n things need you"; security patrol
//   spec §6.2, Q4). Any other k is bad_request.
//
// Tickets: AES-256-GCM. The key is derived from the PUSH_TICKET_SECRET secret (base64, at least 32
// bytes) with HKDF-SHA256, empty salt, info "rapp push ticket/1". A ticket is
// base64url(12-byte random nonce || ciphertext with tag) of JSON {t: token, e: "prod"|"dev",
// i: issued (unix seconds), v: 1}. Tickets older than 30 days are answered {gone: true}.
//
// APNs: token auth, an ES256 JWT signed with APNS_KEY_P8 (PKCS#8 PEM) under APNS_KEY_ID and
// APNS_TEAM_ID, reused for 50 minutes (Apple wants no refresh more often than every 20 minutes,
// and takes a JWT for 60).
//
// What the gateway sees is only the caller's address, the ticket, n and the time (§6.1). Nothing is
// logged and nothing is stored: no console output, no key-value store, database or Durable Object. The rate limit is
// Cloudflare's binding (PUSH_LIMIT), counted per address for tickets and per ticket hash for sends.
// Kept apart from worker.mjs so node can test it; fetch and the clock come in as deps.

const MAX_BODY = 4096;
const TICKET_MAX_AGE = 30 * 86400;
const JWT_REUSE_MS = 50 * 60 * 1000;
const APNS_WAIT_MS = 10000;
const TOPIC = 'com.rapphub.rapp';
const HOSTS = { prod: 'api.push.apple.com', dev: 'api.sandbox.push.apple.com' };
const TICKET_INFO = 'rapp push ticket/1';
const TOKEN = /^(?:[0-9a-f]{2}){32,100}$/;
const B64URL = /^[A-Za-z0-9_-]+$/;
const COLLAPSE = /^[A-Za-z0-9_-]{1,64}$/;
const SECRETS = ['APNS_KEY_P8', 'APNS_KEY_ID', 'APNS_TEAM_ID', 'PUSH_TICKET_SECRET'];

const enc = new TextEncoder();
const dec = new TextDecoder();

/** JSON reply; never cached. */
function reply(status, body, extra = {}) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff', ...extra },
  });
}
const BAD = () => reply(400, { error: 'bad_request' });
const BAD_TICKET = () => reply(400, { error: 'bad_ticket' });
const BUSY = () => reply(429, { error: 'busy' });
const APNS = () => reply(502, { error: 'apns' });
const NOT_SET_UP = () => reply(503, { error: 'push_not_set_up' });
const GONE = () => reply(200, { gone: true });

const b64url = bytes => {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
};
/** Bytes of a base64 or base64url string; throws on anything else. */
function unb64(s) {
  const t = s.replace(/-/g, '+').replace(/_/g, '/');
  return Uint8Array.from(atob(t + '='.repeat((4 - (t.length % 4)) % 4)), c => c.charCodeAt(0));
}

/** The JSON object in the body, or null: JSON content type, at most MAX_BODY. */
async function readJson(request) {
  if (!(request.headers.get('Content-Type') || '').toLowerCase().startsWith('application/json')) return null;
  if (Number(request.headers.get('Content-Length') || 0) > MAX_BODY) return null;
  try {
    const text = await request.text();
    if (text.length > MAX_BODY) return null;
    const body = JSON.parse(text);
    return body && typeof body === 'object' && !Array.isArray(body) ? body : null;
  } catch {
    return null;
  }
}

const onlyKeys = (body, need, may = []) =>
  need.every(k => k in body) && Object.keys(body).every(k => need.includes(k) || may.includes(k));

/** Whether the limiter lets key through; no binding means no limit (tests, local runs). */
async function allowed(env, key) {
  const limiter = env.PUSH_LIMIT;
  if (!limiter) return true;
  try {
    const { success } = await limiter.limit({ key });
    return success === true;
  } catch {
    return false;
  }
}

/** The AES-GCM key for tickets, or null when PUSH_TICKET_SECRET is not 32+ bytes of base64. */
async function ticketKey(env) {
  let raw;
  try {
    raw = unb64(String(env.PUSH_TICKET_SECRET).trim());
  } catch {
    return null;
  }
  if (raw.length < 32) return null;
  const ikm = await crypto.subtle.importKey('raw', raw, 'HKDF', false, ['deriveKey']);
  return crypto.subtle.deriveKey(
    { name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(0), info: enc.encode(TICKET_INFO) },
    ikm, { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'],
  );
}

/** {t, e, i} from a ticket, or null when it is not one of ours. */
async function openTicket(key, ticket) {
  try {
    const bytes = unb64(ticket);
    if (bytes.length < 12 + 16 + 2) return null;
    const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: bytes.subarray(0, 12) }, key, bytes.subarray(12));
    const p = JSON.parse(dec.decode(plain));
    if (!p || p.v !== 1 || typeof p.t !== 'string' || !TOKEN.test(p.t) || !(p.e in HOSTS) || !Number.isInteger(p.i)) return null;
    return p;
  } catch {
    return null;
  }
}

async function sha256Hex(s) {
  const d = new Uint8Array(await crypto.subtle.digest('SHA-256', enc.encode(s)));
  return [...d].map(b => b.toString(16).padStart(2, '0')).join('');
}

// The provider JWT, per key id and team: {jwt, at (ms)}. Module scope, so it lives as long as
// this Worker instance does.
const jwts = new Map();

/** A provider JWT, made anew when the cached one is 50 minutes old; null when the key will not import. */
async function providerJwt(env, now) {
  const id = env.APNS_KEY_ID + '|' + env.APNS_TEAM_ID;
  const hit = jwts.get(id);
  if (hit && now >= hit.at && now - hit.at < JWT_REUSE_MS) return hit.jwt;
  let key;
  try {
    const pem = String(env.APNS_KEY_P8).replace(/\\n/g, '\n').replace(/-----[A-Z ]+-----/g, '').replace(/\s+/g, '');
    key = await crypto.subtle.importKey('pkcs8', unb64(pem), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['sign']);
  } catch {
    return null;
  }
  const head = b64url(enc.encode(JSON.stringify({ alg: 'ES256', kid: env.APNS_KEY_ID })));
  const claims = b64url(enc.encode(JSON.stringify({ iss: env.APNS_TEAM_ID, iat: Math.floor(now / 1000) })));
  // WebCrypto signs ECDSA as raw r||s (IEEE P1363), which is what JWS ES256 wants.
  const sig = await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, key, enc.encode(head + '.' + claims));
  const jwt = head + '.' + claims + '.' + b64url(new Uint8Array(sig));
  jwts.set(id, { jwt, at: now });
  return jwt;
}

async function ticket(request, env, deps) {
  const who = request.headers.get('CF-Connecting-IP') || 'unknown';
  if (!(await allowed(env, 'ticket:' + who))) return BUSY();
  const body = await readJson(request);
  if (!body || !onlyKeys(body, ['token', 'env', 'platform'])) return BAD();
  const { token, env: where, platform } = body;
  if (typeof token !== 'string' || !TOKEN.test(token.toLowerCase())) return BAD();
  if (!(typeof where === 'string' && where in HOSTS) || platform !== 'ios') return BAD();
  const key = await ticketKey(env);
  if (!key) return NOT_SET_UP();
  const plain = enc.encode(JSON.stringify({ t: token.toLowerCase(), e: where, i: Math.floor(deps.now() / 1000), v: 1 }));
  const nonce = crypto.getRandomValues(new Uint8Array(12));
  const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv: nonce }, key, plain));
  const out = new Uint8Array(12 + sealed.length);
  out.set(nonce);
  out.set(sealed, 12);
  return reply(200, { ticket: b64url(out) });
}

async function send(request, env, deps) {
  const body = await readJson(request);
  if (!body || !onlyKeys(body, ['ticket', 'n'], ['r', 'c', 'k'])) return BAD();
  const { ticket: t, n, r, c, k } = body;
  if (k !== undefined && k !== 'sec') return BAD();
  if (typeof t !== 'string' || t.length < 1 || t.length > 1024) return BAD();
  if (!Number.isInteger(n) || n < 1 || n > 99) return BAD();
  if (r !== undefined && !(typeof r === 'string' && r.length <= 256 && B64URL.test(r))) return BAD();
  if (c !== undefined && !(typeof c === 'string' && COLLAPSE.test(c))) return BAD();
  if (!(await allowed(env, 'send:' + (await sha256Hex(t))))) return BUSY();

  const key = await ticketKey(env);
  if (!key) return NOT_SET_UP();
  const p = await openTicket(key, t);
  if (!p) return BAD_TICKET();
  const now = deps.now();
  const nowS = Math.floor(now / 1000);
  if (nowS - p.i > TICKET_MAX_AGE) return GONE();

  const jwt = await providerJwt(env, now);
  if (!jwt) return NOT_SET_UP();
  // One: its own words ("Something needs you"); more: the count goes in (the app's strings, so no words pass here).
  const [oneKey, moreKey, thread] = k === 'sec' ? ['PUSH_SEC_ONE', 'PUSH_SEC', 'sec'] : ['PUSH_NEEDS_ONE', 'PUSH_NEEDS', 'needs'];
  const alert = n === 1 ? { 'title-loc-key': 'PUSH_TITLE', 'loc-key': oneKey } : { 'title-loc-key': 'PUSH_TITLE', 'loc-key': moreKey, 'loc-args': [String(n)] };
  const payload = { aps: { alert, sound: 'default', 'thread-id': thread } };
  if (r !== undefined) payload.r = r;
  const headers = {
    authorization: 'bearer ' + jwt,
    'apns-topic': TOPIC,
    'apns-push-type': 'alert',
    'apns-priority': '10',
    'apns-expiration': String(nowS + 3600),
    'content-type': 'application/json',
  };
  if (c !== undefined) headers['apns-collapse-id'] = c;

  let res;
  try {
    res = await deps.fetch('https://' + HOSTS[p.e] + '/3/device/' + p.t, {
      method: 'POST',
      headers,
      body: JSON.stringify(payload),
      signal: AbortSignal.timeout(APNS_WAIT_MS),
    });
  } catch {
    return APNS();
  }
  if (res.status === 200) return reply(200, { ok: true });
  if (res.status === 410) return GONE();
  if (res.status === 429) return BUSY();
  let reason = '';
  if (res.status === 400 || res.status === 403) {
    try {
      reason = String(JSON.parse(await res.text())?.reason || '');
    } catch { /* no reason given */ }
  }
  if (res.status === 400 && (reason === 'BadDeviceToken' || reason === 'DeviceTokenNotForTopic')) return GONE();
  // A refused provider token: make a new one next time instead of waiting out the 50 minutes.
  if (res.status === 403) jwts.delete(env.APNS_KEY_ID + '|' + env.APNS_TEAM_ID);
  return APNS();
}

const ROUTES = { '/api/push/v1/ticket': ticket, '/api/push/v1/send': send };

/** Answers everything under /api/push/. deps: {fetch, now (ms)}. */
export async function handlePush(request, env, deps = {}) {
  const d = { fetch: deps.fetch ?? ((...a) => globalThis.fetch(...a)), now: deps.now ?? (() => Date.now()) };
  if (!env || SECRETS.some(k => typeof env[k] !== 'string' || env[k].trim() === '')) return NOT_SET_UP();
  const { pathname } = new URL(request.url);
  const route = ROUTES[pathname];
  if (!route) return reply(404, { error: 'not_found' });
  if (request.method !== 'POST') return reply(405, { error: 'method' }, { Allow: 'POST' });
  return route(request, env, d);
}

export const isPush = pathname => pathname.startsWith('/api/push/');
