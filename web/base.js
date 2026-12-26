'use strict';

// Phần mà giao diện chính và bộ cài dùng chung.

// Máy chủ gắn sẵn lựa chọn đã lưu vào trang. Đọc trước khi trang vẽ, để người dùng nền tối không bị chớp trắng.
const prefs = JSON.parse(document.documentElement.dataset.prefs || '{}');
const store = {
  get: (k) => prefs[k] ?? null,
  async set(k, v) {
    if (prefs[k] === v) return true;
    prefs[k] = v;
    try {
      const res = await post('/api/prefs', { key: k, value: v });
      if (!res.ok) toast(await why(res));
      return res.ok;
    } catch { return false; /* mất kết nối đã có thông báo riêng */ }
  },
};
document.documentElement.dataset.theme =
  store.get('theme') || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');

// Có mặt chrome.webview nghĩa là trang nằm trong cửa sổ riêng của S-ware, nơi phần đầu trang thay cho thanh tiêu đề.
if (window.chrome?.webview) document.documentElement.dataset.shell = '';
// Thả một file vào cửa sổ thì trình duyệt sẽ rời trang để mở file đó.
for (const type of ['dragover', 'drop']) addEventListener(type, (e) => e.preventDefault());

const otherLang = LOCALE.startsWith('vi') ? 'en' : 'vi';
const $ = (id) => document.getElementById(id);

// h dựng phần tử. Tên và đường dẫn do chương trình lạ tự đặt, nên chữ luôn đi vào bằng
// nút văn bản, không bao giờ được hiểu là HTML.
function h(tag, props, ...kids) { return fill(document.createElement(tag), props, kids); }
function svg(tag, props, ...kids) { return fill(document.createElementNS('http://www.w3.org/2000/svg', tag), props, kids); }
function fill(el, props, kids) {
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...kids.filter((x) => x !== null && x !== undefined));
  return el;
}
function setText(el, s) { if (el.textContent !== s) el.textContent = s; }
function setAttr(el, k, v) { if (v === null) el.removeAttribute(k); else if (el.getAttribute(k) !== v) el.setAttribute(k, v); }

function call(url, opt = {}) { return fetch(url, { cache: 'no-store', ...opt, headers: { 'X-S-Ware': page, ...opt.headers } }); }
function post(url, body) { return call(url, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }); }
async function why(res) { try { return T.errors[(await res.json()).error] || T.errors.failed; } catch { return T.errors.failed; } }

let toastTimer;
function toast(text, stay) {
  $('toast').textContent = text;
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  if (!stay) toastTimer = setTimeout(() => { $('toast').hidden = true; }, 6000);
}

// Mã trang chỉ nằm trong tab này. Xóa khỏi thanh địa chỉ để không lọt vào lịch sử duyệt web.
let page = '';
function takePage() {
  if (location.hash.length > 1) {
    page = location.hash.slice(1);
    try { sessionStorage.setItem('page', page); } catch { /* vẫn dùng được tới khi tải lại */ }
    history.replaceState(null, '', '/');
  } else {
    try { page = sessionStorage.getItem('page') || ''; } catch { page = ''; }
  }
}
