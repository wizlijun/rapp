// The homepage's public-relay trial block (spec 2026-12-11 public trial queue): a static block with
// an email box. mountTrial(doc, fetchFn, text) wires the form; text() returns the current copy.

// Whether the public relay takes requests yet (spec 2026-12-27 public relay §3.3). Set it to true once
// the public relay runs, then deploy the site: the block and the link to it show. index.html keeps both
// hidden, so nothing flashes while it is false.
export const TRIAL_OPEN = false;

export function showTrial(doc, open = TRIAL_OPEN) {
  if (!open) return;
  const block = doc.getElementById('trial');
  const jump = doc.querySelector('.trial-jump');
  if (block) block.hidden = false;
  if (jump) jump.hidden = false;
}

export const TRIAL_COPY = {
  en: {
    trialTitle: 'No server? Try our public relay.',
    trialLead: 'Free during the public beta, 100 spots. Leave your email. We open accounts in order and email you an activation link. The activation page is in Chinese for now.',
    trialSubmit: 'Request access',
    trialNote: 'End-to-end encrypted · First come, first served',
    trialBusy: 'Sending…',
    trialDone: 'Got it. We will email your activation link once your account is open.',
    trialInvalid: 'Check your email, e.g. bob@example.com.',
    trialFailed: 'Could not send. Please try again later.',
  },
  ja: {
    trialTitle: 'サーバーがなくても、公開中継で試せます。',
    trialLead: 'パブリックベータ期間中は無料、先着 100 名です。メールアドレスを残してください。順番に開通し、有効化リンクをメールでお送りします。有効化ページは今のところ中国語のみです。',
    trialSubmit: '申し込む',
    trialNote: 'エンドツーエンド暗号化 · 申し込み順に開通',
    trialBusy: '送信中…',
    trialDone: '受け付けました。開通したら有効化リンクをメールでお送りします。',
    trialInvalid: 'メールアドレスを確認してください（例：bob@example.com）。',
    trialFailed: '送信できませんでした。しばらくしてからお試しください。',
  },
  zh: {
    trialTitle: '没有服务器？先用公共中继。',
    trialLead: '公测期间免费，限 100 个名额。留下邮箱，按顺序开通，激活链接发到你的邮箱。',
    trialSubmit: '申请试用',
    trialNote: '端到端加密 · 按申请顺序开通',
    trialBusy: '提交中…',
    trialDone: '已收到。开通后会收到一封激活信。',
    trialInvalid: '邮箱格式不对，比如 bob@example.com。',
    trialFailed: '没提交成功，请稍后再试。',
  },
};

export function mountTrial(doc, fetchFn, text) {
  const el = id => doc.getElementById(id);
  // phase: form | busy | done; message: '' | invalid | failed
  const state = { phase: 'form', message: '' };

  function render() {
    const t = text();
    el('trial-form').hidden = state.phase === 'done';
    el('trial-email').disabled = state.phase === 'busy';
    el('trial-submit').disabled = state.phase === 'busy';
    el('trial-submit').textContent = state.phase === 'busy' ? t.trialBusy : t.trialSubmit;
    const status = el('trial-status');
    let line = '';
    if (state.phase === 'done') line = t.trialDone;
    else if (state.message === 'invalid') line = t.trialInvalid;
    else if (state.message === 'failed') line = t.trialFailed;
    status.textContent = line;
    status.hidden = !line;
    status.dataset.kind = state.phase === 'done' ? 'ok' : 'note';
  }

  el('trial-form').addEventListener('submit', async event => {
    event.preventDefault();
    if (state.phase !== 'form') return;
    const email = el('trial-email').value.trim();
    if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) {
      state.message = 'invalid';
      render();
      return;
    }
    state.phase = 'busy';
    state.message = '';
    render();
    try {
      const res = await fetchFn('/api/trial', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email }),
      });
      const body = await res.json().catch(() => ({}));
      if (res.status === 200 && body.ok === true) state.phase = 'done';
      else {
        state.phase = 'form';
        state.message = res.status === 400 && body.error === 'email' ? 'invalid' : 'failed';
      }
    } catch {
      state.phase = 'form';
      state.message = 'failed';
    }
    render();
  });

  return { render, state };
}
