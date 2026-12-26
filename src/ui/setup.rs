//! Cửa sổ của bộ cài: một trang chọn nơi cài, một trang báo đã xong.

use super::d2d::*;
use super::shell::{self, TICK};
use super::theme::{DARK, LIGHT, Palette};
use super::window::{self, app_icon, centered, client, dark_apps, instance, invalidate, register, scale_of};
use crate::app::store::{PREFS, Prefs};
use crate::lang::{self, number, tr};
use crate::model::{Fail, InstallTarget};
use crate::win::ffi::*;
use crate::win::install::{check_target, has_desktop_link, install, installed_version, open_installed, pick_folder};
use crate::win::paths::data_dir;
use crate::win::sys::{os_fail, wide};
use crate::win::window::Icon;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};

const CLASS: &str = "SwareSetup";
const WAKE: u32 = 0x8010;
const W0: i32 = 700;
const H0: i32 = 500;
const EDGE: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Minimize,
    Close,
    Lang,
    Change,
    Desktop,
    Go,
    Open,
}

type Job = Box<dyn FnOnce(&mut Setup) + Send>;

struct Setup {
    c: Canvas,
    p: &'static Palette,
    prefs: Prefs,
    hwnd: H,
    logo: Option<Pixels>,
    old: String, // phiên bản đã cài
    target: InstallTarget,
    desktop: bool,
    busy: bool,
    working: bool, // đang cài, khác với đang mở hộp chọn thư mục
    done: bool,
    toast: String,
    hits: Vec<(Rect, Do)>,
    hover: Option<Do>,
    down: Option<Do>,
    focus: Option<Do>, // nút đang được chọn bằng bàn phím
    jobs: (Sender<Job>, Receiver<Job>),
}

#[derive(Default)]
struct Edit {
    hwnd: Cell<H>,
    font: Cell<H>,
    brush: Cell<H>,
    colors: Cell<(u32, u32)>,
    place: Cell<Option<RectI>>,
}

thread_local! {
    static SETUP: RefCell<Option<Box<Setup>>> = const { RefCell::new(None) };
    static EDIT: Edit = Edit::default();
}

fn with<R>(f: impl FnOnce(&mut Setup) -> R) -> Option<R> {
    SETUP.with(|s| s.try_borrow_mut().ok()?.as_mut().map(|s| f(s)))
}

/// Mở bộ cài và chờ tới khi người dùng đóng nó.
pub fn run() -> Result<(), Fail> {
    let dir = data_dir();
    // Bộ cài có thể bị đóng mà không cài gì, nên chỉ ghi lựa chọn khi S-ware đã có dữ liệu trên máy.
    let file = (!dir.is_empty() && std::fs::metadata(&dir).is_ok()).then(|| format!(r"{dir}\{PREFS}").into());
    let prefs = Prefs::open(file);
    let dark = match prefs.get("theme").as_str() {
        "dark" => true,
        "" => dark_apps(),
        _ => false,
    };
    let p = if dark { &DARK } else { &LIGHT };
    let gear = Gear::new()?;
    register(CLASS, proc, 8);
    let at = centered(W0, H0);
    unsafe {
        let h = CreateWindowExW(
            0,
            wide(CLASS).as_ptr(),
            wide(tr("setup.title")).as_ptr(),
            0x02CA0000,
            at.left,
            at.top,
            at.right - at.left,
            at.bottom - at.top,
            0,
            0,
            instance(),
            0,
        );
        if h == 0 {
            return Err(os_fail("CreateWindowEx"));
        }
        let k = scale_of(h);
        let gdi = |c: Color| c[..3].iter().rev().fold(0, |a, v| a << 8 | (v * 255.0).round() as u32);
        let field = p.raised;
        EDIT.with(|e| {
            e.hwnd.set(CreateWindowExW(0, wide("EDIT").as_ptr(), std::ptr::null(), 0x40000080, 0, 0, 10, 10, h, 1, instance(), 0));
            e.font.set(CreateFontW(-(14.0 * k).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr()));
            e.brush.set(CreateSolidBrush(gdi(field)));
            e.colors.set((gdi(p.ink), gdi(field)));
            SendMessageW(e.hwnd.get(), 0x30, e.font.get() as usize, 1);
            SendMessageW(e.hwnd.get(), 0xC5, 180, 0); // giới hạn độ dài
        });
        let on = dark as i32;
        DwmSetWindowAttribute(h, 20, (&raw const on).cast(), 4);
        let logo = shell::pixels(&Icon(app_icon((52.0 * k).round() as i32))).map(|(size, data)| Pixels { size, data: data.into() });
        let mut s = Box::new(Setup {
            c: Canvas::new(Rc::clone(&gear)),
            p,
            prefs,
            hwnd: h,
            logo,
            old: installed_version(),
            target: InstallTarget::default(),
            desktop: has_desktop_link(),
            busy: false,
            working: false,
            done: false,
            toast: String::new(),
            hits: vec![],
            hover: None,
            down: None,
            focus: Some(Do::Go),
            jobs: channel(),
        });
        s.take(check_target(""));
        SETUP.with(|n| *n.borrow_mut() = Some(s));
        SetWindowPos(h, 0, 0, 0, 0, 0, 0x20 | 0x1 | 0x2 | 0x4);
        ShowWindow(h, 1);
        SetForegroundWindow(h);
        let mut m = Msg::default();
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            // Tab và Enter phải dùng được cả khi con trỏ đang ở ô nhập.
            let key = m.id == 0x100 && (m.w == 9 || m.w == 13) && m.hwnd == EDIT.with(|e| e.hwnd.get());
            if key {
                proc(h, m.id, m.w, m.l);
            } else {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
    Ok(())
}

fn typed() -> String {
    let mut b = [0u16; 400];
    let n = unsafe { GetWindowTextW(EDIT.with(|e| e.hwnd.get()), b.as_mut_ptr(), 400) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}

impl Setup {
    fn take(&mut self, t: InstallTarget) {
        unsafe { SetWindowTextW(EDIT.with(|e| e.hwnd.get()), wide(&t.dir).as_ptr()) };
        self.target = t;
        invalidate(self.hwnd);
    }

    /// Xét lại chữ trong ô nhập. Trả về đúng nếu nó vẫn như lần xét trước.
    fn settle(&mut self) -> bool {
        let text = typed();
        if text == self.target.dir {
            return true;
        }
        self.take(check_target(&text));
        false
    }

    fn again(&self) -> bool {
        self.old == crate::VERSION
    }

    fn able(&self, d: Do) -> bool {
        match d {
            Do::Minimize | Do::Close => true,
            Do::Go => !self.busy && self.target.problem.is_empty(),
            _ => !self.busy,
        }
    }

    /// Làm một việc có thể lâu ở luồng khác, rồi nhận kết quả ở luồng này.
    fn work<T: Send + 'static>(&mut self, job: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut Setup, T) + Send + 'static) {
        self.busy = true;
        self.toast.clear();
        let (to, h) = (self.jobs.0.clone(), self.hwnd);
        std::thread::spawn(move || {
            let v = job();
            _ = to.send(Box::new(move |s| {
                (s.busy, s.working) = (false, false);
                then(s, v);
            }));
            window::wake(h);
        });
    }

    fn fail(&mut self, e: Fail) {
        self.toast = match e {
            Fail::Cancelled => String::new(),
            Fail::Declined => tr("say.declined").into(),
            Fail::Os(..) => tr("say.installFailed").into(),
            e => tr(&format!("errors.{}", e.code())).into(),
        };
    }

    fn act(&mut self, d: Do) {
        if !self.able(d) {
            return;
        }
        match d {
            Do::Minimize => _ = unsafe { ShowWindow(self.hwnd, 6) },
            Do::Close => _ = unsafe { PostMessageW(self.hwnd, 0x10, 0, 0) },
            Do::Lang => {
                let code = if lang::vietnamese() { "en" } else { "vi" };
                lang::set(code);
                self.prefs.set("lang", code);
                unsafe { SetWindowTextW(self.hwnd, wide(tr("setup.title")).as_ptr()) };
            }
            Do::Desktop => self.desktop = !self.desktop,
            Do::Change => {
                let from = self.target.dir.clone();
                self.work(
                    move || pick_folder(tr("say.pickFolder"), &from).map(|d| d.map(|d| check_target(&d))),
                    |s, r| match r {
                        Ok(Some(t)) => s.take(t),
                        Ok(None) => {}
                        Err(e) => s.fail(e),
                    },
                );
            }
            Do::Go => {
                // Người dùng vừa sửa ô nhập thì phải thấy đúng nơi sẽ cài trước đã.
                if !self.settle() {
                    return;
                }
                self.working = true;
                let (dir, desktop, old) = (self.target.dir.clone(), self.desktop, self.old.clone());
                let ask = if old.is_empty() { tf!("say.installAsk", crate::VERSION, dir) } else { tf!("say.updateAsk", old, crate::VERSION, dir) };
                self.work(
                    move || if window::ask(tr("say.setup"), &ask) { install(&dir, desktop) } else { Err(Fail::Cancelled) },
                    |s, r| match r {
                        Ok(()) => (s.done, s.focus) = (true, Some(Do::Open)),
                        Err(e) => s.fail(e),
                    },
                );
                self.working = true;
            }
            Do::Open => match open_installed() {
                Ok(()) => _ = unsafe { PostMessageW(self.hwnd, 0x10, 0, 0) },
                Err(e) => self.fail(e),
            },
        }
        invalidate(self.hwnd);
    }

    fn button(&mut self, text: &str, r: Rect, solid: bool, d: Do) {
        let (p, on) = (self.p, self.able(d));
        let hot = on && self.hover == Some(d);
        let fade = if on { 1.0 } else { 0.45 };
        let ink = if solid {
            self.c.round(r, 5.0, alpha(if hot { mix(p.accent, p.ink, 0.87) } else { p.accent }, fade));
            p.on_accent
        } else {
            self.c.round(r, 5.0, if hot { p.hover } else { p.raised });
            self.c.frame(r, 5.0, 1.0, p.line);
            alpha(p.ink, fade)
        };
        self.c.text(text, r, if solid { Font::Bold } else { Font::Body }, ink, Align::Center);
        self.hits.push((r, d));
    }

    fn paint(&mut self) {
        let k = scale_of(self.hwnd);
        let size = client(self.hwnd);
        let (w, h) = (size[0] as f32 / k, size[1] as f32 / k);
        let p = self.p;
        if !self.c.begin(self.hwnd, size, k, p.surface) {
            return;
        }
        self.hits.clear();
        self.caption(w);
        let (x, right) = (EDGE, w - EDGE);
        if let Some(l) = self.logo.clone() {
            self.c.image(&l, rect(x, 52.0, 52.0, 52.0));
        }
        let (update, again) = (!self.old.is_empty(), self.again());
        let title = tr(if self.done {
            "setup.done"
        } else if !update {
            "setup.install"
        } else if again {
            "setup.again"
        } else {
            "setup.update"
        });
        self.c.text(title, rect(x + 68.0, 50.0, right - x - 68.0, 34.0), Font::Sheet, p.ink, Align::Left);
        let version = if update && !again && !self.done { tf!("setup.from", self.old, crate::VERSION) } else { tf!("setup.version", crate::VERSION) };
        self.c.text(&version, rect(x + 68.0, 82.0, 300.0, 22.0), Font::Body, p.muted, Align::Left);
        let tongue = tr("nowLang");
        let wide_lang = self.c.gear.width(tongue, Font::Body);
        let r = rect(right - wide_lang - 14.0, 79.0, wide_lang + 28.0, 28.0);
        if self.hover == Some(Do::Lang) {
            self.c.round(r, 5.0, p.hover);
        }
        self.c.text(tongue, r, Font::Body, p.muted, Align::Center);
        self.hits.push((r, Do::Lang));

        let foot = h - 60.0;
        let place = if self.done {
            self.c.para(tr("setup.placed"), x, 140.0, right - x, Font::Body, p.ink);
            let tall = self.c.para(&self.target.dir, x, 166.0, right - x, Font::Bold, p.ink);
            self.c.para(tr("setup.remove"), x, 176.0 + tall, right - x, Font::Body, p.muted);
            let text = tr("setup.open");
            let bw = (self.c.gear.width(text, Font::Bold) + 36.0).max(116.0);
            self.button(text, rect(right - bw, foot, bw, 36.0), true, Do::Open);
            None
        } else {
            Some(self.form(x, right, foot))
        };
        if !self.toast.is_empty() {
            let tall = self.c.gear.height(&self.toast, Font::Body, right - x - 28.0) + 20.0;
            self.c.round(rect(x, foot - tall - 14.0, right - x, tall), 6.0, p.ink);
            self.c.para(&self.toast, x + 14.0, foot - tall - 4.0, right - x - 28.0, Font::Body, p.surface);
        }
        if let Some((r, _)) = self.focus.and_then(|f| self.hits.iter().find(|h| h.1 == f)) {
            self.c.frame(r.inset(-3.0, -3.0), 7.0, 2.0, p.accent);
        }
        self.c.end();
        self.place_edit(place, k);
    }

    /// Trang chọn nơi cài. Trả về chỗ đặt ô nhập.
    fn form(&mut self, x: f32, right: f32, foot: f32) -> Rect {
        let p = self.p;
        self.c.text(tr("setup.where"), rect(x, 140.0, 300.0, 22.0), Font::Bold, p.ink, Align::Left);
        let change = tr("setup.change");
        let bw = self.c.gear.width(change, Font::Body) + 36.0;
        let field = rect(x, 168.0, right - x - bw - 8.0, 36.0);
        let bad = self.target.problem;
        self.c.round(field, 5.0, p.raised);
        self.c.frame(field, 5.0, 1.0, if bad.is_empty() { p.muted } else { p.danger });
        self.button(change, rect(right - bw, 168.0, bw, 36.0), false, Do::Change);
        let mut y = 214.0;
        if !bad.is_empty() {
            y += self.c.para(tr(&format!("setup.problem.{bad}")), x, y, right - x, Font::Body, p.danger) + 10.0;
        } else {
            let gb = self.target.free as f64 / (1u64 << 30) as f64;
            let free = number(gb, usize::from(gb < 16.0)) + " GB";
            y += self.c.para(&tf!("setup.space", free), x, y, right - x, Font::Body, p.muted) + 10.0;
            if self.target.weak {
                let text = tr("setup.weak");
                let tall = self.c.gear.height(text, Font::Body, right - x - 28.0) + 20.0;
                self.c.round(rect(x, y, right - x, tall), 5.0, p.warn_bg);
                self.c.para(text, x + 14.0, y + 10.0, right - x - 28.0, Font::Body, p.warn);
                y += tall + 10.0;
            }
        }
        let text = tr("setup.desktop");
        let r = rect(x, y + 4.0, self.c.gear.width(text, Font::Body) + 34.0, 26.0);
        let mark = rect(x, r.y + 4.5, 17.0, 17.0);
        let fade = if self.busy { 0.45 } else { 1.0 };
        if self.desktop {
            self.c.round(mark, 4.0, alpha(p.accent, fade));
            self.c.glyph(TICK, mark.x + 2.5, mark.y + 2.5, 12.0, p.on_accent);
        } else {
            self.c.frame(mark, 4.0, if self.hover == Some(Do::Desktop) { 2.0 } else { 1.25 }, alpha(p.muted, fade));
        }
        self.c.text(text, rect(x + 26.0, r.y, r.w, r.h), Font::Body, alpha(p.ink, fade), Align::Left);
        self.hits.push((r, Do::Desktop));

        self.c.text(tr("setup.asks"), rect(x, foot, right - x - 150.0, 36.0), Font::Body, p.muted, Align::Left);
        let go = tr(if self.working {
            "setup.working"
        } else if self.old.is_empty() || self.again() {
            "setup.go"
        } else {
            "setup.goUpdate"
        });
        let bw = (self.c.gear.width(go, Font::Bold) + 36.0).max(116.0);
        self.button(go, rect(right - bw, foot, bw, 36.0), true, Do::Go);
        rect(field.x + 11.0, field.y + 8.0, field.w - 22.0, 20.0)
    }

    fn caption(&mut self, w: f32) {
        let p = self.p;
        for (i, d) in [Do::Minimize, Do::Close].into_iter().enumerate() {
            let r = rect(w - (2 - i) as f32 * 46.0, 0.0, 46.0, 32.0);
            let mut ink = p.ink;
            if self.hover == Some(d) {
                self.c.fill(r, if d == Do::Close { rgb(0xc42b1c) } else { p.veil });
                if d == Do::Close {
                    ink = rgb(0xffffff);
                }
            }
            let (x, y) = (r.x + 23.0, 16.0);
            if d == Do::Close {
                self.c.line(pt(x - 4.5, y - 4.5), pt(x + 4.5, y + 4.5), 1.0, ink);
                self.c.line(pt(x + 4.5, y - 4.5), pt(x - 4.5, y + 4.5), 1.0, ink);
            } else {
                self.c.hline(x - 5.0, y, 10.0, ink);
            }
            self.hits.push((r, d));
        }
    }

    fn place_edit(&self, r: Option<Rect>, k: f32) {
        let px = |v: f32| (v * k).round() as i32;
        let want = r.map(|r| RectI { left: px(r.x), top: px(r.y), right: px(r.right()), bottom: px(r.bottom()) });
        EDIT.with(|e| unsafe {
            EnableWindow(e.hwnd.get(), !self.busy as i32);
            if e.place.replace(want) != want {
                match want {
                    Some(a) => _ = SetWindowPos(e.hwnd.get(), 0, a.left, a.top, a.right - a.left, a.bottom - a.top, 0x4 | 0x10 | 0x40),
                    None => _ = ShowWindow(e.hwnd.get(), 0),
                }
            }
        });
    }

    fn at(&self, p: Pt) -> Option<Do> {
        self.hits.iter().find(|h| h.0.has(p)).map(|h| h.1)
    }

    /// Tab đi qua ô nhập rồi tới từng nút.
    fn tab(&mut self, back: bool) {
        let mut stops: Vec<Option<Do>> = self.hits.iter().map(|h| h.1).filter(|d| !matches!(d, Do::Minimize | Do::Close) && self.able(*d)).map(Some).collect();
        if !self.done {
            stops.insert(1.min(stops.len()), None); // ô nhập
        }
        let n = stops.len();
        let now = stops.iter().position(|s| *s == self.focus).unwrap_or(0);
        self.focus = stops[(now + if back { n - 1 } else { 1 }) % n];
        invalidate(self.hwnd);
    }
}

unsafe extern "system" fn proc(h: H, id: u32, w: usize, l: isize) -> isize {
    let local = |screen: bool| {
        let mut p = PointI { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
        if screen {
            unsafe { ScreenToClient(h, &mut p) };
        }
        let k = scale_of(h);
        pt(p.x as f32 / k, p.y as f32 / k)
    };
    unsafe {
        match id {
            0x83 if w != 0 => return window::no_title(h, id, w, l),
            0x84 => {
                let r = DefWindowProcW(h, id, w, l);
                let p = local(true);
                return if r == 1 && p.y < 48.0 && with(|s| s.at(p).is_none()).unwrap_or(false) { 2 } else { r };
            }
            0x0F => {
                let mut ps = Paint::default();
                BeginPaint(h, &mut ps);
                with(Setup::paint);
                EndPaint(h, &ps);
            }
            0x14 => return 1,
            0x200 => {
                let p = local(false);
                if with(|s| {
                    let now = s.at(p);
                    std::mem::replace(&mut s.hover, now) != now
                }) == Some(true)
                {
                    invalidate(h);
                }
                TrackMouseEvent(&mut TrackMouse { size: 24, flags: 2, hwnd: h, time: 0 });
            }
            0x2A3 => {
                with(|s| s.hover = None);
                invalidate(h);
            }
            0x201 | 0x203 => {
                SetFocus(h); // ô nhập mất con trỏ thì chữ trong đó được xét ngay
                SetCapture(h);
                with(|s| {
                    s.down = s.at(local(false));
                    s.focus = None;
                });
            }
            0x202 => {
                ReleaseCapture();
                with(|s| {
                    if let Some(d) = s.down.take().filter(|d| s.at(local(false)) == Some(*d)) {
                        s.act(d);
                    }
                });
            }
            0x100 => {
                let edit = EDIT.with(|e| e.hwnd.get());
                let typing = GetFocus() == edit;
                match w {
                    9 => {
                        let back = GetKeyState(16) < 0;
                        if let Some(next) = with(|s| {
                            if typing {
                                s.focus = None;
                            }
                            s.tab(back);
                            s.focus
                        }) {
                            SetFocus(if next.is_none() { edit } else { h });
                        }
                    }
                    13 if typing => _ = with(|s| s.act(Do::Go)),
                    13 | 32 => {
                        _ = with(|s| {
                            if let Some(d) = s.focus {
                                s.act(d)
                            }
                        })
                    }
                    27 => _ = PostMessageW(h, 0x10, 0, 0),
                    _ => {}
                }
            }
            0x111 if w >> 16 == 0x200 => _ = with(|s| s.settle()), // EN_KILLFOCUS
            0x133 | 0x138 => {
                return EDIT.with(|e| {
                    let (ink, back) = e.colors.get();
                    SetTextColor(w as H, ink);
                    SetBkColor(w as H, back);
                    e.brush.get()
                });
            }
            0x2E0 => {
                let r = *(l as *const RectI);
                EDIT.with(|e| {
                    let f = CreateFontW(-(14.0 * scale_of(h)).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
                    SendMessageW(e.hwnd.get(), 0x30, f as usize, 1);
                    DeleteObject(e.font.replace(f));
                    e.place.set(None);
                });
                SetWindowPos(h, 0, r.left, r.top, r.right - r.left, r.bottom - r.top, 0x4 | 0x10);
            }
            WAKE => {
                with(|s| {
                    while let Ok(job) = s.jobs.1.try_recv() {
                        job(s);
                    }
                });
                invalidate(h);
            }
            // Đang cài thì chờ cho xong, không bỏ ngang giữa chừng.
            0x10 => {
                if with(|s| s.busy) != Some(true) {
                    DestroyWindow(h);
                }
            }
            0x02 => {
                drop(SETUP.with(|s| s.borrow_mut().take()));
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(h, id, w, l),
        }
    }
    0
}
