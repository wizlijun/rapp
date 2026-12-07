// POST /api/activate (spec 2026-12-03 relay multi-user §11.3): turns an activation link into a key.
//
// The Worker makes the key, seals its hash to the relay's activation entry over one TCP line
// (rust/relay/api/activate.md), checks the relay's proof, and hands the key to the page. Nothing is
// logged or stored: the key only lives in this request's memory.
//
// Kept apart from worker.mjs so node can test it: the socket API comes in as deps.connect.

import { b32decode, fromCode, makeKey, sealBox, proof, sameText } from './activate-crypto.mjs';

const MAX_BODY = 1024;
const MAX_LINE = 4096;
const WAIT_MS = 5000;
const enc = new TextEncoder();
const dec = new TextDecoder();

/** JSON reply; never cached. */
function reply(status, body) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff' },
  });
}

const BAD = () => reply(400, { error: 'bad request' });
// Connect failures, timeouts, busy, a wrong proof: one answer, so this cannot be used to tell
// whose port is open.
const UNAVAILABLE = () => reply(503, { error: 'unavailable' });

const DOMAIN = /^(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z](?:[a-z0-9-]{0,61}[a-z0-9])?$/;
const IPV4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;

function publicIPv4(parts) {
  const [a, b] = parts;
  if (parts.some(p => p > 255)) return false;
  return !(
    a === 0 || a === 10 || a === 127 || a >= 224 ||
    (a === 100 && b >= 64 && b < 128) || (a === 169 && b === 254) || (a === 172 && b >= 16 && b < 32) ||
    (a === 192 && b === 168) || (a === 192 && b === 0) || (a === 198 && (b === 18 || b === 19))
  );
}

/** { hostname, port } for "host:port" when host is a domain or a public address, else null.
 * allowLocal lets tests use 127.0.0.1 and localhost. */
export function parseRelay(s, allowLocal = false) {
  if (typeof s !== 'string' || s.length > 300) return null;
  const m = /^(\[[0-9a-fA-F:.]+\]|[^:\[\]]+):(\d{1,5})$/.exec(s);
  if (!m) return null;
  const port = Number(m[2]);
  if (!(port >= 1 && port <= 65535) || m[2] !== String(port)) return null;
  let host = m[1].toLowerCase();
  if (allowLocal && (host === 'localhost' || host === '127.0.0.1')) return { hostname: host, port };
  if (host.startsWith('[')) {
    host = host.slice(1, -1);
    // Global unicast only (2000::/3).
    if (!/^[23][0-9a-f]{0,3}:/.test(host) || !/^[0-9a-f:]+$/.test(host) || host.split('::').length > 2) return null;
    return { hostname: host, port };
  }
  const v4 = IPV4.exec(host);
  if (v4) return publicIPv4(v4.slice(1).map(Number)) ? { hostname: host, port } : null;
  return DOMAIN.test(host) ? { hostname: host, port } : null;
}

const CODE = /^[a-z2-7]{52}$/;
const FP16 = /^[a-z2-7]{26}$/;

/** One line to the relay, one line back, within ms; null when nothing usable came back. */
async function exchange(connect, target, line, ms) {
  let socket;
  let timer;
  const timeout = new Promise(resolve => { timer = setTimeout(() => resolve(null), ms); });
  const work = (async () => {
    try {
      socket = connect(target);
      const writer = socket.writable.getWriter();
      await writer.write(enc.encode(line));
      writer.releaseLock();
      const reader = socket.readable.getReader();
      let got = new Uint8Array(0);
      for (;;) {
        const { value, done } = await reader.read();
        if (done) return null;
        const next = new Uint8Array(got.length + value.length);
        next.set(got);
        next.set(value, got.length);
        got = next;
        const nl = got.indexOf(10);
        if (nl >= 0) return JSON.parse(dec.decode(got.subarray(0, nl)));
        if (got.length > MAX_LINE) return null;
      }
    } catch {
      return null;
    }
  })();
  try {
    return await Promise.race([work, timeout]);
  } finally {
    clearTimeout(timer);
    try { socket?.close(); } catch { /* already gone */ }
  }
}

/**
 * deps: { connect, allowLocal?, waitMs? }. env.ACTIVATE_LIMIT is the Workers rate-limit binding
 * (10 a minute per address); without it every request is turned away.
 */
export async function handleActivate(request, env, deps) {
  const url = new URL(request.url);
  if (request.method !== 'POST') return BAD();
  if (request.headers.get('Origin') !== url.origin) return BAD();
  if (!(request.headers.get('Content-Type') || '').toLowerCase().startsWith('application/json')) return BAD();
  const limiter = env?.ACTIVATE_LIMIT;
  if (!limiter) return UNAVAILABLE();
  const who = request.headers.get('CF-Connecting-IP') || 'unknown';
  const { success } = await limiter.limit({ key: who });
  if (!success) return reply(429, { error: 'limit' });

  const len = Number(request.headers.get('Content-Length') || 0);
  if (len > MAX_BODY) return BAD();
  let body;
  try {
    const text = await request.text();
    if (text.length > MAX_BODY) return BAD();
    body = JSON.parse(text);
  } catch {
    return BAD();
  }
  if (!body || typeof body !== 'object' || Array.isArray(body)) return BAD();
  const keys = Object.keys(body).sort().join(',');
  if (keys !== 'code,fp16,relay') return BAD();
  const target = parseRelay(body.relay, deps.allowLocal);
  if (!target || typeof body.code !== 'string' || typeof body.fp16 !== 'string') return BAD();
  const code = body.code.toLowerCase();
  const fp16s = body.fp16.toLowerCase();
  if (!CODE.test(code) || !FP16.test(fp16s)) return BAD();
  let codeBytes, fp16;
  try {
    codeBytes = b32decode(code);
    fp16 = b32decode(fp16s);
  } catch {
    return BAD();
  }
  if (codeBytes.length !== 32 || fp16.length !== 16) return BAD();

  const { id, seal } = await fromCode(codeBytes);
  const { key, keyHash } = await makeKey(fp16, crypto.getRandomValues(new Uint8Array(16)));
  const box = await sealBox(seal, id, keyHash, crypto.getRandomValues(new Uint8Array(12)));
  const line = JSON.stringify({ op: 'activate', id, box }) + '\n';
  const want = await proof(seal, id);

  // No reply: the same line once more (the relay takes a repeat as the same activation).
  const ms = deps.waitMs ?? WAIT_MS;
  const until = performance.now() + 2 * ms;
  let answer = await exchange(deps.connect, target, line, ms);
  if (answer === null) answer = await exchange(deps.connect, target, line, ms);
  if (answer && answer.ok === true && sameText(answer.proof, want)) {
    return reply(200, { endpoint: body.relay, key });
  }
  if (answer && answer.ok === false && answer.error === 'invalid') return reply(410, { error: 'invalid' });
  // As long as two silent tries take: a quick "unavailable" would tell a closed port from an open one.
  // (A loop: timers may fire a moment early.)
  for (let left; (left = until - performance.now()) > 0;) await new Promise(r => setTimeout(r, Math.ceil(left)));
  return UNAVAILABLE();
}

/** Headers for the activation page (§11.2). */
export const PAGE_HEADERS = {
  'Cache-Control': 'no-store',
  'Referrer-Policy': 'no-referrer',
  'Content-Security-Policy': "default-src 'self'; frame-ancestors 'none'",
  'X-Content-Type-Options': 'nosniff',
};

const PAGE_PATHS = new Set(['/activate', '/activate/', '/activate.html']);

/** The site's fetch handler: the API, the page with its headers, everything else from the assets. */
export async function handle(request, env, deps) {
  const url = new URL(request.url);
  if (url.pathname === '/api/activate') return handleActivate(request, env, deps);
  const res = await env.ASSETS.fetch(request);
  if (!PAGE_PATHS.has(url.pathname)) return res;
  const out = new Response(res.body, res);
  for (const [k, v] of Object.entries(PAGE_HEADERS)) out.headers.set(k, v);
  return out;
}
