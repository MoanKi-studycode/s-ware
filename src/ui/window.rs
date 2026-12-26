//! Cửa sổ chính: không có thanh tiêu đề riêng, nhưng Windows vẫn lo việc kéo, đổi cỡ, bóng đổ và ghép vào cạnh màn hình.
//!
//! Windows hay gọi lại hàm xử lý khi hàm đó còn đang chạy dở, nên mọi chỗ chạm vào `UI` đều dùng `with`, lúc đang bận thì bỏ qua.
//! Những gì phải trả lời ngay (kích thước, màu của ô tìm kiếm) nằm riêng trong `SHELL`.

use super::d2d::{Color, Gear, Pt, Rect, pt};
use super::theme::{DARK, LIGHT};
use super::{UI, Ui, shell};
use crate::app::App;
use crate::app::store::{read_json, save};
use crate::json::obj;
use crate::lang::tr;
use crate::model::Fail;
use crate::win::ffi::*;
use crate::win::reg::Key;
use crate::win::sys::{os_fail, wide};
use crate::win::window::Icon;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::path::PathBuf;
use std::ptr::null;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

pub const FRAME: &str = "SwareWindow";
const WAKE: u32 = 0x8010; // có việc nền vừa xong
const STATE: u32 = 0x8011; // có số liệu mới
const TICK: usize = 1;
const HOVER: usize = 2;
const TOP: f32 = 48.0;
const GRIP: f32 = 5.0; // bề dày vùng đổi cỡ ở cạnh trên

#[derive(Default)]
struct Shell {
    hwnd: Cell<H>,
    edit: Cell<H>,
    font: Cell<H>,
    brush: Cell<H>,
    edit_proc: Cell<isize>, // hàm xử lý gốc của ô tìm kiếm
    muted: Cell<u32>,
    colors: Cell<(u32, u32)>,   // chữ và nền của ô tìm kiếm
    place: Cell<Option<RectI>>, // chỗ đang đặt ô tìm kiếm
    hot: Cell<Option<usize>>,   // nút thu nhỏ, phóng to, đóng đang được chỉ vào
    held: Cell<Option<usize>>,
    hand: Cell<bool>,
    watching: Cell<bool>,
    memory: RefCell<Option<PathBuf>>, // file nhớ vị trí
    app: RefCell<Option<Arc<App>>>,
}

/// Cửa sổ đang mở, để luồng lấy mẫu biết mà báo.
static NOW: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static SHELL: Shell = Shell::default();
}

/// Dùng giao diện nếu cửa sổ đang mở và không bận.
pub fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|u| u.try_borrow_mut().ok()?.as_mut().map(|u| f(u)))
}

pub fn wake(h: H) {
    unsafe { PostMessageW(h, WAKE, 0, 0) };
}

/// Báo cửa sổ có số liệu mới. Gọi được từ mọi luồng; không có cửa sổ thì thôi.
pub fn new_state() {
    let h = NOW.load(Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h, STATE, 0, 0) };
    }
}

pub fn invalidate(h: H) {
    unsafe { InvalidateRect(h, null(), 0) };
}

pub fn scale_of(h: H) -> f32 {
    unsafe { GetDpiForWindow(h) }.max(96) as f32 / 96.0
}

pub fn client(h: H) -> [u32; 2] {
    let mut r = RectI::default();
    unsafe { GetClientRect(h, &mut r) };
    [r.right.max(0) as u32, r.bottom.max(0) as u32]
}

fn system_theme(value: &str) -> bool {
    Key::open(HKCU, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize").is_some_and(|k| k.raw(value).is_some() && k.number(value) == 0)
}
/// Windows đang đặt ứng dụng nền tối.
pub fn dark_apps() -> bool {
    system_theme("AppsUseLightTheme")
}
/// Thanh tác vụ đang nền tối. Lựa chọn này tách riêng với nền của ứng dụng.
pub fn dark_taskbar() -> bool {
    !Key::open(HKCU, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize").is_some_and(|k| k.number("SystemUsesLightTheme") != 0)
}

/// So hai chuỗi theo thứ tự chữ cái của một thứ tiếng. Số trong tên được so theo giá trị, nên "10" đứng sau "9".
pub fn compare(a: &str, b: &str, locale: &str) -> Ordering {
    let (x, y): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    match unsafe { CompareStringEx(wide(locale).as_ptr(), 0x10 | 0x8, x.as_ptr(), x.len() as i32, y.as_ptr(), y.len() as i32, 0, 0, 0) } {
        1 => Ordering::Less,
        2 => Ordering::Equal,
        3 => Ordering::Greater,
        _ => a.cmp(b),
    }
}

pub fn copy(h: H, text: &str) -> bool {
    let s = wide(text);
    let n = s.len() * 2;
    unsafe {
        if OpenClipboard(h) == 0 {
            return false;
        }
        EmptyClipboard();
        let m = GlobalAlloc(2, n);
        let to = GlobalLock(m);
        let mut ok = false;
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(s.as_ptr().cast::<u8>(), to, n);
            GlobalUnlock(m);
            ok = SetClipboardData(13, m) != 0; // từ đây vùng nhớ thuộc về Windows
        }
        if !ok && m != 0 {
            GlobalFree(m);
        }
        CloseClipboard();
        ok
    }
}

// ---- Hộp thoại của Windows ----

fn message(title: &str, text: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(0, wide(text).as_ptr(), wide(title).as_ptr(), flags | 0x10000) }
}
/// Hỏi trước một việc có tác động. Nút Không được chọn sẵn, để bấm Enter theo thói quen không gây hại.
pub fn confirm(title: &str, text: &str) -> bool {
    message(title, text, 0x4 | 0x30 | 0x100 | 0x40000) == 6
}
/// Hỏi trước một việc bình thường, nên không dùng dấu cảnh báo.
pub fn ask(title: &str, text: &str) -> bool {
    message(title, text, 0x4 | 0x20 | 0x40000) == 6
}
pub fn alert(text: &str) {
    message("S-ware", text, 0x10);
}
pub fn notify(text: &str) {
    message("S-ware", text, 0x40);
}

// ---- Ô tìm kiếm ----

pub fn set_search(_: H, text: &str) {
    SHELL.with(|s| unsafe { SetWindowTextW(s.edit.get(), wide(text).as_ptr()) });
}

pub fn set_search_hint(_: H) {
    SHELL.with(|s| unsafe { InvalidateRect(s.edit.get(), null(), 1) });
}

/// Tự viết lời nhắc trong ô trống, vì màu chữ của Windows quá mờ trên nền tối.
unsafe extern "system" fn edit_proc(h: H, id: u32, w: usize, l: isize) -> isize {
    unsafe {
        let r = SHELL.with(|s| CallWindowProcW(s.edit_proc.get(), h, id, w, l));
        if id == 0x0F && SendMessageW(h, 0x0E, 0, 0) == 0 {
            let dc = GetDC(h);
            SHELL.with(|s| {
                let old = SelectObject(dc, s.font.get());
                SetTextColor(dc, s.muted.get());
                SetBkMode(dc, 1);
                let mut r = RectI::default();
                GetClientRect(h, &mut r);
                r.left += 1;
                DrawTextW(dc, wide(tr("search")).as_ptr(), -1, &mut r, 0x8020); // một dòng, dài quá thì ...
                SelectObject(dc, old);
            });
            ReleaseDC(h, dc);
        }
        r
    }
}

pub fn focus_search(_: H) {
    const SELECT: u32 = 0xB1;
    SHELL.with(|s| unsafe {
        SetFocus(s.edit.get());
        SendMessageW(s.edit.get(), SELECT, 0, -1);
    });
}

/// Đặt ô nhập chữ vào trong khung r. Khung rỗng thì giấu nó đi.
pub fn place_search(h: H, r: Rect, scale: f32) {
    SHELL.with(|s| {
        let px = |v: f32| (v * scale).round() as i32;
        let at = RectI { left: px(r.x + 34.0), top: px(r.y + 7.0), right: px(r.right() - 10.0), bottom: px(r.y + 26.0) };
        let want = (r.w > 0.0).then_some(at);
        if s.place.replace(want) == want {
            return;
        }
        let e = s.edit.get();
        unsafe {
            match want {
                Some(a) => {
                    SetWindowPos(e, 0, a.left, a.top, a.right - a.left, a.bottom - a.top, 0x4 | 0x10 | 0x40);
                }
                None => {
                    if GetFocus() == e {
                        SetFocus(h);
                    }
                    ShowWindow(e, 0);
                }
            }
        }
    });
}

fn gdi(c: Color) -> u32 {
    let b = |v: f32| (v * 255.0).round() as u32;
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16
}

fn set_font(s: &Shell, scale: f32) {
    const SET_FONT: u32 = 0x30;
    unsafe {
        let f = CreateFontW(-(13.5 * scale).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        SendMessageW(s.edit.get(), SET_FONT, f as usize, 1);
        DeleteObject(s.font.replace(f));
    }
}

/// Màu viền cửa sổ và ô tìm kiếm theo nền đang chọn.
pub fn paint_frame(h: H, dark: bool) {
    const DARK_FRAME: u32 = 20;
    let p = if dark { &DARK } else { &LIGHT };
    let on = dark as i32;
    SHELL.with(|s| unsafe {
        DwmSetWindowAttribute(h, DARK_FRAME, (&raw const on).cast(), 4);
        s.colors.set((gdi(p.ink), gdi(p.surface)));
        s.muted.set(gdi(p.muted));
        DeleteObject(s.brush.replace(CreateSolidBrush(gdi(p.surface))));
        InvalidateRect(s.edit.get(), null(), 1);
    });
}

// ---- Ba nút của cửa sổ ----

pub fn caption(h: H) -> (Option<usize>, bool, bool) {
    SHELL.with(|s| (s.hot.get(), s.held.get().is_some(), unsafe { IsZoomed(h) } != 0))
}

fn caption_at(h: H, p: Pt) -> Option<usize> {
    let w = client(h)[0] as f32 / scale_of(h);
    let from = w - 3.0 * shell::CAPTION;
    (p.y < 32.0 && p.x >= from && p.x < w).then(|| ((p.x - from) / shell::CAPTION) as usize)
}

fn caption_press(h: H, i: usize) {
    unsafe {
        match i {
            0 => _ = ShowWindow(h, 6),
            1 => _ = ShowWindow(h, if IsZoomed(h) != 0 { 9 } else { 3 }),
            _ => _ = PostMessageW(h, 0x10, 0, 0),
        }
    }
}

// ---- Mở, đóng ----

pub struct Open {
    pub app: Arc<App>,
    pub gear: Rc<Gear>,
    pub memory: Option<PathBuf>,
    pub demo: bool,
}

pub fn instance() -> H {
    unsafe { GetModuleHandleW(null()) }
}

pub fn app_icon(size: i32) -> H {
    unsafe { LoadImageW(instance(), 1, 1, size, size, 0) }
}

pub fn register(name: &str, proc: WndProc, style: u32) {
    let name = wide(name);
    unsafe {
        let c = WndClass {
            size: size_of::<WndClass>() as u32,
            style,
            proc,
            extra: [0; 2],
            instance: instance(),
            icon: app_icon(GetSystemMetrics(11)),
            cursor: LoadCursorW(0, 32512),
            brush: 0,
            menu: 0,
            name: name.as_ptr(),
            icon_small: app_icon(GetSystemMetrics(49)),
        };
        RegisterClassExW(&c); // đăng ký lần thứ hai thì Windows giữ lần đầu
    }
}

pub fn to_front(h: H) {
    unsafe {
        if IsIconic(h) != 0 {
            ShowWindow(h, 9);
        }
        SetForegroundWindow(h);
    }
}

/// Phần màn hình không bị thanh tác vụ che, của màn hình chứa r. how 0: không có thì thôi; 1: lấy màn hình chính; 2: gần nhất.
pub fn work_area(r: RectI, how: u32) -> Option<RectI> {
    let mut m = MonitorInfo { size: size_of::<MonitorInfo>() as u32, ..Default::default() };
    let h = unsafe { MonitorFromRect(&r, how) };
    (h != 0 && unsafe { GetMonitorInfoW(h, &mut m) } != 0).then_some(m.work)
}

/// Vị trí lần trước, hoặc giữa màn hình chính. Màn hình đã rút ra thì vị trí cũ bị bỏ.
fn recall(file: &Option<PathBuf>) -> (RectI, bool) {
    let v = read_json(file);
    let [x, y, w, h] = ["X", "Y", "W", "H"].map(|k| v.get(k).int().clamp(-100_000, 100_000) as i32);
    if w >= 200 && h >= 200 && work_area(RectI { left: x + 40, top: y, right: x + w - 40, bottom: y + 40 }, 0).is_some() {
        return (RectI { left: x, top: y, right: x + w, bottom: y + h }, v.get("Max").bool());
    }
    (centered(1240, 820), false)
}

pub fn centered(w: i32, h: i32) -> RectI {
    let area = work_area(RectI::default(), 1).unwrap_or(RectI { left: 0, top: 0, right: w, bottom: h });
    let dpi = unsafe { GetDpiForSystem() }.max(96) as i32;
    let (w, h) = ((w * dpi / 96).min(area.right - area.left), (h * dpi / 96).min(area.bottom - area.top));
    let (x, y) = (area.left + (area.right - area.left - w) / 2, area.top + (area.bottom - area.top - h) / 2);
    RectI { left: x, top: y, right: x + w, bottom: y + h }
}

fn remember(h: H) {
    SHELL.with(|s| {
        let file = s.memory.borrow();
        if file.is_none() || unsafe { IsIconic(h) } != 0 {
            return;
        }
        let zoomed = unsafe { IsZoomed(h) } != 0;
        let mut r = RectI::default();
        unsafe { GetWindowRect(h, &mut r) };
        if zoomed {
            // Đang phóng to thì giữ kích thước cũ, để lần sau thu lại vẫn đúng chỗ.
            r = recall(&file).0;
        }
        let n = |v: i32| (v as i64).into();
        _ = save(&file, obj([("X", n(r.left)), ("Y", n(r.top)), ("W", n(r.right - r.left)), ("H", n(r.bottom - r.top)), ("Max", zoomed.into())]));
    });
}

/// Cửa sổ đang mở, 0 nếu không có.
pub fn current() -> H {
    SHELL.with(|s| s.hwnd.get())
}

/// Mở cửa sổ, hoặc đưa cửa sổ đang mở ra trước.
pub fn open(o: Open) -> Result<H, Fail> {
    let now = current();
    if now != 0 {
        to_front(now);
        return Ok(now);
    }
    register(FRAME, frame_proc, 8); // 8: nhận bấm đúp
    let (at, zoomed) = recall(&o.memory);
    let dark = match o.app.prefs.get("theme").as_str() {
        "dark" => true,
        "" => dark_apps(),
        _ => false,
    };
    unsafe {
        let h = CreateWindowExW(
            0,
            wide(FRAME).as_ptr(),
            wide("S-ware").as_ptr(),
            0x02CF0000,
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
        SHELL.with(|s| {
            s.hwnd.set(h);
            *s.memory.borrow_mut() = o.memory;
            *s.app.borrow_mut() = Some(o.app.clone());
            s.edit.set(CreateWindowExW(0, wide("EDIT").as_ptr(), null(), 0x40000080, 0, 0, 10, 10, h, 1, instance(), 0));
            s.edit_proc.set(SetWindowLongPtrW(s.edit.get(), -4, edit_proc as *const () as isize));
            s.place.set(None);
            set_font(s, scale_of(h));
        });
        paint_frame(h, dark);
        let mut ui = Box::new(Ui::new(o.gear, o.app, h, o.demo, dark));
        let icon = Icon(app_icon((20.0 * scale_of(h)).round() as i32));
        ui.logo = shell::pixels(&icon).map(|(size, data)| super::d2d::Pixels { size, data: data.into() });
        UI.with(|u| *u.borrow_mut() = Some(ui));
        SetWindowPos(h, 0, 0, 0, 0, 0, 0x20 | 0x1 | 0x2 | 0x4); // để WM_NCCALCSIZE bỏ thanh tiêu đề ngay từ đầu
        ShowWindow(h, if zoomed { 3 } else { 1 });
        SetForegroundWindow(h);
        SetTimer(h, TICK, 1500, 0);
        NOW.store(h, Relaxed);
        Ok(h)
    }
}

/// Phím cần giao diện xử lý dù con trỏ đang ở ô tìm kiếm. Trả về đúng nếu đã dùng.
fn search_key(m: &Msg) -> bool {
    let (h, edit) = SHELL.with(|s| (s.hwnd.get(), s.edit.get()));
    if m.id != 0x100 || edit == 0 || m.hwnd != edit {
        return false;
    }
    let (ctrl, shift) = keys();
    match m.w {
        27 => {
            let empty = with(|ui| ui.query.is_empty()).unwrap_or(true);
            if empty {
                unsafe { _ = SetFocus(h) }
            } else {
                set_search(h, "")
            }
            true
        }
        9 | 40 | 13 => {
            unsafe { SetFocus(h) };
            with(|ui| ui.key(if m.w == 13 { 40 } else { m.w as u32 }, ctrl, shift));
            true
        }
        0x46 if ctrl => {
            focus_search(h);
            true
        }
        _ => false,
    }
}

/// Vòng thông điệp, chạy tới khi có lệnh thoát.
pub fn pump() {
    let mut m = Msg::default();
    unsafe {
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            if !search_key(&m) {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
}

fn keys() -> (bool, bool) {
    unsafe { (GetKeyState(17) < 0, GetKeyState(16) < 0) }
}

fn low(l: isize) -> (i32, i32) {
    (l as i16 as i32, (l >> 16) as i16 as i32)
}

fn local(h: H, l: isize, screen: bool) -> Pt {
    let (x, y) = low(l);
    let mut p = PointI { x, y };
    if screen {
        unsafe { ScreenToClient(h, &mut p) };
    }
    let k = scale_of(h);
    pt(p.x as f32 / k, p.y as f32 / k)
}

/// Chỉ lấy mẫu nhanh khi có người nhìn thấy cửa sổ.
fn watch(on: bool) {
    SHELL.with(|s| {
        if s.watching.replace(on) != on
            && let Some(a) = &*s.app.borrow()
        {
            a.watch(on);
        }
    });
}

/// Bỏ thanh tiêu đề, giữ viền hai bên và cạnh dưới của Windows (vô hình, dùng để đổi cỡ).
pub unsafe fn no_title(h: H, id: u32, w: usize, l: isize) -> isize {
    unsafe {
        let r = &mut *(l as *mut RectI);
        let top = r.top;
        DefWindowProcW(h, id, w, l);
        r.top = top;
        if IsZoomed(h) != 0 {
            // Cửa sổ phóng to thì lấn ra ngoài màn hình đúng bằng bề dày viền.
            let dpi = GetDpiForWindow(h);
            r.top += GetSystemMetricsForDpi(33, dpi) + GetSystemMetricsForDpi(92, dpi);
        }
    }
    0
}

unsafe extern "system" fn frame_proc(h: H, id: u32, w: usize, l: isize) -> isize {
    unsafe {
        match id {
            0x83 if w != 0 => return no_title(h, id, w, l), // WM_NCCALCSIZE
            0x84 => {
                // WM_NCHITTEST
                let r = DefWindowProcW(h, id, w, l);
                if r != 1 {
                    return r;
                }
                let p = local(h, l, true);
                if p.y < GRIP && IsZoomed(h) == 0 {
                    return 12;
                }
                if let Some(i) = caption_at(h, p) {
                    return [8, 9, 20][i];
                }
                return if p.y < TOP && with(|ui| ui.drag_at(p)).unwrap_or(false) { 2 } else { 1 };
            }
            0xA0 => {
                // WM_NCMOUSEMOVE
                let i = [8, 9, 20].iter().position(|c| *c == w);
                if SHELL.with(|s| s.hot.replace(i)) != i {
                    invalidate(h);
                }
                if i.is_some() {
                    TrackMouseEvent(&mut TrackMouse { size: 24, flags: 0x12, hwnd: h, time: 0 });
                }
                with(Ui::mouse_leave);
            }
            0x2A2 => {
                // WM_NCMOUSELEAVE
                SHELL.with(|s| (s.hot.set(None), s.held.set(None)));
                invalidate(h);
            }
            0xA1 | 0xA3 if matches!(w, 8 | 9 | 20) => {
                SHELL.with(|s| s.held.set(s.hot.get()));
                invalidate(h);
                return 0;
            }
            0xA2 if matches!(w, 8 | 9 | 20) => {
                let (hot, held) = SHELL.with(|s| (s.hot.get(), s.held.take()));
                invalidate(h);
                if let Some(i) = held.filter(|_| held == hot) {
                    SHELL.with(|s| s.hot.set(None));
                    caption_press(h, i);
                }
                return 0;
            }
            0x0F => {
                let mut ps = Paint::default();
                BeginPaint(h, &mut ps);
                if with(|ui| ui.paint(client(h), scale_of(h))).is_none() && current() == h {
                    wake(h); // đang bận, vẽ lại sau
                }
                EndPaint(h, &ps);
                return 0;
            }
            0x14 => return 1,
            0x05 => {
                watch(w != 1);
                if w != 1 {
                    invalidate(h);
                }
                return 0;
            }
            0x24 => {
                // WM_GETMINMAXINFO
                let k = scale_of(h);
                (*(l as *mut [PointI; 5]))[3] = PointI { x: (520.0 * k) as i32, y: (420.0 * k) as i32 };
                return 0;
            }
            0x2E0 => {
                // WM_DPICHANGED
                let r = *(l as *const RectI);
                SHELL.with(|s| {
                    set_font(s, scale_of(h));
                    s.place.set(None);
                });
                SetWindowPos(h, 0, r.left, r.top, r.right - r.left, r.bottom - r.top, 0x4 | 0x10);
                return 0;
            }
            0x200 => {
                if SHELL.with(|s| s.hot.take()).is_some() {
                    invalidate(h);
                }
                TrackMouseEvent(&mut TrackMouse { size: 24, flags: 2, hwnd: h, time: 0 });
                let p = local(h, l, false);
                if let Some((hand, tip)) = with(|ui| {
                    ui.mouse_move(p);
                    (ui.hand(), ui.tip_due())
                }) {
                    if SHELL.with(|s| s.hand.replace(hand)) != hand {
                        SetCursor(LoadCursorW(0, if hand { 32649 } else { 32512 }));
                    }
                    if tip {
                        SetTimer(h, HOVER, 600, 0);
                    }
                }
                return 0;
            }
            0x2A3 => _ = with(Ui::mouse_leave),
            0x201 | 0x203 => {
                SetCapture(h);
                SetFocus(h);
                with(|ui| ui.mouse_down(local(h, l, false), id == 0x203));
                return 0;
            }
            0x202 => {
                ReleaseCapture();
                with(|ui| ui.mouse_up(local(h, l, false)));
                return 0;
            }
            0x205 => {
                SetFocus(h);
                with(|ui| ui.mouse_right(local(h, l, false)));
                return 0;
            }
            0x20A => {
                let turns = (w >> 16) as i16 as f32 / 120.0;
                with(|ui| ui.wheel(local(h, l, true), turns));
                return 0;
            }
            0x20 if l & 0xffff == 1 && w as H == h => {
                SetCursor(LoadCursorW(0, if SHELL.with(|s| s.hand.get()) { 32649 } else { 32512 }));
                return 1;
            }
            0x100 => {
                let (ctrl, shift) = keys();
                if with(|ui| ui.key(w as u32, ctrl, shift)) == Some(true) {
                    return 0;
                }
            }
            0x133 => {
                // WM_CTLCOLOREDIT
                return SHELL.with(|s| {
                    let (ink, back) = s.colors.get();
                    SetTextColor(w as H, ink);
                    SetBkColor(w as H, back);
                    s.brush.get()
                });
            }
            0x111 if w >> 16 == 0x300 => {
                // EN_CHANGE
                let mut buf = [0u16; 200];
                let n = GetWindowTextW(l, buf.as_mut_ptr(), 200).max(0) as usize;
                let text = String::from_utf16_lossy(&buf[..n]).trim().to_lowercase();
                with(|ui| ui.search_for(text));
                return 0;
            }
            0x113 => {
                if w == HOVER {
                    KillTimer(h, HOVER);
                }
                if w == HOVER || IsIconic(h) == 0 {
                    with(Ui::tick);
                }
                return 0;
            }
            WAKE => {
                with(Ui::finish);
                invalidate(h);
                return 0;
            }
            STATE => {
                if IsIconic(h) == 0 {
                    with(Ui::on_state);
                }
                return 0;
            }
            0x10 => {
                remember(h);
                DestroyWindow(h);
                return 0;
            }
            0x02 => {
                NOW.store(0, Relaxed);
                watch(false);
                drop(UI.with(|u| u.borrow_mut().take()));
                SHELL.with(|s| {
                    s.hwnd.set(0);
                    s.edit.set(0);
                    DeleteObject(s.font.replace(0));
                    DeleteObject(s.brush.replace(0));
                    *s.app.borrow_mut() = None;
                });
                super::closed();
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(h, id, w, l)
    }
}
