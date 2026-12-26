//! Tab Dung lượng: từng ổ còn bao nhiêu chỗ, thư mục và file nào chiếm nhiều nhất. Chỉ xem, không có nút xóa.

use super::fmt::{when, whole};
use super::*;
use crate::engine::places::{self, Tip};
use crate::lang::{bytes, percent};
use crate::win::clean::Stop;
use crate::win::space::FLOOR;
use std::cell::Cell;
use std::sync::atomic::Ordering::Relaxed;

const FOLDER: &str = "M2 14V4h5l2 2h7v8z";
const PAPER: &str = "M4 2h6l4 4v10H4zM10 2v4h4";
const LOCK: &str = "M5 8h8v7H5zM6.5 8V6a2.5 2.5 0 0 1 5 0v2";
const DRIVE: &str = "M2 10l2-6h10l2 6v5H2zM2 10h14M12 12.5h1.5";
const NEXT: &str = "M7 4.5l4.5 4.5L7 13.5";
const MOST: usize = 100;

/// Kết quả đo của một ổ, đã tính sẵn những gì phải duyệt cả cây mới có.
struct Scan {
    s: crate::model::Space,
    tips: Vec<Tip>,
    large: Vec<(Vec<Str>, u64, i64)>,
}

#[derive(Default)]
pub struct Room {
    volumes: Option<Vec<Volume>>,
    drive: Str,
    scans: HashMap<Str, Rc<Scan>>,
    path: Vec<Str>, // thư mục đang xem, tính từ gốc ổ
    view: Option<&'static str>,
    busy: Option<Str>, // ổ đang đo
    seen: (u64, u64),
    stop: Arc<Stop>,
}

impl Drop for Room {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed); // đóng cửa sổ thì thôi đo
    }
}

fn full(drive: &str, path: &[Str]) -> Str {
    format!(r"{drive}\{}", path.join(r"\")).into()
}

/// Ổ còn quá ít chỗ thì Windows cập nhật lỗi và chạy chậm.
fn tight(v: &Volume) -> bool {
    v.total > 0 && v.free * 10 < v.total
}

struct Row1 {
    glyph: &'static str,
    path: Str, // để lấy biểu tượng của file chạy
    name: String,
    text: String,
    share: Option<f64>, // phần trăm so với cả thư mục
    size: u64,
    ink: Option<Color>,
    reveal: Option<Str>,
    key: String,
}

impl Ui {
    pub fn load_space(&mut self) {
        self.work(
            |a| a.src.volumes(),
            |ui, l| {
                if !l.iter().any(|v| v.name == ui.room.drive) {
                    ui.room.drive = l.iter().find(|v| v.system).or(l.first()).map(|v| v.name.clone()).unwrap_or_default();
                }
                ui.room.volumes = Some(l);
                ui.redraw();
            },
        );
    }

    fn measure(&mut self) {
        if self.room.busy.is_some() {
            return;
        }
        let drive = self.room.drive.clone();
        self.room.stop = Default::default();
        (self.room.busy, self.room.seen) = (Some(drive.clone()), (0, 0));
        let (stop, send, last) = (self.room.stop.clone(), self.line(), Cell::new(Instant::now()));
        self.work(
            move |a| {
                let seen = |files, bytes| {
                    if last.get().elapsed().as_millis() > 150 {
                        last.set(Instant::now());
                        send(Box::new(move |ui| {
                            ui.room.seen = (files, bytes);
                            ui.redraw();
                        }));
                    }
                };
                let s = a.space(&drive, &stop, &seen)?;
                Ok((places::tips(&s), places::largest(&s, MOST), s))
            },
            |ui, r: Result<_, Fail>| {
                ui.room.busy = None;
                match r {
                    Ok((tips, large, s)) => {
                        if s.volume.name == ui.room.drive {
                            ui.room.path.clear();
                            ui.scroll_to(VIEW, 0.0);
                        }
                        ui.room.scans.insert(s.volume.name.clone(), Rc::new(Scan { s, tips, large }));
                        ui.load_space();
                    }
                    Err(e) if !ui.room.stop.load(Relaxed) => ui.say(tr(&format!("errors.{}", e.code()))),
                    Err(_) => {}
                }
                ui.redraw();
            },
        );
        self.redraw();
    }

    /// Lên thư mục mẹ. Trả về đúng nếu lên được.
    pub fn space_up(&mut self) -> bool {
        let up = self.room.view.unwrap_or("tree") == "tree" && self.room.path.pop().is_some();
        if up {
            self.scroll_to(VIEW, 0.0);
        }
        up
    }

    pub fn draw_space(&mut self, r: Rect) {
        let top = self.area(VIEW, r);
        let (x, w) = (r.x + 18.0, (r.w - 42.0).min(1000.0));
        let mut y = r.y + 18.0 - top;
        let volumes = self.room.volumes.clone().unwrap_or_default();
        y = self.drive_cards(x, y, w, &volumes);
        if let Some(v) = volumes.iter().find(|v| v.name == self.room.drive) {
            y = self.drive_part(x, y, w, v);
        } else if self.room.volumes.is_some() {
            y = self.fine(x, y, w, tr("space.noDrive"));
        }
        self.area_end(VIEW, y + top - r.y + 24.0);
    }

    fn drive_cards(&mut self, x: f32, y: f32, w: f32, list: &[Volume]) -> f32 {
        const GAP: f32 = 10.0;
        const TALL: f32 = 84.0;
        let p = self.p;
        let across = ((w + GAP) / 240.0).floor().max(1.0) as usize;
        let each = ((w + GAP) / across as f32 - GAP).min(320.0);
        for (i, v) in list.iter().enumerate() {
            let c = rect(x + (i % across) as f32 * (each + GAP), y + (i / across) as f32 * (TALL + GAP), each, TALL);
            let key = format!("drive:{}", v.name);
            let on = v.name == self.room.drive;
            if on || self.look(&key).hot {
                self.c.round(c, 6.0, if on { p.select } else { p.hover });
            }
            self.c.frame(c, 6.0, if on { 1.5 } else { 1.0 }, if on { p.accent } else { p.line });
            self.c.glyph(DRIVE, c.x + 12.0, c.y + 11.0, 18.0, if on { p.accent } else { p.muted });
            let name = if v.label.is_empty() { tf!("space.drive", v.name) } else { format!("{} ({})", v.label, v.name) };
            self.c.text(&name, rect(c.x + 38.0, c.y + 10.0, c.w - 50.0, 20.0), Font::Bold, p.ink, Align::Left);
            let used = (v.total - v.free.min(v.total)) as f64 / v.total.max(1) as f64;
            let bar = rect(c.x + 12.0, c.y + 38.0, c.w - 24.0, 8.0);
            let tone = if tight(v) { p.danger } else { p.accent };
            self.c.round(bar, 4.0, alpha(p.muted, 0.22));
            self.c.round(rect(bar.x, bar.y, (bar.w * used as f32).max(8.0), bar.h), 4.0, tone);
            let free = tf!(if tight(v) { "space.tight" } else { "space.free" }, bytes(v.free as f64), bytes(v.total as f64));
            self.c.text(&free, rect(c.x + 12.0, c.y + 54.0, c.w - 24.0, 18.0), Font::Small, if tight(v) { p.danger } else { p.muted }, Align::Left);
            let name1 = v.name.clone();
            let h = self.push(c, &key, move |ui| {
                if ui.room.drive != name1 {
                    ui.room.drive = name1.clone();
                    ui.room.path.clear();
                    ui.scroll_to(VIEW, 0.0);
                }
            });
            h.name = format!("{name}. {free}");
        }
        y + list.len().div_ceil(across) as f32 * (TALL + GAP)
    }

    fn drive_part(&mut self, x: f32, y: f32, w: f32, v: &Volume) -> f32 {
        let p = self.p;
        let used = v.total - v.free.min(v.total);
        let mine = self.room.busy.as_ref() == Some(&v.name);
        let scan = self.room.scans.get(&v.name).cloned();
        let seen = self.room.seen;
        let (title, note) = match (&scan, mine) {
            (_, true) => (tf!("space.doing", v.name), tf!("space.seen", whole(seen.0 as f64), bytes(seen.1 as f64), bytes(used as f64))),
            (Some(k), _) => (tf!("space.used", bytes(used as f64), v.name), tf!("space.done", whole(k.s.root.files as f64), when(k.s.at))),
            _ => (tf!("space.used", bytes(used as f64), v.name), tr("space.idle").into()),
        };
        let button = tr(if self.room.busy.is_some() {
            "space.stop"
        } else if scan.is_some() {
            "space.again"
        } else {
            "space.start"
        });
        let mut y = self.verdict(x, y, w, &title, &note, false, button, "measure", |ui| {
            if ui.room.busy.is_some() { ui.room.stop.store(true, Relaxed) } else { ui.measure() }
        });
        if mine {
            let part = (seen.1 as f64 / used.max(1) as f64).min(1.0) as f32;
            self.c.round(rect(x, y - 6.0, w, 6.0), 3.0, alpha(p.muted, 0.22));
            self.c.round(rect(x, y - 6.0, (w * part).max(6.0), 6.0), 3.0, p.accent);
            y += 16.0;
        }
        let Some(scan) = scan else { return y };
        self.c.hline(x, y, w, p.line);
        y += 14.0;
        let view = self.room.view.unwrap_or("tree");
        let names = ["tree", "large", "lean"].map(|k| (k, tr(&format!("space.view.{k}"))));
        self.choices(x, y + 16.0, &names, view, |ui, k| {
            ui.room.view = Some(k);
            ui.scroll_to(VIEW, 0.0);
        });
        y += 44.0;
        match view {
            "large" => self.large_part(x, y, w, v, &scan),
            "lean" => self.lean_part(x, y, w, v, &scan),
            _ => self.tree_part(x, y, w, v, &scan),
        }
    }

    fn tree_part(&mut self, x: f32, mut y: f32, w: f32, v: &Volume, scan: &Scan) -> f32 {
        let p = self.p;
        let mut here = &scan.s.root;
        for n in &self.room.path {
            let Some(next) = here.inside.iter().find(|i| i.name == *n) else { break };
            here = next;
        }
        // Đường đi từ gốc ổ, bấm vào tên nào thì về thư mục đó.
        let path = self.room.path.clone();
        let mut cx = x;
        for i in 0..=path.len() {
            let name = if i == 0 { &v.name } else { &path[i - 1] };
            let tw = self.c.gear.width(name, Font::Body).min(260.0);
            if i > 0 && cx + tw > x + w {
                (cx, y) = (x, y + 24.0);
            }
            if i == path.len() {
                self.c.text(name, rect(cx, y, tw + 14.0, 20.0), Font::Bold, p.ink, Align::Left);
            } else {
                self.link(name, cx, y, tw + 1.0, p.accent, &format!("crumb:{i}"), move |ui| {
                    ui.room.path.truncate(i);
                    ui.scroll_to(VIEW, 0.0);
                });
                self.c.glyph(NEXT, cx + tw + 5.0, y + 4.0, 12.0, p.muted);
            }
            cx += tw + 22.0;
        }
        y += 28.0;
        let total = if path.is_empty() { scan.s.volume.total - scan.s.volume.free.min(scan.s.volume.total) } else { here.bytes };
        let share = |b: u64| Some(b as f64 * 100.0 / total.max(1) as f64);
        let mut low: Vec<String> = path.iter().map(|n| n.to_lowercase()).collect();
        for i in &here.inside {
            low.push(i.name.to_lowercase());
            let kind = places::kind(&low, i, v.system);
            low.pop();
            let mut at = path.clone();
            at.push(i.name.clone());
            let file = full(&v.name, &at);
            let text = match kind {
                Some(k) => tr(&format!("place.{k}")).into(),
                None if i.dir => tf!("space.files", whole(i.files as f64)),
                None => tf!("space.changed", when(i.at)),
            };
            let row = Row1 {
                glyph: if i.dir { FOLDER } else { PAPER },
                path: if i.dir { Str::default() } else { file.clone() },
                name: i.name.to_string(),
                text,
                share: share(i.bytes),
                size: i.bytes,
                ink: i.dir.then_some(p.accent),
                key: format!("place:{file}"),
                reveal: Some(file),
            };
            // Bên trong toàn thứ nhỏ thì không có gì để xem tiếp.
            let go = i.inside.first().map(|_| at);
            y = self.space_row(x, y, w, row, go);
        }
        let big: u64 = here.inside.iter().map(|i| i.bytes).sum();
        let small = here.bytes.saturating_sub(big);
        let plain = |key: &str, name: &str, text: String, size: u64| Row1 {
            glyph: if key == "hidden" { LOCK } else { PAPER },
            path: Str::default(),
            name: name.into(),
            text,
            share: share(size),
            size,
            ink: None,
            reveal: None,
            key: format!("rest:{key}"),
        };
        if small > 0 {
            let n = here.files - here.inside.iter().map(|i| i.files).sum::<u64>();
            y = self.space_row(x, y, w, plain("small", tr("space.small"), tf!("space.smallNote", whole(n as f64), bytes(FLOOR as f64)), small), None);
        }
        let hidden = total.saturating_sub(here.bytes);
        if path.is_empty() && hidden >= FLOOR {
            y = self.space_row(x, y, w, plain("hidden", tr("space.hidden"), tf!("space.hiddenNote", whole(scan.s.blind as f64)), hidden), None);
        }
        y
    }

    fn large_part(&mut self, x: f32, mut y: f32, w: f32, v: &Volume, scan: &Scan) -> f32 {
        if scan.large.is_empty() {
            return self.fine(x, y, w, &tf!("space.noLarge", bytes(FLOOR as f64)));
        }
        for (path, size, at) in &scan.large {
            let file = full(&v.name, path);
            let dir = full(&v.name, &path[..path.len() - 1]);
            // File của Windows cũng nằm trong danh sách này, nên phải nói ngay nó là gì.
            let low: Vec<String> = path.iter().map(|n| n.to_lowercase()).collect();
            let what = places::kind(&low, &Place::default(), v.system).map(|k| tr(&format!("place.{k}")).to_string());
            let row = Row1 {
                glyph: PAPER,
                path: file.clone(),
                name: path.last().unwrap().to_string(),
                text: format!("{dir}   {}", what.unwrap_or_else(|| tf!("space.changed", when(*at)))),
                share: None,
                size: *size,
                ink: None,
                key: format!("large:{file}"),
                reveal: Some(file),
            };
            y = self.space_row(x, y, w, row, None);
        }
        y
    }

    fn lean_part(&mut self, x: f32, mut y: f32, w: f32, v: &Volume, scan: &Scan) -> f32 {
        const EACH: usize = 5;
        y = self.fine(x, y - 6.0, w, tr(if scan.tips.is_empty() { "space.noLean" } else { "space.leanNote" }));
        for t in &scan.tips {
            let size = bytes(t.bytes as f64);
            let sw = self.c.gear.width(&size, Font::Head) + 12.0;
            self.c.text(&size, rect(x + w - sw, y + 20.0, sw, 22.0), Font::Head, self.p.ink, Align::Right);
            y = self.heading_in(x, y, w, tr(&format!("place.{}", t.key)), tr(&format!("place.{}.do", t.key)), w - sw - 12.0);
            for (path, size) in t.places.iter().take(EACH) {
                let file = full(&v.name, path);
                let is_file = ["disc", "disk", "hiberfil"].contains(&t.key);
                let row = Row1 {
                    glyph: if is_file { PAPER } else { FOLDER },
                    path: Str::default(),
                    name: path.last().unwrap().to_string(),
                    text: file.to_string(),
                    share: None,
                    size: *size,
                    ink: None,
                    key: format!("lean:{file}"),
                    reveal: Some(file),
                };
                y = self.space_row(x, y, w, row, (!is_file).then(|| path.clone()));
            }
            if t.places.len() > EACH {
                let rest: u64 = t.places[EACH..].iter().map(|p| p.1).sum();
                y = self.fine(x, y + 2.0, w, &tf!("space.more", t.places.len() - EACH, bytes(rest as f64)));
            }
            let go = match t.key {
                "bin" | "temp" => Some((Sweep.name(), Rc::new(|ui: &mut Ui| ui.go(Sweep)) as Go)),
                "winold" | "updates" => Some((tr("sweep.storage"), Rc::new(|ui: &mut Ui| ui.settings("storage")) as Go)),
                _ => None,
            };
            if let Some((text, go)) = go {
                self.button(text, x, y + 8.0, Style::Line, true, &format!("lean:{}", t.key), move |ui| go(ui));
                y += 44.0;
            }
            y += 12.0;
        }
        y
    }

    /// Một dòng: hình, tên, lời giải thích, thanh phần trăm, dung lượng và nút mở thư mục. go là đường dẫn để vào xem tiếp.
    fn space_row(&mut self, x: f32, y: f32, w: f32, l: Row1, go: Option<Vec<Str>>) -> f32 {
        const TALL: f32 = 48.0;
        let r = rect(x, y, w, TALL);
        if r.meet(&self.clip).h <= 0.0 {
            return y + TALL;
        }
        let p = self.p;
        let open = format!("open:{}", l.key);
        if go.is_some() && (self.look(&l.key).hot || self.look(&open).hot) {
            self.c.round(r, 5.0, p.hover);
        }
        let mid = y + TALL / 2.0;
        self.icon_or(&l.path, rect(x + 8.0, mid - 10.0, 20.0, 20.0), l.ink.unwrap_or(p.muted), Some(l.glyph));
        let right = x + w - 44.0;
        self.c.text(&bytes(l.size as f64), rect(right - 90.0, y, 84.0, TALL), Font::Bold, p.ink, Align::Right);
        let mut end = right - 100.0;
        if let Some(s) = l.share.filter(|_| w > 520.0) {
            let bar = rect(end - 170.0, mid - 4.0, 110.0, 8.0);
            self.c.round(bar, 4.0, alpha(p.muted, 0.22));
            self.c.round(rect(bar.x, bar.y, (bar.w * (s as f32 / 100.0).min(1.0)).max(3.0), bar.h), 4.0, p.accent);
            let part = if s < 0.05 { format!("<{}", percent(0.1)) } else { percent(s) };
            self.c.text(&part, rect(end - 56.0, y, 52.0, TALL), Font::Body, p.muted, Align::Right);
            end -= 186.0;
        }
        let room = end - x - 38.0;
        let nw = (self.c.gear.width(&l.name, Font::Bold) + 1.0).min(room - 16.0);
        self.c.text(&l.name, rect(x + 38.0, y + 5.0, nw, 20.0), Font::Bold, p.ink, Align::Left);
        if go.is_some() {
            self.c.glyph(NEXT, x + 41.0 + nw, y + 9.0, 12.0, p.muted);
        }
        self.c.text(&l.text, rect(x + 38.0, y + 24.0, room, 18.0), Font::Body, p.muted, Align::Left);
        self.c.hline(x, y + TALL - 1.0, w, p.veil);
        if let Some(path) = go {
            let h = self.push(r, &l.key, move |ui| {
                (ui.room.path, ui.room.view) = (path.clone(), Some("tree"));
                ui.scroll_to(VIEW, 0.0);
            });
            h.name = l.name.clone();
        }
        if let Some(path) = l.reveal {
            let b = rect(x + w - 40.0, mid - 16.0, 32.0, 32.0);
            if self.look(&open).hot {
                self.c.round(b, 5.0, p.veil);
            }
            self.c.glyph("M10 3h5v5M15 3 8.5 9.5M7 4H3v11h11v-4", b.x + 8.0, b.y + 8.0, 16.0, p.muted);
            let h = self.push(b, &open, move |ui| ui.reveal(path.clone()));
            (h.tip, h.name) = (tr("reveal").into(), format!("{}: {}", tr("reveal"), l.name));
        }
        y + TALL
    }
}
