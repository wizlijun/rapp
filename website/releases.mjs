export const REPOSITORY = 'wizlijun/rapp';
// The public link of App Store Connect's external group "rApp Beta" (its tester limit is set there).
export const TESTFLIGHT = 'https://testflight.apple.com/join/mfmv8HYv';
const rules = {
  macos: { preferred: /^rapp-\d+\.\d+\.\d+(-macos-arm64)?\.pkg$/i, alternate: /^rapp-.*macos-arm64\.zip$/i },
  macosIntel: { preferred: /^rapp-\d+\.\d+\.\d+-macos-x86_64\.pkg$/i, alternate: /^rapp-.*macos-x86_64\.zip$/i },
  linux: { preferred: /^rapp-omarchy-.*-x86_64\.pkg\.tar\.zst$/i, alternate: /^rapp-.*omarchy-x86_64\.tar\.gz$/i },
  windows: { preferred: /^rapp-.*-windows-x64-setup\.exe$/i },
  android: { preferred: /^rapp-.*-android-arm64\.apk$/i },
};
export const PLATFORMS = ['macos', 'macosIntel', 'linux', 'windows', 'android'];

export function selectDownloads(releases) {
  const stable = releases.filter(r => !r.draft && !r.prerelease)
    .sort((a, b) => Date.parse(b.published_at) - Date.parse(a.published_at));
  return Object.fromEntries(Object.entries(rules).map(([os, rule]) => {
    for (const release of stable) {
      const assets = release.assets ?? [];
      const asset = assets.find(a => rule.preferred.test(a.name)) ?? assets.find(a => rule.alternate?.test(a.name));
      if (!asset) continue;
      // Only direct assets from this repository; never construct a /latest/download URL.
      const prefix = `https://github.com/${REPOSITORY}/releases/download/`;
      if (!asset.browser_download_url?.startsWith(prefix)) continue;
      return [os, { ...asset, version: release.tag_name, release: release.html_url }];
    }
    return [os, null];
  }));
}

export function detectOS(ua, platform = '', hints = {}) {
  const text = `${ua} ${platform}`;
  const arch = String(hints?.architecture ?? '').toLowerCase();
  const renderer = String(hints?.renderer ?? '');
  const touchPoints = Number(hints?.maxTouchPoints ?? 0);

  if (/iPhone|iPad|iPod/i.test(text)) return 'ios';
  if (/Macintosh/i.test(text) && touchPoints > 1) return 'ios';

  if (/Android/i.test(text)) {
    if (arch === 'x86' || (/\bx86(_64)?\b|i[3-6]86/i.test(text) && !/arm|aarch64/i.test(text))) return null;
    return 'android';
  }

  if (/Mac/i.test(text)) {
    if (arch === 'x86' || arch === 'x86_64') return 'macosIntel';
    if (arch === 'arm' || arch === 'arm64') return 'macos';
    if (/apple\s*(m\d|gpu)/i.test(renderer)) return 'macos';
    if (/\b(intel|amd|radeon|ati|nvidia|geforce)\b/i.test(renderer)) return 'macosIntel';
    return 'macos';
  }

  if (/Windows|Win32/i.test(text)) {
    if (arch === 'arm' || arch === 'arm64' || (/\barm64\b/i.test(text) && !/\b(x64|win64|wow64|x86_64)\b/i.test(text))) {
      return null;
    }
    return 'windows';
  }

  if (/Linux/i.test(text)) {
    if (arch === 'arm' || arch === 'arm64' || /aarch64|armv|arm64/i.test(text)) return null;
    return 'linux';
  }

  return null;
}

export async function fetchReleases(fetcher = fetch) {
  let url = `https://api.github.com/repos/${REPOSITORY}/releases?per_page=100`;
  const releases = [];
  for (let page = 0; url && page < 10; page++) {
    const response = await fetcher(url, { headers: { Accept: 'application/vnd.github+json' }, signal: AbortSignal.timeout(5000) });
    if (!response.ok) throw new Error(`GitHub ${response.status}`);
    const batch = await response.json();
    if (!Array.isArray(batch)) throw new Error('Invalid releases');
    releases.push(...batch);
    const next = response.headers.get('link')?.match(/<([^>]+)>; rel="next"/)?.[1];
    url = next?.startsWith(`https://api.github.com/repos/${REPOSITORY}/releases?`) ? next : null;
  }
  if (url) throw new Error('Release pagination incomplete');
  return releases;
}
