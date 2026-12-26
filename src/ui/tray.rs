//! Khay hệ thống: chữ khi rê chuột, con số ngay trên biểu tượng, trình đơn, và bảng nhỏ khi bấm vào.
//!
//! Phần này vẽ bằng GDI chứ không bằng Direct2D, vì nó sống suốt lúc S-ware chạy nền còn Direct2D chỉ cần khi cửa sổ mở.

use super::window::{self, app_icon, dark_taskbar, instance, register, to_front, work_area};
use crate::app::App;
use crate::lang::{bits, number, percent, tr};
use crate::model::{Fail, Id, State};
use crate::win::ffi::*;
use crate::win::install::{QUIT, TRAY};
use crate::win::sys::{os_fail, wide};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::null;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

const COMMAND: u32 = 0x111;
const SHOW: u32 = 0x8001; // bản S-ware thứ hai gửi tới để gọi cửa sổ. Các phiên bản dùng chung số này
const EVENT: u32 = 0x8002; // chuột chạm vào biểu tượng
const NUMBERS: u32 = 0x8004; // có số liệu mới
const NEWS: u32 = 0x8005; // có thông báo cần hiện

const OPEN: usize = 1;
const GAME: usize = 3;
const ICON: usize = 100;
const SHOWS: usize = 200;

const ICONS: [&str; 4] = ["logo", "cpu", "ram", "gpu"];
const PARTS: [&str; 7] = ["cpu", "ram", "gpu", "temp", "disk", "net", "top"];
const ICON_PREF: &str = "tray.icon";
const SHOW_PREF: &str = "tray.show";
const NOTHING: &str = "none";

static HWND: AtomicIsize = AtomicIsize::new(0);
/// Thông báo đang chờ hiện và tab sẽ mở khi bấm vào nó.
static WAITING: Mutex<(String, String, &str)> = Mutex::new((String::new(), String::new(), ""));

/// Báo có số liệu mới. Gọi được từ mọi luồng.
pub fn update() {
    post(NUMBERS);
}

/// Hiện một thông báo cạnh đồng hồ. Gọi được từ mọi luồng.
pub fn tell(title: &str, text: &str, tab: &'static str) {
    *WAITING.lock().unwrap() = (title.into(), text.into(), tab);
    post(NEWS);
}

fn post(id: u32) {
    let h = HWND.load(Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h, id, 0, 0) };
    }
}

/// Bảo bản S-ware đang chạy mở cửa sổ của nó.
pub fn show_other() -> bool {
    unsafe {
        let h = FindWindowW(wide(TRAY).as_ptr(), null());
        h != 0 && {
            SetForegroundWindow(h); // nhường quyền đứng trước cho bản kia
            PostMessageW(h, SHOW, 0, 0) != 0
        }
    }
}

// ---- Số liệu ----

/// Số liệu của một nhịp, rút gọn từ trạng thái chung.
#[derive(Default, Clone)]
struct Glance {
    cpu: f64,
    mem: f64,
    gpu: f64,
    disk: f64,
    used: u64,
    total: u64,
    recv: f64,
    sent: f64,
    top: Vec<(String, f64)>,
    temp: f64,
}

impl Glance {
    fn of(st: &State) -> Glance {
        let now = &st.now;
        let mut g = Glance { cpu: now.cpu, mem: now.mem, used: st.machine.mem_used, total: st.machine.mem_total, ..Default::default() };
        g.disk = now.disks.iter().map(|d| d[0]).fold(0.0, f64::max);
        (g.recv, g.sent) = now.nets.iter().fold((0.0, 0.0), |a, n| (a.0 + n[0], a.1 + n[1]));
        let mut all: HashMap<Id, (&str, bool, f64)> = HashMap::new(); // tên, có cửa sổ, CPU
        for r in &st.rows {
            g.gpu += r.gpu;
            let name = if r.title.is_empty() { &*r.name } else { &*r.title };
            let shown = !r.window.is_empty();
            let e = all.entry(r.root).or_insert((name, shown, 0.0));
            e.2 += r.cpu;
            // Gọi nhóm theo ứng dụng có cửa sổ, vì đó là cái tên người dùng nhận ra.
            if !e.1 && (shown || r.id == r.root) {
                (e.0, e.1) = (name, shown);
            }
        }
        g.gpu = g.gpu.min(100.0);
        g.top = all.into_values().filter(|v| v.2 >= 0.5).map(|v| (v.0.into(), v.2)).collect();
        g.top.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        g.top.truncate(3);
        g
    }

    fn lines(&self, show: &[&str]) -> Vec<Entry> {
        let mut out = vec![];
        for k in show {
            let mut add = |value: String, part: Option<f64>| out.push(Entry { name: metric(k).into(), value, part, head: false });
            match *k {
                "cpu" => add(percent(self.cpu), Some(self.cpu)),
                "ram" => add(format!("{} / {}   {}", size(self.used), size(self.total), percent(self.mem)), Some(self.mem)),
                "gpu" => add(percent(self.gpu), Some(self.gpu)),
                // Nhiều máy không cho biết, khi đó bỏ dòng này thay vì hiện số 0.
                "temp" if self.temp > 0.0 => add(format!("{} °C", number(self.temp, 0)), None),
                "disk" => add(percent(self.disk), Some(self.disk)),
                "net" => add(format!("↓ {}   ↑ {}", bits(self.recv), bits(self.sent)), None),
                "top" if !self.top.is_empty() => {
                    out.push(Entry { name: tr("say.heaviest").into(), value: String::new(), part: None, head: true });
                    out.extend(self.top.iter().map(|(n, v)| Entry { name: crate::engine::text::clean(n), value: percent(*v), part: None, head: false }));
                }
                _ => {}
            }
        }
        out
    }

    /// Chữ hiện khi rê chuột lên biểu tượng. Windows chỉ cho 127 ký tự.
    fn tip(&self, show: &[&str]) -> String {
        let mut out = String::from("S-ware");
        for k in show {
            out += &match *k {
                "cpu" => format!("\nCPU {}", percent(self.cpu)),
                "ram" => format!("\nRAM {}", percent(self.mem)),
                "gpu" => format!("\nGPU {}", percent(self.gpu)),
                "disk" => format!("\n{} {}", metric(k), percent(self.disk)),
                "net" => format!("\n{} ↓ {} ↑ {}", metric(k), bits(self.recv), bits(self.sent)),
                _ => String::new(),
            };
        }
        out
    }
}

/// Một dòng trong bảng nhỏ. part là phần đầy của thanh, không có thì không vẽ thanh.
struct Entry {
    name: String,
    value: String,
    part: Option<f64>,
    head: bool,
}

fn metric(k: &str) -> &'static str {
    tr(&format!("say.metrics.{k}"))
}
fn size(v: u64) -> String {
    number(v as f64 / (1u64 << 30) as f64, 1) + " GB"
}

/// Các mục đang được chọn cho bảng xem nhanh. Chưa chọn lần nào thì hiện hết.
fn chosen(pref: &str) -> Vec<&'static str> {
    PARTS.into_iter().filter(|k| pref.is_empty() || pref.split(' ').any(|p| p == *k)).collect()
}

/// Bật hoặc tắt một mục và trả về giá trị để lưu.
fn toggled(pref: &str, key: &str) -> String {
    let now = chosen(pref);
    let next: Vec<&str> = PARTS.into_iter().filter(|k| now.contains(k) != (*k == key)).collect();
    if next.is_empty() { NOTHING.into() } else { next.join(" ") }
}

// ---- Biểu tượng ----

/// Đối tượng GDI, tự hủy khi ra khỏi phạm vi.
struct Gdi(H);
impl Drop for Gdi {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

fn font(size: i32, weight: i32, quality: u32) -> Gdi {
    Gdi(unsafe { CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, quality, 0, wide("Segoe UI").as_ptr()) })
}

/// Vẽ con số vừa khít biểu tượng khay. Trả về 0 nếu không vẽ được.
fn number_icon(v: f64, dark: bool) -> H {
    unsafe {
        let n = GetSystemMetrics(49);
        let dc = CreateCompatibleDC(0);
        if dc == 0 || n <= 0 {
            return 0;
        }
        let text = format!("{:.0}", v.clamp(0.0, 100.0));
        let tall = [100, 88, 62][text.len() - 1] * n / 100;
        let head = BitmapHeader { size: 40, w: n, h: -n, planes: 1, bits: 32, ..Default::default() };
        let mut dots: *mut u32 = std::ptr::null_mut();
        let color = Gdi(CreateDIBSection(dc, &head, 0, &mut dots, 0, 0));
        if color.0 == 0 {
            DeleteDC(dc);
            return 0;
        }
        {
            let f = font(tall, 700, 4);
            let (old, was) = (SelectObject(dc, color.0), SelectObject(dc, f.0));
            SetTextColor(dc, 0xffffff);
            SetBkMode(dc, 1);
            let mut r = RectI { left: 0, top: 0, right: n, bottom: n };
            DrawTextW(dc, wide(&text).as_ptr(), -1, &mut r, 0x1 | 0x4 | 0x20 | 0x100);
            GdiFlush();
            SelectObject(dc, was);
            SelectObject(dc, old);
        }
        DeleteDC(dc);
        // GDI không ghi độ trong suốt, nên lấy độ sáng của nét chữ làm độ đậm rồi tô lại bằng màu cần dùng.
        let ink = if dark { 0xffffff } else { 0 };
        for p in std::slice::from_raw_parts_mut(dots, (n * n) as usize) {
            *p = (*p & 0xff).max(*p >> 8 & 0xff).max(*p >> 16 & 0xff) << 24 | ink;
        }
        let mask = Gdi(CreateBitmap(n, n, 1, 1, 0));
        CreateIconIndirect(&IconInfo { icon: 1, at: [0; 2], mask: mask.0, color: color.0 })
    }
}

struct Tray {
    app: Arc<App>,
    open: fn(Option<&str>), // mở cửa sổ, có thể kèm một tab
    hwnd: H,
    logo: H,
    drawn: H,      // biểu tượng có con số, phải tự hủy
    shown: String, // những gì biểu tượng đang hiện, để không vẽ lại khi không đổi
    created: u32,  // thông điệp Explorer gửi khi thanh tác vụ được tạo lại
    last: Glance,
    panel: H,
    hover: bool,
    shut: u64, // lúc bảng vừa đóng, để bấm lần nữa vào biểu tượng là đóng chứ không phải mở lại
}

thread_local! {
    static TRAY_NOW: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// Dùng khay nếu nó không bận. Không được gọi hàm nào của Windows có thể gửi thông điệp ngược lại mà cần khay trong f.
fn with<R>(f: impl FnOnce(&mut Tray) -> R) -> Option<R> {
    TRAY_NOW.with(|t| t.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Hiện biểu tượng. Sau đó gọi `window::pump`.
pub fn start(app: Arc<App>, open: fn(Option<&str>)) -> Result<(), Fail> {
    const SHADOW: u32 = 0x20000;
    register(TRAY, tray_proc, 0);
    register(PANEL, panel_proc, SHADOW);
    unsafe {
        let h = CreateWindowExW(0, wide(TRAY).as_ptr(), wide("S-ware").as_ptr(), 0, 0, 0, 0, 0, 0, 0, instance(), 0);
        if h == 0 {
            return Err(os_fail("CreateWindowEx"));
        }
        let logo = app_icon(GetSystemMetrics(49));
        let created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let mut t = Tray { app, open, hwnd: h, logo, drawn: 0, shown: String::new(), created, last: Glance::default(), panel: 0, hover: false, shut: 0 };
        t.notify(0);
        TRAY_NOW.with(|n| *n.borrow_mut() = Some(t));
        HWND.store(h, Relaxed);
    }
    Ok(())
}

fn put(to: &mut [u16], s: &str) {
    let last = to.len() - 1;
    to[..last].iter_mut().zip(s.encode_utf16()).for_each(|(a, b)| *a = b);
}

impl Tray {
    fn data(&self) -> NotifyIcon {
        NotifyIcon { size: size_of::<NotifyIcon>() as u32, hwnd: self.hwnd, id: 1, ..unsafe { std::mem::zeroed() } }
    }

    fn shows(&self) -> Vec<&'static str> {
        chosen(&self.app.prefs.get(SHOW_PREF))
    }

    /// op: 0 thêm, 1 sửa.
    fn notify(&mut self, op: u32) {
        let g = &self.last;
        let tip = g.tip(&self.shows());
        let v = match &*self.app.prefs.get(ICON_PREF) {
            "cpu" => Some(g.cpu),
            "ram" => Some(g.mem),
            "gpu" => Some(g.gpu),
            _ => None,
        };
        let dark = v.is_some() && dark_taskbar();
        let what = v.map_or(String::new(), |v| format!("{v:.0} {dark} "));
        let shown = what + &tip;
        if op == 1 && shown == self.shown {
            return;
        }
        let made = v.map_or(0, |v| number_icon(v, dark));
        let old = std::mem::replace(&mut self.drawn, made);
        let mut d = self.data();
        (d.flags, d.message, d.icon) = (1 | 2 | 4, EVENT, if made != 0 { made } else { self.logo });
        put(&mut d.tip, &tip);
        // Lúc đăng nhập, thanh tác vụ có thể chưa sẵn sàng. Không thêm được thì lần có số mới sẽ thử lại.
        let mut ok = unsafe { Shell_NotifyIconW(op, &d) } != 0;
        if !ok && op == 1 {
            ok = unsafe { Shell_NotifyIconW(0, &d) } != 0;
        }
        self.shown = if ok { shown } else { String::new() };
        if old != 0 {
            unsafe { DestroyIcon(old) };
        }
    }

    fn announce(&self) {
        const OWN_ICON: u32 = 4;
        const RESPECT_QUIET: u32 = 0x80;
        let n = WAITING.lock().unwrap();
        let mut d = self.data();
        (d.flags, d.info_flags, d.balloon) = (0x10, OWN_ICON | RESPECT_QUIET, self.logo);
        put(&mut d.title, &n.0);
        put(&mut d.info, &n.1);
        unsafe { Shell_NotifyIconW(1, &d) };
    }

    /// Vẽ lại khi có số mới. Chỉ hỏi nhiệt độ lúc bảng đang mở, vì hỏi liên tục có thể đánh thức card đồ họa rời của máy tính
    /// xách tay.
    fn refresh(&mut self) -> Option<(H, RectI)> {
        let temp = self.last.temp;
        self.last = Glance { temp, ..Glance::of(&self.app.state()) };
        if self.panel != 0 && self.shows().contains(&"temp") {
            self.last.temp = self.app.src.gpu_temperature();
        }
        self.notify(1);
        (self.panel != 0).then(|| (self.panel, self.place()))
    }

    /// Chỗ biểu tượng đang nằm, hoặc con trỏ chuột nếu Windows không cho biết.
    fn spot(&self) -> PointI {
        let id = NotifyPlace { size: size_of::<NotifyPlace>() as u32, hwnd: self.hwnd, id: 1, ..unsafe { std::mem::zeroed() } };
        let mut r = RectI::default();
        if unsafe { Shell_NotifyIconGetRect(&id, &mut r) } == 0 {
            return PointI { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
        }
        let mut p = PointI::default();
        unsafe { GetCursorPos(&mut p) };
        p
    }

    /// Bảng nằm sát góc có thanh tác vụ và trọn trong màn hình.
    fn place(&self) -> RectI {
        let k = px(self.panel);
        let at = self.spot();
        let area = work_area(RectI { left: at.x, top: at.y, right: at.x + 1, bottom: at.y + 1 }, 2).unwrap_or_default();
        let tall = PAD + FOOT + self.last.lines(&self.shows()).iter().map(row_of).sum::<i32>();
        let (w, h, gap) = (k(WIDTH), k(tall), k(12));
        let x = (at.x - w / 2).max(area.left + gap).min(area.right - w - gap);
        let y = if at.y < (area.top + area.bottom) / 2 { area.top + gap } else { area.bottom - h - gap };
        RectI { left: x, top: y, right: x + w, bottom: y + h }
    }

    fn paint(&self, h: H) {
        const RIGHT: u32 = 0x2;
        const CENTER: u32 = 0x1;
        let look = if dark_taskbar() { &DARK } else { &LIGHT };
        let k = px(h);
        unsafe {
            let mut ps = Paint::default();
            let screen = BeginPaint(h, &mut ps);
            let mut all = RectI::default();
            GetClientRect(h, &mut all);
            let dc = CreateCompatibleDC(screen);
            let image = Gdi(CreateCompatibleBitmap(screen, all.right, all.bottom));
            let old = SelectObject(dc, image.0);
            let fill = |r: RectI, c: u32| {
                let b = Gdi(CreateSolidBrush(c));
                FillRect(dc, &r, b.0);
            };
            let (plain, strong) = (font(k(13), 400, 5), font(k(13), 600, 5));
            let write = |s: &str, mut r: RectI, f: &Gdi, c: u32, how: u32| {
                let was = SelectObject(dc, f.0);
                SetTextColor(dc, c);
                DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, how | 0x4 | 0x20 | 0x800 | 0x8000);
                SelectObject(dc, was);
            };
            SetBkMode(dc, 1);
            fill(all, look.back);
            let (mut y, pad) = (k(PAD / 2 + 2), k(PAD));
            for l in self.last.lines(&self.shows()) {
                let r = RectI { left: pad, top: y, right: all.right - pad, bottom: y + k(ROW) };
                if l.head {
                    write(&l.name, r, &plain, look.muted, 0);
                } else {
                    let long = l.part.is_some() || l.value.chars().count() > 12;
                    let mid = if long { r.left + k(90) } else { r.right - k(70) };
                    write(&l.name, RectI { right: mid, ..r }, &plain, look.ink, 0);
                    write(&l.value, RectI { left: mid + k(6), ..r }, &strong, look.ink, RIGHT);
                }
                if let Some(v) = l.part {
                    let bar = RectI { top: y + k(ROW), bottom: y + k(ROW + 3), ..r };
                    fill(bar, look.track);
                    fill(RectI { right: bar.left + ((bar.right - bar.left) as f64 * v.min(100.0) / 100.0) as i32, ..bar }, look.fill);
                }
                y += k(row_of(&l));
            }
            let foot = RectI { top: all.bottom - k(FOOT), ..all };
            if self.hover {
                fill(foot, look.hover);
            }
            fill(RectI { bottom: foot.top + 1, ..foot }, look.track);
            write(tr("say.open"), foot, &strong, look.ink, CENTER);
            BitBlt(screen, 0, 0, all.right, all.bottom, dc, 0, 0, 0x00CC0020);
            SelectObject(dc, old);
            DeleteDC(dc);
            EndPaint(h, &ps);
        }
    }
}

fn refresh() {
    if let Some(Some((h, at))) = with(Tray::refresh) {
        fit(h, at);
        window::invalidate(h);
    }
}

fn fit(h: H, at: RectI) {
    const TOPMOST: H = -1;
    unsafe { SetWindowPos(h, TOPMOST, at.left, at.top, at.right - at.left, at.bottom - at.top, 0x10) };
}

fn open(tab: Option<&str>) {
    if let Some(f) = with(|t| t.open) {
        f(tab);
    }
}

/// Bật hoặc tắt chế độ chơi game từ khay, nơi không có trang nào để báo kết quả.
fn play() {
    let Some(app) = with(|t| t.app.clone()) else { return };
    std::thread::spawn(move || match app.set_game(!app.game.on()) {
        Err(Fail::NoPick) => window::notify(tr("say.gameNoPick")),
        Err(Fail::Cancelled | Fail::Busy) => {}
        Err(e) => window::notify(tr(&format!("errors.{}", e.code()))),
        Ok(left) if !left.is_empty() => window::notify(&format!("{}\n\n{}", tr("say.gameLeft"), left.join("\n"))),
        Ok(_) => {}
    });
}

fn menu() {
    const CHECKED: u32 = 0x8;
    let Some((owner, playing, icon, shows)) = with(|t| (t.hwnd, t.app.game.on(), t.app.prefs.get(ICON_PREF), t.shows())) else { return };
    unsafe {
        let m = CreatePopupMenu();
        let add = |to: H, flags: u32, id: usize, text: &str| AppendMenuW(to, flags, id, wide(text).as_ptr());
        add(m, 0, OPEN, tr("say.open"));
        add(m, if playing { CHECKED } else { 0 }, GAME, tr("say.gameMode"));
        let icons = CreatePopupMenu();
        for (i, k) in ICONS.iter().enumerate() {
            add(icons, 0, ICON + i, metric(k));
        }
        let now = ICONS.iter().position(|k| *k == icon).unwrap_or(0) as u32;
        let from = ICON as u32;
        CheckMenuRadioItem(icons, from, from + 3, from + now, 0);
        add(m, 0x10, icons as usize, tr("say.iconShows"));
        let parts = CreatePopupMenu();
        for (i, k) in PARTS.iter().enumerate() {
            add(parts, if shows.contains(k) { CHECKED } else { 0 }, SHOWS + i, metric(k));
        }
        add(m, 0x10, parts as usize, tr("say.panelShows"));
        AppendMenuW(m, 0x800, 0, null());
        add(m, 0, QUIT, tr("say.quit"));
        SetMenuDefaultItem(m, OPEN as u32, 0);
        let mut p = PointI::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(owner); // thiếu dòng này thì bấm ra ngoài trình đơn không tự đóng
        TrackPopupMenu(m, 0x2, p.x, p.y, 0, owner, 0);
        DestroyMenu(m); // hủy luôn các trình đơn con
    }
}

unsafe extern "system" fn tray_proc(h: H, id: u32, w: usize, l: isize) -> isize {
    match id {
        SHOW => open(None),
        EVENT => match l as u32 {
            0x202 => toggle(),
            0x203 => open(None),
            0x405 => {
                let tab = WAITING.lock().unwrap().2;
                open(Some(tab)); // bấm vào thông báo
            }
            0x7B | 0x205 => menu(),
            _ => {}
        },
        NUMBERS => refresh(),
        NEWS => _ = with(|t| t.announce()),
        COMMAND => match w & 0xffff {
            OPEN => open(None),
            GAME => play(),
            QUIT => _ = unsafe { DestroyWindow(h) },
            i if (SHOWS..SHOWS + PARTS.len()).contains(&i) => {
                with(|t| t.app.prefs.set(SHOW_PREF, &toggled(&t.app.prefs.get(SHOW_PREF), PARTS[i - SHOWS])));
                refresh();
            }
            i if (ICON..ICON + ICONS.len()).contains(&i) => {
                with(|t| t.app.prefs.set(ICON_PREF, ICONS[i - ICON]));
                refresh();
            }
            _ => {}
        },
        0x02 => unsafe {
            HWND.store(0, Relaxed);
            let main = window::current();
            if main != 0 {
                SendMessageW(main, 0x10, 0, 0); // để cửa sổ kịp nhớ vị trí
            }
            with(|t| Shell_NotifyIconW(2, &t.data()));
            PostQuitMessage(0);
        },
        _ => {
            if id != 0 && with(|t| t.created) == Some(id) {
                with(|t| t.notify(0)); // Explorer vừa khởi động lại nên biểu tượng cũ đã mất
                return 0;
            }
            return unsafe { DefWindowProcW(h, id, w, l) };
        }
    }
    0
}

// ---- Bảng nhỏ ----

const PANEL: &str = "SwarePanel";

struct Look {
    back: u32,
    ink: u32,
    muted: u32,
    track: u32,
    fill: u32,
    hover: u32,
}

// Màu viết theo thứ tự xanh lam, xanh lá, đỏ của GDI.
const LIGHT: Look = Look { back: 0xfbf9f9, ink: 0x1b1b1b, muted: 0x5d5d5d, track: 0xe2dedc, fill: 0x756b0b, hover: 0xeeeae8 };
const DARK: Look = Look { back: 0x2b2826, ink: 0xf5f5f5, muted: 0xb8b4b2, track: 0x45403d, fill: 0xd3c85c, hover: 0x3a3633 };

// Kích thước tính ở độ phóng 100%.
const WIDTH: i32 = 320;
const PAD: i32 = 16;
const ROW: i32 = 26;
const FOOT: i32 = 44;

fn row_of(l: &Entry) -> i32 {
    if l.part.is_some() { 34 } else { ROW }
}

fn px(h: H) -> impl Fn(i32) -> i32 {
    let dpi = unsafe { GetDpiForWindow(h) }.max(96) as i32;
    move |v| v * dpi / 96
}

fn toggle() {
    const POPUP: u32 = 0x8000_0000;
    let Some((panel, shut, owner, app)) = with(|t| (t.panel, t.shut, t.hwnd, t.app.clone())) else { return };
    unsafe {
        if panel != 0 {
            DestroyWindow(panel);
            return;
        }
        if GetTickCount64() - shut < 300 {
            return;
        }
        let area = with(|t| t.spot()).unwrap_or_default();
        let h = CreateWindowExW(0x88, wide(PANEL).as_ptr(), wide("S-ware").as_ptr(), POPUP, area.x, area.y, 10, 10, owner, 0, instance(), 0);
        if h == 0 {
            return;
        }
        app.watch(true);
        with(|t| t.panel = h);
        let round = 2i32;
        DwmSetWindowAttribute(h, 33, (&raw const round).cast(), 4);
        refresh();
        ShowWindow(h, 1);
        SetForegroundWindow(h);
    }
}

unsafe extern "system" fn panel_proc(h: H, id: u32, w: usize, l: isize) -> isize {
    let on_foot = || {
        let [width, tall] = window::client(h).map(|v| v as i32);
        let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
        x >= 0 && x < width && y >= tall - px(h)(FOOT) && y < tall
    };
    unsafe {
        match id {
            0x0F => {
                if with(|t| t.paint(h)).is_none() {
                    return DefWindowProcW(h, id, w, l);
                }
            }
            0x14 => return 1,
            0x06 if w & 0xffff == 0 => _ = PostMessageW(h, 0x10, 0, 0), // bấm ra ngoài thì đóng
            0x06 => {}
            0x100 => match w {
                27 => _ = DestroyWindow(h),
                13 | 32 => {
                    DestroyWindow(h);
                    open(None);
                }
                _ => {}
            },
            0x200 => {
                let over = on_foot();
                if with(|t| std::mem::replace(&mut t.hover, over) != over) == Some(true) {
                    window::invalidate(h);
                    TrackMouseEvent(&mut TrackMouse { size: 24, flags: 2, hwnd: h, time: 0 });
                }
            }
            0x2A3 => {
                with(|t| t.hover = false);
                window::invalidate(h);
            }
            0x202 => {
                if on_foot() {
                    DestroyWindow(h);
                    open(None);
                }
            }
            0x205 => menu(),
            0x02 => {
                if let Some(app) = with(|t| {
                    (t.panel, t.hover, t.shut) = (0, false, GetTickCount64());
                    t.app.clone()
                }) {
                    app.watch(false);
                }
            }
            _ => return DefWindowProcW(h, id, w, l),
        }
    }
    0
}

/// Phần việc chung mà khay đang giữ.
pub fn app() -> Option<Arc<App>> {
    with(|t| t.app.clone())
}

/// Đưa cửa sổ đang mở ra trước.
pub fn front() -> bool {
    let h = window::current();
    if h != 0 {
        to_front(h);
    }
    h != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang;
    use crate::model::Row;

    #[test]
    fn choices() {
        assert_eq!(chosen(""), PARTS, "chưa chọn gì phải hiện hết");
        assert_eq!(chosen("net la cpu"), ["cpu", "net"], "phải bỏ mục lạ và giữ đúng thứ tự");
        assert_eq!(toggled("cpu", "cpu"), NOTHING);
        assert!(chosen(NOTHING).is_empty());
        assert_eq!(chosen(&toggled("cpu", "net")).len(), 2);
        assert!(toggled(&toggled("", "cpu"), "cpu").len() <= 40, "dài hơn mức file lựa chọn nhận");
    }

    #[test]
    fn texts_fit() {
        let g = Glance { cpu: 100.0, mem: 100.0, gpu: 100.0, disk: 100.0, recv: 1.2e10, sent: 1.2e10, top: vec![("a".into(), 3.5)], ..Default::default() };
        let n = g.tip(&PARTS).encode_utf16().count();
        assert!(n <= 127, "chữ rê chuột dài {n}, Windows chỉ nhận 127");
        assert!(!g.lines(&PARTS).iter().any(|l| l.name == metric("temp")), "chưa biết nhiệt độ thì không hiện");
        assert_eq!(g.lines(&["top"]).len(), 2);
        assert!(lang::known("vi"));
    }

    /// Nhóm được gọi theo ứng dụng có cửa sổ, và chỉ ba nhóm nặng nhất được nêu.
    #[test]
    fn heaviest() {
        let row = |root: u32, name: &str, window: &str, cpu: f64| Row {
            root: Id { pid: root, ..Default::default() },
            name: name.into(),
            window: window.into(),
            cpu,
            gpu: 60.0,
            ..Default::default()
        };
        let rows = vec![
            row(1, "phụ", "", 3.0),
            row(1, "chính", "Tài liệu", 4.0),
            row(2, "b", "", 1.0),
            row(3, "c", "", 2.0),
            row(4, "d", "", 0.6),
            row(5, "e", "", 0.1),
        ];
        let g = Glance::of(&State { rows, ..Default::default() });
        assert_eq!(g.top, [("chính".into(), 7.0), ("c".into(), 2.0), ("b".into(), 1.0)]);
        assert_eq!(g.gpu, 100.0);
    }

    /// Vẽ thật bằng GDI nhưng không hiện gì lên màn hình.
    #[test]
    fn numbers_on_the_icon() {
        for v in [0.0, 7.0, 42.0, 100.0, 250.0] {
            for dark in [true, false] {
                let h = number_icon(v, dark);
                assert!(h != 0, "{v}");
                unsafe { DestroyIcon(h) };
            }
        }
    }
}
