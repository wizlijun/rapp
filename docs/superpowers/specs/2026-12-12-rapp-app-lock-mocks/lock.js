
// lock.html?v=a|b|c &state=input|setup|wait|wrong &skin=matrix|avatar &device=pad|phone &kbd=1(接了键盘) &still=1(截图)
const q = new URLSearchParams(location.search);
const V = q.get('v') || 'a', SKIN = q.get('skin') || 'matrix', PHONE = q.get('device') === 'phone';
const still = q.has('still');
let state = q.get('state') || 'input';
const CODE = '123456';
let typed = '', first = '', step = 1, wrong = 0, left = 0, note = '', busy = false, timer;
let up = !q.has('kbd'); // 没接键盘就弹出数字键盘
if (state === 'wrong') { state = 'input'; note = '密码不对，再试一次'; wrong = 1; }
if (still) { if (state === 'input' && !note && !q.has('empty')) typed = '482'; if (state === 'setup') typed = '73'; if (state === 'wait') left = 27; }

const icon = {
  face: '<svg viewBox="0 0 32 32"><path d="M3 10V6a3 3 0 013-3h4M22 3h4a3 3 0 013 3v4M29 22v4a3 3 0 01-3 3h-4M10 29H6a3 3 0 01-3-3v-4M11 11v3M21 11v3M16 11v7h-2M11 22q5 4 10 0"/></svg>',
  finger: '<svg viewBox="0 0 32 32"><path d="M7 8q9-9 18 0M5 17q0-10 11-10t11 10v3M9 23q-1-3-1-6 0-7 8-7t8 7q0 6 3 7M12 27q-2-5-1-10 1-4 5-4t5 4q0 8 5 9M16 17q0 8 5 12"/></svg>',
  del: '<svg viewBox="0 0 32 32"><path d="M11 7h17v18H11L3 16zM15 12l8 8M23 12l-8 8"/></svg>',
  down: '<svg viewBox="0 0 32 32"><path d="M4 5h24v13H4zM9 10h1M15 10h1M21 10h1M11 14h10M11 24l5 4 5-4"/></svg>'
};
const bioKind = SKIN === 'avatar' || PHONE ? 'finger' : 'face';

const digit = k => '<button class="key" data-k="' + k + '">' + k + '</button>';
const forgot = '<button class="link u" data-k="forgot">忘了密码</button>';
function padHTML() {
  const f = state === 'setup' ? '' : forgot;
  if (V === 'c') return '<div class="keys">' + '1234567890'.split('').map(digit).join('') + '</div><div class="row"><button class="link" data-k="hide">收起键盘</button>' + (f || '<span></span>') + '<button class="link" data-k="del">删一位</button></div>';
  return '<div class="keys">' + '123456789'.split('').map(digit).join('') +
    '<button class="key fn" data-k="hide" aria-label="收起键盘">' + icon.down + '</button>' + digit('0') +
    '<button class="key fn" data-k="del" aria-label="删一位">' + icon.del + '</button></div>' + (f || '<div style="height:48px"></div>');
}

const stage = document.getElementById('stage');
stage.innerHTML = '<div class="wall"></div><div class="under">进来了</div><i class="door t"></i><i class="door b"></i><div class="ui">' +
  (V === 'c' ? '<div class="clock"><b>21:47</b><span>书房的 iPad</span></div>' : '') +
  '<div class="cap"></div><div class="field"></div><div class="below"></div><div class="pad">' + padHTML() + '</div></div>';
const $ = s => stage.querySelector(s);

function paint() {
  stage.className = SKIN + ' v' + V + (PHONE ? ' phone' : '') + (up ? ' kb' : '') + (state === 'wait' ? ' wait' : note && !typed ? ' bad' : '') + (busy === 'check' ? ' checking' : '');
  $('.pad').classList.toggle('up', up);
  $('.cap').textContent = state !== 'setup' ? '' : typed || note ? (step === 1 ? '设一个 6 位密码' : '再输一遍') : (step === 1 ? '以后打开 rApp 要先输它' : '和刚才的一样就设好了');
  const ph = state === 'wait' ? '输错太多次，' + left + ' 秒后再试' : note || (state === 'setup' ? (step === 1 ? '设一个 6 位密码' : '再输一遍') : '输入密码');
  $('.field').innerHTML = (V === 'b' ? '<svg class="flow"><rect x="2" y="2" style="width:calc(100% - 4px);height:calc(100% - 4px)" pathLength="100"/></svg>' : '') +
    (typed ? '<div class="dots">' + '<i class="dot"></i>'.repeat(typed.length) + '</div>' : '<span class="ph">' + ph + '</span>') +
    (state === 'input' && !typed ? '<button class="bio" data-k="bio" aria-label="' + (bioKind === 'face' ? '面容解锁' : '指纹解锁') + '">' + icon[bioKind] + '</button>' : '') +
    (state === 'wait' ? '<i class="drain" style="width:' + ($('.field').offsetWidth || 650) * left / 30 + 'px"></i>' : '');
  // 键盘收起时, 只有输错过才在框下给「忘了密码」
  $('.below').innerHTML = !up && state !== 'setup' && (wrong || state === 'wait') ? forgot : '';
}
function unlock() {
  busy = 'open'; paint(); stage.classList.add('open');
  setTimeout(() => { busy = false; typed = ''; first = ''; step = 1; wrong = 0; note = ''; state = q.get('state') === 'setup' ? 'setup' : 'input'; paint(); }, 2400);
}
function startWait() {
  state = 'wait'; left = 30; clearInterval(timer);
  timer = setInterval(() => { if (--left <= 0) { clearInterval(timer); state = 'input'; note = ''; wrong = 1; } paint(); }, 1000);
}
function shake() { const u = $('.ui'); u.classList.remove('shake'); void u.offsetWidth; u.classList.add('shake'); }
function done() {
  if (state === 'setup') {
    if (step === 1) { first = typed; typed = ''; step = 2; note = ''; paint(); }
    else if (typed === first) unlock();
    else { typed = ''; first = ''; step = 1; note = '两次不一样，重新设'; paint(); shake(); }
  } else if (typed === CODE) unlock();
  else {
    typed = ''; note = '密码不对，再试一次';
    if (++wrong >= 5) startWait();
    paint(); shake();
  }
}
function press(k, hard) {
  if (busy) return;
  if (k === 'hide') { up = false; paint(); return; }
  if (k === 'forgot' || state === 'wait') return;
  if (k === 'bio') { unlock(); return; }
  if (hard) up = false; // 敲了实体键盘: 屏上键盘让开
  const b = $('[data-k="' + k + '"]');
  if (b && !hard) { b.classList.add('hit'); setTimeout(() => b.classList.remove('hit'), 130); }
  if (k === 'del') typed = typed.slice(0, -1);
  else if (typed.length < 6) { typed += k; note = ''; }
  if (typed.length === 6) { busy = 'check'; paint(); setTimeout(() => { busy = false; done(); }, 420); }
  else paint();
}
stage.addEventListener('pointerdown', e => {
  const b = e.target.closest('[data-k]');
  if (b) press(b.dataset.k);
  else if (e.target.closest('.field') && !busy) { up = true; paint(); }
});
addEventListener('keydown', e => {
  if (/^[0-9]$/.test(e.key)) press(e.key, true);
  else if (e.key === 'Backspace') press('del', true);
});
function fit() {
  const w = PHONE ? 390 : 1366, h = PHONE ? 844 : 1024;
  const s = Math.min(innerWidth / w, innerHeight / h);
  stage.style.transform = 'scale(' + s + ')';
  stage.style.left = (innerWidth - w * s) / 2 + 'px';
  stage.style.top = (innerHeight - h * s) / 2 + 'px';
}
addEventListener('resize', fit);
if (!still && up) { up = false; paint(); setTimeout(() => { up = true; paint(); }, 500); } else paint();
fit();
