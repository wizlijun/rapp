// Tests for the Windows release tools: scripts/windows-manifest.mjs, scripts/publish-windows-release.sh (with the fake
// gh and curl in scripts/testdata/windows-release/, which keep releases in a temp dir) and
// scripts/sync-windows-manifest.sh. No network, no GitHub. Run: node --test scripts/windows-release.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, rmSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { parseVersion, compareVersions, zipUrl, validate, matchesZip, decide, siteCopy, main } from './windows-manifest.mjs';

const here = fileURLToPath(new URL('./', import.meta.url));
const FAKES = join(here, 'testdata/windows-release');
const REPO = 'wizlijun/rapp';
const BASE = 'https://github.com/' + REPO + '/releases/download';
const sha = b => createHash('sha256').update(b).digest('hex');
const tmp = () => mkdtempSync(join(tmpdir(), 'rapp-winrel-'));

// A manifest the way package-windows.ps1 writes it (the shape of 0.15.285's on update-windows).
function manifest(version, zip = Buffer.from('zip of ' + version), extra = {}) {
  return JSON.stringify({
    version,
    published_at: '2026-12-30T05:45:23Z',
    notes: '',
    ...extra,
    assets: { 'windows-x64': { url: zipUrl(version), sha256: sha(zip), size: zip.length } },
  }, null, 2) + '\n';
}

test('versions parse like rust parse_version and compare by number', () => {
  assert.deepEqual(parseVersion('0.15.301'), [0, 15, 301]);
  assert.deepEqual(parseVersion('v1.2.3'), [1, 2, 3]);
  for (const bad of ['0.15', '0.15.3.1', '0.15.x', ' 0.15.3', '0.15.3-rc1', '', null, 15]) assert.equal(parseVersion(bad), null, String(bad));
  assert.equal(compareVersions('0.15.301', '0.15.285'), 1);
  assert.equal(compareVersions('0.15.99', '0.15.100'), -1);
  assert.equal(compareVersions('0.15.3', 'v0.15.3'), 0);
});

test('the 0.15.285 manifest on update-windows passes', () => {
  const real = '{\n  "version": "0.15.285",\n  "published_at": "2026-12-27T05:45:23Z",\n  "notes": "",\n  "assets": {\n    "windows-x64": {\n      "url": "https://github.com/wizlijun/rapp/releases/download/v0.15.285/rapp-0.15.285-windows-x64.zip",\n      "sha256": "1ec2538accb84e5c1e6693d42b376660fc459d18dcfdcd14cfde65b300898fc7",\n      "size": 59867694\n    }\n  }\n}\n';
  const m = validate(real, { version: '0.15.285' });
  assert.equal(m.version, '0.15.285');
  assert.equal(m.asset.size, 59867694);
});

test('validate refuses what an installed Windows machine would refuse, and another version', () => {
  const good = JSON.parse(manifest('0.15.301'));
  const edited = f => { const d = structuredClone(good); f(d); return JSON.stringify(d); };
  const cases = [
    ['not json', 'not JSON', '{'],
    ['array', 'not a JSON object', '[]'],
    ['no version', 'bad version', edited(d => delete d.version)],
    ['bad version', 'bad version', edited(d => { d.version = '0.15'; })],
    ['no asset', 'no windows-x64 asset', edited(d => { d.assets = { 'macos-arm64': d.assets['windows-x64'] }; })],
    ['http', 'not https', edited(d => { d.assets['windows-x64'].url = d.assets['windows-x64'].url.replace('https', 'http'); })],
    ['other site', 'not under', edited(d => { d.assets['windows-x64'].url = 'https://example.com/rapp.zip'; })],
    ['other repo', 'not under', edited(d => { d.assets['windows-x64'].url = 'https://github.com/someone/rapp/releases/download/v0.15.301/rapp-0.15.301-windows-x64.zip'; })],
    ['space in url', 'spaces', edited(d => { d.assets['windows-x64'].url += ' x'; })],
    ['short sha', 'sha256', edited(d => { d.assets['windows-x64'].sha256 = 'abc'; })],
    ['zero size', 'size', edited(d => { d.assets['windows-x64'].size = 0; })],
    ['string size', 'size', edited(d => { d.assets['windows-x64'].size = '12'; })],
    ['host not a string', 'host', edited(d => { d.host = 3; })],
  ];
  for (const [name, want, text] of cases) assert.throws(() => validate(text), new RegExp(want), name);
  assert.throws(() => validate(manifest('0.15.301'), { version: '0.15.302' }), /expected 0\.15\.302/);
  const otherZip = edited(d => { d.assets['windows-x64'].url = zipUrl('0.15.300'); });
  assert.throws(() => validate(otherZip, { version: '0.15.301' }), /expected https:\/\/.*v0\.15\.301\/rapp-0\.15\.301-windows-x64\.zip/);
  const withLines = edited(d => { d.host = '重装巡检技能'; d.notes = 'Line one\n- two'; });
  assert.equal(validate(withLines, { version: '0.15.301' }).version, '0.15.301');
});

test('matchesZip compares sha256 and size with the zip', () => {
  const zip = Buffer.from('the zip');
  const m = validate(manifest('0.15.301', zip));
  matchesZip(m, zip, 'rapp-0.15.301-windows-x64.zip');
  assert.throws(() => matchesZip(m, Buffer.from('the zap'), 'rapp-0.15.301-windows-x64.zip'), /sha256/);
  assert.throws(() => matchesZip(m, zip, 'rapp-0.15.300-windows-x64.zip'), /expected rapp-0\.15\.301/);
});

test('decide: newer or the same version replaces, older keeps, broken or missing is replaced', () => {
  assert.equal(decide(manifest('0.15.301'), manifest('0.15.285')).action, 'replace');
  assert.equal(decide(manifest('0.15.301'), manifest('0.15.301', Buffer.from('rebuilt'))).action, 'replace');
  assert.equal(decide(manifest('0.15.301'), manifest('0.15.303')).action, 'keep');
  assert.equal(decide(manifest('0.15.301'), null).action, 'replace');
  assert.equal(decide(manifest('0.15.301'), '<html>404</html>').action, 'replace');
  assert.throws(() => decide('{}', manifest('0.15.285')), /bad version/);
});

test('siteCopy never writes a broken or older one', () => {
  assert.equal(siteCopy(manifest('0.15.301'), null).action, 'write');
  assert.equal(siteCopy(manifest('0.15.301'), manifest('0.15.285')).action, 'write');
  assert.equal(siteCopy(manifest('0.15.301'), manifest('0.15.301')).action, 'same');
  assert.equal(siteCopy(manifest('0.15.301'), manifest('0.15.303')).action, 'kept');
  assert.equal(siteCopy('<html>rate limited</html>', manifest('0.15.285')).action, 'skip');
  assert.equal(siteCopy(manifest('0.15.301'), 'garbage').action, 'write');
});

test('CLI check: ok line, and the zip is checked', () => {
  const d = tmp();
  try {
    const zip = Buffer.from('zip bytes');
    const zipPath = join(d, 'rapp-0.15.301-windows-x64.zip');
    writeFileSync(join(d, 'latest.json'), manifest('0.15.301', zip));
    writeFileSync(zipPath, zip);
    const ok = main(['check', join(d, 'latest.json'), '--version', '0.15.301', '--zip', zipPath]);
    assert.equal(ok.code, 0, ok.err?.join());
    assert.equal(ok.out[0], 'ok 0.15.301 ' + zip.length + ' ' + sha(zip));
    writeFileSync(zipPath, 'other');
    const bad = main(['check', join(d, 'latest.json'), '--version', '0.15.301', '--zip', zipPath]);
    assert.equal(bad.code, 1);
    assert.match(bad.err[0], /zip sha256/);
    assert.equal(main(['check', join(d, 'latest.json')]).code, 1, 'no --version is a usage error');
  } finally {
    rmSync(d, { recursive: true, force: true });
  }
});

test('CLI site: writes, keeps a newer one, leaves the old copy on a broken one', () => {
  const d = tmp();
  try {
    const dest = join(d, 'website/update/windows/latest.json');
    const src = join(d, 'fetched.json');
    writeFileSync(src, manifest('0.15.301'));
    assert.deepEqual(main(['site', src, dest]).out, ['wrote']);
    assert.equal(readFileSync(dest, 'utf8'), manifest('0.15.301'));
    assert.deepEqual(main(['site', src, dest]).out, ['same']);
    writeFileSync(src, manifest('0.15.300'));
    assert.deepEqual(main(['site', src, dest]).out, ['kept']);
    writeFileSync(src, 'Not Found');
    const r = main(['site', src, dest]);
    assert.equal(r.code, 3);
    assert.equal(readFileSync(dest, 'utf8'), manifest('0.15.301'));
    assert.deepEqual(readdirSync(join(d, 'website/update/windows')), ['latest.json'], 'no temp file left');
  } finally {
    rmSync(d, { recursive: true, force: true });
  }
});

// ---- publish-windows-release.sh --------------------------------------------------------------------------------

function rig({ version = '0.15.301', current = '0.15.285', release = 'published', latest = 'v0.15.301', badManifest = false } = {}) {
  const d = tmp();
  const fake = join(d, 'fake');
  const dist = join(d, 'ship');
  mkdirSync(join(fake, 'store'), { recursive: true });
  mkdirSync(dist);
  writeFileSync(join(fake, 'calls'), '');
  writeFileSync(join(fake, 'latest'), latest + '\n');
  const zip = Buffer.from('zip of ' + version);
  const name = 'rapp-' + version + '-windows-x64';
  writeFileSync(join(dist, name + '.zip'), zip);
  writeFileSync(join(dist, name + '-setup.exe'), 'setup of ' + version);
  writeFileSync(join(dist, name + '-SHA256SUMS'), sha(zip) + '  ' + name + '.zip\n');
  writeFileSync(join(dist, 'latest.json'), badManifest ? manifest('0.15.299', zip) : manifest(version, zip));
  writeFileSync(join(dist, 'BUILD-INFO.json'), '{}\n');
  if (release !== 'missing') {
    mkdirSync(join(fake, 'store', 'v' + version));
    writeFileSync(join(fake, 'store', 'v' + version, '.draft'), release === 'draft' ? 'true\n' : 'false\n');
    writeFileSync(join(fake, 'store', 'v' + version, 'latest.json'), '{"mac":true}\n');
  }
  if (current !== null) {
    mkdirSync(join(fake, 'store', 'update-windows'));
    writeFileSync(join(fake, 'store', 'update-windows', 'latest.json'), manifest(current));
  }
  const env = extra => ({
    ...process.env, PATH: FAKES + ':' + process.env.PATH, FAKE: fake, FAKE_BASE: BASE, REPO,
    FETCH_TRIES: '2', FETCH_SLEEP: '0', GITHUB_STEP_SUMMARY: join(d, 'summary.md'), GITHUB_SHA: '', ...extra,
  });
  const run = (extra = {}, v = version) => spawnSync('bash', [join(here, 'publish-windows-release.sh'), dist, v], { encoding: 'utf8', env: env(extra) });
  const served = (tag, file) => { const p = join(fake, 'store', tag, file); return existsSync(p) ? readFileSync(p, 'utf8') : null; };
  const calls = () => readFileSync(join(fake, 'calls'), 'utf8');
  return { d, fake, dist, run, served, calls, done: () => rmSync(d, { recursive: true, force: true }) };
}

test('publish: a new version goes into its release and update-windows', () => {
  const r = rig();
  try {
    const p = r.run();
    assert.equal(p.status, 0, p.stdout + p.stderr);
    for (const f of ['rapp-0.15.301-windows-x64-setup.exe', 'rapp-0.15.301-windows-x64.zip', 'rapp-0.15.301-windows-x64-SHA256SUMS']) {
      assert.equal(r.served('v0.15.301', f), readFileSync(join(r.dist, f), 'utf8'), f);
    }
    assert.equal(r.served('v0.15.301', 'latest.json'), '{"mac":true}\n', 'the macOS manifest in the release is not touched');
    assert.equal(r.served('v0.15.301', 'BUILD-INFO.json'), null, 'BUILD-INFO.json stays in the artifact');
    assert.equal(r.served('update-windows', 'latest.json'), readFileSync(join(r.dist, 'latest.json'), 'utf8'));
    assert.match(p.stdout, /update-windows manifest now offers 0\.15\.301/);
    assert.match(readFileSync(join(r.d, 'summary.md'), 'utf8'), /now offers 0\.15\.301/);
    assert.doesNotMatch(r.calls(), /release create/);
    assert.match(r.calls(), /gh release upload v0\.15\.301 .*--clobber/);
  } finally {
    r.done();
  }
});

test('publish: a backfill of an older version uploads its files and leaves update-windows on the newer one', () => {
  const r = rig({ current: '0.15.303' });
  try {
    const p = r.run();
    assert.equal(p.status, 0, p.stdout + p.stderr);
    assert.ok(r.served('v0.15.301', 'rapp-0.15.301-windows-x64.zip'));
    assert.equal(r.served('update-windows', 'latest.json'), manifest('0.15.303'));
    assert.match(p.stdout, /kept/);
    assert.doesNotMatch(r.calls(), /release upload update-windows/);
  } finally {
    r.done();
  }
});

test('publish: no release yet, or still a draft: nothing is uploaded', () => {
  for (const release of ['missing', 'draft']) {
    const r = rig({ release });
    try {
      const p = r.run();
      assert.equal(p.status, 1, release);
      assert.doesNotMatch(r.calls(), /release upload/, release);
      assert.equal(r.served('update-windows', 'latest.json'), manifest('0.15.285'), release);
      assert.match(p.stderr, release === 'missing' ? /no GitHub release v0\.15\.301/ : /still a draft/);
      assert.match(readFileSync(join(r.d, 'summary.md'), 'utf8'), /not published/);
    } finally {
      r.done();
    }
  }
});

test('publish: a latest.json for another version stops before anything on GitHub', () => {
  const r = rig({ badManifest: true });
  try {
    const p = r.run();
    assert.equal(p.status, 1);
    assert.equal(r.calls(), '');
  } finally {
    r.done();
  }
});

test('publish: GitHub serving other bytes stops before the manifest moves', () => {
  const r = rig();
  try {
    writeFileSync(join(r.fake, 'corrupt-rapp-0.15.301-windows-x64.zip'), '');
    const p = r.run();
    assert.equal(p.status, 1);
    assert.match(p.stderr, /not the file that was built/);
    assert.equal(r.served('update-windows', 'latest.json'), manifest('0.15.285'));
  } finally {
    r.done();
  }
});

test('publish: a failed upload stops there', () => {
  const r = rig();
  try {
    writeFileSync(join(r.fake, 'upload-fails'), '');
    const p = r.run();
    assert.equal(p.status, 1);
    assert.match(p.stderr, /upload into v0\.15\.301 failed/);
    assert.equal(r.served('update-windows', 'latest.json'), manifest('0.15.285'));
  } finally {
    r.done();
  }
});

test('publish: update-windows unreadable (not a 404) is not overwritten', () => {
  const r = rig();
  try {
    writeFileSync(join(r.fake, 'http-update-windows'), '503');
    const p = r.run();
    assert.equal(p.status, 1);
    assert.match(p.stderr, /HTTP 503/);
    assert.doesNotMatch(r.calls(), /release upload update-windows/);
  } finally {
    r.done();
  }
});

test('publish: no update-windows release yet: it is made, not as Latest', () => {
  const r = rig({ current: null });
  try {
    const p = r.run({ GITHUB_SHA: 'abc123' });
    assert.equal(p.status, 0, p.stdout + p.stderr);
    assert.match(r.calls(), /gh release create update-windows .*--latest=false --target abc123/);
    assert.equal(r.served('update-windows', 'latest.json'), readFileSync(join(r.dist, 'latest.json'), 'utf8'));
  } finally {
    r.done();
  }
});

test('publish: Latest pointing at update-windows fails the run', () => {
  const r = rig({ latest: 'update-windows' });
  try {
    const p = r.run();
    assert.equal(p.status, 1);
    assert.match(p.stderr, /Latest is update-windows/);
  } finally {
    r.done();
  }
});

test('publish: a version with other characters is refused before anything runs', () => {
  for (const v of ['0.15.301;rm', '0.15', '0.15.301.1', '.15.3']) {
    const r = rig();
    try {
      const p = r.run({}, v);
      assert.equal(p.status, 1, v);
      assert.match(p.stderr, /not a version/, v);
      assert.equal(r.calls(), '', v);
    } finally {
      r.done();
    }
  }
});

// ---- sync-windows-manifest.sh ----------------------------------------------------------------------------------

test('sync: copies from the URL, keeps the old copy when the fetch fails or is broken', () => {
  const d = tmp();
  try {
    const site = join(d, 'website');
    mkdirSync(site);
    const src = join(d, 'remote.json');
    const run = url => spawnSync('bash', [join(here, 'sync-windows-manifest.sh'), site], { encoding: 'utf8', env: { ...process.env, RAPP_WINDOWS_MANIFEST_URL: url } });
    writeFileSync(src, manifest('0.15.301'));
    let p = run('file://' + src);
    assert.equal(p.status, 0, p.stderr);
    assert.equal(p.stdout.trim(), 'wrote');
    const dest = join(site, 'update/windows/latest.json');
    assert.equal(readFileSync(dest, 'utf8'), manifest('0.15.301'));
    p = run('file://' + join(d, 'nothing-here.json'));
    assert.equal(p.status, 3);
    assert.match(p.stderr, /could not fetch/);
    writeFileSync(src, '<html>');
    p = run('file://' + src);
    assert.equal(p.status, 3);
    assert.equal(readFileSync(dest, 'utf8'), manifest('0.15.301'));
    const none = spawnSync('bash', [join(here, 'sync-windows-manifest.sh'), join(d, 'no-site')], { encoding: 'utf8' });
    assert.equal(none.status, 3);
  } finally {
    rmSync(d, { recursive: true, force: true });
  }
});
