#!/usr/bin/env node
// The Windows update manifest (latest.json, asset "windows-x64"): what installed Windows machines read from the
// update-windows release and from rapphub.com/update/windows/latest.json.
//
// The checks are the client's (rust/update parse_manifest_for and winpkg::address_allowed without an override), so a
// manifest that passes here is one an installed machine takes. On top of that, it must name the version it is for and
// point at that version's zip in the vX.Y.Z release.
//
//   node scripts/windows-manifest.mjs check <latest.json> --version <x.y.z> [--zip <rapp-x.y.z-windows-x64.zip>]
//       exit 0 ok, 1 not right (one line says why). With --zip, its sha256 and size must be the manifest's.
//   node scripts/windows-manifest.mjs decide <new latest.json> [<current latest.json>]
//       prints "replace" or "keep": the newer version wins, the same version is replaced (a rebuilt package), a current
//       one that is missing or broken is replaced. The new one must pass check, or exit 1.
//   node scripts/windows-manifest.mjs site <fetched latest.json> <website>/update/windows/latest.json
//       copies byte for byte unless the fetched one is broken (exit 3, the old copy stays) or older than the copy
//       there (kept). Prints "wrote", "same" or "kept"; writes through a temp file and a rename.
//
// Node 18 or later; no packages.
import { readFileSync, writeFileSync, renameSync, mkdirSync, existsSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { dirname, basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const PLATFORM = 'windows-x64';
export const REPOSITORY = 'wizlijun/rapp';
export const RELEASE_PREFIX = `https://github.com/${REPOSITORY}/releases/download/`;

/** [major, minor, patch] for "x.y.z" or "vx.y.z" (digits only), else null. Same as rust parse_version. */
export function parseVersion(s) {
  if (typeof s !== 'string') return null;
  const m = /^v?(\d+)\.(\d+)\.(\d+)$/.exec(s);
  return m ? m.slice(1).map(Number) : null;
}

/** -1, 0 or 1; both must parse. */
export function compareVersions(a, b) {
  const x = parseVersion(a), y = parseVersion(b);
  if (!x || !y) throw new Error(`not a version: ${!x ? a : b}`);
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
  return 0;
}

/** Where the zip of a version lives: the asset of its vX.Y.Z release. */
export function zipUrl(version) {
  return `${RELEASE_PREFIX}v${version}/rapp-${version}-windows-x64.zip`;
}

/**
 * Parses and checks a manifest's text. Returns { version, asset, doc }; throws an Error saying what is wrong.
 * opts.version: the manifest must be for this version and point at its zip.
 */
export function validate(text, opts = {}) {
  let doc;
  try {
    doc = JSON.parse(text);
  } catch {
    throw new Error('not JSON');
  }
  if (doc === null || typeof doc !== 'object' || Array.isArray(doc)) throw new Error('not a JSON object');
  if (typeof doc.version !== 'string' || !parseVersion(doc.version)) throw new Error(`bad version: ${JSON.stringify(doc.version)}`);
  if (doc.host !== undefined && typeof doc.host !== 'string') throw new Error('host is not a string');
  if (doc.notes !== undefined && typeof doc.notes !== 'string') throw new Error('notes is not a string');
  const asset = doc.assets?.[PLATFORM];
  if (asset === null || typeof asset !== 'object' || Array.isArray(asset)) throw new Error(`no ${PLATFORM} asset`);
  const { url, sha256, size } = asset;
  if (typeof url !== 'string' || !url.startsWith('https://')) throw new Error('asset url is not https');
  if (/[\x00-\x20\x7f]/.test(url)) throw new Error('asset url has spaces or control characters');
  if (!url.startsWith(RELEASE_PREFIX)) throw new Error(`asset url is not under ${RELEASE_PREFIX}`);
  if (typeof sha256 !== 'string' || !/^[0-9a-fA-F]{64}$/.test(sha256)) throw new Error('sha256 is not 64 hex digits');
  if (!Number.isSafeInteger(size) || size <= 0) throw new Error('size is not a positive whole number');
  if (opts.version !== undefined) {
    if (!parseVersion(opts.version)) throw new Error(`bad expected version: ${opts.version}`);
    if (compareVersions(doc.version, opts.version) !== 0 || doc.version.startsWith('v')) {
      throw new Error(`version is ${doc.version}, expected ${opts.version}`);
    }
    if (url !== zipUrl(opts.version)) throw new Error(`asset url is ${url}, expected ${zipUrl(opts.version)}`);
  }
  return { version: doc.version, asset, doc };
}

/** Checks the manifest against the zip it describes: same sha256 (any case) and size. */
export function matchesZip(manifest, zipBytes, zipName) {
  const want = `rapp-${manifest.version}-windows-x64.zip`;
  if (zipName !== undefined && zipName !== want) throw new Error(`zip is ${zipName}, expected ${want}`);
  const sha = createHash('sha256').update(zipBytes).digest('hex');
  if (sha !== manifest.asset.sha256.toLowerCase()) throw new Error(`zip sha256 is ${sha}, manifest says ${manifest.asset.sha256}`);
  if (zipBytes.length !== manifest.asset.size) throw new Error(`zip size is ${zipBytes.length}, manifest says ${manifest.asset.size}`);
}

/** Whether update-windows moves to `next` (text) from `current` (text, or null when there is none). */
export function decide(next, current) {
  const n = validate(next);
  if (current === null || current === undefined) return { action: 'replace', reason: 'no manifest there yet' };
  let c;
  try {
    c = validate(current);
  } catch (e) {
    return { action: 'replace', reason: `the one there is broken (${e.message})` };
  }
  const cmp = compareVersions(n.version, c.version);
  if (cmp > 0) return { action: 'replace', reason: `${c.version} -> ${n.version}` };
  if (cmp === 0) return { action: 'replace', reason: `same version ${n.version}, rebuilt` };
  return { action: 'keep', reason: `${c.version} there is newer than ${n.version}; not going back` };
}

/** What to do with the site's copy: { action: 'write' | 'same' | 'kept' | 'skip', reason }. */
export function siteCopy(fetched, existing) {
  let f;
  try {
    f = validate(fetched);
  } catch (e) {
    return { action: 'skip', reason: `fetched manifest is broken (${e.message})` };
  }
  if (existing === null || existing === undefined) return { action: 'write', reason: `new, ${f.version}` };
  if (existing === fetched) return { action: 'same', reason: `already ${f.version}` };
  let e;
  try {
    e = validate(existing);
  } catch (err) {
    return { action: 'write', reason: `the copy there is broken (${err.message}), now ${f.version}` };
  }
  if (compareVersions(f.version, e.version) < 0) return { action: 'kept', reason: `copy there is ${e.version}, newer than ${f.version}` };
  return { action: 'write', reason: `${e.version} -> ${f.version}` };
}

function readOrNull(path) {
  return path && existsSync(path) ? readFileSync(path, 'utf8') : null;
}

function writeAtomic(path, text) {
  mkdirSync(dirname(path), { recursive: true });
  const tmp = join(dirname(path), `.${basename(path)}.${process.pid}.tmp`);
  writeFileSync(tmp, text);
  renameSync(tmp, path);
}

function flag(args, name) {
  const i = args.indexOf(name);
  if (i < 0) return undefined;
  const v = args[i + 1];
  if (v === undefined) throw new Error(`${name} needs a value`);
  args.splice(i, 2);
  return v;
}

export function main(argv) {
  const [cmd, ...args] = argv;
  const out = [];
  try {
    if (cmd === 'check') {
      const version = flag(args, '--version');
      const zip = flag(args, '--zip');
      if (args.length !== 1 || version === undefined) throw new Error('usage: check <latest.json> --version <x.y.z> [--zip <zip>]');
      const m = validate(readFileSync(args[0], 'utf8'), { version });
      if (zip !== undefined) matchesZip(m, readFileSync(zip), basename(zip));
      out.push(`ok ${m.version} ${m.asset.size} ${m.asset.sha256}`);
      return { code: 0, out };
    }
    if (cmd === 'decide') {
      if (args.length < 1 || args.length > 2) throw new Error('usage: decide <new latest.json> [<current latest.json>]');
      const d = decide(readFileSync(args[0], 'utf8'), readOrNull(args[1]));
      out.push(d.action);
      return { code: 0, out, err: [d.reason] };
    }
    if (cmd === 'site') {
      if (args.length !== 2) throw new Error('usage: site <fetched latest.json> <website>/update/windows/latest.json');
      const fetched = readFileSync(args[0], 'utf8');
      const d = siteCopy(fetched, readOrNull(args[1]));
      if (d.action === 'write') writeAtomic(args[1], fetched);
      if (d.action === 'skip') return { code: 3, out: ['skipped'], err: [`${d.reason}; ${args[1]} left as it was`] };
      out.push(d.action === 'write' ? 'wrote' : d.action);
      return { code: 0, out, err: [d.reason] };
    }
    throw new Error('usage: windows-manifest.mjs check|decide|site ...');
  } catch (e) {
    return { code: 1, out, err: [`windows-manifest: ${e.message}`] };
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const r = main(process.argv.slice(2));
  for (const l of r.out) process.stdout.write(l + '\n');
  for (const l of r.err ?? []) process.stderr.write(l + '\n');
  process.exitCode = r.code;
}
