// The activation page (spec 2026-12-03 relay multi-user §7.4, §11.2).
//
// Reads ?relay=<endpoint>#<code>.<fp16> and, after the user presses the button, asks
// /api/activate for a key. The part after # never reaches a server; nothing is stored in the
// browser; everything shown is written with textContent.

export const MESSAGES = {
  incomplete: '这个链接不完整，请从邮件里完整复制再打开。',
  invalid: '这个链接已经失效（超过 24 小时，或者已经用过）。请联系管理员重新发送。如果你没有用过它，说明别人可能用了，请告诉管理员。',
  unavailable: '暂时连不上服务器，请稍后再试。这个链接还没有用掉。',
};

const CODE = /^[a-z2-7]{52}$/;
const FP16 = /^[a-z2-7]{26}$/;
const RELAY = /^(\[[0-9a-fA-F:.]+\]|[A-Za-z0-9.-]+):\d{1,5}$/;

/** { relay, code, fp16 } from the address, or null when something is missing or malformed. */
export function parseLink(search, hash) {
  const relay = new URLSearchParams(search).get('relay');
  const frag = (hash || '').replace(/^#/, '').toLowerCase();
  const [code, fp16, extra] = frag.split('.');
  if (!relay || !RELAY.test(relay) || extra !== undefined || !CODE.test(code || '') || !FP16.test(fp16 || '')) return null;
  return { relay, code, fp16 };
}

/** What a reply from /api/activate means: { key, endpoint } or { error: <MESSAGES key> }. */
export async function readReply(res) {
  if (res && res.status === 200) {
    try {
      const v = await res.json();
      if (typeof v.key === 'string' && typeof v.endpoint === 'string') return { key: v.key, endpoint: v.endpoint };
    } catch { /* falls through */ }
    return { error: 'unavailable' };
  }
  if (res && res.status === 410) return { error: 'invalid' };
  if (res && res.status === 400) return { error: 'incomplete' };
  return { error: 'unavailable' };
}

/** Wires the page up. doc, loc, fetchFn and clip are the browser's, or a test's fakes. */
export function boot(doc, loc, fetchFn, clip, hist) {
  const $ = id => doc.getElementById(id);
  const show = (id, on) => { $(id).hidden = !on; };
  const fail = which => {
    $('error').textContent = MESSAGES[which];
    show('error', true);
  };
  const link = parseLink(loc.search, loc.hash);
  if (!link) {
    fail('incomplete');
    return;
  }
  $('ready-endpoint').textContent = link.relay;
  show('ready', true);
  const go = $('go');
  go.addEventListener('click', async () => {
    go.disabled = true;
    show('busy', true);
    show('error', false);
    let res = null;
    try {
      res = await fetchFn('/api/activate', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(link),
        cache: 'no-store',
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
      });
    } catch { /* unavailable */ }
    const out = await readReply(res);
    show('busy', false);
    if (out.error) {
      fail(out.error);
      // Only a link that may still work gets the button back.
      go.disabled = out.error !== 'unavailable';
      return;
    }
    show('ready', false);
    $('done-endpoint').textContent = out.endpoint;
    $('done-key').textContent = out.key;
    show('done', true);
    // The link is spent: take it out of the address bar and the history entry.
    try { hist?.replaceState(null, '', loc.pathname); } catch { /* not allowed */ }
    for (const [button, value] of [['copy-endpoint', out.endpoint], ['copy-key', out.key]]) {
      $(button).addEventListener('click', async () => {
        try {
          await clip.writeText(value);
          $(button).textContent = '已复制';
        } catch {
          $(button).textContent = '请手动复制';
        }
      });
    }
  });
}

if (typeof document !== 'undefined' && typeof location !== 'undefined') {
  boot(document, location, (...a) => fetch(...a), navigator.clipboard, history);
}
