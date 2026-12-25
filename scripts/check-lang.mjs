// So web/vi.js với web/en.js: cùng khóa, cùng kiểu, cùng số tham số, và bản tiếng Anh không lẫn tiếng Việt.
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const load = (code) => vm.runInNewContext(`${readFileSync(new URL(`../web/${code}.js`, import.meta.url), 'utf8')};({ LOCALE, T, ABOUT, LOSE })`);
const vi = load('vi'), en = load('en'), wrong = [];
const letters = /[ăđơưĂĐƠƯ\u1EA0-\u1EF9]/;

function walk(a, b, at) {
  if (typeof a !== typeof b) return wrong.push(`${at}: ${typeof a} so với ${typeof b}`);
  if (typeof a === 'function') {
    if (a.length !== b.length) wrong.push(`${at}: khác số tham số`);
    if (letters.test(b.toString())) wrong.push(`${at}: còn tiếng Việt`);
  } else if (typeof a === 'string') {
    if (!b) wrong.push(`${at}: trống`);
    if (letters.test(b) && at !== '.T.otherLang') wrong.push(`${at}: còn tiếng Việt`);
  } else {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) {
      if (!(k in a)) wrong.push(`${at}.${k}: thiếu ở vi.js`);
      else if (!(k in b)) wrong.push(`${at}.${k}: thiếu ở en.js`);
      else walk(a[k], b[k], `${at}.${k}`);
    }
  }
}
walk(vi, en, '');
if (wrong.length) { console.error(wrong.join('\n')); process.exit(1); }
console.log('Hai bản ngôn ngữ khớp nhau.');
