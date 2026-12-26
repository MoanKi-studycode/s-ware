'use strict';

// Phần chăm máy: mục mới tự chạy, tắt nhiều mục một lần, chế độ chơi game, nhật ký máy nặng, quét và dọn.

// ask gửi một việc cần xác nhận mà không gắn với dòng nào trong bảng. Trả về null nếu không làm được.
async function askFor(url, body, done, wait = T.waiting) {
  if (asking) return null;
  asking = true;
  if (wait) toast(wait, true);
  render();
  let out = null, text;
  try {
    const res = await post(url, body);
    if (res.ok) {
      out = res.status === 204 ? {} : await res.json();
      text = done(out);
    } else text = await why(res);
  } catch { text = T.errors.failed; }
  asking = false;
  if (text) toast(text); else $('toast').hidden = true;
  render();
  return out;
}

function box(checked, label, onchange, key, disabled) {
  const el = h('input', { type: 'checkbox', 'aria-label': label, 'data-key': key, disabled: disabled || asking, onchange: (e) => onchange(e.target.checked) });
  el.checked = checked;
  return el;
}
const button = (text, onclick, solid, key, disabled) => h('button', { class: solid ? 'cmd solid' : 'cmd', type: 'button', 'data-key': key || text, disabled: disabled || asking, onclick }, text);

// ---- Mới tự chạy ----

const NEWS = { startup: ['startup', 'startup', 'off', 'disable'], service: ['services', 'mode', 'manual', 'mode'], task: ['tasks', 'task', 'off', 'disable'] };
function newsPart(list) {
  const quiet = store.get('tell.new') === 'off';
  const row = (x) => {
    const [to, kind, state, name] = NEWS[x.kind];
    const item = { name: x.name, items: [], data: { id: x.id, name: x.id, state: '' } };
    return finding(`new${x.kind}${x.id}`, x.path, x.name, x.cat === 'unknown' ? [T.cat.unknown, 'warn'] : null, `${T.news.why[x.kind]} ${T.news.at(stamp(x.at))}`, [[T.hw.f.kind, T.news.kind[x.kind]]],
      [[T.check.noAuto, () => change(name, kind, state, item), true], [T.show, async () => {
        await load(to);
        go(to);
        const hit = x.kind === 'startup' ? lists.startup?.find((s) => s.id === x.id) : null;
        jump(to, x.kind === 'startup' ? hit && startupKey(hit) : x.id);
      }]]);
  };
  return part(T.news.title, list.length ? T.news.note : T.news.none,
    listOf(list.map(row)),
    h('div', { class: 'tools' },
      list.length ? button(T.news.seen, async () => { await post('/api/news', {}); loadCheck(); }, false, 'seen') : null,
      h('button', { class: 'flip', type: 'button', role: 'switch', 'aria-checked': String(!quiet), 'data-key': 'tell', onclick: async () => { await store.set('tell.new', quiet ? 'on' : 'off'); render(); } }, h('i', { 'aria-hidden': 'true' }), T.news.tell)));
}

// ---- Tắt nhiều mục ----

const marked = new Set();
const spareKey = (x) => x.kind + x.id;
function sparePart(list) {
  for (const k of marked) if (!list.some((x) => spareKey(x) === k)) marked.delete(k);
  const total = (some) => some.reduce((t, x) => t + (x.open ? 0 : x.mem), 0); // ứng dụng đang mở thì tắt tự chạy cũng chưa giải phóng gì
  const on = list.filter((x) => marked.has(spareKey(x)));
  const rows = list.map((x) => {
    const el = spareRow(x), k = spareKey(x);
    el.classList.add('choose');
    el.prepend(box(marked.has(k), T.batch.pick(x.name), (yes) => { if (yes) marked.add(k); else marked.delete(k); render(); }, `pick ${k}`));
    return el;
  });
  if (!list.length) return part(T.check.spare, '', h('p', { class: 'fine' }, T.check.noSpare));
  return part(T.check.spare, T.check.spareNote(bytes(total(list))), listOf(rows),
    h('div', { class: 'tools' },
      button(on.length ? T.batch.off(on.length) : T.batch.none, async () => {
        const items = on.map((x) => ({ kind: x.kind, id: x.id }));
        if (await askFor('/api/batch', { items }, () => T.batch.done(items.length))) { marked.clear(); }
        loadCheck();
      }, true, 'batch', !on.length),
      button(on.length === list.length ? T.batch.clear : T.batch.all, () => { if (on.length === list.length) marked.clear(); else for (const x of list) marked.add(spareKey(x)); render(); }, false, 'all'),
      on.length ? h('span', null, T.batch.gain(bytes(total(on)))) : null));
}

// ---- Chế độ chơi game ----

async function play(on) {
  await askFor('/api/game', { on }, (out) => (out.left?.length ? T.game.left(out.left.join(', ')) : on ? T.game.isOn : T.game.isOff));
  loadCheck();
  setTimeout(() => { if (tab === 'check') loadCheck(); }, 2500); // lần lấy mẫu sau mới thấy chương trình đã chạy lại
}
function gamePart(g) {
  if (g.on) {
    return part(T.game.title, null, h('div', { class: 'playing' }, h('p', null, h('b', null, T.game.now(g.names.length, stamp(g.since))), h('span', null, g.names.join(', '))), button(T.game.stop, () => play(false), true, 'game')));
  }
  const n = g.items.filter((x) => x.pick).length, twin = (x) => g.items.some((o) => o !== x && o.name === x.name);
  return part(T.game.title, T.game.note,
    g.items.length ? h('ul', { class: 'sleepers' }, ...g.items.map((x) => h('li', null, h('label', null,
      box(!!x.pick, x.name, async (yes) => {
        x.pick = yes;
        render();
        const res = await post('/api/pick', { path: x.path, on: yes });
        if (!res.ok) { toast(await why(res)); loadCheck(); }
      }, `game ${x.path}`),
      (() => { const i = makeIcon(); setIcon(i, x.path); return i; })(), h('span', { title: x.path }, twin(x) ? `${x.name} (${base(x.path)})` : x.name), h('small', null, bytes(x.mem))))))
      : h('p', { class: 'fine' }, T.game.none),
    h('div', { class: 'tools' }, button(n ? T.game.start(n) : T.game.pickFirst, () => play(true), true, 'game', !n), h('span', null, T.game.missing)));
}

// ---- Nhật ký máy nặng ----

const DAY = 86400e3;
const midnight = (t) => new Date(t).setHours(0, 0, 0, 0);
const weekday = new Intl.DateTimeFormat(LOCALE, { weekday: 'long', day: 'numeric', month: 'numeric' });
let dayShown = null;
function slowPart(list) {
  if (!list.length) return part(T.slow.title, T.slow.note, h('p', { class: 'fine' }, T.slow.none));
  const today = midnight(Date.now());
  const days7 = Array.from({ length: 7 }, (_, i) => midnight(today - i * DAY + DAY / 2)); // cộng nửa ngày để ngày đổi giờ không làm lệch
  const on = (day) => list.filter((e) => e.start < midnight(day + 1.5 * DAY) && e.end >= day);
  if (!days7.includes(dayShown) || !on(dayShown).length) dayShown = days7.find((d) => on(d).length) ?? today;
  const name = (day, i) => (i === 0 ? T.slow.today : i === 1 ? T.slow.yesterday : weekday.format(day));
  const mark = (e, day) => {
    const next = midnight(day + 1.5 * DAY), a = Math.max(e.start, day), b = Math.min(e.end, next);
    const el = h('i', { class: e.kind });
    el.style.left = `${(100 * (a - day)) / (next - day)}%`;
    el.style.width = `${(100 * (b - a)) / (next - day)}%`;
    return el;
  };
  const span = (e) => (e.live ? T.slow.live(hour.format(e.start)) : hour.format(e.start) === hour.format(e.end) ? hour.format(e.start) : `${hour.format(e.start)}–${hour.format(e.end)}`);
  const show = { cpu: pct, mem: bytes, disk: speed };
  return part(T.slow.title, T.slow.note,
    h('div', { class: 'week' },
      h('div', { class: 'hours', 'aria-hidden': 'true' }, ...[0, 6, 12, 18, 24].map((v) => h('span', null, `${v}h`))),
      ...days7.map((day, i) => {
        const some = on(day);
        return h('button', { type: 'button', class: 'day', 'data-key': `day ${i}`, 'aria-pressed': String(day === dayShown), disabled: !some.length, onclick: () => { dayShown = day; report.shape = ''; render(); } },
          h('b', null, name(day, i)), h('span', { class: 'track' }, ...some.map((e) => mark(e, day))), h('small', null, some.length ? T.slow.count(some.length) : T.slow.quiet));
      })),
    h('ul', { class: 'legend' }, ...['cpu', 'mem', 'disk'].map((k) => h('li', { class: k }, T.slow.kind[k]))),
    h('table', { class: 'spells' }, h('thead', null, h('tr', null, ...T.slow.cols.map((c) => h('th', null, c)))),
      h('tbody', null, ...on(dayShown).map((e) => h('tr', null, h('td', null, span(e)), h('td', { class: e.kind }, h('span', { class: 'what' }, T.slow.kind[e.kind])), h('td', null, pct(e.peak)),
        h('td', null, ...(e.top.length ? e.top.map((c) => { const i = makeIcon(); setIcon(i, c.path || ''); return h('span', { class: 'who' }, i, h('b', null, c.name), show[e.kind](c.value)); }) : [T.slow.nobody])))))));
}

// ---- Quét và dọn ----

const sweep = { step: '', seen: 0, strays: null, looked: 0, junk: null, stop: null, freed: 0 };
const picks = new Set(['temp', 'crash', 'shader']); // hai loại còn lại có cái giá riêng nên để người dùng tự chọn

// follow đọc tiến độ từng dòng và trả về kết quả cuối.
async function follow(url) {
  const res = await call(url, { signal: sweep.stop.signal });
  if (!res.ok) throw new Error(await why(res));
  const reader = res.body.pipeThrough(new TextDecoderStream()).getReader();
  let rest = '', end = null;
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    const lines = (rest + value).split('\n');
    rest = lines.pop();
    for (const l of lines) { if (l) { end = JSON.parse(l); sweep.seen = end.seen; } }
    if (tab === 'sweep') render();
  }
  if (!end || end.error || !end.done) throw new Error(T.errors[end?.error] || T.errors.failed);
  return end.done;
}
async function scan(steps = ['hunt', 'junk']) {
  if (sweep.step) return;
  sweep.stop = new AbortController();
  try {
    for (const step of steps) {
      Object.assign(sweep, { step, seen: 0 });
      render();
      const got = await follow(`/api/${step}`);
      if (step === 'hunt') Object.assign(sweep, { strays: got, looked: sweep.seen });
      else sweep.junk = got;
    }
  } catch (e) {
    if (!sweep.stop.signal.aborted) toast(e.message);
  }
  sweep.step = '';
  render();
}

const sweepPage = h('div', { class: 'report' });
function renderSweep() {
  const s = sweep, busy = !!s.step;
  const shape = JSON.stringify([s.step, s.strays, s.junk, s.looked, s.freed, asking, [...picks]]);
  if (sweepPage.shape === shape) {
    if (busy) setText(sweepPage.querySelector('.seen'), T.sweep.seen(s.seen));
    return sweepPage;
  }
  sweepPage.shape = shape;
  const top = sweepPage.parentNode?.scrollTop, focus = document.activeElement?.dataset?.key;
  const some = s.junk?.filter((x) => x.bytes) || [], chosen = some.filter((x) => picks.has(x.kind)), gain = chosen.reduce((t, x) => t + x.bytes, 0);
  const title = busy ? T.sweep.doing[s.step] : s.strays?.length ? T.sweep.found(s.strays.length) : s.junk ? T.sweep.can(bytes(some.reduce((t, x) => t + x.bytes, 0))) : T.sweep.idle;
  sweepPage.replaceChildren(
    h('header', { class: s.strays?.length && !busy ? 'verdict bad' : 'verdict' }, h('div', null, h('h2', null, title), h('p', { class: busy ? 'seen' : '' }, busy ? T.sweep.seen(s.seen) : T.sweep.basis)),
      busy ? button(T.sweep.stop, () => s.stop.abort(), true, 'scan') : button(s.junk ? T.sweep.again : T.sweep.start, () => scan(), true, 'scan')),
    part(T.sweep.strays, T.sweep.straysNote,
      s.strays ? (s.strays.length ? listOf(s.strays.map(strayRow)) : h('p', { class: 'fine' }, T.sweep.none(s.looked))) : null,
      h('div', { class: 'tools' }, button(T.sweep.defender, () => post('/api/settings', { page: 'defender' }), false, 'defender'), h('span', null, T.sweep.notAv))),
    part(T.sweep.junk, T.sweep.junkNote,
      s.freed ? h('p', { class: 'fine' }, T.sweep.freed(bytes(s.freed))) : null,
      s.junk ? listOf(s.junk.map(junkRow)) : null,
      h('div', { class: 'tools' },
        s.junk ? button(gain ? T.sweep.clean(bytes(gain)) : T.sweep.pickFirst, clean, true, 'clean', !gain || busy) : null,
        button(T.sweep.storage, () => post('/api/settings', { page: 'storage' }), false, 'storage'), h('span', null, T.sweep.noMyth))));
  if (top) sweepPage.parentNode.scrollTop = top;
  if (focus) sweepPage.querySelector(`[data-key="${CSS.escape(focus)}"]`)?.focus();
  return sweepPage;
}
async function clean() {
  const kinds = sweep.junk.filter((x) => x.bytes && picks.has(x.kind)).map((x) => x.kind);
  const out = await askFor('/api/clean', { kinds }, (o) => T.sweep.freed(bytes(o.freed)));
  if (!out) return;
  sweep.freed += out.freed;
  scan(['junk']);
}
function strayRow(x) {
  const drop = () => { sweep.strays = sweep.strays.filter((o) => o !== x); render(); };
  const why = x.risk.signs.map((s) => T.sign[s.k][0]).join('. ');
  return finding(x.risk.key + x.path, x.path, base(x.path), [levelOf(x.risk), x.risk.trust ? 'calm' : x.risk.lv], `${why}. ${x.path}`, [[T.col.score, String(x.risk.score)], [T.d.size, bytes(x.file?.size || 0)]], [
    [T.sweep.bin, async () => { if (await askFor('/api/trash', { path: x.path }, () => T.sweep.binned(base(x.path)))) drop(); }, true],
    [T.reveal, () => post('/api/reveal', { path: x.path })],
    x.risk.trust ? null : [T.trust, async () => { if (await askFor('/api/trust', { key: x.risk.key, on: true }, () => T.did.trust(base(x.path)))) drop(); }],
  ].filter(Boolean));
}
function junkRow(x) {
  const k = T.sweep.kind[x.kind], notes = [k[1]];
  if (x.open) notes.push(T.sweep.open(x.open.join(', ')));
  if (x.kept) notes.push(T.sweep.kept(bytes(x.kept)));
  const id = `junk ${x.kind}`;
  return h('label', { class: 'finding junk' }, box(picks.has(x.kind) && !!x.bytes, k[0], (yes) => { if (yes) picks.add(x.kind); else picks.delete(x.kind); render(); }, id, !x.bytes || !!sweep.step),
    h('div', { class: 'say' }, h('p', null, h('b', null, k[0])), h('p', null, notes.join(' '))), h('b', { class: 'size' }, bytes(x.bytes)), h('small', null, x.files ? T.sweep.files(x.files) : ''));
}
