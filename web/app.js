'use strict';

const GLYPH = {
  check: 'M9 2.500a6.500 6.500 0 1 0 6.200 4.500M6 9l2.500 2.500L15.500 4',
  sweep: 'M10.5 2.5 8 9.500M5 9.500h7l1.500 6H3.500zM7 12.500v3M10 12.500v3',
  fold: 'M3 5h12M3 9h12M3 13h12',
  procs: 'M3 3h5v5H3zM11 3h4v5h-4zM3 11h5v4H3zM11 11h4v4h-4z',
  perf: 'M2 10h3l2-6 4 11 2-5h3',
  startup: 'M9 2v7M5 4.5a6 6 0 1 0 8 0',
  tasks: 'M9 2.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM9 5v4l3 2',
  details: 'M3 4h1M7 4h8M3 9h1M7 9h8M3 14h1M7 14h8',
  services: 'M9 6.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM9 2v2M9 14v2M2 9h2M14 9h2M4 4l1.5 1.5M12.5 12.5 14 14M14 4l-1.5 1.5M5.5 12.5 4 14',
  hardware: 'M5 5h8v8H5zM7 2v3M11 2v3M7 13v3M11 13v3M2 7h3M2 11h3M13 7h3M13 11h3',
  lang: 'M9 2.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM2.5 9h13M9 2.5c-4 4-4 9 0 13M9 2.5c4 4 4 9 0 13',
  theme: 'M9 2.5a6.5 6.5 0 1 0 0 13zM9 2.5a6.5 6.5 0 0 1 0 13',
  stop: 'M4 4l10 10M14 4 4 14', wsl: 'M4 4l10 10M14 4 4 14', suspend: 'M6 4v10M12 4v10', resume: 'M6 4l8 5-8 5z', reveal: 'M2 14V4h5l2 2h7v8z', enable: 'M3 9.5l4 4 8-9', disable: 'M4 4l10 10M14 4 4 14', start: 'M6 4l8 5-8 5z', halt: 'M5 5h8v8H5z', mode: 'M9 2v7M5 4.5a6 6 0 1 0 8 0', undo: 'M6 4 3 7l3 3M3 7h7a4 4 0 0 1 0 8H7', safety: 'M9 2l6 2v5c0 3.5-2.5 5.800-6 7-3.500-1.200-6-3.500-6-7V4z', trust: 'M9 2l6 2v5c0 3.500-2.500 5.800-6 7-3.500-1.200-6-3.500-6-7V4zM6 9l2 2 4-4', untrust: 'M9 2l6 2v5c0 3.500-2.500 5.800-6 7-3.500-1.200-6-3.500-6-7V4zM7 7l4 4M11 7l-4 4', goItem: 'M3 9h11M10 5l4 4-4 4', history: 'M3 9a6 6 0 1 0 2-4.5M3 3v3h3M9 6v3.5l2.5 1.5', goProc: 'M3 9h11M10 5l4 4-4 4',
};
const glyph = (name) => svg('svg', { class: 'glyph', viewBox: '0 0 18 18', 'aria-hidden': 'true' }, svg('path', { d: GLYPH[name] }));

const n0 = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 0 });
const n1 = new Intl.NumberFormat(LOCALE, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const when = new Intl.DateTimeFormat(LOCALE, { dateStyle: 'short', timeStyle: 'medium' });
const pct = (v) => `${v >= 10 || v === 0 ? n0.format(v) : n1.format(v)}%`;
function bytes(v) {
  const units = ['KB', 'MB', 'GB', 'TB'];
  let x = v / 1024, i = 0;
  while (x >= 1000 && i < 3) { x /= 1024; i++; }
  return `${x >= 100 || i === 0 ? n0.format(x) : n1.format(x)} ${units[i]}`;
}
const speed = (v) => `${bytes(v)}/s`;
function bits(v) {
  const x = v * 8;
  if (x >= 1e9) return `${n1.format(x / 1e9)} Gbps`;
  if (x >= 1e6) return `${x >= 1e7 ? n0.format(x / 1e6) : n1.format(x / 1e6)} Mbps`;
  return `${n0.format(x / 1e3)} Kbps`;
}
const two = (v) => String(v).padStart(2, '0');
const clock = (s) => `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
const days = (s) => (s >= 86400 ? T.days(Math.floor(s / 86400), clock(s % 86400)) : clock(s));
const low = (s) => (s || '').toLowerCase();
const base = (path) => path.slice(path.lastIndexOf('\\') + 1);

// ---- Trạng thái ----

const rows = new Map();  // mã tiến trình -> dòng số liệu
let info = { ready: false, cpu: 0, machine: null, now: null };
let hist = [];           // điểm hiệu năng, cũ trước
const lists = { services: null, startup: null, tasks: null, history: null, safety: null, hardware: null };
const blind = { safety: [], hardware: [] };
let unchecked = false;
let tab = 'procs', query = '', asking = false;
let byTime = false;   // tab Tiến trình xếp theo lúc mở thay vì theo loại
const filter = { procs: 'all', details: 'all', services: 'all', startup: 'all', tasks: 'all', history: 'all', safety: 'all', hardware: 'all' };

const ofWindows = (cat) => cat === 'windows' || cat === 'core';
const pidOf = (id) => id.slice(0, id.indexOf('-'));
const titleOf = (r) => r.title || r.name;
const aboutOf = (r) => (isWSL(r) ? T.wslIs : r.sys && ABOUT[low(r.name)]) || '';
function publisher(x, path) {
  if (!path) return [x.lock ? T.kernel : x.sig ? T.noFile : '', 'quiet'];
  if (!x.sig) return [T.checking, 'quiet'];
  if (x.sig !== 'valid') return [x.missing ? T.missing : T.sig[x.sig], 'warn'];
  return [x.signer || '', ''];
}
const stateOf = (list) => (list.some((r) => r.hung) ? T.hung : list.every((r) => r.susp) ? T.suspended : '');

const vmNames = (roots) => [...new Set(roots.map((k) => groupLine(k)?.name).filter(Boolean))].join(', ');
// Phần bộ nhớ của máy ảo WSL. Dừng thẳng thì Windows không cho, nên nó có nút riêng.
const isWSL = (r) => !r.path && low(r.name) === 'vmmemwsl';
const nameOf = (r) => (r.svc && low(r.name) === 'svchost.exe' ? T.svcHost(r.svc) : titleOf(r));

// gather cộng số liệu của các tiến trình có cùng khóa thành một dòng.
function gather(list, keyOf) {
  const out = new Map();
  for (const r of list) {
    const key = keyOf(r);
    let g = out.get(key);
    if (!g) out.set(key, g = { key, items: [], gpu: 0, cpu: 0, mem: 0, io: 0, net: 0, first: r });
    if (r.at < g.first.at) g.first = r;
    g.items.push(r);
    g.gpu = Math.min(g.gpu + (r.gpu || 0), 100); g.cpu += r.cpu; g.mem += r.mem; g.io += (r.rd || 0) + (r.wr || 0); g.net += r.net || 0;
  }
  return [...out.values()];
}
// faceOf chọn tiến trình đại diện cho nhóm. Nhiều ứng dụng được dịch vụ của chính hãng mở; khi đó người dùng nhận ra tên
// của ứng dụng có cửa sổ, không phải tên dịch vụ. Chỉ đổi khi cùng người ký, để thứ lạ không mượn được tên của ứng dụng khác.
function faceOf(items, root) {
  const head = items.find((r) => r.id === root) || items.reduce((a, b) => (b.at < a.at ? b : a));
  if (head.win || !head.signer) return head;
  const kin = items.filter((r) => r.signer === head.signer);
  // Không có cửa sổ thì "Docker Desktop" vẫn dễ hiểu hơn trình khởi chạy "Docker Desktop Launcher" của nó.
  return kin.find((r) => r.win) || kin.find((r) => r.title && head.title?.startsWith(`${r.title} `)) || head;
}
const fileOf = (r) => low(r.path || r.name);

// programs xếp tiến trình theo nhóm mà S-ware đã tính: chương trình bạn mở, cùng mọi thứ nó kéo theo.
// Đang tìm thì tách riêng từng chương trình khớp, nếu không kết quả sẽ núp trong một nhóm mang tên khác.
function programs(list) {
  const all = gather(list, query ? (r) => `${r.root}|${fileOf(r)}` : (r) => r.root);
  for (const g of all) {
    const head = rows.get(g.first.root);
    if (!query) g.first = faceOf(g.items, g.key);
    g.icon = g.first.path; g.name = nameOf(g.first);
    g.sub = query && head && fileOf(head) !== fileOf(g.first) ? T.inFamily(nameOf(head)) : sub(g);
    // Có lẫn một thứ không phải của Windows thì không được nằm trong mục Windows.
    g.kind = g.items.some((r) => r.win) ? 'app' : g.items.every((r) => ofWindows(r.cat)) ? 'windows' : 'bg';
  }
  return all;
}
// within dựng các dòng con: nhóm nhiều chương trình thì liệt kê từng chương trình, chương trình nhiều tiến trình thì mở thêm một tầng nữa.
function within(g, p, out) {
  if (p.items.length < 2 || !g.open.has(p.key)) return;
  const leaf = (r, depth) => single(r, { key: `${p.key}>${r.id}`, depth, leaf: true, icon: r.path, name: nameOf(r), sub: r.win || aboutOf(r) || (r.title ? r.name : '') });
  const parts = gather(p.items, (r) => `${p.key}>${fileOf(r)}`);
  if (parts.length < 2) { out.push(...g.arrange(p.items.map((r) => leaf(r, (p.depth || 0) + 1)))); return; }
  for (const x of parts) Object.assign(x, x.items.length > 1 ? { name: nameOf(x.first), icon: x.first.path, sub: sub(x), depth: 1 } : leaf(x.first, 1));
  for (const x of g.arrange(parts)) { out.push(x); within(g, x, out); }
}

// moments xếp các nhóm theo lúc được mở, mới nhất trước. Hai nhóm mở cách nhau không quá 20 giây được coi là cùng lúc.
function moments(all) {
  const boot = (info.now?.t || Date.now()) - (info.machine?.uptime || 0) * 1000, out = [];
  const early = { logon: [], boot: [] };
  for (const g of [...all].sort((a, b) => b.first.at - a.first.at)) {
    const at = g.first.at || 0;
    if (g.first.by === 'logon') { early.logon.push(g); continue; }
    if (at < boot + 120000) { early.boot.push(g); continue; }
    const last = out.at(-1);
    if (last && last.from - at <= 20000) { last.list.push(g); last.from = at; } else out.push({ list: [g], from: at, till: at });
  }
  return [...out.map((m) => ({ key: `:t${m.till}`, name: T.moment(stamp(m.from)), list: m.list })),
    ...['logon', 'boot'].filter((k) => early[k].length).map((k) => ({ key: `:${k}`, name: T.moments[k], list: early[k] }))];
}
const hour = new Intl.DateTimeFormat(LOCALE, { hour: '2-digit', minute: '2-digit' });
const dayHour = new Intl.DateTimeFormat(LOCALE, { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
const stamp = (at) => (new Date(at).toDateString() === new Date().toDateString() ? hour : dayHour).format(new Date(at));
const single = (r, extra) => ({ key: r.id, items: [r], first: r, cpu: r.cpu, gpu: r.gpu || 0, mem: r.mem, io: (r.rd || 0) + (r.wr || 0), net: r.net || 0, name: nameOf(r), ...extra });

const KEEP = {
  all: () => true,
  active: (r) => r.cpu >= 0.5 || r.gpu >= 0.5,
  danger: (r) => r.risk?.lv === 'danger', warn: (r) => r.risk?.lv === 'warn', risky: (r) => !!r.risk?.lv, trusted: (r) => !!r.risk?.trust,
  other: (r) => !ofWindows(r.cat),
  unsigned: (r) => !!r.sig && r.sig !== 'valid',
  running: (r) => r.state === 'running',
  on: (r) => r.on, off: (r) => !r.on, hidden: (r) => r.hidden, open: (r) => !r.undone,
};
const keeps = (which) => KEEP[which] || ((r) => r.cat === which);
function matches(...texts) { return !query || texts.some((t) => low(t).includes(query)); }

// ---- Biểu tượng ----

// Vẽ bằng canvas thay cho thẻ img: img không gửi được mã trang, còn địa chỉ blob: thì phải nới CSP.
const icons = new Map();
let fetching = 0;
const waiting = [];
function iconOf(path) {
  if (!icons.has(path)) {
    icons.set(path, new Promise((done) => { waiting.push([path, done]); pump(); }));
  }
  return icons.get(path);
}
async function pump() {
  if (fetching >= 3 || !waiting.length) return;
  fetching++;
  const [path, done] = waiting.shift();
  let img = null;
  try {
    const res = await call(`/api/icon?path=${encodeURIComponent(path)}`);
    if (res.status === 200) img = await createImageBitmap(await res.blob());
  } catch { /* không có biểu tượng thì vẽ khung trống */ }
  done(img);
  fetching--;
  pump();
}
function makeIcon() { return h('canvas', { class: 'ico none', width: 32, height: 32, 'aria-hidden': 'true' }); }
function setIcon(el, path) {
  if (el.path === path) return;
  el.path = path;
  el.classList.add('none');
  el.getContext('2d').clearRect(0, 0, 32, 32);
  if (!path) return;
  iconOf(path).then((img) => {
    if (!img || el.path !== path) return;
    el.getContext('2d').drawImage(img, 0, 0, 32, 32);
    el.classList.remove('none');
  });
}

// ---- Bảng ----

// opt là thứ tự nhường chỗ khi bảng hẹp: số nhỏ ẩn trước, 0 không bao giờ ẩn.
const cls = (c) => (c.num ? 'num' : null);
const NAME_WIDTH = 230;
const ROW = 32, SECTION = 42, SPARE = 8; // chiều cao dòng khớp với style.css; SPARE là số dòng vẽ dư ở mỗi đầu
const tall = (l) => (l.section ? SECTION : ROW);

// Bảng chỉ dựng những dòng đang nằm trong khung nhìn. Dựng cả vài trăm dòng, mỗi dòng một biểu tượng, từng làm WebView2
// giữ thêm gần 100 MB RAM.
class Grid {
  constructor(name, cols, sort, down) {
    this.name = name; this.cols = cols;
    const saved = (store.get(`sort.${name}`) || '').split(' ');
    const known = cols.some((c) => c.k === saved[0]);
    this.sort = known ? saved[0] : sort;
    this.down = known ? saved[1] === 'down' : !!down;
    this.open = new Set(); this.shown = new Map(); this.lines = []; this.at = new Map(); this.sel = null; this.hover = false;
    this.head = h('tr'); this.body = h('tbody');
    this.above = h('tr', { class: 'gap', 'aria-hidden': 'true' }, h('td')); this.below = this.above.cloneNode(true);
    this.body.append(this.above, this.below);
    this.none = h('p', { class: 'empty', hidden: true });
    this.table = h('table', null, h('thead', null, this.head), this.body);
    this.el = h('div', { class: `list-${name}`, tabindex: -1 }, this.table, this.none);
    for (const c of cols) {
      c.total = h('b'); c.total.hidden = !c.sum;
      const th = h('th', { scope: 'col', class: cls(c) },
        h('button', { type: 'button', title: T.tip[c.k] || null, onclick: () => this.sortBy(c.k) }, c.total, h('span', null, T.col[c.k])));
      if (c.w) th.style.width = `${c.w}px`;
      c.th = th;
      this.head.append(th);
    }
    this.body.addEventListener('pointerenter', () => { this.hover = true; });
    this.body.addEventListener('pointerleave', () => { this.hover = false; });
    this.el.addEventListener('keydown', (e) => this.key(e));
    this.mark();
  }
  // fit ẩn bớt cột phụ để cột Tên luôn đọc được.
  fit(width) {
    if (width === this.width) return;
    this.width = width;
    let room = width - (this.name === 'procs' ? 330 : NAME_WIDTH); // tên nhóm còn kèm số tiến trình và tên cửa sổ
    for (const c of this.cols) { c.hide = false; room -= c.w || 0; }
    const spare = this.cols.filter((c) => c.opt).sort((a, b) => a.opt - b.opt);
    while (room < 0 && spare.length) { const c = spare.shift(); c.hide = true; room += c.w; }
    this.cols.forEach((c, i) => {
      c.th.hidden = c.hide;
      for (const e of this.shown.values()) if (e.cells) e.cells[i].hidden = c.hide;
    });
    this.el.classList.toggle('nostate', !!this.cols.find((c) => c.k === 'state')?.hide);
  }
  mark() { for (const c of this.cols) setAttr(c.th, 'aria-sort', c.k === this.sort ? (this.down ? 'descending' : 'ascending') : null); }
  sortBy(k) {
    const c = this.cols.find((x) => x.k === k);
    if (this.sort === k) this.down = !this.down;
    else { this.sort = k; this.down = !!c.num && k !== 'pid'; }
    store.set(`sort.${this.name}`, `${k} ${this.down ? 'down' : 'up'}`);
    this.mark(); this.hover = false; render();
  }
  arrange(list) {
    const c = this.cols.find((x) => x.k === this.sort);
    const val = new Map(list.map((l) => [l, c.val(l)]));
    const by = (a, b) => {
      const x = val.get(a), y = val.get(b);
      const d = typeof x === 'number' ? x - y : String(x).localeCompare(String(y), LOCALE);
      return (this.down ? -d : d) || a.name.localeCompare(b.name, LOCALE) || (a.key < b.key ? -1 : 1);
    };
    list.sort(by);
    // Đang rê chuột trên bảng thì giữ nguyên thứ tự, để dòng không chạy mất đúng lúc bấm.
    if (this.hover) {
      list.sort((a, b) => (this.at.get(a.key) ?? 1e9) - (this.at.get(b.key) ?? 1e9));
    }
    return list;
  }
  make(line) {
    if (line.section) {
      const td = h('td');
      return { tr: h('tr', { class: line.tone ? `section ${line.tone}` : 'section' }, td), td };
    }
    const e = { cells: this.cols.map((c) => h('td', { class: cls(c), hidden: c.hide },
      c.chip ? h('span', { class: 'chip' }) : c.flip ? h('button', { class: 'flip', type: 'button', role: 'switch', onclick: (ev) => { ev.stopPropagation(); this.select(line.key); flip(); } }, h('i', { 'aria-hidden': 'true' }), h('span')) : null)) };
    e.twist = h('button', { class: 'twist', type: 'button', tabindex: -1, 'aria-label': T.expand, onclick: (ev) => { ev.stopPropagation(); this.toggle(line.key); } });
    e.icon = makeIcon(); e.t = h('span', { class: 't' }); e.n = h('span', { class: 'n' }); e.s = h('span', { class: 's' });
    e.tag = h('span', { class: 'tag' });
    e.st = h('span', { class: 'st' }); // thay cho cột Trạng thái khi cột đó bị ẩn
    e.cells[0].append(h('div', { class: 'what' }, e.twist, e.icon, e.t, e.n, e.tag, e.st, e.s));
    e.tr = h('tr', { tabindex: -1,
      onclick: () => this.select(line.key), ondblclick: () => this.toggle(line.key),
      oncontextmenu: (ev) => { ev.preventDefault(); this.select(line.key); openMenu(ev, e.tr); } }, ...e.cells);
    return e;
  }
  toggle(key) {
    const line = this.find(key);
    if (!line || line.items.length < 2 || line.leaf) return;
    if (!this.open.delete(key)) this.open.add(key);
    render();
  }
  select(key) { this.sel = key; more = null; render(); }
  find(key) { return this.lines[this.at.get(key)] || null; }
  get line() { return this.find(this.sel); }
  key(ev) {
    if (ev.target.closest('thead')) return;
    const keys = this.lines.filter((l) => !l.section).map((l) => l.key);
    const at = keys.indexOf(this.sel);
    const go = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: keys.length - 1, PageDown: at + 15, PageUp: at - 15 }[ev.key];
    if (go !== undefined) {
      ev.preventDefault();
      this.select(keys[Math.min(keys.length - 1, Math.max(0, go))]);
      this.reveal(this.sel);
    } else if ((ev.key === 'ArrowRight' && !this.open.has(this.sel)) || (ev.key === 'ArrowLeft' && this.open.has(this.sel))) {
      ev.preventDefault(); this.toggle(this.sel);
    } else if (ev.key === 'Delete') run('stop');
  }
  // paint nhận danh sách mới, draw dựng phần đang nhìn thấy. Cả hai chỉ sửa những ô đã đổi, để cập nhật liên tục mà vẫn nhẹ.
  paint(lines, empty) {
    this.lines = lines;
    this.at = new Map(lines.map((l, i) => [l.key, i]));
    if (this.sel && !this.at.has(this.sel)) this.sel = null;
    setAttr(this.table, 'aria-rowcount', String(lines.length + 1));
    this.draw(true);
    for (const c of this.cols) if (c.sum) setText(c.total, c.sum());
    this.none.hidden = lines.length > 0;
    setText(this.none, empty);
  }
  draw(all) {
    const view = $('view'), seen = view.scrollTop, top = seen - SPARE * ROW, end = seen + view.clientHeight + SPARE * ROW;
    let y = 0, over = 0, under = 0;
    const want = [];
    for (const l of this.lines) {
      const next = y + tall(l);
      if (next <= top) over = next;
      else if (y >= end) under += tall(l);
      else want.push(l);
      y = next;
    }
    const keep = new Set(want.map((l) => l.key));
    let lost = false;
    for (const [k, e] of this.shown) {
      if (keep.has(k)) continue;
      lost ||= e.tr.contains(document.activeElement);
      e.tr.remove(); this.shown.delete(k);
    }
    const first = keep.has(this.sel) ? this.sel : want.find((l) => !l.section)?.key;
    let at = this.above.nextElementSibling;
    for (const line of want) {
      const old = this.shown.get(line.key), e = old || this.make(line);
      e.line = line;
      if (line.section) setText(e.td, line.name);
      else if (all || !old) this.update(e, line, first);
      setAttr(e.tr, 'aria-rowindex', String(this.at.get(line.key) + 2));
      if (e.tr === at) at = at.nextElementSibling;
      else this.body.insertBefore(e.tr, at);
      this.shown.set(line.key, e);
    }
    for (const [gap, px] of [[this.above, over], [this.below, under]]) {
      gap.hidden = !px;
      gap.firstChild.style.height = `${px}px`;
    }
    // Giữa lúc thay dòng, bảng có thể ngắn đi trong chốc lát và trình duyệt kéo thanh cuộn ngược lên.
    if (view.scrollTop !== seen) view.scrollTop = seen;
    // Dòng đang giữ con trỏ bàn phím đã cuộn đi thì chuyển con trỏ sang bảng, để phím mũi tên vẫn dùng được.
    if (lost) this.el.focus({ preventScroll: true });
  }
  // reveal cuộn tới một dòng rồi đặt con trỏ bàn phím vào đó.
  reveal(key, center) {
    const at = this.at.get(key), view = $('view');
    if (at === undefined) return;
    const y = this.lines.slice(0, at).reduce((t, l) => t + tall(l), 0), room = view.clientHeight - this.head.offsetHeight - ROW;
    if (center) view.scrollTop = y - room / 2;
    else view.scrollTop = Math.max(y - room, Math.min(y, view.scrollTop));
    this.draw();
    this.shown.get(key)?.tr.focus({ preventScroll: true });
  }
  // rest bỏ các dòng đã dựng khi người dùng sang tab khác.
  rest() {
    for (const e of this.shown.values()) e.tr.remove();
    this.shown.clear();
  }
  update(e, line, first) {
    const many = line.items.length > 1 && !line.leaf;
    e.twist.classList.toggle('off', !many);
    if (many) setAttr(e.twist, 'aria-expanded', String(this.open.has(line.key)));
    setIcon(e.icon, line.icon || '');
    setAttr(e.icon, 'data-tone', (line.data || line.first).cat || null);
    setText(e.t, line.name);
    setText(e.n, many ? `(${line.items.length})` : '');
    setText(e.s, line.sub || '');
    const risk = tab === 'safety' ? null : riskOf(line), lv = risk?.lv || '', far = line.items.some((x) => x.cat === 'remote');
    const inside = lv && line.first && line.first.risk !== risk;
    e.tag.hidden = !lv && !far;
    e.tag.classList.toggle('danger', lv === 'danger');
    if (!e.tag.hidden) { setText(e.tag, lv ? (inside ? T.inside[lv] : T.level[lv]) : T.remoteTag); setAttr(e.tag, 'title', lv ? T.signs : T.cat.remote); }
    setText(e.st, line.data ? '' : stateOf(line.items));
    setAttr(e.cells[0], 'title', line.sub ? `${line.name}\n${line.sub}` : line.name);
    this.cols.forEach((c, i) => {
      if (!i) return;
      const v = c.get(line), text = Array.isArray(v) ? v[0] : v, td = e.cells[i];
      if (c.flip) {
        const b = td.firstChild, able = asking || c.able(line);
        setAttr(b, 'aria-checked', String(c.on(line)));
        setAttr(b, 'aria-disabled', String(!able));
        setAttr(b, 'aria-label', `${line.name}: ${text}`);
        setAttr(b, 'title', able ? (c.on(line) ? T.flipOff : T.flipOn) : blocked(line));
        b.tabIndex = line.key === first ? 0 : -1;
        setText(b.lastChild, text);
        return;
      }
      if (c.chip) {
        setText(td.firstChild, text);
        setAttr(td.firstChild, 'data-tone', c.chip(line) || null);
        setAttr(td, 'title', text || null);
        return;
      }
      setText(td, text);
      if (Array.isArray(v)) { td.classList.toggle('quiet', v[1] === 'quiet'); td.classList.toggle('warn', v[1] === 'warn'); }
      if (c.heat) setAttr(td, 'data-heat', String(c.heat(line)));
      else if (!c.num) setAttr(td, 'title', text || null);
    });
    setAttr(e.tr, 'data-depth', line.depth ? String(line.depth) : null);
    e.tr.classList.toggle('on', line.key === this.sel);
    setAttr(e.tr, 'aria-selected', String(line.key === this.sel));
    e.tr.tabIndex = line.key === first ? 0 : -1;
  }
}

// riskOf lấy phần đáng lo nhất trong một dòng có nhiều tiến trình.
const riskOf = (l) => l.items.reduce((top, x) => (x.risk && (!top || x.risk.score > top.score) ? x.risk : top), null);
const levelOf = (r) => (r.trust && !r.lv ? T.trusted : T.level[r.lv || '']);
const gpuCol = { k: 'gpu', w: 60, num: true, opt: 2, val: (l) => l.gpu, get: (l) => (l.gpu ? pct(l.gpu) : ''), heat: (l) => step(l.gpu, 0.5, 5, 20, 50) };

const step = (v, ...at) => at.filter((x) => v >= x).length;
const sum = (k) => { let t = 0; for (const r of rows.values()) t += k(r); return t; };
const cpuCol = { k: 'cpu', w: 68, num: true, val: (l) => l.cpu, get: (l) => pct(l.cpu), heat: (l) => step(l.cpu, 0.5, 3, 10, 30) };
const memCol = { k: 'mem', w: 80, num: true, val: (l) => l.mem, get: (l) => bytes(l.mem), heat: (l) => step((100 * l.mem) / (info.machine?.memTotal || 1), 0.4, 1.5, 5, 15) };
const pidCol = { k: 'pid', w: 66, num: true, opt: 2, val: (l) => (l.items.length > 1 ? 0 : +pidOf(l.first.id)), get: (l) => (l.items.length > 1 ? '' : pidOf(l.first.id)) };
const stateCol = { k: 'state', w: 108, opt: 1, val: (l) => stateOf(l.items), get: (l) => [stateOf(l.items), l.items.some((r) => r.hung) ? 'warn' : ''] };
const textCol = (k, w, get, opt = 2) => ({ k, w, opt, get, val: (l) => { const v = get(l); return Array.isArray(v) ? v[0] : v; } });

// chipCol là cột có số giá trị ít và lặp lại nhiều: mỗi giá trị một màu cố định, luôn kèm chữ, để lướt mắt là phân biệt được.
const chipCol = (k, w, get, tone, opt = 2) => ({ ...textCol(k, w, get, opt), chip: tone });
const catCol = (opt) => chipCol('cat', 160, (l) => T.cat[l.data.cat], (l) => l.data.cat, opt);
// flipCol là công tắc bật tắt. Bấm vào vẫn phải qua hộp xác nhận, nên công tắc chỉ đổi khi Windows đã đổi thật.
const flipCol = (on, get) => ({ ...textCol('state', 140, get, 0), flip: true, on, able: () => true });
const FLIP = ['enable', 'disable', 'start', 'halt'];
const flipOf = (l) => commandsFor(l).find(([k]) => FLIP.includes(k)) || ['', false];
function flip() {
  const l = picked(), [name, able] = flipOf(l);
  if (able) run(name); else if (!asking) toast(blocked(l));
}
// blocked giải thích vì sao công tắc không bấm được.
function blocked(l) {
  const x = l.data;
  if (x.lock) return T.errors.core;
  if (x.prot) return T.errors.protected;
  if (x.from === 'wmi') return T.errors.viewonly;
  return x.start === 'disabled' ? T.errors.off : T.errors.slow;
}
const isOn = (x) => (x.on === undefined ? x.state !== 'stopped' : x.on);
// Mục khởi động đang bật chưa chắc đang chạy, và ngược lại, nên cho biết cả hai. Nhiều ứng dụng khai báo một trình khởi chạy
// nằm cạnh chương trình thật; khi đó so theo thư mục và người ký.
function runningNow(x) {
  const path = low(x.path || ''), signer = x.file?.sig?.state === 'valid' && !x.sys && x.file.sig.signer;
  if (!path) return false;
  const dir = path.slice(0, path.lastIndexOf('\\') + 1);
  for (const r of rows.values()) {
    const at = low(r.path || '');
    if (at === path || (signer && r.signer === signer && at.startsWith(dir))) return true;
  }
  return false;
}

const whenOf = (x) => (x.when || []).map((k) => T.when[k]).join(', ') || T.whenNone;
const grids = {
  procs: new Grid('procs', [
    { k: 'name', val: (l) => l.name },
    { ...stateCol }, chipCol('by', 128, (l) => (l.depth ? '' : T.by[l.first.by] || ''), (l) => `by-${l.first.by}`, 3), textCol('pub', 150, (l) => publisher(l.first, l.first.path), 2),
    { k: 'started', w: 92, num: true, opt: 1, val: (l) => l.first.at || 0, get: (l) => (l.first.at ? stamp(l.first.at) : '') }, { ...pidCol, opt: 1 },
    { ...cpuCol, sum: () => pct(info.cpu) },
    { ...gpuCol },
    { ...memCol, sum: () => pct((100 * (info.machine?.memUsed || 0)) / (info.machine?.memTotal || 1)) },
    { k: 'io', w: 92, num: true, opt: 4, val: (l) => l.io, get: (l) => (l.io ? speed(l.io) : '0'), heat: (l) => step(l.io, 5e4, 1e6, 1e7, 1e8), sum: () => speed(sum((r) => (r.rd || 0) + (r.wr || 0))) },
    { k: 'net', w: 88, num: true, opt: 4, val: (l) => l.net, get: (l) => (l.net ? bits(l.net) : ''), heat: (l) => step(l.net, 1e4, 1.25e5, 1.25e6, 1.25e7), sum: () => bits((info.now?.nets || []).reduce((t, n) => t + n[0] + n[1], 0)) },
  ], 'name'),
  details: new Grid('details', [
    { k: 'name', val: (l) => l.name }, { ...pidCol, opt: 9 }, { ...stateCol, opt: 6 }, textCol('user', 100, (l) => l.first.user || '', 7),
    { ...cpuCol }, { ...memCol },
    { k: 'time', w: 114, num: true, opt: 5, val: (l) => l.first.time, get: (l) => clock(l.first.time) },
    { k: 'thr', w: 64, num: true, opt: 2, val: (l) => l.first.thr, get: (l) => n0.format(l.first.thr) },
    { k: 'hnd', w: 74, num: true, opt: 1, val: (l) => l.first.hnd, get: (l) => n0.format(l.first.hnd) },
    textCol('arch', 84, (l) => l.first.arch || '', 3), textCol('admin', 118, (l) => (l.first.elev ? T.yes : l.first.user ? T.no : ''), 4),
    textCol('about', 200, (l) => aboutOf(l.first) || l.first.title || '', 8),
  ], 'name'),
  startup: new Grid('startup', [
    { k: 'name', val: (l) => l.name }, flipCol((l) => l.data.on, (l) => (l.data.on ? T.onNow : T.offNow)),
    chipCol('now', 116, (l) => (l.data.from === 'store' || l.data.inline || !l.data.path ? '' : runningNow(l.data) ? T.running : T.notRunning), (l) => (runningNow(l.data) ? 'on' : 'off'), 5),
    textCol('pub', 170, (l) => l.pub, 4), catCol(3), textCol('from', 190, (l) => T.from[l.data.from]),
    textCol('path', 220, (l) => l.data.path || '', 1),
  ], 'name'),
  tasks: new Grid('tasks', [
    { k: 'name', val: (l) => l.name }, flipCol((l) => l.data.on, (l) => (!l.data.on ? T.offNow : l.data.state === 'running' ? T.running : T.onNow)),
    textCol('when', 150, (l) => whenOf(l.data), 3), { k: 'last', w: 150, opt: 1, val: (l) => l.data.last || 0, get: (l) => (l.data.last ? when.format(new Date(l.data.last)) : [T.never, 'quiet']) },
    catCol(4), textCol('pub', 170, (l) => l.pub, 2),
  ], 'name'),
  safety: new Grid('safety', [
    { k: 'name', val: (l) => l.name }, chipCol('level', 120, (l) => levelOf(l.data.risk), (l) => l.data.risk.lv || 'off', 0), { k: 'score', w: 70, num: true, val: (l) => l.data.risk.score, get: (l) => String(l.data.risk.score) },
    textCol('kind', 210, (l) => T.kind[l.data.kind], 1),
  ], 'score', true),
  hardware: new Grid('hardware', [
    { k: 'name', val: (l) => l.name }, chipCol('state', 160, (l) => T.hw.state[l.data.state], (l) => ({ good: 'on', warn: 'warn', bad: 'danger' }[l.data.state] || 'off'), 0),
    { k: 'life', w: 128, num: true, val: (l) => (l.data.wear === undefined ? 101 : lifeLeft(l.data)), get: (l) => (l.data.wear === undefined ? '' : pct(lifeLeft(l.data))) },
    { k: 'temp', w: 92, num: true, val: (l) => l.data.temp || 0, get: (l) => (l.data.temp ? T.hw.degrees(l.data.temp) : '') }, textCol('note', 260, (l) => l.note, 1),
  ]),
  history: new Grid('history', [
    { k: 'name', val: (l) => l.name }, textCol('what', 180, (l) => l.data.title, 0), { k: 'at', w: 145, num: true, val: (l) => l.data.at, get: (l) => when.format(new Date(l.data.at)) },
    chipCol('undone', 170, (l) => (l.data.undone ? T.undone : T.canUndo), (l) => (l.data.undone ? 'off' : 'on'), 1),
  ], 'at', true),
  services: new Grid('services', [
    { k: 'name', val: (l) => l.name }, { k: 'pid', w: 66, num: true, opt: 2, val: (l) => l.data.pid || 0, get: (l) => (l.data.pid ? String(l.data.pid) : '') },
    flipCol((l) => isOn(l.data), (l) => T.svc[l.data.state] || ''),
    chipCol('start', 146, (l) => T.startType[l.data.start] || '', (l) => `start-${l.data.start}`), catCol(2),
    textCol('pub', 190, (l) => l.pub, 1), textCol('user', 170, (l) => l.data.user || '', 1),
  ], 'name'),
};
for (const g of ['startup', 'tasks', 'services']) grids[g].cols.find((c) => c.flip).able = (l) => flipOf(l)[1];
// Cột trạng thái có khi là chữ thường, có khi kèm kiểu; đưa về một dạng để kiểu cũ không còn sót lại.
for (const g of Object.values(grids)) {
  for (const c of g.cols) if (c.get && !c.num) { const get = c.get; c.get = (l) => { const v = get(l); return Array.isArray(v) ? v : [v, '']; }; }
}

const sub = (l) => {
  const r = l.first;
  if (low(r.name) === 'svchost.exe' && r.svc) return '';
  const vm = l.items.find((x) => x.vmfor);
  if (vm) return T.vmFor(vmNames(vm.vmfor.split(' ')));
  return l.items.find((x) => x.win)?.win || aboutOf(r) || (r.title && low(r.title) !== low(r.name) ? r.name : '');
};
const warned = new Set(); // nhóm có mục lạ bên trong được mở sẵn một lần, để người dùng thấy ngay mục nào
const lineOf = {
  procs() {
    const list = [...rows.values()].filter(keeps(filter.procs)).filter((r) => matches(r.name, r.title, r.signer, r.path, r.win, r.svc, pidOf(r.id)));
    const g = grids.procs, all = programs(list), out = [];
    for (const p of all) if (!warned.has(p.key) && p.items.some((x) => x.risk?.lv && x.risk !== p.first.risk)) { warned.add(p.key); g.open.add(p.key); }
    const parts = byTime ? moments(all) : ['app', 'bg', 'windows'].map((k) => ({ key: `:${k}`, name: T.sections[k], list: all.filter((x) => x.kind === k) }));
    for (const { key, name, list: part } of parts) {
      if (!part.length) continue;
      out.push({ key, section: true, name: T.sectionCount(name, part.length) });
      for (const p of g.arrange(part)) { out.push(p); within(g, p, out); }
    }
    return out;
  },
  details() {
    const list = [...rows.values()].filter(keeps(filter.details)).filter((r) => matches(r.name, r.title, r.signer, r.path, r.user, r.svc, pidOf(r.id)));
    return grids.details.arrange(list.map((r) => single(r, { name: r.name, icon: r.path })));
  },
  startup: () => extra('startup', (x) => ({ key: startupKey(x), name: x.file?.title || x.name, sub: x.file?.title && low(x.file.title) !== low(x.name) ? x.name : '' })),
  tasks: () => extra('tasks', (x) => ({ key: x.id, name: base(x.id), sub: x.id.slice(0, x.id.lastIndexOf('\\')) })),
  safety: () => extra('safety', (x) => ({ key: x.risk.key + x.kind + x.where, name: x.kind === 'run' ? x.value : x.kind === 'tasks' || x.kind === 'task' ? base(x.name) : x.name,
    sub: x.risk.signs.map((s) => T.sign[s.k][0]).join('. ') })),
  hardware: () => (lists.hardware || []).length ? partLines() : [],
  history: () => extra('history', (x) => ({ key: String(x.id), name: x.name, sub: '' })),
  services: () => extra('services', (x) => ({ key: x.name, name: x.display || x.name, sub: x.name })),
};
const partName = (x) => (x.kind === 'disk' ? T.hw.disk(x.name) : x.kind === 'faults' ? T.hw.faults[x.id] : x.kind === 'ram' ? `RAM ${x.slot || ''}` : x.name || T.hw.kind[x.kind]);
// Ổ ghi vượt mức nhà sản xuất tính thì báo đã dùng hơn 100%, khi đó coi như còn 0.
const lifeLeft = (x) => Math.max(0, 100 - x.wear);
function partLines() {
  const note = (x) => {
    if (x.kind === 'disk') return [x.media && T.hw.media[x.media], bytes(x.size), x.wear !== undefined && T.hw.worn(lifeLeft(x))];
    if (x.kind === 'battery') return [x.charge !== undefined && pct(x.charge), x.design && T.hw.left(Math.min(100, (100 * x.full) / x.design))];
    if (x.kind === 'ram') return [x.media, bytes(x.size), x.speed && T.hw.mts(x.speed)];
    if (x.kind === 'gpu') return [x.size && bytes(x.size), x.driver && `driver ${x.driver}`];
    return [T.hw.times(x.count || 0)];
  };
  const list = lists.hardware.filter((x) => filter.hardware === 'all' || x.state === 'warn' || x.state === 'bad');
  const lines = list.map((x) => ({ key: x.id, name: partName(x), sub: x.kind === 'disk' ? x.model : '', data: x, items: [x], part: x.kind, note: note(x).filter(Boolean).join(', ') })).filter((l) => matches(l.name, l.sub, l.note));
  // Giữ đúng thứ tự nhóm khi chưa chọn cột nào để xếp.
  return grids.hardware.sort ? grids.hardware.arrange(lines) : lines;
}
// forecast nói bao lâu nữa ổ hết tuổi thọ. Chưa đủ ngày theo dõi thì chỉ nói theo giờ bật máy, và nói rõ là đang theo dõi.
function forecast(x, list) {
  const f = T.hw.f;
  if (x.daily) list.push([f.daily, T.hw.perDay(bytes(x.daily), x.days)]);
  if (x.left) list.push([f.ends, x.left > 3650 ? T.hw.long : T.hw.about(x.left, new Intl.DateTimeFormat(LOCALE, { month: 'long', year: 'numeric' }).format(Date.now() + x.left * 86400e3))]);
  else if (x.leftOn) list.push([f.ends, `${T.hw.leftOn(x.leftOn)} ${T.hw.watching(x.days || 0)}`]);
  else if (x.wear < 5) list.push([f.ends, T.hw.tooNew]);
}
const startupKey = (x) => `${x.from}|${x.cmd || ''}|${x.name}`;
function flat(x) { // đưa thông tin file về cùng dạng với dòng tiến trình
  const s = x.file?.sig;
  return { sig: s?.state, signer: s?.signer, ms: s?.ms, missing: s?.code === 2 || s?.code === 3 };
}
function extra(name, about) {
  const list = (lists[name] || []).filter(keeps(filter[name])).map((x) => {
    const f = flat(x);
    x.path ||= '';
    return { ...about(x), data: x, items: [x], icon: x.path, pub: x.from === 'store' ? ['', ''] : x.inline ? [T.via(x.via), 'warn'] : publisher(f, x.path) };
  });
  const g = grids[name], found = list.filter((l) => matches(l.name, l.sub, l.pub[0], l.data.path, l.data.cmd, l.data.about, String(l.data.pid || '')));
  if (!T.halves[name]) return g.arrange(found);
  return [true, false].flatMap((on) => {
    const half = found.filter((l) => isOn(l.data) === on);
    return half.length ? [{ key: `:${on}`, section: true, tone: on ? 'is-on' : 'is-off', name: T.sectionCount(T.halves[name][on ? 0 : 1], half.length) }, ...g.arrange(half)] : [];
  });
}

// ---- Lệnh ----

const grid = () => grids[tab];
const picked = () => grid()?.line || null;
const pathOf = (l) => (l ? (l.data ? l.data.path : l.first.path) || '' : '');
const isProc = () => tab === 'procs' || tab === 'details';
const lockedLine = (l) => l.items.some((r) => r.lock);

function commandsFor(l) {
  const frozen = l && isProc() && l.items.every((r) => r.susp);
  const canAct = !!l && isProc() && !lockedLine(l) && !asking;
  const act = isProc() ? l?.items.some(isWSL) ? [['wsl', !asking]] : [[frozen ? 'resume' : 'suspend', canAct], ['stop', canAct]] : [];
  const x = l?.data, may = !!x && !x.lock && !x.prot && !asking;
  if (tab === 'startup' || tab === 'tasks') act.push([x && !x.on ? 'enable' : 'disable', may && x.from !== 'wmi']);
  if (tab === 'services') act.push([x && x.state === 'stopped' ? 'start' : 'halt', may && x.state !== 'pending' && !(x.state === 'stopped' && x.start === 'disabled')], ['mode', may], ['goProc', !!x?.pid]);
  if (tab === 'hardware') return [];
  if (tab === 'safety') return [[x?.risk.trust ? 'untrust' : 'trust', !!x && !asking], ['goItem', !!x && !!GO[x.kind]], ['reveal', !!pathOf(l)]];
  if (tab === 'history') return [['undo', !!x && !x.undone && !asking]];
  return [...act, ['reveal', !!pathOf(l)]];
}
// Mục trong tab An toàn dẫn tới dòng tương ứng ở tab khác, nơi có nút dừng hoặc tắt.
const NAV = [['check', 'sweep', 'procs', 'perf'], ['startup', 'services', 'tasks'], ['safety', 'hardware'], ['details', 'history']];
const GO = { proc: 'details', svc: 'services', startup: 'startup', tasks: 'tasks' };
const ACT = {
  trust: () => act('trust', '/api/trust', (l) => ({ key: l.data.risk.key, on: true }), (l) => T.did.trust(l.name)),
  untrust: () => act('untrust', '/api/trust', (l) => ({ key: l.data.risk.key, on: false }), (l) => T.did.untrust(l.name)),
  async goItem() {
    const x = picked().data, to = GO[x.kind];
    go(to);
    if (to in lists && !lists[to]) await load(to);
    const hit = x.kind === 'startup' ? lists.startup?.find((s) => s.id === x.where) : null;
    jump(to, x.kind === 'startup' ? hit && startupKey(hit) : x.where);
  },
  wsl: () => stopWSL(), stop: () => send('stop'), suspend: () => send('suspend'), resume: () => send('resume'),
  enable: () => change('enable', kindOf(), 'on'), disable: () => change('disable', kindOf(), 'off'),
  start: () => change('start', 'run', 'running'), halt: () => change('halt', 'run', 'stopped'),
  mode() {
    const l = picked(), now = l.data.start === 'trigger' ? 'manual' : l.data.start, at = $('commands').querySelector('[data-act="mode"]').getBoundingClientRect();
    showMenu(['auto', 'delayed', 'manual', 'disabled'].map((k) => [T.state[k], k !== now, () => change('mode', 'mode', k)]), at.left, at.bottom + 4, grids.services.shown.get(l.key)?.tr);
  },
  undo: () => act('undo', '/api/undo', (l) => ({ id: l.data.id }), (l) => T.undoneOne(l.name)),
  async reveal() {
    const res = await post('/api/reveal', { path: pathOf(picked()) });
    if (!res.ok) toast(await why(res));
  },
  async copy() { await navigator.clipboard.writeText(pathOf(picked())); toast(T.copied); },
  goDetails() { const id = picked().first.id; go('details'); jump('details', id); },
  goProc() {
    const pid = String(picked().data.pid);
    const r = [...rows.values()].find((x) => pidOf(x.id) === pid);
    if (r) { go('details'); jump('details', r.id); }
  },
};
function run(name) {
  const l = picked();
  if (l && (name === 'copy' || name === 'goDetails' || commandsFor(l).some(([k, on]) => k === name && on))) ACT[name]();
}
function jump(name, key) {
  query = ''; $('search').value = ''; filter[name] = 'all';
  render();
  grids[name].select(key);
  grids[name].reveal(key, true);
}

function renderCommands() {
  const box = $('commands');
  if (!grid()) { box.replaceChildren(); box.shape = ''; return; }
  const list = commandsFor(picked());
  const shape = `${tab} ${list.map((x) => x[0])}`;
  if (box.shape !== shape) {
    const had = box.contains(document.activeElement) && document.activeElement.dataset.act;
    box.shape = shape;
    const names = T.filters[tab];
    const select = h('select', { 'aria-label': T.show, onchange: (e) => { filter[tab] = e.target.value; render(); } },
      ...Object.keys(names).map((k) => h('option', { value: k }, names[k])));
    box.replaceChildren(
      ...list.map(([k]) => h('button', { class: 'cmd', type: 'button', 'data-act': k, onclick: () => run(k) }, glyph(k), h('span', null, T[k]))),
      h('label', { class: 'pick' }, T.show, select));
    if (had) box.querySelector(`[data-act="${had === 'suspend' ? 'resume' : had === 'resume' ? 'suspend' : had}"]`)?.focus();
  }
  list.forEach(([, on], i) => { box.children[i].disabled = !on; });
  box.querySelector('select').value = filter[tab];
}

let menuFrom = null;
function openMenu(ev, tr) {
  const l = picked();
  if (!l) return;
  const list = [...commandsFor(l), ['copy', !!pathOf(l)]];
  if (tab === 'procs') list.push(['goDetails', true]);
  // Mở bằng bàn phím thì không có tọa độ chuột, lấy vị trí của dòng.
  const r = tr.getBoundingClientRect();
  showMenu(list.map(([k, on]) => [T[k], on, () => run(k)]), ev.clientX || r.left + 60, ev.clientY || r.bottom, tr);
}
function showMenu(list, x, y, from) {
  const m = $('menu');
  m.replaceChildren(...list.map(([text, on, go]) => h('button', { type: 'button', role: 'menuitem', disabled: !on, onclick: () => { closeMenu(); go(); } }, text)));
  m.hidden = false;
  menuFrom = from;
  m.style.left = `${Math.min(x, innerWidth - m.offsetWidth - 8)}px`;
  m.style.top = `${Math.min(y, innerHeight - m.offsetHeight - 8)}px`;
  m.querySelector('button:not(:disabled)')?.focus();
}
function closeMenu() {
  if ($('menu').hidden) return;
  const back = $('menu').contains(document.activeElement);
  $('menu').hidden = true;
  if (back) menuFrom?.focus({ preventScroll: true });
}

function send(action, line) {
  return act(action, '/api/process', (l) => ({ ids: [...l.items].sort((a, b) => a.at - b.at).map((r) => r.id), action }), (l) => T.did[action](l.name), line);
}
const stopWSL = (line) => act('wsl', '/api/linux', () => ({}), () => T.did.wsl(), line);
const kindOf = () => (tab === 'tasks' ? 'task' : 'startup');
const change = (name, kind, to, line) => act(name, '/api/change', (l) => ({ kind, id: kind === 'run' || kind === 'mode' ? l.data.name : l.data.id, to }),
  (l) => T.did[name](l.name) + (kind === 'mode' && l.data.state === 'running' && to === 'disabled' ? `. ${T.stillRuns}` : ''), line);

// act gửi một việc cần người dùng xác nhận, rồi đọc lại danh sách để thấy kết quả thật.
async function act(name, url, body, done, l = picked()) {
  if (asking || !l) return;
  asking = true;
  toast(T.waiting, true);
  render();
  let text;
  try {
    const res = await post(url, body(l));
    text = res.ok ? done(l) : await why(res);
  } catch {
    text = T.errors.failed;
  }
  asking = false;
  toast(text);
  render();
  if (tab === 'check') loadCheck();
  else if (url !== '/api/process' && tab in lists) load(tab);
}

function notice(text) { $('notice').textContent = text || ''; $('notice').hidden = !text; }

// Kẻ lừa đảo hay nhờ nạn nhân tự cài phần mềm điều khiển từ xa, nên nhắc ở mọi tab khi nó đang chạy.
let seenRemote = '';
function renderRemote() {
  const names = [...new Set([...rows.values()].filter((r) => r.cat === 'remote').map(titleOf))].sort().join(', ');
  $('remote').hidden = !names || names === seenRemote;
  if ($('remote').hidden || $('remote').names === names) return;
  $('remote').names = names;
  $('remote').replaceChildren(h('span', null, T.remoteOn(names)),
    h('button', { class: 'link', type: 'button', onclick: () => { go('procs'); filter.procs = 'remote'; render(); } }, T.show),
    h('button', { class: 'link', type: 'button', onclick: () => { seenRemote = names; renderRemote(); } }, T.hide));
}

// Chỉ nhắc về chương trình đang chạy; phần còn lại nằm trong tab An toàn.
let seenRisk = '';
function renderRisk() {
  const names = [...new Set([...rows.values()].filter((r) => r.risk?.lv).map(titleOf))].sort().join(', ');
  $('risk').hidden = !names || names === seenRisk || tab === 'safety' || tab === 'check';
  if ($('risk').hidden || $('risk').names === names) return;
  $('risk').names = names;
  $('risk').replaceChildren(h('span', null, T.riskOn(names)),
    h('button', { class: 'link', type: 'button', onclick: () => go('safety') }, T.show),
    h('button', { class: 'link', type: 'button', onclick: () => { seenRisk = names; renderRisk(); } }, T.hide));
}

// ---- Bảng chi tiết ----

let more = null;    // { id, data } hỏi riêng cho tiến trình đang chọn
let asked = 0;
async function askMore(id) {
  if (more?.id === id && Date.now() - asked < 4000) return;
  asked = Date.now();
  if (more?.id !== id) more = { id, data: null };
  try {
    const res = await call(`/api/detail?id=${encodeURIComponent(id)}`);
    if (res.ok && more?.id === id) { more.data = await res.json(); renderDetail(); }
  } catch { /* nhịp sau hỏi lại */ }
}

// Mỗi mục là [nhãn, chữ, dựng?]. Chữ không đổi thì không vẽ lại, để người dùng bôi đen sao chép được.
let panel = null;
function renderDetail() {
  const box = $('detail'), l = picked();
  box.hidden = !l;
  if (!l) { panel = null; return; }
  const parts = l.data ? aboutItem(l) : aboutProc(l), risk = riskOf(l);
  if (risk) parts.unshift({ title: T.signs, list: risk.signs.map((s) => [`${T.sign[s.k][0]} (${T.points(s.p)}${s.hard ? `, ${T.hard}` : ''})`, T.sign[s.k][1](s.d || '')]), wide: true });
  const shape = `${tab}|${l.key}|${parts.map((p) => `${p.title}:${p.list.map((x) => x[0])}`)}`;
  if (panel?.shape !== shape) {
    const top = panel?.key === l.key ? box.scrollTop : 0;
    const focus = panel?.key === l.key && box.contains(document.activeElement);
    panel = { shape, key: l.key, icon: makeIcon(), name: h('h2'), sub: h('p'), hint: h('p', { class: 'hint' }), cells: new Map() };
    const close = h('button', { class: 'close', type: 'button', 'aria-label': T.d.close, onclick: () => { grid().sel = null; render(); } }, '×');
    box.replaceChildren(h('div', { class: 'head' }, panel.icon, h('div', null, panel.name, panel.sub), close), panel.hint);
    for (const p of parts) {
      const dl = h('dl');
      for (const [k] of p.list) {
        const dd = h('dd', { class: p.wide ? 'wide' : null });
        if (p.wide) { panel.cells.set(`${p.title}|${k}`, dd); dl.append(h('dt', { class: 'wide' }, k), dd); continue; }
        panel.cells.set(`${p.title}|${k}`, dd);
        if (k) dl.append(h('dt', null, k));
        else dd.style.gridColumn = '1 / -1';
        dl.append(dd);
      }
      box.append(h('h3', null, p.title), dl);
    }
    box.scrollTop = top;
    if (focus) close.focus();
  }
  setIcon(panel.icon, pathOf(l)); panel.icon.hidden = tab === 'hardware';
  setText(panel.name, l.name);
  setText(panel.sub, l.data ? l.data.about || l.sub || '' : aboutOf(l.first) || l.first.name);
  const tip = isProc() && l.items.some(isWSL) ? T.wslHint : isProc() && lockedLine(l) ? T.locked : hintOf(l);
  panel.hint.hidden = !tip;
  setText(panel.hint, tip);
  for (const p of parts) {
    for (const [k, text, make] of p.list) {
      const dd = panel.cells.get(`${p.title}|${k}`);
      if (dd.was === text) continue;
      dd.was = text;
      if (make) dd.replaceChildren(make());
      else dd.textContent = text;
    }
  }
}

function hintOf(l) {
  const x = l.data || l.first;
  if (tab === 'safety') return T.safetyHint[x.risk.lv || ''];
  if (tab === 'hardware') return x.state === 'unknown' ? T.hw.unsure : x.why ? x.why.map((k) => T.hw.why[k]).join('\n') : T.hw.fine[x.kind];
  if (tab === 'history' || x.from === 'store') return '';
  if (l.data && x.prot) return T.protectedItem;
  if (x.inline) return `${T.inline}. ${T.hint.unknown}`;
  return (tab === 'services' && ofWindows(x.cat) && x.cat !== 'core' && LOSE[low(x.name).replace(/_[0-9a-f]+$/, '')]) || T.hint[x.cat] || '';
}

function fileFacts(f, path, cmd) {
  const out = [[T.d.path, path || T.d.noPath, () => h('div', null, path || T.d.noPath,
    path ? h('div', { class: 'links' }, h('button', { class: 'link', type: 'button', onclick: () => run('reveal') }, T.reveal), h('button', { class: 'link', type: 'button', onclick: () => run('copy') }, T.copy)) : null)]];
  if (cmd) out.push([T.d.cmd, cmd]);
  if (path && f) {
    const s = f.sig;
    let text = T.sigLong[s.state] || T.sigValid;
    if (s.code === 2 || s.code === 3) text = T.missing;
    else if (s.pkg && s.state === 'valid') text = T.sigPackage;
    else if (s.ms) text = T.sigMicrosoft;
    else if (s.state === 'valid' && /^microsoft (corporation|windows)$/i.test(s.signer || '')) text = T.sigFake;
    out.push([T.d.sig, text]);
    if (s.signer) out.push([T.d.signer, s.signer]);
    if (f.pkg) out.push([T.d.pkg, f.pkg]);
    if (f.version) out.push([T.d.version, f.version]);
    if (f.company) out.push([T.d.company, f.company]);
    if (f.size) out.push([T.d.size, bytes(f.size)], [T.d.modified, when.format(new Date(f.modified))]);
  } else if (path) out.push([T.d.sig, T.checking]);
  return out;
}

function aboutProc(l) {
  const r = l.first, d = more?.id === r.id ? more.data : null, many = l.items.length > 1;
  const add = (k) => l.items.reduce((t, x) => t + (x[k] || 0), 0);
  const win = l.items.find((x) => x.win)?.win;
  const use = [['CPU', pct(l.cpu)], [T.col.mem, bytes(l.mem)], [T.d.ws, bytes(add('ws'))], [T.d.commit, bytes(add('com'))],
    [T.d.read, speed(add('rd'))], [T.d.write, speed(add('wr'))], [T.col.net, bits(add('net'))], [T.col.thr, n0.format(add('thr'))], [T.col.hnd, n0.format(add('hnd'))], [T.col.time, clock(add('time'))]];
  if (many) use.unshift([T.d.count, n0.format(l.items.length)]);
  const kin = many ? gather(l.items, fileOf).sort((a, b) => b.mem - a.mem) : [];
  const par = r.par && rows.get(r.par);
  const proc = [['PID', pidOf(r.id)], [T.col.state, stateOf(l.items) || T.running]];
  if (win) proc.push([T.d.window, win]);
  if (r.svc) proc.push([T.d.services, r.svc]);
  proc.push([T.d.parent, par ? `${titleOf(par)} (PID ${pidOf(par.id)})` : T.d.parentGone, par
    ? () => h('button', { class: 'link', type: 'button', onclick: () => { go('details'); jump('details', par.id); } }, `${titleOf(par)} (PID ${pidOf(par.id)})`)
    : undefined]);
  if (r.by && r.root === r.id) proc.push([T.col.by, T.byLong[r.by]]);
  if (r.at) proc.push([T.d.started, when.format(new Date(r.at))]);
  if (r.user) proc.push([T.col.user, r.user], [T.col.admin, r.elev ? T.yes : T.no]);
  if (r.arch) proc.push([T.col.arch, r.arch]);
  if (d?.prio) proc.push([T.d.prio, T.prio[d.prio]]);
  if (d?.linux) proc.push([T.d.linux, d.linux.join(', ') || T.d.noLinux]);
  const parts = [{ title: T.d.use, list: use }, ...(kin.length > 1 ? [{ title: T.d.kin, list: kin.slice(0, 12).map((g) => [`${nameOf(g.first)}${g.items.length > 1 ? ` (${g.items.length})` : ''}`, `${bytes(g.mem)}, CPU ${pct(g.cpu)}`]) }] : []), { title: T.d.file, list: fileFacts(d?.file, r.path, d?.cmd) }, { title: T.d.proc, list: proc }];
  if (d) parts.push({ title: T.d.net, list: [['', JSON.stringify(d.conns), () => connList(d.conns)]] });
  return parts;
}
function connList(list) {
  if (!list.length) return T.d.noNet;
  const most = 30, sorted = [...list].sort((a, b) => !a.remote - !b.remote);
  const items = sorted.slice(0, most).map((c) => h('li', null, c.remote || c.local, ' ', h('span', null, T.tcp[c.state])));
  if (list.length > most) items.push(h('li', null, T.d.more(list.length - most)));
  return h('ul', { class: 'conns' }, ...items);
}
const chip = (text, tone) => [text, () => h('span', { class: 'chip', 'data-tone': tone }, text)];
function aboutItem(l) {
  const x = l.data, list = [];
  if (tab === 'history') {
    const step = (c) => `${c.id}: ${c.kind === 'startup' ? x.title : `${T.state[c.from] || c.from}, ${T.state[c.to] || c.to}`}`;
    return [{ title: T.tabs.history, list: [[T.col.what, x.title], [T.col.at, when.format(new Date(x.at))], [T.col.undone, x.undone ? T.undone : T.canUndo], [T.changedTo, x.changes.map(step).join('\n')]] }];
  }
  if (tab === 'hardware') {
    const f = T.hw.f, add = (k, v, show = String) => { if (v !== undefined && v !== '') list.push([f[k], show(v)]); };
    list.push([T.col.state, T.hw.state[x.state]]);
    add('kind', x.media && (T.hw.media[x.media] || x.media)); add('model', x.model); add('maker', x.maker); add('slot', x.slot); add(x.kind === 'gpu' ? 'memory' : 'kind', x.kind === 'gpu' && x.size ? x.size : undefined, bytes);
    if (x.kind !== 'gpu' && x.size) list.push([T.d.size, bytes(x.size)]);
    add('temp', x.temp, T.hw.degrees); if (x.wear !== undefined) add('wear', lifeLeft(x), pct); add('spare', x.spare, pct); add('written', x.written, bytes); add('read', x.read, bytes); if (x.kind === 'disk' && x.wear !== undefined) forecast(x, list); add('hours', x.hours, T.hw.hours); add('unsafe', x.unsafe, T.hw.times);
    if (x.bus === 'nvme') add('errors', x.errors || 0, T.hw.times);
    add('charge', x.charge, pct); if (x.power) list.push([f.power, T.hw.power[x.power]]); add('full', x.full, T.hw.wh); add('design', x.design, T.hw.wh); add('cycles', x.cycles, T.hw.times);
    add('speed', x.speed, T.hw.mts); add('rated', x.rated, T.hw.mts); add('driver', x.driver); add('date', x.date, (v) => new Intl.DateTimeFormat(LOCALE, { dateStyle: 'short' }).format(new Date(v))); add('fan', x.fan, T.hw.rpm);
    if (x.kind === 'faults') { add('count', x.count || 0, T.hw.times); add('last', x.last, (v) => when.format(new Date(v))); }
    return [{ title: T.hw.kind[x.kind], list }];
  }
  if (tab === 'safety') {
    const facts = [[T.col.kind, T.kind[x.kind]], [T.col.level, levelOf(x.risk)], [T.col.score, String(x.risk.score)]];
    if (x.kind !== 'proc') facts.push([T.col.from, x.where]);
    if (x.value) facts.push([T.d.cmd, x.value]);
    return [{ title: T.tabs.safety, list: facts }, ...(x.path ? [{ title: T.d.file, list: x.file ? fileFacts(x.file, x.path) : [[T.d.path, x.path]] }] : [])];
  }
  if (tab === 'services') {
    list.push([T.d.name, x.name], [T.col.state, ...chip(T.svc[x.state] || '', isOn(x) ? 'on' : 'off')], [T.col.start, T.startType[x.start] || T.d.noPath]);
    if (x.pid) list.push(['PID', String(x.pid)]);
    if (x.user) list.push([T.col.user, x.user]);
  } else if (tab === 'tasks') {
    list.push([T.d.where, l.sub || '\\'], [T.col.state, ...chip(x.on && x.state === 'ready' ? T.onNow : T.taskState[x.state] || '', x.on ? 'on' : 'off')], [T.col.when, whenOf(x)], [T.col.last, x.last ? when.format(new Date(x.last)) : T.never]);
    if (x.last) list.push([T.d.result, x.result === 0 ? T.d.good : `0x${x.result.toString(16).toUpperCase()}`]);
    if (x.next) list.push([T.d.next, when.format(new Date(x.next))]);
    if (x.user) list.push([T.col.user, x.user]);
    list.push([T.col.admin, x.elev || x.user === 'SYSTEM' ? T.yes : T.no], [T.d.hidden, x.hidden ? T.yes : T.no]);
    if (x.also) list.push([T.d.also, x.also.join('\n')]);
    if (x.author) list.push([T.d.author, x.author]);
  } else list.push([T.col.state, ...chip(x.on ? T.onNow : T.offNow, x.on ? 'on' : 'off')], [T.col.from, T.from[x.from]]);
  if (x.via) list.push([T.d.via, x.inline ? `${T.via(x.via)}. ${T.inline}` : T.via(x.via)]);
  list.push([T.col.cat, ...chip(T.cat[x.cat], x.cat)]);
  return [{ title: T.tabs[tab], list }, { title: T.d.file, list: x.from === 'store' ? [[T.d.name, x.cmd]] : fileFacts(x.file, x.path, x.cmd) }];
}

// ---- Hiệu năng ----

let device = 'cpu', eachCore = false, sheet = null;
const SPAN = 60;
function devices() {
  const m = info.machine;
  if (!m) return [];
  const p = info.now || {};
  return [
    { id: 'cpu', tone: 'cpu', name: T.perf.cpu, line: pct(p.cpu || 0), max: 100, val: (x) => [x.cpu] },
    { id: 'mem', tone: 'mem', name: T.perf.mem, line: T.ofTotal(bytes(m.memUsed), bytes(m.memTotal)), max: 100, val: (x) => [x.mem] },
    ...m.disks.map((d, i) => ({ id: `disk${i}`, tone: 'disk', name: T.hw.disk(d.name), line: `${pct(p.disks?.[i]?.[0] || 0)}, ${d.model}`, max: 100, val: (x) => [x.disks?.[i]?.[0]], disk: d, i })),
    ...m.nets.map((d, i) => ({ id: `net${i}`, tone: 'net', name: d.name, line: `↓ ${bits(p.nets?.[i]?.[0] || 0)}  ↑ ${bits(p.nets?.[i]?.[1] || 0)}`, max: 0, val: (x) => x.nets?.[i] || [], net: d, i })),
  ];
}
const recent = () => { const end = info.now?.t || 0; return hist.filter((p) => end - p.t <= (SPAN + 6) * 1000); };
function peak(val, floor) {
  let top = floor;
  for (const p of recent()) for (const v of val(p)) if (v > top) top = v;
  const unit = 10 ** Math.floor(Math.log10(top));
  return Math.ceil(top / unit) * unit;
}

class Chart {
  constructor(tone, label, format, small) {
    this.format = format; this.small = small;
    this.area = svg('path', { class: 'area' }); this.a = svg('path'); this.b = svg('path', { class: 'second' });
    this.cross = svg('line', { class: 'cross', y1: 0, y2: 100, visibility: 'hidden' });
    const lines = small ? [] : [25, 50, 75].map((y) => svg('line', { class: 'grid', x1: 0, x2: 600, y1: y, y2: y }))
      .concat([100, 200, 300, 400, 500].map((x) => svg('line', { class: 'grid', y1: 0, y2: 100, x1: x, x2: x })));
    this.svg = svg('svg', { class: 'plot', viewBox: '0 0 600 100', preserveAspectRatio: 'none', role: 'img', 'aria-label': label }, ...lines, this.area, this.a, this.b, this.cross);
    this.tip = h('div', { class: 'tip', hidden: true });
    this.el = h('div', { class: `chart ${tone}` }, this.svg, this.tip);
    if (small) return;
    this.el.addEventListener('pointermove', (e) => { this.at = (e.clientX - this.el.getBoundingClientRect().left) / this.el.clientWidth; this.point(); });
    this.el.addEventListener('pointerleave', () => { this.at = undefined; this.point(); });
  }
  draw(val, max, names) {
    const end = info.now?.t || 0;
    this.val = val; this.max = max; this.names = names;
    this.points = recent().map((p) => ({ t: p.t, x: 600 - (end - p.t) / (SPAN * 1000) * 600, v: val(p) })).filter((p) => p.v[0] !== undefined);
    const path = (n) => {
      let d = '', prev = null;
      for (const p of this.points) {
        if (p.v[n] === undefined) continue;
        // Máy ngủ thì có khoảng trống, không nối thẳng qua như thể vẫn đo được.
        d += `${prev !== null && p.t - prev < 15000 ? 'L' : 'M'}${p.x.toFixed(1)} ${(100 - Math.min(100, (100 * p.v[n]) / max)).toFixed(1)}`;
        prev = p.t;
      }
      return d;
    };
    const a = path(0);
    setAttr(this.a, 'd', a); setAttr(this.b, 'd', path(1));
    const last = a.lastIndexOf('M');
    setAttr(this.area, 'd', this.points.length ? `${a.slice(last)}L600 100L${a.slice(last + 1).split(' ')[0]} 100Z` : '');
    if (!this.small) this.point();
  }
  point() {
    const p = this.at === undefined || !this.points?.length ? null : this.points.reduce((a, b) => (Math.abs(b.x - this.at * 600) < Math.abs(a.x - this.at * 600) ? b : a));
    this.tip.hidden = !p;
    setAttr(this.cross, 'visibility', p ? 'visible' : 'hidden');
    if (!p) return;
    setAttr(this.cross, 'x1', String(p.x)); setAttr(this.cross, 'x2', String(p.x));
    const s = Math.round((info.now.t - p.t) / 1000);
    this.tip.replaceChildren(...p.v.map((v, i) => h('div', null, this.names ? `${this.names[i]} ${this.format(v)}` : this.format(v))), h('span', null, s ? T.perf.ago(s) : T.perf.now));
    const x = (Math.max(0, p.x) / 600) * this.el.clientWidth;
    this.tip.style.left = `${x > this.el.clientWidth / 2 ? x - this.tip.offsetWidth - 10 : x + 10}px`;
  }
}

function perfView() {
  const v = { cards: new Map(), list: h('div', { class: 'devices' }), main: h('div', { class: 'sheet' }) };
  v.el = h('div', { class: 'perf' }, v.list, v.main);
  return v;
}
let perf = null;
function renderPerf() {
  perf ||= perfView();
  const all = devices();
  if (!all.length) return perf.el;
  if (!all.some((d) => d.id === device)) device = 'cpu';
  const shape = all.map((d) => d.id + d.name).join();
  if (perf.shape !== shape) {
    perf.shape = shape; perf.cards.clear(); sheet = null;
    perf.list.replaceChildren(...all.map((d) => {
      const c = { chart: new Chart(d.tone, d.name, String, true), text: h('span') };
      c.chart.el.className = `mini ${d.tone}`;
      c.el = h('button', { class: `device ${d.tone}`, type: 'button', onclick: () => { device = d.id; render(); } }, c.chart.el, h('div', null, h('b', null, d.name), c.text));
      perf.cards.set(d.id, c);
      return c.el;
    }));
  }
  for (const d of all) {
    const c = perf.cards.get(d.id);
    setText(c.text, d.line); setAttr(c.el, 'title', d.line);
    setAttr(c.el, 'aria-current', d.id === device ? 'true' : null);
    c.chart.draw(d.val, d.max || peak(d.val, 12500));
  }
  renderSheet(all.find((d) => d.id === device));
  return perf.el;
}

function renderSheet(d) {
  const m = info.machine, p = info.now || {}, key = `${d.id} ${d.id === 'cpu' && eachCore} ${m.threads}`;
  if (sheet?.key !== key) { sheet = { key, stats: new Map(), dl: h('dl', { class: 'stats' }) }; buildSheet(d, m); }
  for (const draw of sheet.draw) draw();
  const disk = d.disk && (p.disks?.[d.i] || [0, 0, 0]), net = d.net && (p.nets?.[d.i] || [0, 0]);
  const stats = d.id === 'cpu' ? [[T.perf.use, pct(p.cpu || 0)], [T.perf.procs, n0.format(m.procs)], [T.perf.threads, n0.format(m.threadCount)], [T.perf.handles, n0.format(m.handles)],
    [T.perf.uptime, days(m.uptime)], [T.perf.base, `${(m.mhz / 1000).toLocaleString(LOCALE, { maximumFractionDigits: 2 })} GHz`], [T.perf.cores, String(m.cores)], [T.perf.logical, String(m.threads)]]
    : d.id === 'mem' ? [[T.perf.used, bytes(m.memUsed)], [T.perf.free, bytes(m.memTotal - m.memUsed)], [T.perf.commit, `${bytes(m.commit)} / ${bytes(m.commitLimit)}`],
      [T.perf.cached, bytes(m.cached)], [T.perf.paged, bytes(m.paged)], [T.perf.nonPaged, bytes(m.nonPaged)]]
    : disk ? [[T.perf.busy, pct(disk[0])], [T.perf.read, speed(disk[1])], [T.perf.write, speed(disk[2])], [T.perf.size, bytes(d.disk.size)]]
    : [[T.perf.recv, bits(net[0])], [T.perf.sent, bits(net[1])], [T.perf.link, bits(d.net.speed / 8)], [T.perf.kind, d.net.wifi ? T.perf.wifi : T.perf.wire]];
  for (const [k, text] of stats) {
    if (!sheet.stats.has(k)) { const dd = h('dd'); sheet.stats.set(k, dd); sheet.dl.append(h('div', null, h('dt', null, k), dd)); }
    setText(sheet.stats.get(k), text);
  }
}

function buildSheet(d, m) {
  sheet.draw = [];
  const wide = d.disk?.model || d.net?.model || (d.id === 'cpu' ? m.cpu : bytes(m.memTotal));
  const nodes = [h('div', { class: 'name' }, h('h2', null, d.name), h('span', null, wide))];
  const block = (label, chart, draw, names) => {
    const top = h('span');
    nodes.push(h('div', { class: `caption ${d.tone}` }, h('span', null, label), names ? h('span', { class: 'legend' }, h('span', { class: 'key' }, names[0]), h('span', { class: 'key second' }, names[1])) : null, top),
      chart.el, h('div', { class: 'axis' }, h('span', null, T.perf.minute), h('span', null, T.perf.now)));
    sheet.draw.push(() => draw(chart, top));
  };
  const fixed = (val) => (c, top) => { c.draw(val, 100); setText(top, '100%'); };
  if (d.id === 'cpu') {
    const swap = h('button', { class: 'link', type: 'button', onclick: () => { eachCore = !eachCore; render(); $('view').querySelector('.sheet > .link')?.focus(); } }, eachCore ? T.perf.whole : T.perf.each);
    if (eachCore) {
      const box = h('div', { class: 'cores' });
      for (let i = 0; i < m.threads; i++) {
        const c = new Chart('cpu', T.perf.core(i), pct, true), v = h('span');
        box.append(h('figure', null, c.el, h('figcaption', null, h('span', null, T.perf.core(i)), v)));
        sheet.draw.push(() => { c.draw((p) => [p.cores?.[i]], 100); setText(v, pct(info.now?.cores?.[i] || 0)); });
      }
      nodes.push(h('div', { class: 'caption' }, `${T.perf.cpuUse}, ${T.perf.minute}`), box, swap);
    } else {
      block(T.perf.cpuUse, new Chart('cpu', T.perf.cpuUse, pct), fixed(d.val));
      nodes.push(swap);
    }
  } else if (d.id === 'mem') {
    block(T.perf.memUse, new Chart('mem', T.perf.memUse, (v) => `${bytes((v / 100) * info.machine.memTotal)} (${pct(v)})`), (c, top) => { c.draw(d.val, 100); setText(top, bytes(info.machine.memTotal)); });
  } else if (d.disk) {
    block(T.perf.busy, new Chart('disk', T.perf.busy, pct), fixed(d.val));
    const val = (x) => x.disks?.[d.i]?.slice(1) || [], names = [T.perf.read, T.perf.write], c = new Chart('disk', T.perf.speed, speed);
    c.el.classList.add('small');
    block(T.perf.speed, c, (ch, top) => { const max = peak(val, 102400); ch.draw(val, max, names); setText(top, speed(max)); }, names);
  } else {
    const names = [T.perf.recv, T.perf.sent];
    block(T.perf.netSpeed, new Chart('net', T.perf.netSpeed, bits), (c, top) => { const max = peak(d.val, 12500); c.draw(d.val, max, names); setText(top, bits(max)); }, names);
  }
  perf.main.replaceChildren(...nodes, sheet.dl);
}

// ---- Nhịp máy trên đầu cửa sổ ----

const VITALS = [
  { id: 'cpu', tone: 'cpu', max: 100, val: (x) => [x.cpu], show: (p) => pct(p.cpu || 0) },
  { id: 'mem', tone: 'mem', max: 100, val: (x) => [x.mem], show: (p) => pct(p.mem || 0) },
  { id: 'disk0', key: 'disk', tone: 'disk', max: 100, val: (x) => [Math.max(0, ...(x.disks || []).map((d) => d[0]))], show: (p) => pct(Math.max(0, ...(p.disks || []).map((d) => d[0]))) },
  { id: 'net0', key: 'net', tone: 'net', max: 0, val: (x) => [(x.nets || []).reduce((t, n) => t + n[0] + n[1], 0)], show: (p) => bits((p.nets || []).reduce((t, n) => t + n[0] + n[1], 0)) },
];
function renderVitals() {
  const box = $('vitals');
  if (!box.firstChild) {
    for (const v of VITALS) {
      v.chart = new Chart(v.tone, T.vital[v.key || v.id], String, true); v.chart.el.className = `mini ${v.tone}`; v.text = h('b');
      box.append(h('button', { class: `vital ${v.tone}`, type: 'button', title: T.tabs.perf, onclick: () => { device = v.id; go('perf'); } }, v.chart.el, h('span', null, T.vital[v.key || v.id]), v.text));
    }
  }
  if (!info.now?.t) return;
  for (const v of VITALS) { v.chart.draw(v.val, v.max || peak(v.val, 125000)); setText(v.text, v.show(info.now)); }
}

// ---- Kiểm tra máy ----

let checkup = null, checkedAt = 0, seen = {}, checking = false;
async function loadCheck() {
  if (checking) return;
  checking = true;
  checkedAt = Date.now();
  const [found] = await Promise.all([
    call('/api/checkup').then((res) => (res.ok ? res.json() : null)).catch(() => null),
    load('safety'),
  ]);
  if (found) checkup = found;
  checking = false;
  if (tab === 'check') render();
}

// Mỗi nhóm dấu hiệu trong bảng "đã kiểm tra gì", kèm những chỗ không đọc được làm nó thiếu.
const PROBES = {
  names: { signs: ['fake', 'trick'] }, files: { signs: ['broken', 'temp'] }, inject: { signs: ['swapped', 'sideload'] }, miner: { signs: ['busy', 'dodge'] },
  relay: { signs: ['relay', 'proxy'] }, hooks: { signs: ['hijack', 'replaced', 'com', 'concealed', 'fetch', 'pasted'], blind: ['ifeo', 'tasks', 'tasklist', 'startup', 'services'] },
  driver: { signs: ['driver'], blind: ['drivers'] }, guard: { signs: ['weakened'], blind: ['exclusions', 'hosts'] },
};
let report = null;
function renderCheck() {
  report ||= h('div', { class: 'report' });
  const alarms = (lists.safety || []).filter((x) => x.risk.lv).sort((a, b) => b.risk.score - a.risk.score);
  const ready = checkup && lists.safety;
  // Con số đổi từng nhịp thì làm tròn trước khi so, để không dựng lại trang lúc người dùng sắp bấm.
  const shape = JSON.stringify([ready && checkup, alarms, blind.safety, unchecked, seen, asking, [...marked], store.get('tell.new')]);
  if (report.shape === shape) return report;
  report.shape = shape;
  if (!ready) { report.replaceChildren(h('p', { class: 'empty' }, T.check.first)); return report; }
  const top = report.parentNode?.scrollTop, focus = document.activeElement?.dataset?.key;
  const verdict = alarms.length ? T.check.alarm(alarms.length) : checkup.heavy.length ? T.check.busy(checkup.heavy.length) : T.check.calm;
  report.replaceChildren(...[
    h('header', { class: alarms.length ? 'verdict bad' : 'verdict' }, h('div', null, h('h2', null, verdict), h('p', null, checkup.span < 20 ? T.check.measuring : T.check.basis(checkup.span))),
      h('button', { class: 'cmd solid', type: 'button', 'data-key': 'again', onclick: loadCheck }, T.check.again)),
    checkup.news.length ? newsPart(checkup.news) : null,
    part(T.check.bad, unchecked ? T.check.stillChecking : T.check.seen(seen.procs || 0, seen.services || 0, seen.startup || 0, seen.tasks || 0), listOf(alarms.map(alarmRow)), probes(alarms), report.partial ? h('p', { class: 'fine' }, T.check.blind) : null),
    part(T.check.heavy, T.check.heavyNote, checkup.heavy.length ? listOf(checkup.heavy.map(heavyRow)) : h('p', { class: 'fine' }, checkup.span < 20 ? T.check.measuring : T.check.noHeavy)),
    sparePart(checkup.spare), gamePart(checkup.game), slowPart(checkup.slow), checkup.news.length ? null : newsPart([])].filter(Boolean));
  if (top) report.parentNode.scrollTop = top;
  if (focus) report.querySelector(`[data-key="${CSS.escape(focus)}"]`)?.focus();
  return report;
}
const part = (title, note, ...kids) => h('section', { class: 'part' }, h('h3', null, title), note ? h('p', { class: 'note' }, note) : null, ...kids);
const listOf = (items) => (items.length ? h('div', { class: 'findings' }, ...items) : null);
function probes(alarms) {
  report.partial = false;
  const hit = (keys) => alarms.filter((x) => x.risk.signs.some((s) => keys.includes(s.k))).length;
  return h('ul', { class: 'probes' }, ...Object.entries(PROBES).map(([k, p]) => {
    const n = hit(p.signs), missing = (p.blind || []).some((b) => blind.safety.includes(b));
    const state = n ? 'hit' : missing ? 'part' : unchecked ? 'wait' : 'ok';
    report.partial ||= state === 'part';
    return h('li', { class: state }, h('span', { class: 'mark', 'aria-hidden': 'true' }, { hit: '!', part: '?', wait: '…', ok: '✓' }[state]), h('span', null, T.check.probe[k]), h('b', null, n ? T.check.hits(n) : T.check.state[state]));
  }));
}
function finding(key, path, name, tag, text, facts, buttons) {
  const icon = makeIcon();
  setIcon(icon, path || '');
  return h('article', { class: 'finding' }, icon, h('div', { class: 'say' }, h('p', null, h('b', null, name), tag ? h('span', { class: `tag ${tag[1]}` }, tag[0]) : null), h('p', null, text)),
    h('dl', null, ...facts.map(([k, v]) => h('div', null, h('dt', null, k), h('dd', null, v)))),
    h('div', { class: 'does' }, ...buttons.map(([text, go, main]) => h('button', { class: main ? 'cmd solid' : 'cmd', type: 'button', disabled: asking, 'data-key': `${key} ${text}`, onclick: go }, text))));
}
const groupLine = (root) => { const items = [...rows.values()].filter((r) => r.root === root), first = items.length && faceOf(items, root); return first ? { items, first, name: nameOf(first) } : null; };
const seeGroup = (root) => { filter.procs = 'all'; go('procs'); jump('procs', root); };
function alarmRow(x) {
  const name = x.kind === 'proc' ? titleOf(rows.get(x.where) || x) : x.kind === 'run' ? x.value : x.kind === 'tasks' || x.kind === 'task' ? base(x.name) : x.name;
  return finding(x.risk.key + x.where, x.path, name, [T.level[x.risk.lv], x.risk.lv], x.risk.signs.map((s) => T.sign[s.k][0]).join('. '), [[T.hw.f.kind, T.kind[x.kind]], [T.col.score, String(x.risk.score)]],
    [[T.check.see, () => { go('safety'); jump('safety', x.risk.key + x.kind + x.where); }, true]]);
}
function heavyRow(x) {
  const l = groupLine(x.root);
  if (!l) return null;
  const show = { cpu: ['CPU', pct(x.cpu)], gpu: ['GPU', pct(x.gpu)], mem: ['RAM', bytes(x.mem)], io: [T.col.io, speed(x.io)], net: [T.col.net, bits(x.net)] };
  const why = x.why.includes('mem') ? x.why : [...x.why, 'mem'];
  const users = x.users ? vmNames(x.users) : '';
  const buttons = users ? [[T.check.seeUser(users), () => seeGroup(x.users[0])]] : [[T.check.seeGroup, () => seeGroup(x.root)]];
  if (!lockedLine(l) && (x.say === 'yours' || x.say === 'idle' || x.say === 'unknown')) buttons.push([T.stop, () => send('stop', l), x.say === 'idle' || x.say === 'unknown']);
  if (x.say === 'wsl') return finding(x.root, users ? groupLine(x.users[0]).first.path : '', T.check.vmName(users), null, T.check.vmText(users, checkup.linux), why.map((k) => show[k]), [...buttons, [T.wsl, () => stopWSL(l), true]]);
  return finding(x.root, l.first.path, l.name, null, `${aboutOf(l.first) ? `${aboutOf(l.first)}. ` : ''}${T.check.say[x.say]}`, why.map((k) => show[k]), buttons);
}
function spareRow(x) {
  const lose = x.why === 'optional' ? LOSE[low(x.id).replace(/_[0-9a-f]+$/, '')] : '', key = x.kind + x.id;
  const text = [lose || T.check.why[x.kind === 'startup' ? 'startup' : x.why], x.open ? T.check.open : '', x.shared ? T.check.shared(x.shared) : ''].filter(Boolean).join(' ');
  const item = { name: x.name, items: [], data: { id: x.id, name: x.id, state: 'running' } }, l = x.root && groupLine(x.root), buttons = [];
  if (x.kind === 'startup') buttons.push([T.check.noAuto, () => change('disable', 'startup', 'off', item), true]);
  else if (x.start !== 'manual') buttons.push([T.check.manual, () => change('mode', 'mode', 'manual', item), true]);
  if (x.kind === 'svc') buttons.push([T.check.stopNow, () => change('halt', 'run', 'stopped', item), x.start === 'manual']);
  else if (l && !lockedLine(l)) buttons.push([T.check.stopNow, () => send('stop', l)]);
  const facts = [[T.hw.f.kind, T.kind[x.kind]]];
  if (x.mem) facts.push(['RAM', bytes(x.mem)], ['CPU', pct(x.cpu)]);
  return finding(key, x.path, x.name, null, text, facts, buttons);
}

// ---- Vẽ và nhận dữ liệu ----

function render() {
  if (document.hidden) return;
  const view = $('view');
  const el = tab === 'perf' ? renderPerf() : tab === 'check' ? renderCheck() : tab === 'sweep' ? renderSweep() : grid().el;
  grid()?.fit(view.clientWidth);
  if (view.firstElementChild !== el) view.replaceChildren(el);
  if (grid()) {
    const loaded = isProc() ? rows.size > 0 : lists[tab];
    const spotless = tab === 'safety' && loaded && !loaded.length;
    grid().paint(lineOf[tab](), !loaded ? T.empty.loading : spotless ? (unchecked ? T.checking : T.clean) : T.empty.none);
    if (tab === 'safety' || tab === 'hardware') {
      setText(blindNote, blind[tab].length ? T.blindNote([...new Set(blind[tab])].map((k) => T.blind[k]).join(', ')) : '');
      if (blindNote.parentNode !== grid().el) grid().el.append(blindNote);
    }
    const l = picked();
    if (l && isProc()) askMore(l.first.id);
  }
  $('search').disabled = !grid();
  $('views').hidden = tab !== 'procs';
  renderVitals();
  renderCommands();
  renderDetail();
}

const blindNote = h('p', { class: 'blind' });
const loading = {};
// load trả về lượt đọc đang chạy nếu có, để bên gọi luôn chờ được tới lúc danh sách đã về.
const load = (name) => (loading[name] ||= fetchList(name));
async function fetchList(name) {
  try {
    const res = await call(`/api/${name}`);
    if (res.ok) {
      const got = await res.json();
      if (name in blind) { lists[name] = got.items; blind[name] = got.blind; if (name === 'safety') { unchecked = got.pending; seen = got.seen; } } else lists[name] = got;
    }
    else if (tab === name) toast(await why(res));
  } catch { /* mất kết nối đã có thông báo riêng */ }
  loading[name] = null;
  if (tab === name) render();
}
let loadedAt = 0;
function refresh() {
  if (tab === 'check' && !document.hidden && Date.now() - checkedAt > (unchecked ? 4000 : 15000)) loadCheck();
  // danh sách ít đổi nên đọc thưa, trừ khi còn file đang kiểm tra chữ ký
  if (!(tab in lists) || document.hidden) return;
  const busy = tab === 'safety' ? unchecked : lists[tab]?.some((x) => x.cat === 'pending');
  const wait = busy ? 3000 : tab === 'tasks' || tab === 'safety' ? 30000 : 10000;
  if (lists[tab] && Date.now() - loadedAt < wait) return;
  loadedAt = Date.now();
  load(tab);
}

function go(name) {
  if (name !== tab) grid()?.rest();
  tab = name;
  closeMenu();
  more = null; panel = null; loadedAt = 0; checkedAt = 0;
  store.set('tab', name);
  renderRisk();
  setText($('title'), T.tabs[name]);
  for (const b of $('tabs').querySelectorAll('button')) setAttr(b, 'aria-current', b.dataset.tab === name ? 'page' : null);
  $('view').scrollTop = 0; // trước khi vẽ, vì bảng chỉ dựng phần đang nhìn thấy
  render();
  refresh();
}

function onState(f) {
  if (f.full) {
    rows.clear();
    hist = f.hist || [];
    $('demo').hidden = !f.demo;
  } else if (f.now?.t && f.now.t !== hist.at(-1)?.t) {
    // Vừa cắm hay rút thiết bị thì điểm cũ chỉ vào thiết bị khác.
    const was = info.machine, is = f.machine;
    if (was && (was.disks.length !== is.disks.length || was.nets.length !== is.nets.length)) hist = [];
    hist.push(f.now);
    if (hist.length > 90) hist.shift();
  }
  for (const r of f.rows || []) rows.set(r.id, r);
  for (const id of f.gone || []) rows.delete(id);
  info = f;
  if (f.go in T.tabs) go(f.go);
  renderRemote();
  renderRisk();
  render();
}

// Dùng fetch thay cho EventSource vì EventSource không gửi kèm header được.
async function listen() {
  const res = await call('/api/stream');
  if (res.status === 401) return 'session';
  if (!res.ok) throw new Error(res.status);
  notice('');
  const reader = res.body.pipeThrough(new TextDecoderStream()).getReader();
  let rest = '';
  for (;;) {
    const { value, done } = await reader.read();
    if (done) return 'closed';
    const parts = (rest + value).split('\n\n');
    rest = parts.pop();
    for (const p of parts) if (p.startsWith('data: ')) onState(JSON.parse(p.slice(6)));
  }
}

async function connect() {
  for (let tries = 0; tries < 5; tries++) {
    try {
      const end = await listen();
      if (end === 'session') { notice(T.noSession); return; }
      tries = -1; // đã từng kết nối được thì đếm lại từ đầu
    } catch { /* S-ware chưa trả lời, thử lại bên dưới */ }
    notice(T.lost);
    await new Promise((ok) => setTimeout(ok, 1500));
  }
  notice(T.ended);
}

function setTheme(t) {
  document.documentElement.dataset.theme = t;
  // Nút ghi thứ đang dùng, giống mọi cài đặt khác; bấm vào thì được gì nằm ở lời nhắc khi rê chuột.
  $('theme').replaceChildren(glyph('theme'), h('span', null, T.nowTheme[t]));
  $('theme').title = T.toTheme[t === 'dark' ? 'light' : 'dark'];
}
function setFold(on) {
  document.body.classList.toggle('folded', on);
  setAttr($('fold'), 'aria-expanded', String(!on));
}

function start() {
  takePage();
  setTheme(document.documentElement.dataset.theme);
  $('theme').addEventListener('click', () => {
    const t = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
    store.set('theme', t);
    setTheme(t);
  });
  $('lang').append(glyph('lang'), h('span', null, T.nowLang));
  $('lang').title = T.toOther;
  $('lang').addEventListener('click', async () => { if (await store.set('lang', otherLang)) location.reload(); });
  $('fold').append(glyph('fold')); $('fold').setAttribute('aria-label', T.fold);
  $('fold').title = T.fold;
  setFold(store.get('fold') === '1');
  $('fold').addEventListener('click', () => {
    const on = !document.body.classList.contains('folded');
    store.set('fold', on ? '1' : '0');
    setFold(on);
  });
  for (const group of NAV) {
    $('tabs').append(h('div', { class: 'nav-group' }, ...group.map((k) => h('button', { class: 'nav-item', type: 'button', 'data-tab': k, title: T.tabs[k], onclick: () => go(k) }, glyph(k), h('span', null, T.tabs[k])))));
  }
  byTime = store.get('group') === 'time';
  $('views').setAttribute('aria-label', T.groupBy);
  for (const k of ['app', 'time']) {
    $('views').append(h('button', { type: 'button', 'aria-pressed': String(byTime === (k === 'time')), title: T.viewTip[k], onclick: (e) => {
      byTime = k === 'time';
      store.set('group', k);
      for (const b of $('views').children) setAttr(b, 'aria-pressed', String(b === e.currentTarget));
      grids.procs.hover = false;
      render();
      $('view').scrollTop = 0;
    } }, T.views[k]));
  }
  $('demo').textContent = T.demo;
  $('search').placeholder = T.search;
  $('search').setAttribute('aria-label', T.search);
  $('search').addEventListener('input', (e) => { query = e.target.value.trim().toLowerCase(); render(); });
  document.addEventListener('pointerdown', (e) => { if (!$('menu').contains(e.target)) closeMenu(); });
  $('view').addEventListener('scroll', () => { closeMenu(); grid()?.draw(); });
  addEventListener('blur', closeMenu);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') closeMenu();
    if (e.key === 'f' && e.ctrlKey && grid()) { e.preventDefault(); $('search').focus(); }
    if ($('menu').hidden || !['ArrowDown', 'ArrowUp'].includes(e.key)) return;
    e.preventDefault();
    const list = [...$('menu').querySelectorAll('button:not(:disabled)')], at = list.indexOf(document.activeElement);
    list[(at + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length]?.focus();
  });
  document.addEventListener('visibilitychange', () => { render(); refresh(); });
  new ResizeObserver(() => { grid()?.fit($('view').clientWidth); grid()?.draw(); }).observe($('view'));
  setInterval(refresh, 1500);
  const saved = store.get('tab');
  go(saved in T.tabs ? saved : 'procs');
  connect();
}

document.addEventListener('DOMContentLoaded', start);
