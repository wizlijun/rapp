// The public relay trial: an append-only list of requests (spec 2026-12-11 public trial queue).
//
// POST /api/trial {email}: appends one line, "<ISO time> <email>", and never changes a line.
// GET /api/trial/file with "Authorization: Bearer <admin key>": the whole list as text, for
// `rapprelay-admin queue`. The key lives only in the Worker secret TRIAL_ADMIN_KEY and with the
// admin, who types it in; never in code.
//
// The list is kept in this Worker's own Durable Object (TrialLog, SQLite storage); nothing else is
// stored and nothing is logged. Kept apart from worker.mjs so node can test it.

const MAX_BODY = 1024;
/** A guard against floods, not a seat count: past this many lines, requests are turned away. */
export const MAX_LINES = 100000;
// Same rule as rapprelay-admin's check_email; both test against trial-email-cases.json.
const EMAIL = /^[a-z0-9][a-z0-9._%+-]{0,63}@[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+$/;

/** The normalized email, or null: a plain name@domain only. */
export function checkEmail(s) {
  if (typeof s !== 'string') return null;
  const e = s.trim().toLowerCase();
  return e.length <= 254 && EMAIL.test(e) ? e : null;
}

function reply(status, body) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff' },
  });
}
const BAD = () => reply(400, { error: 'bad request' });
const UNAVAILABLE = () => reply(503, { error: 'unavailable' });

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

/** Whether the request carries the admin key. Digests are compared, so timing says nothing. */
export async function isAdmin(request, env) {
  const key = env?.TRIAL_ADMIN_KEY;
  const got = /^Bearer (.+)$/.exec(request.headers.get('Authorization') || '')?.[1];
  if (typeof key !== 'string' || key.length < 32 || !got) return false;
  const enc = new TextEncoder();
  const [a, b] = await Promise.all([got, key].map(s => crypto.subtle.digest('SHA-256', enc.encode(s))));
  const x = new Uint8Array(a), y = new Uint8Array(b);
  let d = 0;
  for (let i = 0; i < x.length; i++) d |= x[i] ^ y[i];
  return d === 0;
}

const log = env => env.TRIAL_LOG.get(env.TRIAL_LOG.idFromName('requests'));

async function apply(request, env, now) {
  const url = new URL(request.url);
  if (request.headers.get('Origin') !== url.origin) return BAD();
  // The activation API's rate-limit binding, under keys of its own: no new resource.
  const limiter = env.ACTIVATE_LIMIT;
  if (!limiter) return UNAVAILABLE();
  const who = request.headers.get('CF-Connecting-IP') || 'unknown';
  const { success } = await limiter.limit({ key: 'trial:' + who });
  if (!success) return reply(429, { error: 'limit' });
  const body = await readJson(request);
  if (!body || Object.keys(body).join(',') !== 'email') return BAD();
  const email = checkEmail(body.email);
  if (!email) return reply(400, { error: 'email' });
  const res = await log(env).fetch('https://trial-log/append', { method: 'POST', body: `${now().toISOString()} ${email}` });
  if (res.status !== 200) return UNAVAILABLE();
  return reply(200, { ok: true });
}

/** Answers /api/trial and /api/trial/file; deps.now for tests. */
export async function handleTrial(request, env, deps = {}) {
  const now = deps.now ?? (() => new Date());
  const { pathname } = new URL(request.url);
  if (!env?.TRIAL_LOG) return UNAVAILABLE();
  if (pathname === '/api/trial' && request.method === 'POST') return apply(request, env, now);
  if (pathname === '/api/trial/file' && request.method === 'GET') {
    if (!(await isAdmin(request, env))) return reply(401, { error: 'unauthorized' });
    const res = await log(env).fetch('https://trial-log/read');
    return new Response(await res.text(), {
      status: 200,
      headers: { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff' },
    });
  }
  return reply(404, { error: 'not found' });
}

export const isTrial = pathname => pathname === '/api/trial' || pathname.startsWith('/api/trial/');

/**
 * The list itself: a Durable Object with SQLite storage, one per Worker (named "requests").
 * Only appends; there is no way to change or delete a line from outside.
 */
export class TrialLog {
  constructor(state) {
    this.sql = state.storage.sql;
    this.sql.exec('CREATE TABLE IF NOT EXISTS lines (n INTEGER PRIMARY KEY, line TEXT NOT NULL)');
  }

  async fetch(request) {
    const { pathname } = new URL(request.url);
    if (pathname === '/append' && request.method === 'POST') {
      const line = await request.text();
      if (line.length > 300 || /[\r\n]/.test(line)) return new Response('bad', { status: 400 });
      const { c } = this.sql.exec('SELECT count(*) AS c FROM lines').one();
      if (c >= MAX_LINES) return new Response('full', { status: 507 });
      this.sql.exec('INSERT INTO lines (line) VALUES (?)', line);
      return new Response('ok');
    }
    if (pathname === '/read') {
      const rows = this.sql.exec('SELECT line FROM lines ORDER BY n').toArray();
      return new Response(rows.map(r => r.line + '\n').join(''));
    }
    return new Response('not found', { status: 404 });
  }
}
