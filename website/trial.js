// The homepage's public-relay trial block (spec 2026-12-11 public trial queue): a static block with
// an email box. mountTrial(doc, fetchFn, text) wires the form; text() returns the current copy.

export const TRIAL_COPY = {
  en: {
    trialTitle: 'No server? Try our public relay.',
    trialLead: 'Free trial, 100 spots. Leave your email. When we open your account, you get an activation link by email.',
    trialSubmit: 'Request access',
    trialNote: 'End-to-end encrypted. The relay only sees ciphertext · First come, first served',
    trialBusy: 'Sending…',
    trialDone: 'Got it. We will email your activation link once your account is open.',
    trialInvalid: 'Check your email, e.g. bob@example.com.',
    trialFailed: 'Could not send. Please try again later.',
  },
  ja: {
    trialTitle: 'サーバーがなくても、公開中継で試せます。',
    trialLead: '無料トライアル、先着 100 名。メールアドレスを残してください。開通したら有効化リンクをメールでお送りします。',
    trialSubmit: '申し込む',
    trialNote: 'エンドツーエンド暗号化。中継は暗号文しか見られません · 申し込み順に開通',
    trialBusy: '送信中…',
    trialDone: '受け付けました。開通したら有効化リンクをメールでお送りします。',
    trialInvalid: 'メールアドレスを確認してください（例：bob@example.com）。',
    trialFailed: '送信できませんでした。しばらくしてからお試しください。',
  },
  zh: {
    trialTitle: '没有服务器？先用公共中转。',
    trialLead: '免费试用，限 100 个名额。留下邮箱，开通后激活链接会发到你的邮箱。',
    trialSubmit: '申请试用',
    trialNote: '端到端加密，中转只看到密文 · 按申请顺序开通',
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
