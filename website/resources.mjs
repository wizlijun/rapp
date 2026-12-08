// GET /dl/<name>: where the app's downloadable resources (speech models) come from. The app knows only this address and
// the file's size and SHA-256; this table knows the sources, so they can change without an app release.
//
// It only redirects. The models are never stored on or sent through our site: they stay their makers' to distribute
// (docs/superpowers/specs/2026-12-08-rapp-resource-links-design.md). Every source must hold the very same bytes; the app
// refuses a file whose SHA-256 differs, whoever sent it. Only names in the table redirect, only to the table's URLs.

const XASR = 'sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8-2026-06-05';

/** name -> { sha256, home: the makers' own address, cn: copies that are fast in mainland China }. */
export const RESOURCES = {
  'x-asr-zh-en-480ms-int8-2026-06-05.tar.bz2': {
    sha256: 'fa5f63d618e5a01526e275a358bb7772e403f84808a4769fba52cffd8160bf74',
    home: [`https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/${XASR}.tar.bz2`],
    cn: [
      `https://www.modelscope.cn/models/adaada88/sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8/resolve/master/${XASR}.tar.bz2`,
      `https://www.modelscope.cn/models/zyaztec/${XASR}/resolve/master/${XASR}.tar.bz2`,
    ],
  },
  'whisper-ggml-base.bin': {
    sha256: '60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe',
    home: ['https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin'],
    cn: [
      'https://www.modelscope.cn/models/cjc1887415157/whisper.cpp/resolve/master/ggml-base.bin',
      'https://www.modelscope.cn/models/iceCream2025/whisper.cpp/resolve/master/ggml-base.bin',
    ],
  },
};

const PREFIX = '/dl/';
const CHECK_MS = 1500;
const KEEP_MS = 10 * 60 * 1000;
/** url -> { ok, at }: this isolate's recent checks. */
const checked = new Map();

export const isResource = pathname => pathname.startsWith(PREFIX);

/** The sources for a visitor from `country`, best first. */
export const sourcesFor = (r, country) => (country === 'CN' ? [...r.cn, ...r.home] : [...r.home, ...r.cn]);

/**
 * False only when the source says so: the file is gone, or it names another SHA-256 (ModelScope and Hugging Face name it).
 * No answer, an error or a refusal is about the way from here, not the visitor's: the table's order stands, and the
 * app's next try moves on.
 */
async function has(url, sha256, { fetch, now }) {
  const had = checked.get(url);
  if (had && now() - had.at < KEEP_MS) return had.ok;
  let ok = true;
  try {
    const res = await fetch(url, { method: 'HEAD', redirect: 'manual', signal: AbortSignal.timeout(CHECK_MS) });
    const tag = (res.headers.get('X-Linked-Etag') || '').replaceAll('"', '');
    ok = ![404, 410, 451].includes(res.status) && (!tag || tag === sha256);
  } catch {
    // No answer in time.
  }
  checked.set(url, { ok, at: now() });
  return ok;
}

/** For tests. */
export const forgetChecks = () => checked.clear();

const plain = (status, text, headers = {}) =>
  new Response(text, { status, headers: { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff', ...headers } });

/**
 * 302 to the first source that has the file. `?n=1` is the app's second try, which starts from the next source.
 * `?cn=1`: the device's time zone is mainland China's. Behind a proxy the address we see is the proxy's, abroad, while
 * the copies in China are often reached directly.
 */
export async function handleResource(request, deps = {}) {
  const { fetch = (u, o) => globalThis.fetch(u, o), now = Date.now } = deps;
  if (request.method !== 'GET' && request.method !== 'HEAD') return plain(405, 'method not allowed', { Allow: 'GET, HEAD' });
  const url = new URL(request.url);
  const name = url.pathname.slice(PREFIX.length);
  if (!Object.hasOwn(RESOURCES, name)) return plain(404, 'not found');
  const r = RESOURCES[name];
  const list = sourcesFor(r, url.searchParams.get('cn') === '1' ? 'CN' : request.cf?.country);
  const n = /^\d{1,4}$/.test(url.searchParams.get('n') || '') ? Number(url.searchParams.get('n')) : 0;
  const turn = list.map((_, i) => list[(i + n) % list.length]);
  let to = turn[0];
  for (const s of turn) {
    if (await has(s, r.sha256, { fetch, now })) {
      to = s;
      break;
    }
  }
  return plain(302, '', { Location: to });
}
