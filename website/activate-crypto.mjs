// The activation page's cryptography (spec 2026-12-03 relay multi-user §6, §8.6, §11.3), shared by the
// page, the Worker and the tests. WebCrypto only, so it runs in the browser, in Workers and in Node.

const B32 = 'abcdefghijklmnopqrstuvwxyz234567';
const enc = new TextEncoder();

export function hex(bytes) {
  return Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
}

export function unhex(s) {
  if (!/^(?:[0-9a-f]{2})*$/.test(s)) throw new Error('not hex');
  const out = new Uint8Array(s.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(s.slice(i * 2, i * 2 + 2), 16);
  return out;
}

/** RFC 4648 base32, lowercase, no padding. */
export function b32encode(bytes) {
  let out = '', bits = 0, value = 0;
  for (const b of bytes) {
    value = (value << 8) | b;
    bits += 8;
    while (bits >= 5) {
      out += B32[(value >>> (bits - 5)) & 31];
      bits -= 5;
    }
  }
  if (bits > 0) out += B32[(value << (5 - bits)) & 31];
  return out;
}

/** Strict: lowercase or uppercase letters of the alphabet, no padding, zero trailing bits. */
export function b32decode(s) {
  s = s.toLowerCase();
  const out = [];
  let bits = 0, value = 0;
  for (const c of s) {
    const v = B32.indexOf(c);
    if (v < 0) throw new Error('not base32');
    value = ((value << 5) | v) & 0xffff;
    bits += 5;
    if (bits >= 8) {
      out.push((value >>> (bits - 8)) & 255);
      bits -= 8;
    }
  }
  if (bits >= 5 || (value & ((1 << bits) - 1)) !== 0) throw new Error('not base32');
  return new Uint8Array(out);
}

export function b64url(bytes) {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** HKDF-SHA-256, empty salt, info = label, 32 bytes (as rust/wire/src/key.rs). */
export async function hkdf(ikm, label) {
  const k = await crypto.subtle.importKey('raw', ikm, 'HKDF', false, ['deriveBits']);
  const bits = await crypto.subtle.deriveBits(
    { name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(0), info: enc.encode(label) }, k, 256);
  return new Uint8Array(bits);
}

export async function hmac(key, data) {
  const k = await crypto.subtle.importKey('raw', key, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  return new Uint8Array(await crypto.subtle.sign('HMAC', k, data));
}

export async function sha256(data) {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', data));
}

function concat(...parts) {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

/** The activation id (hex) and seal key (bytes) a 32-byte activation code stands for. */
export async function fromCode(code) {
  return { id: hex(await hkdf(code, 'rapp activate id/1')), seal: await hkdf(code, 'rapp activate seal/1') };
}

/** A key as devices take it, and its key hash (hex), from the relay fingerprint's first 16 bytes and a 16-byte root. */
export async function makeKey(fp16, root) {
  const key = 'rapp' + b32encode(concat(fp16, root));
  const keyHash = await sha256(await hkdf(root, 'rapp join/1'));
  return { key, keyHash };
}

/** nonce ‖ AES-256-GCM(seal, nonce, keyHash, aad = id) ‖ tag, base64url: 60 bytes before encoding. */
export async function sealBox(seal, id, keyHash, nonce) {
  const k = await crypto.subtle.importKey('raw', seal, 'AES-GCM', false, ['encrypt']);
  const ct = await crypto.subtle.encrypt({ name: 'AES-GCM', iv: nonce, additionalData: enc.encode(id) }, k, keyHash);
  return b64url(concat(nonce, new Uint8Array(ct)));
}

/** What the relay answers with on success: hex(HMAC(seal, "rapp activated/1" ‖ 0 ‖ id)). */
export async function proof(seal, id) {
  return hex(await hmac(seal, concat(enc.encode('rapp activated/1'), new Uint8Array([0]), enc.encode(id))));
}

/** Constant-time compare of two equal-length strings. */
export function sameText(a, b) {
  if (typeof a !== 'string' || a.length !== b.length) return false;
  let d = 0;
  for (let i = 0; i < a.length; i++) d |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return d === 0;
}
