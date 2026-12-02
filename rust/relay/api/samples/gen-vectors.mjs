// Regenerates vectors.json: node rust/relay/api/samples/gen-vectors.mjs > rust/relay/api/samples/vectors.json
// Values come from fixed inputs, so a rerun gives the same file. Rust, Python and JavaScript each check it.
import { createHmac } from 'node:crypto';
import { hex, unhex, b32encode, fromCode, makeKey, sealBox, proof } from '../../../../website/activate-crypto.mjs';

const fill = (n, f) => Uint8Array.from({ length: n }, (_, i) => f(i) & 255);
const fps = [fill(32, i => i), fill(32, i => 255 - i * 7), fill(32, () => 0xab)];
const emails = ['alice@example.com', '  Alice@Example.COM\n', 'bob.smith+rapp@corp.example.org', 'X@Y.Z'];

const userIds = [];
for (const fp of fps) {
  for (const email of emails) {
    const norm = email.trim().toLowerCase();
    const mac = createHmac('sha256', fp).update(Buffer.concat([Buffer.from('rapp user/1'), Buffer.from([0]), Buffer.from(norm)]));
    userIds.push({ relay_fp: hex(fp), email, normalized: norm, user_id: mac.digest('hex') });
  }
}

const codes = [fill(32, i => i * 3 + 1), fill(32, () => 0), fill(32, i => 0xff - i)];
const activation = [];
for (const code of codes) {
  const { id, seal } = await fromCode(code);
  activation.push({ code: hex(code), code_b32: b32encode(code), id, seal: hex(seal) });
}

const keys = [];
for (const [fp, root] of [[null, fill(16, () => 7)], [fps[0].slice(0, 16), fill(16, i => i * 11)], [fps[1].slice(0, 16), fill(16, () => 0)]]) {
  const { key, keyHash } = fp ? await makeKey(fp, root) : { key: null, keyHash: (await makeKey(new Uint8Array(0), root)).keyHash };
  keys.push({ fp16: fp && hex(fp), fp16_b32: fp && b32encode(fp), root: hex(root), key, key_hash: hex(keyHash) });
}

const boxes = [];
for (const [i, a] of activation.entries()) {
  const nonce = fill(12, j => j + i * 12);
  const keyHash = unhex(keys[i].key_hash);
  const seal = unhex(a.seal);
  boxes.push({ seal: a.seal, id: a.id, nonce: hex(nonce), key_hash: keys[i].key_hash,
    box: await sealBox(seal, a.id, keyHash, nonce), proof: await proof(seal, a.id) });
}

console.log(JSON.stringify({ comment: 'spec 2026-12-03-rapp-relay-multi-user §6, §8.6; regenerate with gen-vectors.mjs', user_id: userIds, activation, key: keys, box: boxes }, null, 2));
