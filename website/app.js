import { PLATFORMS, TESTFLIGHT, selectDownloads, detectOS, fetchReleases } from './releases.mjs';
import { TRIAL_COPY, mountTrial } from './trial.js';

const copy = {
  en: {
    headline1: 'More agents.', headline2: 'One Pad.',
    intro: 'Your agents work across machines. Keep your attention in one place.',
    recommendation: 'Recommended: an Omarchy tablet.',
    download: 'Download for', choose: 'Choose your download',
    downloadsTitle: 'Downloads', otherPlatforms: 'All platforms ↓',
    thisDevice: 'This device', switchToIntel: 'Intel Mac (x86_64)?', switchToApple: 'Apple silicon Mac?',
    macos: 'macOS', macosPrimary: 'macOS (Apple silicon)', apple: 'Apple silicon · .pkg',
    macosIntel: 'macOS (Intel)', macosIntelPrimary: 'macOS (Intel)', appleIntel: 'Intel x86_64 · .pkg',
    linux: 'Omarchy / Arch', linuxArch: 'x86_64 · .pkg.tar.zst',
    windows: 'Windows', windowsArch: 'x64 · .exe',
    windowsUnsigned: 'Unsigned: Windows warns on first run — choose “Run anyway”.',
    android: 'Android', androidArch: 'arm64 · Android 14+ · .apk',
    ios: 'iOS / iPadOS', iosArch: 'iPhone & iPad · iOS 17+', testflight: 'Join the TestFlight beta', testflightSpots: 'TestFlight beta · 100 spots',
    unavailable: 'No build yet', all: 'All releases ↗',
    relayTitle: 'Your relay. Your rules.',
    e2e: 'End-to-end encrypted.',
    relayNote: 'rApp 0.6+ on both devices · Open UDP 22026 · Save the key printed at install',
    script: 'View script ↗', releases: 'Releases ↗', codeSigningPolicy: 'Code signing policy ↗', privacy: 'Privacy ↗', theme: 'Theme', themes: { avatar: 'Hologram', matrix: 'Terminal', westworld: 'Carbon', paper: 'Paper', bull: 'Bull' },
    copied: 'Copied', copy: 'Copy install command',
    legacy: 'Linux v0.5.2 uses legacy connections. The E2E relay requires rApp 0.6+ on both devices.',
    cached: 'Saved release list', unsupported: 'Choose a supported platform below.',
    apple_mobile: 'Works on iPhone Duo',
  },
  ja: {
    headline1: 'エージェントが増えても。', headline2: 'One Pad.',
    intro: 'エージェントは複数のマシンで。あなたの集中は、ひとつの場所に。',
    recommendation: 'おすすめ：Omarchy 搭載のタブレット。',
    download: 'ダウンロード：', choose: 'ダウンロードを選択',
    downloadsTitle: 'ダウンロード', otherPlatforms: 'すべてのプラットフォーム ↓',
    thisDevice: 'このデバイス', switchToIntel: 'Intel Mac (x86_64) をお使いですか？', switchToApple: 'Apple シリコン Mac をお使いですか？',
    macos: 'macOS', macosPrimary: 'macOS (Apple シリコン)', apple: 'Apple シリコン · .pkg',
    macosIntel: 'macOS (Intel)', macosIntelPrimary: 'macOS (Intel)', appleIntel: 'Intel x86_64 · .pkg',
    linux: 'Omarchy / Arch', linuxArch: 'x86_64 · .pkg.tar.zst',
    windows: 'Windows', windowsArch: 'x64 · .exe',
    windowsUnsigned: '未署名：初回実行時に Windows が警告を表示します。「実行」を選んでください。',
    android: 'Android', androidArch: 'arm64 · Android 14 以降 · .apk',
    ios: 'iOS / iPadOS', iosArch: 'iPhone / iPad · iOS 17 以降', testflight: 'TestFlight ベータ版に参加', testflightSpots: 'TestFlight ベータ版 · 先着 100 名',
    unavailable: '未提供', all: 'すべてのリリース ↗',
    relayTitle: '自分の中継サーバーを、自由に。',
    e2e: 'エンドツーエンド暗号化。',
    relayNote: '両端に rApp 0.6 以降が必要 · UDP 22026 を開放 · インストール時のキーを保存',
    script: 'スクリプト ↗', releases: 'リリース ↗', codeSigningPolicy: 'Code signing policy ↗', privacy: 'プライバシー ↗', theme: 'テーマ', themes: { avatar: 'Hologram', matrix: 'Terminal', westworld: 'Carbon', paper: 'Paper', bull: 'Bull' },
    copied: 'コピーしました', copy: 'インストールコマンドをコピー',
    legacy: 'Linux v0.5.2 は旧接続方式です。E2E 中継には両端で rApp 0.6 以降が必要です。',
    cached: '保存済みリリース一覧', unsupported: '下から対応プラットフォームを選択してください。',
    apple_mobile: 'iPhone Duo 対応',
  },
  zh: {
    headline1: '更多 Agent。', headline2: '一个 Pad。',
    intro: 'Agent 分布在不同机器，你的注意力，留在一处。',
    recommendation: '推荐使用 Omarchy 平板电脑。',
    download: '下载', choose: '选择下载版本',
    downloadsTitle: '全部平台下载', otherPlatforms: '查看全部平台 ↓',
    thisDevice: '当前设备', switchToIntel: '使用 Intel 芯片 Mac？', switchToApple: '使用 Apple 芯片 Mac？',
    macos: 'macOS', macosPrimary: 'macOS (Apple 芯片)', apple: 'Apple 芯片 · .pkg',
    macosIntel: 'macOS (Intel)', macosIntelPrimary: 'macOS (Intel)', appleIntel: 'Intel x86_64 · .pkg',
    linux: 'Omarchy / Arch', linuxArch: 'x86_64 · .pkg.tar.zst',
    windows: 'Windows', windowsArch: 'x64 · .exe',
    windowsUnsigned: '未签名：首次运行时 Windows 会提示，选“仍要运行”',
    android: '安卓', androidArch: 'arm64 · Android 14 及以上 · .apk',
    ios: 'iOS / iPadOS', iosArch: 'iPhone 与 iPad · iOS 17 及以上', testflight: '加入 TestFlight 测试', testflightSpots: 'TestFlight 测试版 · 限 100 人',
    unavailable: '暂未提供', all: '全部版本 ↗',
    relayTitle: '自己的中继，自己掌握。',
    e2e: '端到端加密。',
    relayNote: '两端均需 rApp 0.6+ · 开放 UDP 22026 · 保存安装时显示的 key',
    script: '查看脚本 ↗', releases: '发布记录 ↗', codeSigningPolicy: '代码签名政策 (Code signing policy) ↗', privacy: '隐私政策 ↗', theme: '主题', themes: { avatar: 'Hologram', matrix: 'Terminal', westworld: 'Carbon', paper: 'Paper', bull: 'Bull' },
    copied: '已复制', copy: '复制安装命令',
    legacy: 'Linux v0.5.2 使用旧连接方式；E2E 新中继需要两端均为 rApp 0.6+。',
    cached: '已保存的版本列表', unsupported: '请从下方选择支持的平台。',
    apple_mobile: '已适配 iPhone Duo',
  },
};

const sceneCopy = {
  en: { sceneTitle: 'A command pad for your agents', sceneDescription: 'Terminal runs on cloud Linux and Claude on a remote Mac. View and control both in One Pad on Omarchy. A note labeled Context sits beside the sessions.', sceneCloud: 'LINUX IN THE CLOUD', sceneMac2: 'MAC AT WORK', sceneHere: 'OMARCHY', sceneCloudTab: 'cloud', sceneWork: 'work', sceneInput: 'Reply from here…', sceneCaption: 'A command pad for your agents.' },
  ja: { sceneTitle: 'エージェントを操作する、一枚のパッド', sceneDescription: 'クラウドの Linux で動く Terminal と、別の Mac で動く Claude を、Omarchy の One Pad で表示し、操作できます。セッションの横には Context と書かれたメモがあります。', sceneCloud: 'クラウド LINUX', sceneMac2: '職場の MAC', sceneHere: 'OMARCHY', sceneCloudTab: 'クラウド', sceneWork: '職場', sceneInput: 'ここから返信…', sceneCaption: 'エージェントを操作する、一枚のパッド。' },
  zh: { sceneTitle: '你的 Agent 指挥台', sceneDescription: 'Terminal 在云端 Linux 上运行，Claude 在远程 Mac 上运行。在 Omarchy 的 One Pad 中查看和操作这两个会话。会话旁有一张写着 Context 的便签。', sceneCloud: '云端 LINUX', sceneMac2: '办公室的 MAC', sceneHere: 'OMARCHY', sceneCloudTab: '云端', sceneWork: '办公室', sceneInput: '在这里回复…', sceneCaption: '你的 Agent 指挥台。' },
};
for (const language of Object.keys(copy)) Object.assign(copy[language], sceneCopy[language], TRIAL_COPY[language]);

function probeRenderer() {
  try {
    const canvas = document.createElement('canvas');
    const gl = canvas.getContext('webgl') || canvas.getContext('experimental-webgl');
    if (!gl) return '';
    const debug = gl.getExtension('WEBGL_debug_renderer_info');
    const renderer = debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    gl.getExtension('WEBGL_lose_context')?.loseContext();
    return typeof renderer === 'string' ? renderer : '';
  } catch {
    return '';
  }
}

const params = new URLSearchParams(location.search);
let language = Object.hasOwn(copy, params.get('lang')) ? params.get('lang') : 'en';
let downloads = {};
let cached = false;
const webglRenderer = probeRenderer();
const basePlatform = navigator.userAgentData?.platform ?? navigator.platform ?? '';
const touchPoints = navigator.maxTouchPoints ?? 0;
let detectedOS = detectOS(navigator.userAgent, basePlatform, { renderer: webglRenderer, maxTouchPoints: touchPoints });
let selectedOS = detectedOS;
let userPicked = false;
const $ = s => document.querySelector(s);
let trial = null;

function archOf(t, name) {
  if (name === 'macos') return t.apple;
  if (name === 'macosIntel') return t.appleIntel;
  if (name === 'android') return t.androidArch;
  if (name === 'windows') return t.windowsArch;
  return t.linuxArch;
}

function primaryNameOf(t, name) {
  if (name === 'macos') return t.macosPrimary;
  if (name === 'macosIntel') return t.macosIntelPrimary;
  return t[name];
}

function render() {
  const t = copy[language];
  document.documentElement.lang = language === 'zh' ? 'zh-Hans' : language;
  document.title = `rapp — ${t.headline1} ${t.headline2}`;
  document.querySelector('meta[name=description]').content = t.intro;
  document.querySelectorAll('[data-i18n]').forEach(el => { el.textContent = t[el.dataset.i18n]; });
  document.querySelectorAll('[data-language]').forEach(el => {
    if (el.dataset.language === language) el.setAttribute('aria-current', 'page');
    else el.removeAttribute('aria-current');
  });
  $('#theme').setAttribute('aria-label', t.theme);
  for (const option of $('#theme').options) option.textContent = t.themes[option.value];
  $('#copy').setAttribute('aria-label', t.copy);
  $('#copy-label').textContent = t.copy;
  trial?.render();

  const os = selectedOS;
  const asset = os ? downloads[os] : null;
  $('#download-label').textContent = asset ? `${t.download} ${primaryNameOf(t, os)}` : t.choose;
  $('#download').href = asset?.browser_download_url ?? '#downloads';
  $('#download-meta').textContent = asset
    ? `${asset.version} · ${archOf(t, os)} · ${(asset.size / 1e6).toFixed(1)} MB${cached ? ` · ${t.cached}` : ''}`
    : t.unsupported;
  if (os === 'ios') {
    $('#download-label').textContent = t.testflight;
    $('#download').href = TESTFLIGHT;
    $('#download-meta').textContent = t.iosArch;
  }

  // Quick links under the primary button: Mac chip switcher + jump to unified downloads grid.
  const links = $('#download-links');
  links.replaceChildren();
  if (os === 'macos' || os === 'macosIntel') {
    const other = os === 'macos' ? 'macosIntel' : 'macos';
    if (downloads[other]) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.textContent = os === 'macos' ? t.switchToIntel : t.switchToApple;
      btn.addEventListener('click', () => {
        selectedOS = other;
        userPicked = true;
        render();
      });
      links.append(btn);
    }
  }
  const allJump = document.createElement('a');
  allJump.href = '#downloads';
  allJump.textContent = t.otherPlatforms;
  links.append(allJump);

  // Unified multi-platform downloads grid.
  const grid = $('#platforms');
  grid.replaceChildren();
  for (const name of PLATFORMS) {
    const available = downloads[name];
    const card = document.createElement(available ? 'a' : 'div');
    card.className = available ? 'platform-card' : 'platform-card unavailable';
    if (name === selectedOS) card.dataset.selected = 'true';
    if (available) {
      card.href = available.browser_download_url;
      card.addEventListener('click', event => {
        if (event.shiftKey) return;
        selectedOS = name;
        userPicked = true;
        render();
      });
    }

    const head = document.createElement('div');
    head.className = 'platform-head';
    const titleWrap = document.createElement('div');
    const title = document.createElement('div');
    title.className = 'platform-name';
    title.textContent = t[name];
    const arch = document.createElement('div');
    arch.className = 'platform-arch';
    arch.textContent = archOf(t, name);
    titleWrap.append(title, arch);
    head.append(titleWrap);

    if (name === detectedOS) {
      const badge = document.createElement('span');
      badge.className = 'platform-badge';
      badge.textContent = t.thisDevice;
      head.append(badge);
    }

    const foot = document.createElement('div');
    foot.className = 'platform-foot';
    const info = document.createElement('span');
    info.textContent = available ? `${available.version} · ${(available.size / 1e6).toFixed(1)} MB` : t.unavailable;
    foot.append(info);
    if (available) {
      const arrow = document.createElement('span');
      arrow.className = 'platform-arrow';
      arrow.setAttribute('aria-hidden', 'true');
      arrow.textContent = '↓';
      foot.append(arrow);
    }

    card.append(head);
    if (name === 'windows' && available) {
      const note = document.createElement('div');
      note.className = 'platform-note';
      note.textContent = t.windowsUnsigned;
      card.append(note);
    }
    card.append(foot);
    grid.append(card);
  }

  // iOS / iPadOS: no file to download, the card opens TestFlight.
  const mobile = document.createElement('a');
  mobile.className = 'platform-card';
  mobile.href = TESTFLIGHT;
  if (selectedOS === 'ios') mobile.dataset.selected = 'true';
  const mHead = document.createElement('div');
  mHead.className = 'platform-head';
  const mWrap = document.createElement('div');
  const mTitle = document.createElement('div');
  mTitle.className = 'platform-name';
  mTitle.textContent = t.ios;
  const mArch = document.createElement('div');
  mArch.className = 'platform-arch';
  mArch.textContent = t.iosArch;
  mWrap.append(mTitle, mArch);
  mHead.append(mWrap);
  if (detectedOS === 'ios') {
    const badge = document.createElement('span');
    badge.className = 'platform-badge';
    badge.textContent = t.thisDevice;
    mHead.append(badge);
  }
  const mNote = document.createElement('div');
  mNote.className = 'platform-note';
  mNote.textContent = t.apple_mobile;
  const mFoot = document.createElement('div');
  mFoot.className = 'platform-foot';
  const mInfo = document.createElement('span');
  mInfo.textContent = t.testflightSpots;
  const mArrow = document.createElement('span');
  mArrow.className = 'platform-arrow';
  mArrow.setAttribute('aria-hidden', 'true');
  mArrow.textContent = '↗';
  mFoot.append(mInfo, mArrow);
  mobile.append(mHead, mNote, mFoot);
  grid.append(mobile);

  const note = $('#compatibility');
  const legacyLinux = Boolean(downloads.linux && /^v?0\.[0-5]\./.test(downloads.linux.version));
  const winUnsigned = Boolean(downloads.windows && os === 'windows');
  const notes = [ifLegacy(legacyLinux, t.legacy), ifLegacy(winUnsigned, t.windowsUnsigned)].filter(Boolean);
  note.hidden = notes.length === 0;
  note.textContent = notes.join(' · ');
}

function ifLegacy(cond, text) { return cond ? text : ''; }

document.querySelectorAll('[data-language]').forEach(el => el.addEventListener('click', event => {
  event.preventDefault();
  language = el.dataset.language;
  const url = new URL(location.href);
  url.searchParams.set('lang', language);
  history.replaceState(null, '', url);
  render();
}));

$('#theme').value = document.documentElement.dataset.theme;
$('#theme').addEventListener('change', event => {
  document.documentElement.dataset.theme = event.target.value;
  // The browser's own bar takes the page's colour, white under Paper.
  document.querySelector('meta[name=theme-color]').content = getComputedStyle(document.body).backgroundColor;
});

$('#copy').addEventListener('click', async () => {
  try {
    await navigator.clipboard.writeText($('#install-command').textContent);
    $('#copy').setAttribute('aria-label', copy[language].copied);
    $('#copy').innerHTML = '<span aria-live="polite">✓</span>';
    setTimeout(() => {
      $('#copy').innerHTML = '<svg aria-hidden="true" viewBox="0 0 20 20"><rect x="7" y="6" width="9" height="11" rx="1"/><path d="M12 6V3H3v11h4"/></svg>';
      $('#copy').setAttribute('aria-label', copy[language].copy);
    }, 1800);
  } catch {
    const range = document.createRange();
    range.selectNodeContents($('#install-command'));
    getSelection().removeAllRanges();
    getSelection().addRange(range);
  }
});

trial = mountTrial(document, (url, init) => fetch(url, init), () => copy[language]);
render();

// Refine CPU architecture asynchronously on Chromium browsers (accurately tells Intel x86_64 from Apple silicon).
if (navigator.userAgentData?.getHighEntropyValues) {
  navigator.userAgentData.getHighEntropyValues(['architecture', 'platform']).then(values => {
    const refined = detectOS(navigator.userAgent, values.platform || basePlatform, {
      architecture: values.architecture,
      renderer: webglRenderer,
      maxTouchPoints: touchPoints,
    });
    if (refined !== detectedOS) {
      detectedOS = refined;
      if (!userPicked) selectedOS = refined;
      render();
    }
  }).catch(() => {});
}

try {
  const response = await fetch('./releases.json');
  if (response.ok) {
    downloads = selectDownloads(await response.json());
    cached = true;
    render();
  }
} catch {}

try {
  downloads = selectDownloads(await fetchReleases());
  cached = false;
  render();
} catch {
  /* Keep the last verified per-platform links. */
}
