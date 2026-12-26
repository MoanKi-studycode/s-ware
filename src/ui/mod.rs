//! Giao diện của S-ware, tự vẽ bằng Win32 và Direct2D.
//!
//! Mỗi lần vẽ là vẽ lại cả cửa sổ từ số liệu hiện có, và ghi lại những vùng bấm được (`Hit`). Chuột và bàn phím chỉ tra trong
//! danh sách vùng bấm đó. Không có cây phần tử nào phải giữ trong RAM hay phải cập nhật từng phần.

pub mod check;
pub mod d2d;
pub mod fmt;
pub mod grid;
pub mod lines;
pub mod pane;
pub mod perf;
pub mod setup;
pub mod shell;
pub mod space;
pub mod svc;
pub mod sweep;
pub mod theme;
pub mod tray;
pub mod window;

use crate::app::App;
use crate::app::history::Entry;
use crate::app::lists::{Report, Safety};
use crate::lang::{self, tr};
use crate::model::*;
use crate::win::ffi::H;
use d2d::*;
use grid::Grid;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use theme::{DARK, LIGHT, Palette};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tab {
    Check,
    Sweep,
    Space,
    Procs,
    Perf,
    Boot,
    Services,
    Tasks,
    Safety,
    Hardware,
    Details,
    History,
}
use Tab::*;

pub const TABS: [Tab; 12] = [Check, Sweep, Space, Procs, Perf, Boot, Services, Tasks, Safety, Hardware, Details, History];
/// Thanh bên chia bốn cụm: xem máy, mở tắt, an toàn, tra cứu.
const NAV: [&[Tab]; 4] = [&[Check, Sweep, Space, Procs, Perf], &[Boot, Services, Tasks], &[Safety, Hardware], &[Details, History]];

impl Tab {
    pub fn key(self) -> &'static str {
        ["check", "sweep", "space", "procs", "perf", "startup", "services", "tasks", "safety", "hardware", "details", "history"][self as usize]
    }
    pub fn from(key: &str) -> Option<Tab> {
        TABS.into_iter().find(|t| t.key() == key)
    }
    pub fn name(self) -> &'static str {
        tr(&format!("tabs.{}", self.key()))
    }
    /// Có bảng danh sách không. Kiểm tra máy, Quét và dọn, Dung lượng, Hiệu năng là các trang riêng.
    pub fn listed(self) -> bool {
        !matches!(self, Check | Sweep | Space | Perf)
    }
    pub fn procs(self) -> bool {
        matches!(self, Procs | Details)
    }
}

pub type Go = Rc<dyn Fn(&mut Ui)>;

/// Một vùng bấm được trong khung hình vừa vẽ.
pub struct Hit {
    r: Rect,
    key: u64,
    go: Option<Go>,
    alt: Option<Go>, // bấm chuột phải
    twice: Option<Go>,
    tip: String,
    stop: bool, // phím Tab có dừng ở đây không
    hand: bool,
    pub name: String, // cho trình đọc màn hình
}

/// Trạng thái của vùng bấm, để vẽ nền.
#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub hot: bool,
    pub held: bool,
}

/// Một vùng cuộn được.
#[derive(Clone, Copy, Default)]
struct Area {
    r: Rect,
    y: f32,
    tall: f32, // bề cao nội dung ở lần vẽ trước
}
pub const VIEW: usize = 0;
pub const PANE: usize = 1;
pub const SIDE: usize = 2;
pub const NAVS: usize = 3;

pub struct MenuItem {
    pub text: String,
    pub on: bool,
    pub ticked: Option<bool>,
    pub go: Go,
}
struct Menu {
    at: Pt,
    items: Vec<MenuItem>,
    hot: usize,
}

type Job = Box<dyn FnOnce(&mut Ui) + Send>;

/// Các danh sách đọc theo yêu cầu. None là chưa đọc lần nào.
#[derive(Default)]
pub struct Lists {
    pub services: Option<Rc<Vec<Service>>>,
    pub startup: Option<Rc<Vec<Startup>>>,
    pub tasks: Option<Rc<Vec<Task>>>,
    pub safety: Option<Rc<Safety>>,
    pub hardware: Option<Rc<Health>>,
    pub history: Option<Rc<Vec<Entry>>>,
    pub report: Option<Rc<Report>>,
}

pub struct Ui {
    pub c: Canvas,
    pub p: &'static Palette,
    pub hwnd: H,
    pub app: Arc<App>,
    pub demo: bool,
    pub st: Arc<State>,
    pub lists: Lists,
    pub size: (f32, f32),

    hits: Vec<Hit>,
    clip: Rect,
    clips: Vec<Rect>,
    mouse: Pt,
    inside: bool, // chuột đang ở trong cửa sổ
    hover: u64,
    down: u64,
    focus: u64,
    ring: bool,     // đang dùng bàn phím nên vẽ khung quanh chỗ đang chọn
    since: Instant, // chuột đứng yên từ lúc nào, để hiện lời nhắc
    tipped: bool,
    areas: [Area; 4],
    drag: Option<(usize, f32)>,
    live: Vec<Rect>, // vùng phải vẽ lại mỗi khi chuột di chuyển, như biểu đồ
    menu: Option<Menu>,
    toast: Option<(String, Option<Instant>)>,

    pub tab: Tab,
    pub query: String,
    pub grids: HashMap<Tab, Grid>,
    pub filter: HashMap<Tab, &'static str>,
    pub by_time: bool,
    pub folded: bool,
    pub asking: bool,
    dirty: bool, // danh sách trong bảng phải tính lại
    loading: HashSet<Tab>,
    loaded_at: Instant,
    more: Option<(Id, Option<Rc<Detail>>, Instant)>,
    warned: HashSet<String>, // nhóm có mục lạ bên trong được mở sẵn một lần
    hidden_risk: String,
    hidden_remote: String,
    pub search: Rect, // chỗ của ô tìm kiếm trong lần vẽ này
    pub drag_zone: Rect,

    icons: HashMap<(Str, u32), Option<Pixels>>,
    icon_asks: Sender<(Str, u32)>,
    pub logo: Option<Pixels>,
    send: Sender<Job>,
    jobs: Receiver<Job>,

    pub perf: perf::Perf,
    pub check: check::Check,
    pub sweep: sweep::Sweep,
    pub room: space::Room,
}

pub fn hash(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish() | 1
}

impl Ui {
    pub fn new(gear: Rc<Gear>, app: Arc<App>, hwnd: H, demo: bool, dark: bool) -> Ui {
        let (send, jobs) = channel::<Job>();
        let (icon_asks, asks) = channel::<(Str, u32)>();
        let (tx, a) = (send.clone(), app.clone());
        // Đọc biểu tượng ở luồng nền, vì file có thể nằm trên ổ đang ngủ.
        std::thread::spawn(move || {
            for (path, size) in asks {
                let got = a.src.icon(&path, size as i32).and_then(|i| shell::pixels(&i));
                let job: Job = Box::new(move |ui| {
                    ui.icons.insert((path, size), got.map(|(size, data)| Pixels { size, data: data.into() }));
                    ui.redraw();
                });
                if tx.send(job).is_err() {
                    return;
                }
                window::wake(hwnd);
            }
        });
        let pref = |k: &str| app.prefs.get(k);
        let tab = Tab::from(&pref("tab")).unwrap_or(Check);
        let grids = TABS.into_iter().filter(|t| t.listed()).map(|t| (t, Grid::new(t, &pref(&format!("sort.{}", t.key()))))).collect();
        let theme = pref("theme");
        let mut ui = Ui {
            c: Canvas::new(gear),
            p: if theme == "dark" || theme.is_empty() && dark { &DARK } else { &LIGHT },
            hwnd,
            demo,
            st: app.state(),
            lists: Lists::default(),
            size: (0.0, 0.0),
            hits: vec![],
            clip: Rect::default(),
            clips: vec![],
            mouse: pt(-1.0, -1.0),
            inside: false,
            hover: 0,
            down: 0,
            focus: 0,
            ring: false,
            since: Instant::now(),
            tipped: false,
            areas: Default::default(),
            drag: None,
            live: vec![],
            menu: None,
            toast: None,
            tab,
            query: String::new(),
            grids,
            filter: HashMap::new(),
            by_time: pref("group") == "time",
            folded: pref("fold") == "1",
            asking: false,
            dirty: true,
            loading: HashSet::new(),
            loaded_at: Instant::now(),
            more: None,
            warned: HashSet::new(),
            hidden_risk: String::new(),
            hidden_remote: String::new(),
            search: Rect::default(),
            drag_zone: Rect::default(),
            icons: HashMap::new(),
            icon_asks,
            logo: None,
            send,
            jobs,
            perf: Default::default(),
            check: Default::default(),
            sweep: Default::default(),
            room: Default::default(),
            app,
        };
        ui.go(tab);
        ui
    }

    pub fn redraw(&self) {
        window::invalidate(self.hwnd);
    }

    // ---- Việc chạy nền ----

    /// Làm việc ở luồng khác rồi quay lại luồng giao diện với kết quả. Giao diện không bao giờ chờ Windows trả lời.
    pub fn work<T: Send + 'static>(&self, job: impl FnOnce(&App) -> T + Send + 'static, then: impl FnOnce(&mut Ui, T) + Send + 'static) {
        let (app, tx, hwnd) = (self.app.clone(), self.send.clone(), self.hwnd);
        std::thread::spawn(move || {
            let out = job(&app);
            _ = tx.send(Box::new(move |ui| then(ui, out)));
            window::wake(hwnd);
        });
    }

    /// Để việc nền tự báo tiến độ giữa chừng.
    pub fn line(&self) -> impl Fn(Job) + Send + 'static {
        let (tx, hwnd) = (self.send.clone(), self.hwnd);
        move |job| {
            _ = tx.send(job);
            window::wake(hwnd);
        }
    }

    pub fn finish(&mut self) {
        while let Ok(job) = self.jobs.try_recv() {
            job(self);
        }
    }

    pub fn on_state(&mut self) {
        self.st = self.app.state();
        self.dirty = true;
        self.redraw();
    }

    pub fn save(&mut self, key: &str, value: &str) {
        if !self.app.prefs.set(key, value) {
            self.say(tr("errors.unsaved"));
        }
    }

    pub fn say(&mut self, text: &str) {
        self.toast = Some((text.into(), Some(Instant::now() + Duration::from_secs(6))));
        self.redraw();
    }

    /// Làm một việc cần người dùng xác nhận, rồi đọc lại danh sách để thấy kết quả thật.
    pub fn act<T: Send + 'static>(
        &mut self,
        job: impl FnOnce(&App) -> Result<T, Fail> + Send + 'static,
        done: impl FnOnce(&mut Ui, T) -> String + Send + 'static,
    ) {
        if self.asking {
            return;
        }
        self.asking = true;
        self.toast = Some((tr("waiting").into(), None));
        self.redraw();
        self.work(job, |ui, r| {
            ui.asking = false;
            let text = match r {
                Ok(v) => done(ui, v),
                Err(e) => tr(&format!("errors.{}", e.code())).into(),
            };
            if text.is_empty() {
                ui.toast = None
            } else {
                ui.say(&text)
            }
            ui.on_state();
            match ui.tab {
                Check => ui.load_check(),
                t if t.listed() && !t.procs() => ui.load(t),
                _ => {}
            }
        });
    }

    // ---- Danh sách ----

    pub fn has(&self, t: Tab) -> bool {
        match t {
            Boot => self.lists.startup.is_some(),
            Services => self.lists.services.is_some(),
            Tasks => self.lists.tasks.is_some(),
            Safety => self.lists.safety.is_some(),
            Hardware => self.lists.hardware.is_some(),
            History => self.lists.history.is_some(),
            _ => self.st.ready,
        }
    }

    pub fn load(&mut self, t: Tab) {
        self.load_then(t, |_| {});
    }

    pub fn load_then(&mut self, t: Tab, then: impl FnOnce(&mut Ui) + Send + 'static) {
        if !self.loading.insert(t) {
            return;
        }
        self.loaded_at = Instant::now();
        fn put<T: Send + 'static>(ui: &Ui, t: Tab, read: fn(&App) -> Result<T, Fail>, keep: fn(&mut Lists, T), then: impl FnOnce(&mut Ui) + Send + 'static) {
            ui.work(read, move |ui, r| {
                ui.loading.remove(&t);
                match r {
                    Ok(v) => keep(&mut ui.lists, v),
                    Err(e) if ui.tab == t => ui.say(tr(&format!("errors.{}", e.code()))),
                    Err(_) => {}
                }
                ui.dirty = true;
                then(ui);
                ui.redraw();
            });
        }
        match t {
            Boot => put(self, t, App::startup, |l, v| l.startup = Some(Rc::new(v)), then),
            Services => put(self, t, App::services, |l, v| l.services = Some(Rc::new(v)), then),
            Tasks => put(self, t, App::tasks, |l, v| l.tasks = Some(Rc::new(v)), then),
            Safety => put(self, t, App::safety, |l, v| l.safety = Some(Rc::new(v)), then),
            Hardware => put(self, t, App::hardware, |l, v| l.hardware = Some(Rc::new(v)), then),
            History => put(self, t, |a| Ok(a.history.list()), |l, v| l.history = Some(Rc::new(v)), then),
            _ => _ = self.loading.remove(&t),
        }
    }

    /// Danh sách ít đổi nên đọc thưa, trừ khi còn file đang kiểm tra chữ ký.
    pub fn refresh(&mut self) {
        let since = self.loaded_at.elapsed().as_secs();
        if self.tab == Check {
            let pending = self.lists.safety.as_ref().is_some_and(|s| s.pending);
            if since >= if pending { 4 } else { 15 } {
                self.load_check();
            }
            return;
        }
        if !self.tab.listed() || self.tab.procs() {
            return;
        }
        let pending = match self.tab {
            Safety => self.lists.safety.as_ref().is_some_and(|s| s.pending),
            Boot => self.lists.startup.as_ref().is_some_and(|l| l.iter().any(|x| x.cat == Cat::Pending)),
            Services => self.lists.services.as_ref().is_some_and(|l| l.iter().any(|x| x.cat == Cat::Pending)),
            Tasks => self.lists.tasks.as_ref().is_some_and(|l| l.iter().any(|x| x.main.cat == Cat::Pending)),
            _ => false,
        };
        let wait = if pending {
            3
        } else if matches!(self.tab, Tasks | Safety) {
            30
        } else {
            10
        };
        if !self.has(self.tab) || since >= wait {
            self.load(self.tab);
        }
    }

    pub fn go(&mut self, t: Tab) {
        self.tab = t;
        self.menu = None;
        self.more = None;
        self.dirty = true;
        self.areas[VIEW] = Area::default();
        self.areas[PANE] = Area::default();
        if self.app.prefs.get("tab") != t.key() {
            self.save("tab", t.key());
        }
        match t {
            Check => self.load_check(),
            Space => self.load_space(),
            t if t.listed() && !t.procs() => self.load(t),
            _ => {}
        }
        self.redraw();
    }

    /// Bỏ lọc và ô tìm kiếm rồi tới đúng một dòng trong bảng.
    pub fn jump(&mut self, t: Tab, key: &str) {
        self.query.clear();
        window::set_search(self.hwnd, "");
        self.filter.remove(&t);
        if self.tab != t {
            self.go(t);
        }
        if let Some(g) = self.grids.get_mut(&t) {
            g.sel = Some(key.into());
        }
        self.dirty = true;
        self.rebuild();
        self.reveal_line(true);
    }

    // ---- Vẽ ----

    pub fn paint(&mut self, size: [u32; 2], scale: f32) {
        self.size = (size[0] as f32 / scale, size[1] as f32 / scale);
        if !self.c.begin(self.hwnd, size, scale, self.p.bg) {
            return;
        }
        self.hits.clear();
        self.live.clear();
        self.clips.clear();
        self.clip = rect(0.0, 0.0, self.size.0, self.size.1);
        self.rebuild();
        self.frame();
        self.overlay();
        self.c.end();
        // Nội dung vừa dời đi thì thứ nằm dưới chuột cũng đổi.
        let now = self.under();
        if now != self.hover {
            self.hover = now;
            self.redraw();
        }
        window::place_search(self.hwnd, self.search, scale);
    }

    fn overlay(&mut self) {
        if self.ring
            && self.menu.is_none()
            && let Some(h) = self.hits.iter().find(|h| h.key == self.focus)
        {
            self.c.frame(h.r, 5.0, 2.0, self.p.accent);
        }
        if let Some((text, until)) = &self.toast {
            if until.is_some_and(|t| Instant::now() >= t) {
                self.toast = None;
            } else {
                let most = (self.size.0 * 0.9).min(480.0);
                let w = (self.c.gear.width(text, Font::Body) + 36.0).min(most);
                let h = self.c.gear.height(text, Font::Body, w - 36.0) + 20.0;
                let (x, y) = ((self.size.0 - w) / 2.0, self.size.1 - h - 22.0);
                self.c.round(rect(x, y, w, h), 6.0, self.p.ink);
                self.c.para(text, x + 18.0, y + 10.0, w - 36.0, Font::Body, self.p.bg);
            }
        }
        self.draw_menu();
        self.draw_tip();
    }

    fn draw_tip(&mut self) {
        if !self.tipped || self.menu.is_some() || self.down != 0 {
            return;
        }
        let Some(h) = self.hits.iter().rev().find(|h| h.key == self.hover && !h.tip.is_empty()) else { return };
        let g = &self.c.gear;
        let w = (g.width(&h.tip, Font::Small) + 1.0).min(380.0);
        // Nhiều dòng thì bề rộng tính theo dòng dài nhất.
        let w = h.tip.split('\n').map(|l| g.width(l, Font::Small)).fold(0.0, f32::max).min(w.max(380.0)).min(380.0) + 2.0;
        let tall = g.height(&h.tip, Font::Small, w);
        let (bw, bh) = (w + 18.0, tall + 12.0);
        let x = self.mouse.x.min(self.size.0 - bw - 6.0).max(6.0);
        let y = if self.mouse.y + 22.0 + bh > self.size.1 { self.mouse.y - bh - 8.0 } else { self.mouse.y + 22.0 };
        self.c.round(rect(x, y, bw, bh), 5.0, self.p.raised);
        self.c.frame(rect(x, y, bw, bh), 5.0, 1.0, mix(self.p.muted, self.p.line, 0.4));
        self.c.para(&h.tip, x + 9.0, y + 6.0, w, Font::Small, self.p.ink);
    }

    fn draw_menu(&mut self) {
        let Some(m) = self.menu.take() else { return };
        let ticks = m.items.iter().any(|i| i.ticked.is_some());
        let left = if ticks { 32.0 } else { 14.0 };
        let w = m.items.iter().map(|i| self.c.gear.width(&i.text, Font::Body)).fold(0.0, f32::max) + left + 24.0;
        let (w, h) = (w.max(200.0), m.items.len() as f32 * 32.0 + 8.0);
        let (x, y) = (m.at.x.min(self.size.0 - w - 8.0).max(8.0), m.at.y.min(self.size.1 - h - 8.0).max(8.0));
        // Bấm ra ngoài thì đóng, và không bấm trúng thứ nằm bên dưới.
        self.clip = rect(0.0, 0.0, self.size.0, self.size.1);
        self.push(self.clip, "menu:back", |ui| ui.menu = None).stop = false;
        for i in 1..5 {
            let d = i as f32;
            self.c.round(rect(x - d, y - d + 3.0, w + 2.0 * d, h + 2.0 * d), 8.0 + d, [0.0, 0.0, 0.0, 0.035]);
        }
        self.c.round(rect(x, y, w, h), 8.0, self.p.raised);
        self.c.frame(rect(x, y, w, h), 8.0, 1.0, self.p.line);
        for (i, item) in m.items.iter().enumerate() {
            let r = rect(x + 4.0, y + 4.0 + i as f32 * 32.0, w - 8.0, 32.0);
            let key = format!("menu:{i}");
            let hot = item.on && (self.hover == hash(&key) || self.ring && m.hot == i);
            if hot {
                self.c.round(r, 4.0, mix(self.p.ink, self.p.raised, 0.08));
            }
            if item.ticked == Some(true) {
                self.c.glyph(shell::TICK, r.x + 8.0, r.y + 9.0, 14.0, self.p.accent);
            }
            let ink = if item.on { self.p.ink } else { alpha(self.p.muted, 0.7) };
            self.c.text(&item.text, rect(r.x + left - 4.0, r.y, r.w - left, r.h), Font::Body, ink, Align::Left);
            if item.on {
                let go = item.go.clone();
                self.push(r, &key, move |ui| {
                    ui.menu = None;
                    go(ui);
                });
            }
        }
        self.menu = Some(m);
    }

    pub fn show_menu(&mut self, at: Pt, items: Vec<MenuItem>) {
        if items.is_empty() {
            return;
        }
        let hot = items.iter().position(|i| i.ticked == Some(true)).or(items.iter().position(|i| i.on)).unwrap_or(0);
        self.menu = Some(Menu { at, items, hot });
        self.redraw();
    }

    // ---- Vùng bấm và vùng cuộn ----

    pub fn push(&mut self, r: Rect, key: &str, go: impl Fn(&mut Ui) + 'static) -> &mut Hit {
        let key = hash(key);
        self.hits.push(Hit {
            r: r.meet(&self.clip),
            key,
            go: Some(Rc::new(go)),
            alt: None,
            twice: None,
            tip: String::new(),
            stop: true,
            hand: false,
            name: String::new(),
        });
        self.hits.last_mut().unwrap()
    }

    pub fn look(&self, key: &str) -> Look {
        let hot = self.hover == hash(key);
        Look { hot, held: hot && self.down == self.hover }
    }

    pub fn pointed(&self, r: Rect) -> Option<Pt> {
        (self.inside && self.menu.is_none() && r.meet(&self.clip).has(self.mouse)).then_some(self.mouse)
    }

    /// Vùng này phải vẽ lại mỗi khi chuột di chuyển trong nó.
    pub fn follow(&mut self, r: Rect) {
        self.live.push(r.meet(&self.clip));
    }

    /// Mở một vùng cuộn, trả về độ lệch theo chiều dọc của nội dung.
    pub fn area(&mut self, id: usize, r: Rect) -> f32 {
        let a = &mut self.areas[id];
        a.r = r;
        a.y = a.y.min(a.tall - r.h).max(0.0);
        self.clips.push(self.clip);
        self.clip = self.clip.meet(&r);
        self.c.clip(r);
        self.areas[id].y
    }

    /// Đóng vùng cuộn khi đã biết bề cao nội dung, và vẽ thanh cuộn.
    pub fn area_end(&mut self, id: usize, tall: f32) {
        self.c.unclip();
        self.clip = self.clips.pop().unwrap_or(self.clip);
        let a = &mut self.areas[id];
        a.tall = tall;
        let y = a.y.min(tall - a.r.h).max(0.0);
        if (y - a.y).abs() > 0.5 {
            a.y = y;
            self.redraw();
        }
        let Some(bar) = self.thumb(id) else { return };
        let a = self.areas[id];
        let near = self.inside && rect(a.r.right() - 14.0, a.r.y, 14.0, a.r.h).has(self.mouse) || self.drag.is_some_and(|d| d.0 == id);
        let w = if near { 8.0 } else { 3.0 };
        self.c.round(rect(a.r.right() - w - 2.0, bar.y, w, bar.h), w / 2.0, alpha(self.p.muted, if near { 0.8 } else { 0.45 }));
    }

    fn thumb(&self, id: usize) -> Option<Rect> {
        let a = &self.areas[id];
        if a.r.h <= 0.0 || a.tall <= a.r.h + 1.0 {
            return None;
        }
        let h = (a.r.h * a.r.h / a.tall).max(28.0);
        Some(rect(a.r.right() - 14.0, a.r.y + (a.r.h - h) * a.y / (a.tall - a.r.h), 14.0, h))
    }

    pub fn scroll_to(&mut self, id: usize, y: f32) {
        self.areas[id].y = y.max(0.0);
        self.redraw();
    }
    pub fn scrolled(&self, id: usize) -> (f32, f32) {
        (self.areas[id].y, self.areas[id].r.h)
    }

    // ---- Chuột ----

    fn under(&self) -> u64 {
        if !self.inside { 0 } else { self.hits.iter().rev().find(|h| h.r.has(self.mouse)).map_or(0, |h| h.key) }
    }

    pub fn mouse_move(&mut self, p: Pt) {
        let was = std::mem::replace(&mut self.mouse, p);
        self.inside = true;
        if let Some((id, grab)) = self.drag {
            if let Some(t) = self.thumb(id) {
                let a = self.areas[id];
                self.scroll_to(id, ((p.y - grab - a.r.y) / (a.r.h - t.h)).clamp(0.0, 1.0) * (a.tall - a.r.h));
            }
            return;
        }
        let now = self.under();
        if now != self.hover {
            self.hover = now;
            self.since = Instant::now();
            self.tipped = false;
            if self.menu.is_some() {
                self.ring = false;
            }
            self.redraw();
        } else if self.live.iter().any(|r| r.has(p) || r.has(was)) {
            self.redraw();
        }
        let edge = |p: Pt, a: &Area| a.tall > a.r.h && rect(a.r.right() - 14.0, a.r.y, 14.0, a.r.h).has(p);
        if self.areas.iter().any(|a| edge(p, a) != edge(was, a)) {
            self.redraw();
        }
    }

    pub fn mouse_leave(&mut self) {
        self.inside = false;
        self.tipped = false;
        self.hover = 0;
        self.redraw();
    }

    pub fn mouse_down(&mut self, p: Pt, twice: bool) {
        self.mouse = p;
        self.inside = true;
        self.ring = false;
        self.tipped = false;
        self.since = Instant::now();
        if self.menu.is_none() {
            for id in 0..self.areas.len() {
                if let Some(t) = self.thumb(id).filter(|_| rect(self.areas[id].r.right() - 14.0, self.areas[id].r.y, 14.0, self.areas[id].r.h).has(p)) {
                    // Bấm vào phần trống của thanh cuộn thì con trượt nhảy tới đó.
                    self.drag = Some((id, if t.has(p) { p.y - t.y } else { t.h / 2.0 }));
                    self.mouse_move(p);
                    self.redraw();
                    return;
                }
            }
        }
        self.hover = self.under();
        self.down = self.hover;
        self.focus = 0;
        if twice && let Some(go) = self.hits.iter().rev().find(|h| h.key == self.hover).and_then(|h| h.twice.clone()) {
            self.down = 0;
            go(self);
        }
        self.redraw();
    }

    pub fn mouse_up(&mut self, p: Pt) {
        self.mouse = p;
        self.inside = true;
        if self.drag.take().is_some() {
            return self.redraw();
        }
        let down = std::mem::take(&mut self.down);
        if down != 0 && down == self.under() {
            self.press(down);
        }
        self.redraw();
    }

    pub fn mouse_right(&mut self, p: Pt) {
        self.mouse = p;
        self.inside = true;
        self.menu = None;
        self.hover = self.under();
        if let Some(go) = self.hits.iter().rev().find(|h| h.key == self.hover).and_then(|h| h.alt.clone()) {
            go(self);
        }
        self.redraw();
    }

    pub fn wheel(&mut self, p: Pt, turns: f32) {
        self.menu = None;
        // Vùng trong cùng nằm dưới chuột được cuộn trước.
        for id in [PANE, SIDE, NAVS, VIEW] {
            let a = self.areas[id];
            if a.r.has(p) && a.tall > a.r.h {
                self.scroll_to(id, (a.y - turns * 96.0).min(a.tall - a.r.h));
                return;
            }
        }
    }

    pub fn hand(&self) -> bool {
        self.hits.iter().rev().find(|h| h.key == self.hover).is_some_and(|h| h.hand)
    }

    /// Chỗ này của đầu cửa sổ nắm kéo được không.
    pub fn drag_at(&self, p: Pt) -> bool {
        self.menu.is_none() && self.drag_zone.has(p) && !self.search.has(p) && !self.hits.iter().any(|h| h.r.has(p))
    }

    pub fn tip_due(&self) -> bool {
        self.hover != 0 && !self.tipped
    }

    pub fn search_for(&mut self, text: String) {
        if text != self.query {
            self.query = text;
            self.scroll_to(VIEW, 0.0);
            self.stale();
        }
    }

    fn press(&mut self, key: u64) {
        if let Some(go) = self.hits.iter().rev().find(|h| h.key == key).and_then(|h| h.go.clone()) {
            go(self);
        }
    }

    // ---- Bàn phím ----

    /// Trả về đúng nếu phím đã được dùng.
    pub fn key(&mut self, vk: u32, ctrl: bool, shift: bool) -> bool {
        const TAB: u32 = 9;
        const ENTER: u32 = 13;
        const ESC: u32 = 27;
        const SPACE: u32 = 32;
        const BACK: u32 = 8;
        const UP: u32 = 38;
        const DOWN: u32 = 40;
        self.tipped = false;
        self.redraw();
        if let Some(m) = &mut self.menu {
            let n = m.items.len();
            let step = |from: usize, by: usize| (1..=n).map(|i| (from + i * by) % n).find(|i| m.items[*i].on).unwrap_or(from);
            match vk {
                ESC => self.menu = None,
                DOWN | TAB if !shift => (m.hot, self.ring) = (step(m.hot, 1), true),
                UP | TAB => (m.hot, self.ring) = (step(m.hot, n - 1), true),
                ENTER | SPACE => {
                    let go = Some(&m.items[m.hot]).filter(|i| i.on).map(|i| i.go.clone());
                    self.menu = None;
                    if let Some(go) = go {
                        go(self);
                    }
                }
                _ => return false,
            }
            return true;
        }
        match vk {
            0x46 if ctrl && self.tab.listed() => window::focus_search(self.hwnd),
            TAB if ctrl => {
                let at = TABS.iter().position(|t| *t == self.tab).unwrap();
                self.go(TABS[(at + if shift { TABS.len() - 1 } else { 1 }) % TABS.len()]);
            }
            TAB => {
                let stops: Vec<u64> = self.hits.iter().filter(|h| h.stop && h.r.h > 0.0).map(|h| h.key).collect();
                let at = stops.iter().position(|k| *k == self.focus);
                let n = stops.len();
                self.ring = true;
                if n > 0 {
                    self.focus = stops[match at {
                        None if shift => n - 1,
                        None => 0,
                        Some(i) => (i + if shift { n - 1 } else { 1 }) % n,
                    }];
                }
            }
            ENTER | SPACE if self.ring && self.focus != 0 => self.press(self.focus),
            ESC => {
                self.ring = false;
                self.focus = 0;
            }
            BACK if self.tab == Space => return self.space_up(),
            _ => return self.tab.listed() && self.grid_key(vk),
        }
        true
    }

    /// Mỗi nhịp đồng hồ: hiện lời nhắc, ẩn thông báo, đọc lại danh sách.
    pub fn tick(&mut self) {
        if !self.tipped && self.inside && self.hover != 0 && self.since.elapsed().as_millis() > 550 {
            self.tipped = true;
            self.redraw();
        }
        if self.toast.as_ref().is_some_and(|t| t.1.is_some_and(|t| Instant::now() >= t)) {
            self.redraw();
        }
        self.refresh();
    }

    // ---- Các mảnh dùng chung ----

    pub fn icon(&mut self, path: &Str, r: Rect, empty: Color) {
        self.icon_or(path, r, empty, None);
    }

    /// Như `icon`, nhưng file không có biểu tượng thì vẽ hình này thay cho khung trống.
    pub fn icon_or(&mut self, path: &Str, r: Rect, empty: Color, other: Option<&'static str>) {
        let size = (r.w * self.c.scale).round() as u32;
        let found = if path.is_empty() {
            None
        } else {
            match self.icons.get(&(path.clone(), size)) {
                Some(p) => p.clone(),
                None => {
                    self.icons.insert((path.clone(), size), None);
                    _ = self.icon_asks.send((path.clone(), size));
                    None
                }
            }
        };
        match found {
            Some(p) => self.c.image(&p, r),
            None if other.is_some() => self.c.glyph(other.unwrap(), r.x, r.y, r.w, empty),
            None => {
                let r = r.inset(0.0, r.h / 16.0);
                self.c.frame(r, 3.0, 1.5, alpha(empty, 0.7));
                self.c.fill(rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, 3.0), alpha(empty, 0.7));
            }
        }
    }

    /// Nhãn có nền nhạt. Trả về bề rộng.
    pub fn tag(&mut self, text: &str, x: f32, mid: f32, most: f32, ink: Color, back: Color) -> f32 {
        let w = (self.c.gear.width(text, Font::Body) + 14.0).min(most);
        if w > 20.0 {
            self.c.round(rect(x, mid - 11.0, w, 22.0), 4.0, back);
            self.c.text(text, rect(x + 7.0, mid - 11.0, w - 13.0, 22.0), Font::Body, ink, Align::Left);
        }
        w
    }

    /// Nút chữ. solid là nút chính, line là nút có viền. Trả về bề rộng.
    pub fn button(&mut self, text: &str, x: f32, y: f32, style: Style, on: bool, key: &str, go: impl Fn(&mut Ui) + 'static) -> f32 {
        let w = self.c.gear.width(text, Font::Body) + 28.0;
        self.button_in(text, rect(x, y, w, 32.0), style, on, key, go);
        w
    }

    pub fn button_in(&mut self, text: &str, r: Rect, style: Style, on: bool, key: &str, go: impl Fn(&mut Ui) + 'static) {
        let on = on && !self.asking;
        let look = self.look(key);
        let hot = on && look.hot;
        let p = self.p;
        let mut ink = if on { p.ink } else { p.muted };
        match style {
            Style::Solid if on => {
                self.c.round(r, 5.0, if hot { mix(p.accent, p.ink, if look.held { 0.75 } else { 0.87 }) } else { p.accent });
                ink = p.on_accent;
            }
            Style::Line if on => {
                if hot {
                    self.c.round(r, 5.0, p.accent);
                    ink = p.on_accent;
                } else {
                    self.c.frame(r, 5.0, 1.0, p.accent);
                    ink = p.accent;
                }
            }
            Style::Plain => {
                if hot {
                    self.c.round(r, 5.0, p.hover);
                }
            }
            _ => self.c.frame(r, 5.0, 1.0, alpha(p.muted, 0.5)),
        }
        self.c.text(text, r, Font::Body, ink, Align::Center);
        if on {
            self.push(r, key, go).name = text.into();
        }
    }

    /// Chữ bấm được, có gạch chân. Trả về bề rộng.
    pub fn link(&mut self, text: &str, x: f32, y: f32, most: f32, ink: Color, key: &str, go: impl Fn(&mut Ui) + 'static) -> f32 {
        let w = self.c.gear.width(text, Font::Body).min(most);
        let r = rect(x, y, w, 20.0);
        let ink = if self.look(key).hot { mix(ink, self.p.ink, 0.6) } else { ink };
        self.c.text(text, r, Font::Body, ink, Align::Left);
        self.c.hline(x, y + 18.0, w, ink);
        let h = self.push(r, key, go);
        (h.hand, h.name) = (true, text.into());
        w
    }

    /// Công tắc bật tắt kèm chữ. able sai thì vẽ khác đi, để không nhầm với công tắc đang chờ được bấm.
    pub fn switch(&mut self, x: f32, mid: f32, on: bool, able: bool, hot: bool) {
        let p = self.p;
        let r = rect(x, mid - 9.0, 34.0, 18.0);
        let c = if on { p.on } else { p.muted };
        let knob = pt(if on { r.right() - 9.0 } else { r.x + 9.0 }, mid);
        if able && hot {
            self.c.round(r.inset(-3.0, -3.0), 12.0, alpha(c, 0.22));
        }
        if able && on {
            self.c.round(r, 9.0, c);
            self.c.dot(knob, 5.0, p.surface);
        } else {
            self.c.frame(r, 9.0, if able { 1.5 } else { 1.0 }, alpha(c, if able { 1.0 } else { 0.55 }));
            self.c.dot(knob, 5.0, alpha(c, if able { 1.0 } else { 0.55 }));
        }
    }

    pub fn checkbox(&mut self, x: f32, mid: f32, on: bool, able: bool, key: &str, name: &str, go: impl Fn(&mut Ui) + 'static) {
        let r = rect(x, mid - 8.5, 17.0, 17.0);
        let able = able && !self.asking;
        let c = alpha(if on { self.p.accent } else { self.p.muted }, if able { 1.0 } else { 0.45 });
        if on {
            self.c.round(r, 4.0, c);
            self.c.glyph(shell::TICK, r.x + 2.5, r.y + 2.5, 12.0, self.p.on_accent);
        } else {
            self.c.frame(r, 4.0, if self.look(key).hot { 2.0 } else { 1.25 }, c);
        }
        if able {
            self.push(r.inset(-5.0, -6.0), key, go).name = name.into();
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Solid,
    Line,
    Plain,
}

/// Chuỗi so sánh theo thứ tự chữ cái của thứ tiếng đang dùng.
pub fn collate(a: &str, b: &str) -> std::cmp::Ordering {
    window::compare(a, b, if lang::vietnamese() { "vi-VN" } else { "en-US" })
}

/// Cửa sổ chính vừa đóng.
fn closed() {
    ON_CLOSE.with(|f| f.get()());
}

thread_local! {
    /// Bản thật còn chạy ở khay hệ thống; máy mô phỏng thì đổi thành thoát.
    pub static ON_CLOSE: std::cell::Cell<fn()> = const { std::cell::Cell::new(|| {}) };
    pub static UI: RefCell<Option<Box<Ui>>> = const { RefCell::new(None) };
}
