import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { hex, unhex, b32encode, b32decode, fromCode, makeKey, sealBox, proof } from './activate-crypto.mjs';

const vectors = JSON.parse(await readFile(new URL('../rust/relay/api/samples/vectors.json', import.meta.url), 'utf8'));

test('vectors: activation codes', async () => {
  for (const t of vectors.activation) {
    const code = unhex(t.code);
    assert.equal(b32encode(code), t.code_b32);
    assert.deepEqual(b32decode(t.code_b32), code);
    const { id, seal } = await fromCode(code);
    assert.equal(id, t.id);
    assert.equal(hex(seal), t.seal);
  }
});

test('vectors: keys and key hashes', async () => {
  for (const t of vectors.key.filter(k => k.key)) {
    const { key, keyHash } = await makeKey(b32decode(t.fp16_b32), unhex(t.root));
    assert.equal(key, t.key);
    assert.equal(hex(keyHash), t.key_hash);
  }
});

test('vectors: boxes and proofs', async () => {
  for (const t of vectors.box) {
    assert.equal(await sealBox(unhex(t.seal), t.id, unhex(t.key_hash), unhex(t.nonce)), t.box);
    assert.equal(await proof(unhex(t.seal), t.id), t.proof);
  }
});

test('base32 rejects what Rust rejects', () => {
  for (const bad of ['a', 'abc', '0189', 'ab', 'aa=']) assert.throws(() => b32decode(bad));
});
