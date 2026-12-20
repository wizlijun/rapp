// The activation page (spec 2026-12-03 relay multi-user §7.4, §11.2).
//
// Reads ?relay=<endpoint>#<code>.<fp16> and, after the user presses the button, asks
// /api/activate for a key. The part after # never reaches a server; nothing is stored in the
// browser; everything shown is written with textContent. The words come from activate-copy.mjs: English
// unless the address says ?lang=ja or ?lang=zh; the language links at the top switch in place.

import { ACTIVATE_COPY, HTML_LANG, pickLanguage } from './activate-copy.mjs';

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

/** What a reply from /api/activate means: { key, endpoint } or { error: <ACTIVATE_COPY key> }. */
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
  let language = pickLanguage(loc.search);
  let spent = false;
  // Every line on the page names its words with data-i18n, including the ones written later.
  const render = () => {
    const t = ACTIVATE_COPY[language];
    doc.documentElement.lang = HTML_LANG[language];
    doc.title = t.title;
    for (const el of doc.querySelectorAll('[data-i18n]')) el.textContent = t[el.dataset.i18n];
    for (const el of doc.querySelectorAll('[data-language]')) {
      if (el.dataset.language === language) el.setAttribute('aria-current', 'page');
      else el.removeAttribute('aria-current');
    }
  };
  const say = (id, key) => {
    $(id).dataset.i18n = key;
    $(id).textContent = ACTIVATE_COPY[language][key];
  };
  const fail = which => {
    say('error', which);
    show('error', true);
  };
  for (const el of doc.querySelectorAll('[data-language]')) {
    el.addEventListener('click', event => {
      event?.preventDefault?.();
      language = el.dataset.language;
      // Stay on this link: keep ?relay and the part after #, only the language changes.
      const q = new URLSearchParams(spent ? '' : loc.search);
      q.set('lang', language);
      try { hist?.replaceState(null, '', loc.pathname + '?' + q + (spent ? '' : loc.hash)); } catch { /* not allowed */ }
      render();
    });
  }
  render();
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
    // The link is spent: take it out of the address bar and the history entry (the language may stay).
    spent = true;
    try { hist?.replaceState(null, '', loc.pathname + (language === 'en' ? '' : '?lang=' + language)); } catch { /* not allowed */ }
    for (const [button, value] of [['copy-endpoint', out.endpoint], ['copy-key', out.key]]) {
      $(button).addEventListener('click', async () => {
        try {
          await clip.writeText(value);
          say(button, 'copied');
        } catch {
          say(button, 'copyFailed');
        }
      });
    }
  });
}

if (typeof document !== 'undefined' && typeof location !== 'undefined') {
  boot(document, location, (...a) => fetch(...a), navigator.clipboard, history);
}
