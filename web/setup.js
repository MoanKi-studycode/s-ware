'use strict';

const S = T.setup;
let info, target, desktop, busy = false;

const size = (b) => `${(b / 2 ** 30).toLocaleString(LOCALE, { maximumFractionDigits: b < 2 ** 34 ? 1 : 0 })} GB`;

// ask gửi một yêu cầu, trả về null và báo lý do nếu không được.
async function ask(url, body) {
  try {
    const res = await (body ? post(url, body) : call(url));
    if (res.ok) return res.status === 204 ? {} : await res.json();
    toast(res.status === 401 ? S.ended : await why(res));
  } catch { toast(S.ended, true); }
  return null;
}

function take(t) {
  if (!t?.dir && !t?.problem) return;
  target = t;
  $('dir').value = t.dir;
  const bad = Boolean(t.problem);
  $('dir').setAttribute('aria-invalid', String(bad));
  $('problem').textContent = bad ? S.problem[t.problem] : '';
  $('problem').hidden = !bad;
  $('space').textContent = bad ? '' : S.space(size(t.free));
  $('weak').hidden = bad || !t.weak;
  $('go').disabled = bad || busy;
}

const check = async () => take(await ask('/api/setup/check', { dir: $('dir').value }));

function form() {
  const same = info.old === info.version;
  $('title').textContent = info.old ? (same ? S.again : S.update) : S.install;
  $('about').textContent = info.old && !same ? S.from(info.old, info.version) : S.version(info.version);
  $('view').replaceChildren(h('form', { onsubmit: install },
    h('label', { for: 'dir' }, S.where),
    h('div', { class: 'field' },
      h('input', { id: 'dir', type: 'text', autocomplete: 'off', spellcheck: 'false', 'aria-describedby': 'problem space', onchange: check }),
      h('button', { type: 'button', onclick: pick }, S.change)),
    h('p', { id: 'problem', class: 'bad', role: 'alert', hidden: true }),
    h('p', { id: 'space', class: 'quiet' }),
    h('p', { id: 'weak', class: 'notice', hidden: true }, S.weak),
    h('label', { class: 'check' }, h('input', { id: 'desktop', type: 'checkbox', checked: desktop, onchange: (e) => { desktop = e.target.checked; } }), S.desktop),
    h('footer', null, h('p', { class: 'quiet' }, S.asks), h('button', { id: 'go', class: 'main', type: 'submit' }, info.old && !same ? S.goUpdate : S.go))));
  take(target);
}

async function pick() {
  if (busy) return;
  lock(true);
  const t = await ask('/api/setup/pick', { dir: $('dir').value });
  lock(false);
  take(t);
}

function lock(on) {
  busy = on;
  for (const el of $('view').querySelectorAll('input, button')) el.disabled = on;
  if (!on) $('go').disabled = Boolean(target.problem);
}

async function install(e) {
  e.preventDefault();
  if (busy) return;
  // Bấm Enter trong ô thì trình duyệt chưa báo ô đã đổi, nên xét lại để người dùng thấy đúng nơi sẽ cài.
  if ($('dir').value !== target.dir) { await check(); return; }
  lock(true);
  $('go').textContent = S.working;
  const done = await ask('/api/setup/install', { dir: target.dir, desktop });
  if (done) finish(); else { form(); $('go').focus(); }
}

function finish() {
  $('title').textContent = S.done;
  $('about').textContent = S.version(info.version);
  const open = h('button', { class: 'main', type: 'button', onclick: async () => {
    open.disabled = true;
    if (!await ask('/api/setup/open', {})) { open.disabled = false; return; }
    window.close();
    open.replaceWith(h('p', null, S.close)); // trình duyệt thường không cho trang tự đóng tab
  } }, S.open);
  $('view').replaceChildren(h('div', { class: 'form' },
    h('p', null, S.placed), h('p', { class: 'path' }, target.dir), h('p', { class: 'quiet' }, S.remove), h('footer', null, h('span'), open)));
  open.focus();
}

async function start() {
  takePage();
  document.title = S.title;
  $('lang').textContent = T.otherLang;
  $('lang').lang = T.otherLang === 'English' ? 'en' : 'vi';
  $('lang').addEventListener('click', async () => { if (!busy && await store.set('lang', $('lang').lang)) location.reload(); });
  info = await ask('/api/setup');
  if (!info) return;
  target = info.target;
  desktop = info.desktop;
  form();
  call('/api/setup/alive').then((r) => r.text()).catch(() => {}).then(() => toast(S.ended, true)); // bộ cài thoát khi kết nối này đóng
}
document.addEventListener('DOMContentLoaded', start);
