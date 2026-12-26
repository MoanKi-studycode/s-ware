//! Vẽ bằng Direct2D và DirectWrite. Mọi chữ lên màn hình đều đi qua file này, và luôn được làm sạch trước: tên tiến trình là
//! dữ liệu không đáng tin, có thể chứa ký tự đảo chiều để "gpj.exe" hiện thành "exe.jpg".

use crate::engine::text::clean;
use crate::model::Fail;
use crate::win::com::{Object, com, hr};
use crate::win::ffi::*;
use crate::win::sys::wide;
use std::borrow::Cow;
use std::collections::HashMap;
use std::ptr::null_mut;
use std::rc::Rc;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

pub fn pt(x: f32, y: f32) -> Pt {
    Pt { x, y }
}

/// Khung chữ nhật, tính bằng điểm ở độ phóng 100%.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn has(&self, p: Pt) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }
    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }
    pub fn meet(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    fn raw(&self) -> [f32; 4] {
        [self.x, self.y, self.right(), self.bottom()]
    }
}

pub type Color = [f32; 4];

pub const fn rgb(v: u32) -> Color {
    [(v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0]
}

pub fn alpha(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}

/// Pha t phần của a vào b.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] * t + b[i] * (1.0 - t))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    Body,
    Bold,
    Small,
    SmallBold,
    Label,   // 14,5 đậm, tên thiết bị
    Section, // 14 đậm
    Head,    // 16 đậm
    Total,   // 17 đậm
    Stat,    // 19
    Title,   // 20 đậm
    Sheet,   // 26 đậm
    Hero,    // 28 đậm
}

const FONTS: [(f32, u32, bool); 12] = [
    (13.5, 400, false),
    (13.5, 600, false),
    (12.0, 400, false),
    (12.0, 600, false),
    (14.5, 600, false),
    (14.0, 600, false),
    (16.0, 600, false),
    (17.0, 600, false),
    (19.0, 400, false),
    (20.0, 600, true),
    (26.0, 600, true),
    (28.0, 600, true),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Right,
    Center,
}

const D2D_FACTORY: Guid = Guid(0x06152247, 0x6f50, 0x465a, [0x92, 0x45, 0x11, 0x8b, 0xfd, 0x3b, 0x60, 0x07]);
const DWRITE_FACTORY: Guid = Guid(0xb859ee5a, 0xd838, 0x4b5b, [0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48]);

dll!("d2d1" {
    fn D2D1CreateFactory(threads: u32, iid: *const Guid, options: usize, out: *mut P) -> i32;
});
dll!("dwrite" {
    fn DWriteCreateFactory(kind: u32, iid: *const Guid, out: *mut P) -> i32;
});

/// Gọi hàm không trả lỗi thứ i của đối tượng o.
macro_rules! call {
    ($o:expr, $i:expr $(, $a:expr => $t:ty)* $(,)?) => {{
        let o: &Object = &$o;
        let f: unsafe extern "system" fn(P $(, $t)*) = std::mem::transmute(o.slot($i));
        f(o.0 $(, $a)*)
    }};
}

/// Phần dùng chung giữa các cửa sổ: hai thư viện vẽ và các kiểu chữ đã tạo.
pub struct Gear {
    d2d: Object,
    write: Object,
    round: Object, // nét vẽ có đầu tròn
    dash: Object,
    formats: [[Object; 4]; FONTS.len()], // trái, phải, giữa, và loại tự xuống dòng
    glyphs: std::cell::RefCell<HashMap<&'static str, Rc<Object>>>,
}

fn made(f: impl FnOnce(*mut P) -> i32, name: &str) -> Result<Object, Fail> {
    let mut p = null_mut();
    hr(f(&mut p), name)?;
    Ok(Object(p))
}

impl Gear {
    pub fn new() -> Result<Rc<Gear>, Fail> {
        unsafe {
            let d2d = made(|p| D2D1CreateFactory(0, &D2D_FACTORY, 0, p), "D2D1CreateFactory")?;
            let write = made(|p| DWriteCreateFactory(0, &DWRITE_FACTORY, p), "DWriteCreateFactory")?;
            let stroke = |dashes: &[f32]| -> Result<Object, Fail> {
                let mut p = null_mut();
                let style = [2u32, 2, 0, 2, 10f32.to_bits(), if dashes.is_empty() { 0 } else { 5 }, 0];
                let list = if dashes.is_empty() { std::ptr::null() } else { dashes.as_ptr() };
                com!(d2d, 11, &style => *const [u32; 7], list => *const f32, dashes.len() as u32 => u32, &mut p => *mut P)?;
                Ok(Object(p))
            };
            let (round, dash) = (stroke(&[])?, stroke(&[2.5, 2.0])?);
            let mut formats = vec![];
            for (size, weight, display) in FONTS {
                // Windows 10 không có phông Variable; DirectWrite tự rơi về Segoe UI nhờ phần dò phông của hệ thống.
                let family = wide(if display { "Segoe UI Variable Display" } else { "Segoe UI Variable Text" });
                let family = if has_font(&write, &family) { family } else { wide("Segoe UI") };
                let mut four = vec![];
                for kind in 0..4u32 {
                    let mut p = null_mut();
                    com!(write, 15, family.as_ptr() => W, 0 => usize, weight => u32, 0 => u32, 5 => u32, size => f32, wide("vi").as_ptr() => W, &mut p => *mut P)?;
                    let f = Object(p);
                    com!(f, 3, [0, 1, 2, 0][kind as usize] => u32)?;
                    if kind < 3 {
                        com!(f, 4, 2 => u32)?; // giữa theo chiều dọc
                        com!(f, 5, 1 => u32)?; // không xuống dòng
                        let mut sign = null_mut();
                        com!(write, 20, f.0 => P, &mut sign => *mut P)?;
                        let sign = Object(sign);
                        com!(f, 9, &[1u32, 0, 0] => *const [u32; 3], sign.0 => P)?; // cắt bớt và thêm dấu ba chấm
                    } else {
                        com!(f, 5, 0 => u32)?;
                        com!(f, 10, 1 => u32, (size * 1.42).round() => f32, (size * 1.08).round() => f32)?;
                    }
                    four.push(f);
                }
                formats.push(<[Object; 4]>::try_from(four).ok().unwrap());
            }
            Ok(Rc::new(Gear { d2d, write, round, dash, formats: formats.try_into().ok().unwrap(), glyphs: Default::default() }))
        }
    }

    fn layout(&self, s: &str, font: Font, wrap: bool, w: f32) -> Option<Object> {
        let text: Vec<u16> = tidy(s).encode_utf16().collect();
        let format = &self.formats[font as usize][if wrap { 3 } else { 0 }];
        let mut p = null_mut();
        unsafe { com!(self.write, 18, text.as_ptr() => W, text.len() as u32 => u32, format.0 => P, w => f32, 100_000.0 => f32, &mut p => *mut P) }.ok()?;
        Some(Object(p))
    }

    /// Bề rộng của một dòng chữ.
    pub fn width(&self, s: &str, font: Font) -> f32 {
        if s.is_empty() { 0.0 } else { self.layout(s, font, false, 100_000.0).map_or(0.0, |l| extent(&l).0.ceil() + 1.0) }
    }

    /// Bề cao của một đoạn chữ tự xuống dòng trong bề rộng w.
    pub fn height(&self, s: &str, font: Font, w: f32) -> f32 {
        if s.is_empty() { 0.0 } else { self.layout(s, font, true, w).map_or(0.0, |l| extent(&l).1.ceil()) }
    }

    /// Dựng hình từ chuỗi lệnh vẽ của SVG, nhờ vậy dùng lại được bộ biểu tượng có sẵn.
    fn glyph(&self, d: &'static str) -> Option<Rc<Object>> {
        if let Some(g) = self.glyphs.borrow().get(d) {
            return Some(g.clone());
        }
        let g = Rc::new(self.shape(|sink| draw_svg(sink, d))?);
        self.glyphs.borrow_mut().insert(d, g.clone());
        Some(g)
    }

    fn shape(&self, f: impl FnOnce(&mut Sink)) -> Option<Object> {
        unsafe {
            let mut p = null_mut();
            com!(self.d2d, 10, &mut p => *mut P).ok()?;
            let path = Object(p);
            let mut s = null_mut();
            com!(path, 17, &mut s => *mut P).ok()?;
            let mut sink = Sink { to: Object(s), open: false };
            f(&mut sink);
            sink.end(false);
            com!(sink.to, 9).ok()?;
            Some(path)
        }
    }
}

fn has_font(write: &Object, family: &[u16]) -> bool {
    unsafe {
        let mut p = null_mut();
        if com!(write, 3, &mut p => *mut P, 0 => i32).is_err() {
            return false;
        }
        let (mut at, mut found) = (0u32, 0i32);
        com!(Object(p), 5, family.as_ptr() => W, &mut at => *mut u32, &mut found => *mut i32).is_ok() && found != 0
    }
}

/// Bề rộng, bề cao đã dùng.
fn extent(l: &Object) -> (f32, f32) {
    let mut m = [0f32; 9];
    _ = unsafe { com!(l, 60, m.as_mut_ptr() => *mut f32) };
    (m[3], m[4])
}

/// Làm sạch chữ nhưng giữ dấu xuống dòng, vì đoạn văn cần nó.
fn tidy(s: &str) -> Cow<'_, str> {
    let hostile = |s: &str| !s.is_ascii() || s.bytes().any(|b| b < 32 || b == 127);
    if !hostile(s) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(s.split('\n').map(clean).collect::<Vec<_>>().join("\n"))
}

pub struct Sink {
    to: Object,
    open: bool,
}

impl Sink {
    pub fn start(&mut self, p: Pt, filled: bool) {
        self.end(false);
        unsafe { call!(self.to, 5, p => Pt, u32::from(!filled) => u32) };
        self.open = true;
    }
    pub fn line(&mut self, p: Pt) {
        unsafe { call!(self.to, 10, p => Pt) };
    }
    fn curve(&mut self, a: Pt, b: Pt, c: Pt) {
        unsafe { call!(self.to, 11, &[a, b, c] => *const [Pt; 3]) };
    }
    fn arc(&mut self, to: Pt, r: Pt, turn: f32, large: bool, sweep: bool) {
        #[repr(C)]
        struct Arc {
            to: Pt,
            r: Pt,
            turn: f32,
            sweep: u32,
            large: u32,
        }
        unsafe { call!(self.to, 14, &Arc { to, r, turn, sweep: sweep.into(), large: large.into() } => *const Arc) };
    }
    pub fn end(&mut self, closed: bool) {
        if std::mem::take(&mut self.open) {
            unsafe { call!(self.to, 8, u32::from(closed) => u32) };
        }
    }
}

/// Tách chuỗi lệnh SVG thành từng lệnh cùng các số của nó.
fn svg_steps(d: &str) -> Vec<(char, Vec<f32>)> {
    let mut out: Vec<(char, Vec<f32>)> = vec![];
    let b = d.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic() {
            out.push((c as char, vec![]));
            i += 1;
        } else if c == b'-' || c == b'.' || c.is_ascii_digit() {
            let from = i;
            i += 1;
            let mut dot = c == b'.';
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' && !dot) {
                dot |= b[i] == b'.';
                i += 1;
            }
            if let Some(last) = out.last_mut() {
                last.1.push(d[from..i].parse().unwrap_or(0.0));
            }
        } else {
            i += 1;
        }
    }
    out
}

fn draw_svg(to: &mut Sink, d: &str) {
    let (mut at, mut first) = (Pt::default(), Pt::default());
    for (c, v) in svg_steps(d) {
        let base = |at: Pt| if c.is_ascii_lowercase() { at } else { Pt::default() };
        let size = match c.to_ascii_lowercase() {
            'h' | 'v' => 1,
            'c' => 6,
            'a' => 7,
            'z' => {
                to.end(true);
                at = first;
                continue;
            }
            _ => 2,
        };
        for (n, x) in v.chunks_exact(size).enumerate() {
            let o = base(at);
            let end = |i: usize| pt(o.x + x[i], o.y + x[i + 1]);
            if !to.open && !c.eq_ignore_ascii_case(&'m') {
                to.start(at, false);
            }
            match c.to_ascii_lowercase() {
                'm' if n == 0 => {
                    at = end(0);
                    first = at;
                    to.start(at, false);
                    continue;
                }
                'h' => at.x = o.x + x[0],
                'v' => at.y = o.y + x[0],
                'c' => {
                    at = end(4);
                    to.curve(end(0), end(2), at);
                    continue;
                }
                'a' => {
                    at = end(5);
                    to.arc(at, pt(x[0], x[1]), x[2], x[3] != 0.0, x[4] != 0.0);
                    continue;
                }
                _ => at = end(0),
            }
            to.line(at);
        }
    }
}

/// Ảnh nhỏ đã sẵn sàng để vẽ: BGRA, màu đã nhân với độ đục.
#[derive(Clone)]
pub struct Pixels {
    pub size: u32,
    pub data: Rc<[u8]>,
}

/// Mặt vẽ của một cửa sổ.
pub struct Canvas {
    pub gear: Rc<Gear>,
    pub scale: f32,
    target: Option<(Object, Object, [u32; 2])>, // mặt vẽ, cọ, kích thước tính bằng điểm ảnh
    images: HashMap<*const u8, Object>,
    clips: usize,
}

impl Canvas {
    pub fn new(gear: Rc<Gear>) -> Canvas {
        Canvas { gear, scale: 1.0, target: None, images: HashMap::new(), clips: 0 }
    }

    /// Bắt đầu một khung hình trên cửa sổ có kích thước size điểm ảnh.
    pub fn begin(&mut self, hwnd: H, size: [u32; 2], scale: f32, back: Color) -> bool {
        self.scale = scale;
        let size = size.map(|v| v.max(1));
        if let Some((t, _, now)) = &mut self.target
            && *now != size
        {
            if unsafe { com!(t, 58, &size => *const [u32; 2]) }.is_ok() {
                *now = size;
            } else {
                self.drop_target();
            }
        }
        if self.target.is_none() && self.make(hwnd, size).is_err() {
            return false;
        }
        let (t, ..) = self.target.as_ref().unwrap();
        unsafe {
            call!(t, 51, 96.0 * scale => f32, 96.0 * scale => f32);
            call!(t, 48);
            call!(t, 47, &back => *const Color);
        }
        true
    }

    fn make(&mut self, hwnd: H, size: [u32; 2]) -> Result<(), Fail> {
        #[repr(C)]
        struct Props([u32; 3], [f32; 2], [u32; 2]);
        #[repr(C)]
        struct Window(H, [u32; 2], u32);
        // Vẽ bằng phần mềm: đo được 11 MB RAM và chưa tới 4 ms cho cả một bảng đầy chữ, còn vẽ bằng card đồ họa thì Windows giữ
        // trước 55 MB cho driver.
        let props = Props([1, 87, 3], [96.0, 96.0], [0, 0]);
        let (mut t, mut brush) = (null_mut(), null_mut());
        unsafe {
            com!(self.gear.d2d, 14, &props => *const Props, &Window(hwnd, size, 2) => *const Window, &mut t => *mut P)?;
            let t = Object(t);
            com!(t, 8, &[0.0; 4] => *const Color, 0 => usize, &mut brush => *mut P)?;
            call!(t, 34, 2 => u32); // chữ khử răng cưa bằng độ xám, như mọi ứng dụng của Windows 11
            self.target = Some((t, Object(brush), size));
        }
        Ok(())
    }

    fn drop_target(&mut self) {
        self.images.clear();
        self.target = None;
    }

    pub fn end(&mut self) {
        while self.clips > 0 {
            self.unclip();
        }
        let Some((t, ..)) = &self.target else { return };
        if unsafe { com!(t, 49, 0 => usize, 0 => usize) }.is_err() {
            self.drop_target(); // card đồ họa vừa đổi, lần sau dựng lại
        }
    }

    fn on(&self, c: Color, f: impl FnOnce(&Object, P)) {
        if let Some((t, brush, _)) = &self.target {
            unsafe { call!(brush, 8, &c => *const Color) };
            f(t, brush.0);
        }
    }

    /// Bám vào điểm ảnh thật, để nét mảnh không bị nhòe ở độ phóng lẻ.
    fn snap(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }
    fn snapped(&self, r: Rect) -> [f32; 4] {
        r.raw().map(|v| self.snap(v))
    }

    pub fn fill(&self, r: Rect, c: Color) {
        let r = self.snapped(r);
        self.on(c, |t, b| unsafe { call!(t, 17, &r => *const [f32; 4], b => P) });
    }

    /// Nét ngang hoặc dọc dày đúng một điểm ảnh.
    pub fn hline(&self, x: f32, y: f32, w: f32, c: Color) {
        self.fill(rect(x, self.snap(y), w, self.scale.floor().max(1.0) / self.scale), c);
    }
    pub fn vline(&self, x: f32, y: f32, h: f32, c: Color) {
        self.fill(rect(self.snap(x), y, self.scale.floor().max(1.0) / self.scale, h), c);
    }

    pub fn round(&self, r: Rect, radius: f32, c: Color) {
        let [a, b, x, y] = self.snapped(r);
        self.on(c, |t, brush| unsafe { call!(t, 19, &[a, b, x, y, radius, radius] => *const [f32; 6], brush => P) });
    }

    pub fn frame(&self, r: Rect, radius: f32, width: f32, c: Color) {
        let [a, b, x, y] = self.snapped(r);
        let h = width / 2.0;
        self.on(c, |t, brush| unsafe { call!(t, 18, &[a + h, b + h, x - h, y - h, radius, radius] => *const [f32; 6], brush => P, width => f32, 0 => usize) });
    }

    pub fn dot(&self, at: Pt, radius: f32, c: Color) {
        self.on(c, |t, b| unsafe { call!(t, 21, &[at.x, at.y, radius, radius] => *const [f32; 4], b => P) });
    }

    pub fn line(&self, a: Pt, b: Pt, width: f32, c: Color) {
        self.on(c, |t, brush| unsafe { call!(t, 15, a => Pt, b => Pt, brush => P, width => f32, self.gear.round.0 => P) });
    }

    pub fn clip(&mut self, r: Rect) {
        let r = self.snapped(r);
        if let Some((t, ..)) = &self.target {
            unsafe { call!(t, 45, &r => *const [f32; 4], 1 => u32) };
            self.clips += 1;
        }
    }
    pub fn unclip(&mut self) {
        if let Some((t, ..)) = &self.target
            && self.clips > 0
        {
            unsafe { call!(t, 46) };
            self.clips -= 1;
        }
    }

    /// Một dòng chữ, căn giữa theo chiều dọc của r, dài quá thì cắt và thêm dấu ba chấm.
    pub fn text(&self, s: &str, r: Rect, font: Font, c: Color, align: Align) {
        if s.is_empty() || r.w <= 1.0 {
            return;
        }
        let text: Vec<u16> = tidy(s).encode_utf16().map(|c| if c == 10 { 32 } else { c }).collect();
        let format = &self.gear.formats[font as usize][align as usize];
        let r = r.raw();
        self.on(c, |t, b| unsafe {
            call!(t, 27, text.as_ptr() => W, text.len() as u32 => u32, format.0 => P, &r => *const [f32; 4], b => P, 2 => u32, 0 => u32)
        });
    }

    /// Đoạn chữ tự xuống dòng. Trả về bề cao đã dùng.
    pub fn para(&self, s: &str, x: f32, y: f32, w: f32, font: Font, c: Color) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let Some(l) = self.gear.layout(s, font, true, w) else { return 0.0 };
        self.on(c, |t, b| unsafe { call!(t, 28, pt(x, self.snap(y)) => Pt, l.0 => P, b => P, 0 => u32) });
        extent(&l).1.ceil()
    }

    fn place(&self, m: [f32; 6]) {
        if let Some((t, ..)) = &self.target {
            unsafe { call!(t, 30, &m => *const [f32; 6]) };
        }
    }

    /// Biểu tượng nét mảnh, vẽ trong khung 18 điểm rồi thu phóng về size.
    pub fn glyph(&self, d: &'static str, x: f32, y: f32, size: f32, c: Color) {
        let Some(g) = self.gear.glyph(d) else { return };
        let k = size / 18.0;
        self.place([k, 0.0, 0.0, k, x, y]);
        self.on(c, |t, b| unsafe { call!(t, 22, g.0 => P, b => P, 1.5 => f32, self.gear.round.0 => P) });
        self.place([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    }

    /// Đường gấp khúc. Mỗi đoạn liền là một danh sách điểm riêng.
    pub fn poly(&self, runs: &[Vec<Pt>], width: f32, dashed: bool, c: Color) {
        let shape = self.gear.shape(|s| {
            for run in runs.iter().filter(|r| r.len() > 1) {
                s.start(run[0], false);
                run[1..].iter().for_each(|p| s.line(*p));
            }
        });
        let style = if dashed { &self.gear.dash } else { &self.gear.round };
        if let Some(g) = shape {
            self.on(c, |t, b| unsafe { call!(t, 22, g.0 => P, b => P, width => f32, style.0 => P) });
        }
    }

    /// Phần nằm giữa đường gấp khúc và đáy.
    pub fn area(&self, runs: &[Vec<Pt>], bottom: f32, c: Color) {
        let shape = self.gear.shape(|s| {
            for run in runs.iter().filter(|r| r.len() > 1) {
                s.start(pt(run[0].x, bottom), true);
                run.iter().for_each(|p| s.line(*p));
                s.line(pt(run[run.len() - 1].x, bottom));
                s.end(true);
            }
        });
        if let Some(g) = shape {
            self.on(c, |t, b| unsafe { call!(t, 23, g.0 => P, b => P, 0 => usize) });
        }
    }

    pub fn image(&mut self, img: &Pixels, r: Rect) {
        #[repr(C)]
        struct Props([u32; 2], [f32; 2]);
        let Some((t, ..)) = &self.target else { return };
        let bitmap = self.images.entry(img.data.as_ptr()).or_insert_with(|| {
            let mut p = null_mut();
            let n = img.size;
            _ = unsafe { com!(t, 4, Size::from([n, n]) => Size, img.data.as_ptr() => *const u8, n * 4 => u32, &Props([87, 1], [96.0, 96.0]) => *const Props, &mut p => *mut P) };
            Object(p)
        });
        if !bitmap.0.is_null() {
            let r = r.raw().map(|v| (v * self.scale).round() / self.scale);
            unsafe { call!(t, 26, bitmap.0 => P, &r => *const [f32; 4], 1.0 => f32, 1 => u32, 0 => usize) };
        }
    }
}

/// D2D1_SIZE_U truyền theo giá trị; mảng không đi được qua lời gọi C nên cần một kiểu riêng.
#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    w: u32,
    h: u32,
}
impl From<[u32; 2]> for Size {
    fn from(v: [u32; 2]) -> Size {
        Size { w: v[0], h: v[1] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_paths() {
        assert_eq!(svg_steps("M9 2.5a6.5 6.5 0 1 0-.5-13z"), [('M', vec![9.0, 2.5]), ('a', vec![6.5, 6.5, 0.0, 1.0, 0.0, -0.5, -13.0]), ('z', vec![])]);
    }

    #[test]
    fn names_never_turn_around() {
        assert_eq!(tidy("hoa\u{202e}fdp.exe\nhai"), "hoa\u{fffd}fdp.exe\nhai");
        assert!(matches!(tidy("chrome.exe"), Cow::Borrowed(_)));
    }

    #[test]
    fn text_is_measured() {
        let g = Gear::new().unwrap();
        assert!(g.width("Tiến trình", Font::Body) > 40.0 && g.width("Tiến trình", Font::Hero) > g.width("Tiến trình", Font::Body));
        let (one, many) = (g.height("một", Font::Body, 200.0), g.height(&"một hai ba ".repeat(20), Font::Body, 200.0));
        assert!(one > 15.0 && many > 4.0 * one, "{one} {many}");
    }
}
