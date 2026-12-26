import { PLATFORMS, TESTFLIGHT, selectDownloads, detectOS, fetchReleases } from './releases.mjs';
import { TRIAL_COPY, mountTrial, showTrial } from './trial.js';
import { COPY } from './copy.mjs';

const copy = Object.fromEntries(Object.entries(COPY).map(([language, words]) => [language, { ...words, ...TRIAL_COPY[language] }]));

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

// A headline: the pieces between | never break inside; a line may break only between them (a space in English,
// nothing in Japanese and Chinese). Built from text nodes, never markup.
function phrases(el, text) {
  el.replaceChildren();
  text.split(/(\s*\|\s*)/).forEach((part, i) => {
    if (i % 2) el.append(/\s/.test(part) ? ' ' : document.createElement('wbr'));
    else if (part) {
      const span = document.createElement('span');
      span.className = 'phrase';
      span.textContent = part;
      el.append(span);
    }
  });
}

// The FAQPage JSON-LD (written at build time from the English page) follows the questions as they are shown.
// A "<" in the JSON is written as its escape, so the text can never close the script tag.
const LT = '\\' + 'u003c';
function faqData() {
  for (const el of document.querySelectorAll('script[type="application/ld+json"]')) {
    let data;
    try { data = JSON.parse(el.textContent); } catch { continue; }
    if (data['@type'] !== 'FAQPage') continue;
    data.inLanguage = document.documentElement.lang;
    data.mainEntity = [...document.querySelectorAll('#faq details')].map(d => ({
      '@type': 'Question',
      name: d.querySelector('summary').textContent.trim(),
      acceptedAnswer: { '@type': 'Answer', text: d.querySelector('p').textContent.trim() },
    }));
    el.textContent = JSON.stringify(data).replace(/</g, LT);
  }
}

function render() {
  const t = copy[language];
  document.documentElement.lang = language === 'zh' ? 'zh-Hans' : language;
  document.title = t.title;
  document.querySelector('meta[name=description]').content = t.intro;
  // Each language is its own page for search engines (hreflang in index.html): the canonical URL follows it.
  const canonical = document.querySelector('link[rel=canonical]');
  if (canonical) canonical.href = 'https://rapphub.com/' + (language === 'en' ? '' : '?lang=' + language);
  document.querySelectorAll('[data-i18n]').forEach(el => { el.textContent = t[el.dataset.i18n]; });
  document.querySelectorAll('[data-i18n-href]').forEach(el => { el.href = t[el.dataset.i18nHref]; });
  document.querySelectorAll('[data-i18n-phrases]').forEach(el => phrases(el, t[el.dataset.i18nPhrases]));
  document.querySelectorAll('[data-language]').forEach(el => {
    if (el.dataset.language === language) el.setAttribute('aria-current', 'page');
    else el.removeAttribute('aria-current');
  });
  $('#theme').setAttribute('aria-label', t.theme);
  for (const option of $('#theme').options) option.textContent = t.themes[option.value];
  $('#copy').setAttribute('aria-label', t.copy);
  $('#copy-label').textContent = t.copy;
  trial?.render();
  faqData();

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
showTrial(document);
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
