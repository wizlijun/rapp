// Local preview of the site with a working /api/trial (not deployed).
//   node website/dev-server.mjs [--port 4173]
// The admin key is TRIAL_ADMIN_KEY, or "dev-key-dev-key-dev-key-dev-key-0" when unset.

import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname } from 'node:path';
import { handleTrial, isTrial } from './trial-api.mjs';
import { fakeTrialLog } from './trial-log-fake.mjs';

const args = process.argv.slice(2);
const opt = (name, fallback) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : fallback; };
const port = Number(opt('--port', 4173));
const env = {
  TRIAL_LOG: fakeTrialLog().binding,
  ACTIVATE_LIMIT: { limit: async () => ({ success: true }) },
  TRIAL_ADMIN_KEY: process.env.TRIAL_ADMIN_KEY || 'dev-key-dev-key-dev-key-dev-key-0',
};
const TYPES = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript', '.mjs': 'text/javascript', '.json': 'application/json', '.sh': 'text/plain' };
const root = new URL('./', import.meta.url);

createServer(async (req, res) => {
  const url = new URL(req.url, `http://${req.headers.host}`);
  try {
    if (isTrial(url.pathname)) {
      const chunks = [];
      for await (const c of req) chunks.push(c);
      const headers = new Headers(Object.entries(req.headers).map(([k, v]) => [k, String(v)]));
      if (req.method === 'POST' && !headers.has('origin')) headers.set('origin', url.origin);
      const body = chunks.length ? Buffer.concat(chunks) : undefined;
      const out = await handleTrial(new Request(url, { method: req.method, headers, body }), env);
      res.writeHead(out.status, Object.fromEntries(out.headers));
      res.end(Buffer.from(await out.arrayBuffer()));
      return;
    }
    const path = url.pathname === '/' ? '/index.html' : url.pathname;
    if (path.includes('..')) throw new Error('bad path');
    const data = await readFile(new URL('.' + path, root));
    res.writeHead(200, { 'Content-Type': TYPES[extname(path)] || 'application/octet-stream', 'Cache-Control': 'no-store' });
    res.end(data);
  } catch {
    res.writeHead(404).end('not found');
  }
}).listen(port, '127.0.0.1', () => console.log(`http://127.0.0.1:${port}/`));
