// The activation page's words in every language (activate.html, activate.js). English is the default;
// ?lang=ja and ?lang=zh switch, as on the homepage. activate-page.test.mjs checks every key is in all three.
//
// The app's screens are still Chinese only, so the English and Japanese lines name a place in the app by
// its Chinese words with a translation after them, the way the activation email does.

export const ACTIVATE_COPY = {
  en: {
    title: 'Generate your rApp key',
    relayLabel: 'Relay address',
    intro: 'Press the button below to get a key that is yours alone. This link works only once.',
    go: 'Generate my key',
    busy: 'Generating…',
    once: 'You will see this only once. Copy it and keep it somewhere safe.',
    keyLabel: 'Key',
    copy: 'Copy',
    copied: 'Copied',
    copyFailed: 'Copy it by hand',
    next: 'On each of your devices, open rApp and go to 设备 → 本机 (Devices → This device). Enter the relay address (接入点) and the key. Your devices then trust each other on their own.',
    lost: 'Closed the page before you saved them? Ask the admin to send you a new link.',
    incomplete: 'This link is incomplete. Copy the whole link from the email and open it again.',
    invalid: 'This link no longer works. It is more than 24 hours old, or it was already used. Ask the admin to send you a new one. If you did not use it, someone else may have. Please tell the admin.',
    unavailable: 'Can’t reach the server right now. Please try again later. This link has not been used yet.',
  },
  ja: {
    title: 'rApp のキーを生成',
    relayLabel: '中継サーバーのアドレス',
    intro: '下のボタンを押すと、あなた専用のキーができます。このリンクは 1 回しか使えません。',
    go: 'キーを生成',
    busy: '生成しています…',
    once: '表示されるのはこの 1 回だけです。先にコピーして、安全な場所に保存してください。',
    keyLabel: 'キー',
    copy: 'コピー',
    copied: 'コピーしました',
    copyFailed: '手動でコピーしてください',
    next: 'お使いの各デバイスで rApp を開き、「设备 → 本机」（デバイス → このデバイス）を開きます。中継サーバーのアドレス（接入点）とキーを入力してください。あとはデバイス同士が自動で信頼し合います。',
    lost: '保存する前にページを閉じてしまった場合は、管理者に新しいリンクを送ってもらってください。',
    incomplete: 'このリンクは途中で切れています。メールからリンクを全部コピーして、もう一度開いてください。',
    invalid: 'このリンクはもう使えません。24 時間を過ぎたか、すでに使われています。管理者に新しいリンクを送ってもらってください。使った覚えがない場合は、ほかの人が使った可能性があります。管理者に知らせてください。',
    unavailable: 'いまサーバーにつながりません。しばらくしてから、もう一度お試しください。このリンクはまだ使われていません。',
  },
  zh: {
    title: '生成你的 rApp key',
    relayLabel: '接入点',
    intro: '点下面的按钮，生成只属于你的 key。这个链接只能用一次。',
    go: '生成我的 key',
    busy: '正在生成…',
    once: '只显示这一次。请先复制保存好。',
    keyLabel: 'key',
    copy: '复制',
    copied: '已复制',
    copyFailed: '请手动复制',
    next: '在你的每台设备上打开 rApp：设备 → 本机，填入接入点和 key。设备之间会自动互信。',
    lost: '没抄下来、关掉了页面？请联系管理员重新发送。',
    incomplete: '这个链接不完整，请从邮件里完整复制再打开。',
    invalid: '这个链接已经失效（超过 24 小时，或者已经用过）。请联系管理员重新发送。如果你没有用过它，说明别人可能用了，请告诉管理员。',
    unavailable: '暂时连不上服务器，请稍后再试。这个链接还没有用掉。',
  },
};

/** The page's language from the address: ?lang=ja or ?lang=zh, English for anything else. */
export function pickLanguage(search) {
  const lang = new URLSearchParams(search || '').get('lang');
  return lang && Object.hasOwn(ACTIVATE_COPY, lang) ? lang : 'en';
}

/** What goes in <html lang>. */
export const HTML_LANG = { en: 'en', ja: 'ja', zh: 'zh-Hans' };
