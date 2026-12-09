import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { selectDownloads, detectOS, fetchReleases, PLATFORMS, REPOSITORY } from './releases.mjs';

// The selection rules are tested against a frozen fixture, not against releases.json: that snapshot is
// refreshed at every release, and tests pinned to whatever it held that day fail on the next one.
const url = (tag, name) => `https://github.com/${REPOSITORY}/releases/download/${tag}/${name}`;
const release = (tag, at, names) => ({
  assets: names.map(name => ({ browser_download_url: url(tag, name), name, size: 1024 })),
  draft: false,
  html_url: `https://github.com/${REPOSITORY}/releases/tag/${tag}`,
  prerelease: false,
  published_at: at,
  tag_name: tag,
});
// macOS ships in the newest release; the Linux package only in an older one, which is the whole
// reason each platform is resolved on its own.
const fixture = [
  release('v2.0.0', '2026-03-02T00:00:00Z', ['rapp-2.0.0.pkg', 'rapp-2.0.0-macos-arm64.zip', 'latest.json']),
  release('v1.0.0', '2026-01-01T00:00:00Z', ['rapp-omarchy-1.0.0-1-x86_64.pkg.tar.zst']),
];

test('finds the latest package independently for every platform', () => {
  const result = selectDownloads(fixture);
  assert.equal(result.macos.version, 'v2.0.0');
  assert.equal(result.macosIntel, null);
  assert.equal(result.linux.version, 'v1.0.0');
  assert.match(result.macos.browser_download_url, /v2\.0\.0\/rapp-2\.0\.0\.pkg$/);
  assert.match(result.linux.name, /\.pkg\.tar\.zst$/);
  assert.equal(result.windows, null);
  assert.equal(result.android, null);
});

test('Intel macOS pkg resolves to macosIntel and does not hijack Apple silicon macos', () => {
  const result = selectDownloads([
    release('v2.0.0', '2026-03-02T00:00:00Z', [
      'rapp-2.0.0-macos-arm64.pkg',
      'rapp-2.0.0-macos-arm64.zip',
      'rapp-2.0.0-macos-x86_64.pkg',
      'rapp-2.0.0-macos-x86_64.zip',
      'latest.json',
    ]),
  ]);
  assert.equal(result.macos.name, 'rapp-2.0.0-macos-arm64.pkg');
  assert.equal(result.macosIntel.name, 'rapp-2.0.0-macos-x86_64.pkg');
});

test('finds the Windows setup exe independently while macOS keeps its own newest release', () => {
  const result = selectDownloads([
    release('v2.0.0', '2026-03-02T00:00:00Z', ['rapp-2.0.0.pkg', 'latest.json']),
    release('v1.5.0', '2026-02-01T00:00:00Z', ['rapp-1.5.0-windows-x64-setup.exe', 'rapp-1.5.0-windows-x64.zip']),
    release('v1.0.0', '2026-01-01T00:00:00Z', ['rapp-1.0.0-windows-x64-setup.exe']),
  ]);
  assert.equal(result.macos.version, 'v2.0.0');
  assert.equal(result.macos.name, 'rapp-2.0.0.pkg');
  assert.equal(result.windows.version, 'v1.5.0');
  assert.equal(result.windows.name, 'rapp-1.5.0-windows-x64-setup.exe');
});

test('other Windows asset names are not the Windows installer download', () => {
  const result = selectDownloads([
    release('v2.0.0', '2026-03-02T00:00:00Z', ['rapp-2.0.0-windows-x64.zip', 'rapp-2.0.0-windows-arm64-setup.exe', 'setup.exe']),
  ]);
  assert.equal(result.windows, null);
});

test('finds the Android apk as its own row, newest first', () => {
  const result = selectDownloads([
    release('v2.0.0', '2026-03-02T00:00:00Z', ['rapp-2.0.0.pkg', 'rapp-2.0.0-android-arm64.apk', 'latest.json']),
    release('v1.0.0', '2026-01-01T00:00:00Z', ['rapp-1.0.0-android-arm64.apk']),
  ]);
  assert.equal(result.android.version, 'v2.0.0');
  assert.equal(result.android.name, 'rapp-2.0.0-android-arm64.apk');
});

test('other apk names are not the Android download', () => {
  const result = selectDownloads([release('v2.0.0', '2026-03-02T00:00:00Z', ['app-release.apk', 'rapp-2.0.0-android-x86_64.apk'])]);
  assert.equal(result.android, null);
});

test('every platform row has a selection rule', () => {
  assert.deepEqual(Object.keys(selectDownloads([])).sort(), [...PLATFORMS].sort());
});

test('prefers the pkg but falls back to the zip', () => {
  const zipOnly = [release('v2.0.0', '2026-03-02T00:00:00Z', ['rapp-2.0.0-macos-arm64.zip'])];
  assert.equal(selectDownloads(zipOnly).macos.name, 'rapp-2.0.0-macos-arm64.zip');
});

test('ignores prereleases and drafts, and sorts stable releases by publication', () => {
  const future = { ...fixture[0], tag_name: 'v99.0.0', published_at: '2099-01-01', prerelease: true };
  const draft = { ...future, prerelease: false, draft: true };
  assert.equal(selectDownloads([...fixture].reverse().concat(future, draft)).macos.version, 'v2.0.0');
});

test('uses the real asset URL and refuses a foreign download origin', () => {
  const foreign = structuredClone(fixture[0]);
  foreign.assets.forEach(a => (a.browser_download_url = 'https://example.org/installer.pkg'));
  assert.equal(selectDownloads([foreign]).macos, null);
});

test('OS and CPU architecture detection picks Apple silicon vs Intel Mac, Android, Windows and Linux', () => {
  const macUA = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36';
  // High-entropy Client Hints (Chrome/Edge/Brave)
  assert.equal(detectOS(macUA, 'macOS', { architecture: 'x86' }), 'macosIntel');
  assert.equal(detectOS(macUA, 'macOS', { architecture: 'arm' }), 'macos');
  // WebGL GPU renderer fallback (Safari / Firefox)
  assert.equal(detectOS(macUA, 'MacIntel', { renderer: 'Intel(R) Iris(TM) Plus Graphics 655' }), 'macosIntel');
  assert.equal(detectOS(macUA, 'MacIntel', { renderer: 'AMD Radeon Pro 5500M OpenGL Engine' }), 'macosIntel');
  assert.equal(detectOS(macUA, 'MacIntel', { renderer: 'Apple GPU' }), 'macos');
  assert.equal(detectOS(macUA, 'MacIntel', { renderer: 'Apple M4 Max' }), 'macos');
  // No architecture or GPU hints falls back to Apple silicon
  assert.equal(detectOS(macUA), 'macos');
  // iPadOS reporting desktop Mac UA with touch points, plus iPhone
  assert.equal(detectOS(macUA, 'MacIntel', { maxTouchPoints: 5 }), 'ios');
  assert.equal(detectOS('iPhone'), 'ios');
  assert.equal(detectOS('iPad'), 'ios');
  // Android arm64 supported; x86 Android excluded
  assert.equal(detectOS('Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36'), 'android');
  assert.equal(detectOS('Mozilla/5.0 (Linux; Android 14; x86_64) AppleWebKit/537.36'), null);
  assert.equal(detectOS('Mozilla/5.0 (Linux; Android 14)', 'Android', { architecture: 'x86' }), null);
  // Windows x64 vs ARM64
  assert.equal(detectOS('Windows NT 10.0; Win64; x64'), 'windows');
  assert.equal(detectOS('Windows NT 10.0; Win64; x64', 'Windows', { architecture: 'arm' }), null);
  // Linux x86_64 vs ARM
  assert.equal(detectOS('X11; Linux x86_64'), 'linux');
  for (const ua of ['Linux aarch64', 'Linux armv7l']) assert.equal(detectOS(ua), null);
});

test('follows GitHub pagination so packages in older releases are found', async () => {
  let count = 0;
  const result = await fetchReleases(async () => {
    count++;
    return new Response(JSON.stringify(count === 1 ? [fixture[0]] : fixture.slice(1)), {
      headers: count === 1 ? { link: `<https://api.github.com/repos/${REPOSITORY}/releases?per_page=100&page=2>; rel="next"` } : {},
    });
  });
  assert.equal(count, 2);
  assert.equal(selectDownloads(result).linux.version, 'v1.0.0');
});

test('API failure is surfaced for the UI to retain its verified snapshot', async () => {
  await assert.rejects(fetchReleases(async () => new Response('', { status: 403 })), /GitHub 403/);
});

// The snapshot is what the page falls back to when GitHub cannot be reached, so it has to stay usable
// in its own right, whatever release it was taken at.
test('the shipped snapshot is well formed and offers a macOS download', async () => {
  const snapshot = JSON.parse(await readFile(new URL('./releases.json', import.meta.url)));
  assert.ok(Array.isArray(snapshot) && snapshot.length > 0);
  for (const r of snapshot) {
    assert.equal(typeof r.tag_name, 'string');
    assert.equal(typeof r.published_at, 'string');
    assert.ok(!Number.isNaN(Date.parse(r.published_at)), `${r.tag_name} has a readable date`);
    assert.equal(typeof r.draft, 'boolean');
    assert.equal(typeof r.prerelease, 'boolean');
    assert.ok(Array.isArray(r.assets));
    for (const a of r.assets) {
      assert.equal(typeof a.name, 'string');
      assert.equal(typeof a.size, 'number');
      assert.ok(a.browser_download_url.startsWith(`https://github.com/${REPOSITORY}/releases/download/`), a.browser_download_url);
    }
  }
  const macos = selectDownloads(snapshot).macos;
  assert.ok(macos, 'the snapshot resolves a macOS download');
  assert.match(macos.name, /\.pkg$|-macos-arm64\.zip$/);
});
