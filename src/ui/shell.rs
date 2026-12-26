//! Phần khung quanh nội dung: đầu cửa sổ, thanh bên, thanh lệnh, lời nhắc, và các lệnh trên mục đang chọn.

use super::Tab::*;
use super::lines::*;
use super::*;
use crate::app::act::Act;
use crate::engine::checkup::is_wsl;
use crate::lang::{bits, percent};
use crate::win::ffi::*;
use crate::win::window::Icon;

pub const TICK: &str = "M3.5 9.5l3.5 3.5 7.5-8";
const TOP: f32 = 48.0;
pub const CAPTION: f32 = 46.0; // bề rộng mỗi nút thu nhỏ, phóng to, đóng

impl Tab {
    fn glyph(self) -> &'static str {
        match self {
            Check => "M9 2.5a6.5 6.5 0 1 0 6.2 4.5M6 9l2.5 2.5L15.5 4",
            Sweep => "M10.5 2.5 8 9.5M5 9.5h7l1.5 6H3.5zM7 12.5v3M10 12.5v3",
            Space => "M2 10l2-6h10l2 6v5H2zM2 10h14M12 12.5h1.5",
            Procs => "M3 3h5v5H3zM11 3h4v5h-4zM3 11h5v4H3zM11 11h4v4h-4z",
            Perf => "M2 10h3l2-6 4 11 2-5h3",
            Boot => "M9 2v7M5 4.5a6 6 0 1 0 8 0",
            Services => "M9 6.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM9 2v2M9 14v2M2 9h2M14 9h2M4 4l1.5 1.5M12.5 12.5 14 14M14 4l-1.5 1.5M5.5 12.5 4 14",
            Tasks => "M9 2.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM9 5v4l3 2",
            Safety => "M9 2l6 2v5c0 3.5-2.5 5.8-6 7-3.5-1.2-6-3.5-6-7V4z",
            Hardware => "M5 5h8v8H5zM7 2v3M11 2v3M7 13v3M11 13v3M2 7h3M2 11h3M13 7h3M13 11h3",
            Details => "M3 4h1M7 4h8M3 9h1M7 9h8M3 14h1M7 14h8",
            History => "M3 9a6 6 0 1 0 2-4.5M3 3v3h3M9 6v3.5l2.5 1.5",
        }
    }

    /// Các bộ lọc, theo thứ tự hiện ra.
    fn filters(self) -> &'static [&'static str] {
        match self {
            Procs => &["all", "risky", "active", "other", "unsigned", "remote"],
            Details => &["all", "active", "other", "unsigned", "remote"],
            Services => &["all", "running", "other", "unknown", "core", "security", "remote", "windows", "background", "app"],
            Boot => &["all", "on", "off", "unknown", "background", "app"],
            Tasks => &["all", "other", "on", "off", "hidden", "unknown", "background"],
            Safety => &["all", "danger", "warn", "trusted"],
            Hardware => &["all", "issue"],
            History => &["all", "open"],
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Stop,
    Suspend,
    Resume,
    Wsl,
    Enable,
    Disable,
    Discard,
    Start,
    Halt,
    Mode,
    Undo,
    Trust,
    Untrust,
    GoItem,
    GoProc,
    GoDetails,
    Reveal,
    Copy,
}
use Cmd::*;

const CROSS: &str = "M4 4l10 10M14 4 4 14";
const PLAY: &str = "M6 4l8 5-8 5z";
const ARROW: &str = "M3 9h11M10 5l4 4-4 4";
const POWER: &str = "M9 2v7M5 4.5a6 6 0 1 0 8 0";

impl Cmd {
    fn parts(self) -> (&'static str, &'static str) {
        match self {
            Stop => ("stop", CROSS),
            Suspend => ("suspend", "M6 4v10M12 4v10"),
            Resume => ("resume", PLAY),
            Wsl => ("wsl", CROSS),
            Enable => ("enable", "M3 9.5l4 4 8-9"),
            Disable => ("disable", CROSS),
            Discard => ("discard", "M3 5h12M7 5V3h4v2M5 5l1 10h6l1-10"),
            Start => ("start", PLAY),
            Halt => ("halt", "M5 5h8v8H5z"),
            Mode => ("mode", POWER),
            Undo => ("undo", "M6 4 3 7l3 3M3 7h7a4 4 0 0 1 0 8H7"),
            Trust => ("trust", "M9 2l6 2v5c0 3.5-2.5 5.8-6 7-3.5-1.2-6-3.5-6-7V4zM6 9l2 2 4-4"),
            Untrust => ("untrust", "M9 2l6 2v5c0 3.5-2.5 5.8-6 7-3.5-1.2-6-3.5-6-7V4zM7 7l4 4M11 7l-4 4"),
            GoItem => ("goItem", ARROW),
            GoProc => ("goProc", ARROW),
            GoDetails => ("goDetails", ARROW),
            Reveal => ("reveal", "M2 14V4h5l2 2h7v8z"),
            Copy => ("copy", ""),
        }
    }
}

impl Ui {
    // ---- Khung ----

    pub fn frame(&mut self) {
        let (w, h) = self.size;
        let p = self.p;
        self.search = Rect::default();
        self.draw_top();
        let slim = self.folded || w < 1000.0;
        let nav = if slim { 56.0 } else { 212.0 };
        self.draw_nav(rect(0.0, TOP, nav, h - TOP), slim);

        // Góc trên trái của phần nội dung bo tròn, còn cạnh phải và cạnh dưới liền với cửa sổ.
        let page = rect(nav, TOP, w - nav, h - TOP);
        self.c.clip(page);
        let big = rect(page.x, page.y, page.w + 20.0, page.h + 20.0);
        self.c.round(big, 8.0, p.surface);
        self.c.frame(big, 8.0, 1.0, p.line);
        self.c.unclip();

        let mut y = self.draw_bar(page);
        y = self.draw_banners(page, y);
        self.c.hline(page.x + 1.0, y, page.w, p.line);
        y += 1.0;
        let mut body = rect(page.x + 1.0, y, page.w - 1.0, h - y);
        if self.tab.listed() && self.grid().is_some_and(|g| g.line().is_some()) {
            if w < 760.0 {
                let top = rect(body.x, body.y, body.w, (body.h * 0.45).round());
                self.draw_pane(top);
                self.c.hline(body.x, top.bottom(), body.w, p.line);
                body = rect(body.x, top.bottom() + 1.0, body.w, body.h - top.h - 1.0);
            } else {
                let side = if w < 1000.0 { 300.0 } else { 330.0 };
                body.w -= side;
                self.c.vline(body.right(), body.y, body.h, p.line);
                self.draw_pane(rect(body.right() + 1.0, body.y, side - 1.0, body.h));
            }
        }
        match self.tab {
            Perf => self.draw_perf(body),
            Check => self.draw_check(body),
            Sweep => self.draw_sweep(body),
            Space => self.draw_space(body),
            _ => self.draw_grid(body),
        }
    }

    fn square(&mut self, r: Rect, glyph: &'static str, key: &str, tip: &str, go: impl Fn(&mut Ui) + 'static) {
        if self.look(key).hot {
            self.c.round(r, 5.0, self.p.veil);
        }
        self.c.glyph(glyph, r.x + (r.w - 18.0) / 2.0, r.y + (r.h - 18.0) / 2.0, 18.0, self.p.ink);
        let h = self.push(r, key, go);
        (h.tip, h.name) = (tip.into(), tip.into());
    }

    fn draw_top(&mut self) {
        let p = self.p;
        let w = self.size.0;
        self.square(rect(8.0, 6.0, 38.0, 36.0), "M3 5h12M3 9h12M3 13h12", "fold", tr("fold"), |ui| {
            ui.folded = !ui.folded;
            let v = if ui.folded { "1" } else { "0" };
            ui.save("fold", v);
        });
        let mut x = 56.0;
        if let Some(l) = self.logo.clone() {
            self.c.image(&l, rect(x, 14.0, 20.0, 20.0));
        }
        x += 30.0;
        if w >= 1000.0 {
            self.c.text("S-ware", rect(x, 0.0, 70.0, TOP), Font::Bold, p.ink, Align::Left);
            x += 70.0;
        }
        if self.demo {
            x += self.tag(tr("demo"), x, TOP / 2.0, 200.0, p.warn, p.warn_bg) + 10.0;
        }
        let end = w - 3.0 * CAPTION - 8.0;
        let mut vitals: Vec<usize> = if w < 760.0 { vec![] } else { vec![0, 1, 2, 3] };
        vitals.retain(|v| !(*v == 2 && w < 1160.0 || *v == 3 && w < 1000.0));
        let need: f32 = vitals.iter().map(|v| if *v == 3 { 132.0 } else { 108.0 }).sum();
        let room = (end - need - x - 16.0).clamp(120.0, 340.0);
        let r = rect(x, 8.0, room, 32.0);
        let listed = self.tab.listed();
        self.c.round(r, 5.0, if listed { p.surface } else { mix(p.surface, p.bg, 0.5) });
        self.c.frame(r, 5.0, 1.0, p.line);
        self.c.hline(r.x + 3.0, r.bottom() - 1.0, r.w - 6.0, alpha(p.muted, if listed { 1.0 } else { 0.4 }));
        self.c.glyph(
            "M8 3.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM11.3 11.3 15 15",
            r.x + 10.0,
            r.y + 8.0,
            16.0,
            alpha(p.muted, if listed { 1.0 } else { 0.5 }),
        );
        if listed {
            self.search = r;
        } else {
            self.c.text(tr("search"), rect(r.x + 34.0, r.y, r.w - 44.0, r.h), Font::Body, alpha(p.muted, 0.6), Align::Left);
        }
        self.drag_zone = rect(0.0, 0.0, end, TOP);
        let mut x = end - need;
        for v in vitals {
            let wide = if v == 3 { 132.0 } else { 108.0 };
            self.draw_vital(v, rect(x, 4.0, wide - 2.0, 40.0));
            x += wide;
        }
        self.draw_caption();
    }

    /// Ba nút của cửa sổ. Tự vẽ nhưng Windows vẫn nhận ra chúng, nên bảng chọn chỗ ghép cửa sổ vẫn hiện khi rê vào nút phóng to.
    fn draw_caption(&mut self) {
        let p = self.p;
        let (hot, held, zoomed) = window::caption(self.hwnd);
        for i in 0..3 {
            let r = rect(self.size.0 - (3 - i) as f32 * CAPTION, 0.0, CAPTION, 32.0);
            let here = hot == Some(i);
            let mut ink = p.ink;
            if here && i == 2 {
                self.c.fill(r, if held { rgb(0xb4271b) } else { rgb(0xc42b1c) });
                ink = rgb(0xffffff);
            } else if here {
                self.c.fill(r, if held { alpha(p.veil, 1.6) } else { p.veil });
            }
            let (x, y) = (r.x + r.w / 2.0, 16.0);
            match i {
                0 => self.c.hline(x - 5.0, y, 10.0, ink),
                1 if zoomed => {
                    self.c.frame(rect(x - 5.0, y - 3.0, 8.0, 8.0), 1.0, 1.0, ink);
                    self.c.line(pt(x - 2.5, y - 5.0), pt(x + 4.5, y - 5.0), 1.0, ink);
                    self.c.line(pt(x + 5.0, y - 4.5), pt(x + 5.0, y + 2.5), 1.0, ink);
                }
                1 => self.c.frame(rect(x - 5.0, y - 5.0, 10.0, 10.0), 1.0, 1.0, ink),
                _ => {
                    self.c.line(pt(x - 4.5, y - 4.5), pt(x + 4.5, y + 4.5), 1.0, ink);
                    self.c.line(pt(x + 4.5, y - 4.5), pt(x - 4.5, y + 4.5), 1.0, ink);
                }
            }
        }
    }

    fn draw_vital(&mut self, i: usize, r: Rect) {
        let p = self.p;
        let key = ["vital.cpu", "vital.mem", "vital.disk", "vital.net"][i];
        let now = self.st.now.clone();
        let value = match i {
            0 => percent(now.cpu),
            1 => percent(now.mem),
            2 => percent(now.disks.iter().map(|d| d[0]).fold(0.0, f64::max)),
            _ => bits(now.nets.iter().map(|n| n[0] + n[1]).sum()),
        };
        if self.look(key).hot {
            self.c.round(r, 5.0, p.veil);
        }
        let tone = [p.cpu, p.mem, p.disk, p.net][i];
        let of = move |x: &Point| match i {
            0 => x.cpu,
            1 => x.mem,
            2 => x.disks.iter().map(|d| d[0]).fold(0.0, f64::max),
            _ => x.nets.iter().map(|n| n[0] + n[1]).sum(),
        };
        let chart = rect(r.x + 8.0, r.y + 7.0, 40.0, 26.0);
        let top = if i == 3 { self.peak(125_000.0, |x, f| f(of(x))) } else { 100.0 };
        self.spark(chart, tone, top, of);
        self.c.hline(chart.x, chart.bottom(), chart.w, tone);
        self.c.text(tr(key), rect(r.x + 56.0, r.y + 4.0, r.w - 58.0, 16.0), Font::Small, p.muted, Align::Left);
        self.c.text(&value, rect(r.x + 56.0, r.y + 19.0, r.w - 58.0, 16.0), Font::SmallBold, p.ink, Align::Left);
        let h = self.push(r, key, move |ui| {
            ui.perf.device = ["cpu", "mem", "disk0", "net0"][i].into();
            ui.go(Perf);
        });
        (h.tip, h.name) = (Perf.name().into(), format!("{} {value}", tr(key)));
    }

    fn nav_item(&mut self, r: Rect, slim: bool, glyph: &'static str, text: &str, tip: &str, on: bool, key: &str, go: impl Fn(&mut Ui) + 'static) {
        let p = self.p;
        if on || self.look(key).hot {
            self.c.round(r, 5.0, p.veil);
        }
        if on {
            self.c.round(rect(r.x, r.y + 10.0, 3.0, r.h - 20.0), 1.5, p.accent);
        }
        self.c.glyph(glyph, r.x + 11.0, r.y + 9.0, 18.0, if on { p.accent } else { p.ink });
        if !slim {
            self.c.text(text, rect(r.x + 42.0, r.y, r.w - 46.0, r.h), if on { Font::Bold } else { Font::Body }, p.ink, Align::Left);
        }
        let h = self.push(r, key, go);
        (h.tip, h.name) = (if slim { format!("{text}\n{tip}").trim_end().into() } else { tip.into() }, text.into());
    }

    fn draw_nav(&mut self, r: Rect, slim: bool) {
        let p = self.p;
        let foot = 2.0 * 38.0 + 10.0;
        let list = rect(r.x, r.y, r.w, (r.h - foot).max(0.0));
        let top = self.area(NAVS, list);
        let (x, w) = (r.x + 8.0, r.w - 16.0);
        let mut y = r.y + 4.0 - top;
        for (i, group) in NAV.into_iter().enumerate() {
            if i > 0 {
                self.c.hline(x, y + 5.0, w, alpha(p.veil, 1.5));
                y += 13.0;
            }
            for t in group {
                let t = *t;
                self.nav_item(rect(x, y, w, 36.0), slim, t.glyph(), t.name(), "", self.tab == t, t.key(), move |ui| ui.go(t));
                y += 38.0;
            }
        }
        self.area_end(NAVS, y + top - r.y);
        let y = r.bottom() - foot + 4.0;
        const GLOBE: &str = "M9 2.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM2.5 9h13M9 2.5c-4 4-4 9 0 13M9 2.5c4 4 4 9 0 13";
        const HALF: &str = "M9 2.5a6.5 6.5 0 1 0 0 13zM9 2.5a6.5 6.5 0 0 1 0 13";
        // Hai nút ghi thứ đang dùng, giống mọi cài đặt khác; bấm vào thì được gì nằm ở lời nhắc khi rê chuột.
        self.nav_item(rect(x, y, w, 36.0), slim, GLOBE, tr("nowLang"), tr("toOther"), false, "lang", |ui| {
            let next = if lang::vietnamese() { "en" } else { "vi" };
            lang::set(next);
            ui.save("lang", next);
            window::set_search_hint(ui.hwnd);
            ui.stale();
        });
        let dark = p.dark;
        let (now, to) = if dark { (tr("nowTheme.dark"), tr("toTheme.light")) } else { (tr("nowTheme.light"), tr("toTheme.dark")) };
        self.nav_item(rect(x, y + 38.0, w, 36.0), slim, HALF, now, to, false, "theme", move |ui| {
            ui.p = if dark { &LIGHT } else { &DARK };
            ui.save("theme", if dark { "light" } else { "dark" });
            window::paint_frame(ui.hwnd, !dark);
            ui.redraw();
        });
    }

    /// Tên tab, cách xếp nhóm, lệnh và bộ lọc. Trả về cạnh dưới.
    fn draw_bar(&mut self, page: Rect) -> f32 {
        let p = self.p;
        let (y, tall) = (page.y + 1.0, 54.0);
        let g = self.c.gear.clone();
        let mid = y + 28.0;
        let title = self.tab.name();
        let w = g.width(title, Font::Title);
        self.c.text(title, rect(page.x + 18.0, mid - 16.0, w, 32.0), Font::Title, p.ink, Align::Left);
        let mut left = page.x + 18.0 + w + 16.0;
        if self.tab == Procs {
            let texts = ["app", "time"].map(|k| (k, tr(&format!("views.{k}"))));
            let now = if self.by_time { "time" } else { "app" };
            left += self.choices(left, mid, &texts, now, |ui, k| {
                ui.by_time = k == "time";
                ui.save("group", k);
                ui.scroll_to(VIEW, 0.0);
                ui.stale();
            }) + 14.0;
        }
        if !self.tab.listed() {
            return y + tall;
        }
        // Từ phải sang trái: bộ lọc, rồi các lệnh. Không đủ chỗ thì lệnh chỉ còn biểu tượng.
        let mut x = page.right() - 14.0;
        let which = tr(&format!("filters.{}.{}", self.tab.key(), self.filter_of(self.tab)));
        let fw = g.width(which, Font::Body) + 38.0;
        let r = rect(x - fw, mid - 16.0, fw, 32.0);
        self.c.frame(r, 5.0, 1.0, if self.look("filter").hot { p.muted } else { p.line });
        self.c.text(which, rect(r.x + 10.0, r.y, r.w - 32.0, r.h), Font::Body, p.ink, Align::Left);
        self.c.glyph("M5 7l4 4 4-4", r.right() - 24.0, r.y + 8.0, 16.0, p.muted);
        let show = tr("show");
        let sw = g.width(show, Font::Body);
        self.c.text(show, rect(r.x - sw - 8.0, r.y, sw, r.h), Font::Body, p.muted, Align::Left);
        let h = self.push(r, "filter", move |ui| {
            let tab = ui.tab;
            let now = ui.filter_of(tab);
            let items = tab
                .filters()
                .iter()
                .map(|k| MenuItem {
                    text: tr(&format!("filters.{}.{k}", tab.key())).into(),
                    on: true,
                    ticked: Some(*k == now),
                    go: Rc::new(move |ui| {
                        ui.filter.insert(tab, k);
                        ui.scroll_to(VIEW, 0.0);
                        ui.stale();
                    }),
                })
                .collect();
            ui.show_menu(pt(r.x, r.bottom() + 4.0), items);
        });
        h.name = format!("{show}: {which}");
        x = r.x - sw - 18.0;
        let cmds = self.commands(self.picked().as_ref());
        let wide = |c: Cmd| g.width(tr(c.parts().0), Font::Body) + 46.0;
        let slim = cmds.iter().map(|c| wide(c.0) + 4.0).sum::<f32>() > x - left;
        for (c, on) in cmds.into_iter().rev() {
            let (key, glyph) = c.parts();
            let w = if slim { 38.0 } else { wide(c) };
            x -= w;
            let r = rect(x, mid - 16.0, w, 32.0);
            let k = format!("cmd:{key}");
            let on = on && !self.asking;
            if on && self.look(&k).hot {
                self.c.round(r, 5.0, p.hover);
            }
            let ink = if on { p.ink } else { alpha(p.muted, 0.6) };
            self.c.glyph(glyph, r.x + 11.0, r.y + 8.0, 16.0, ink);
            if !slim {
                self.c.text(tr(key), rect(r.x + 35.0, r.y, r.w - 38.0, r.h), Font::Body, ink, Align::Left);
            }
            if on {
                let h = self.push(r, &k, move |ui| ui.run(c));
                h.name = tr(key).into();
                if slim {
                    h.tip = tr(key).into();
                }
            }
            x -= 4.0;
        }
        y + tall
    }

    /// Vài cách xem đứng cạnh nhau, chọn một. Trả về bề rộng.
    pub fn choices(&mut self, x: f32, mid: f32, list: &[(&'static str, &'static str)], now: &str, go: fn(&mut Ui, &'static str)) -> f32 {
        let p = self.p;
        let ws: Vec<f32> = list.iter().map(|t| self.c.gear.width(t.1, Font::Bold) + 24.0).collect();
        let all = ws.iter().sum::<f32>() + 4.0;
        self.c.round(rect(x, mid - 16.0, all, 32.0), 6.0, p.hover);
        let mut at = x + 2.0;
        for ((k, text), w) in list.iter().copied().zip(ws) {
            let r = rect(at, mid - 14.0, w, 28.0);
            let key = format!("view:{k}");
            if k == now {
                self.c.round(r, 4.0, p.surface);
                self.c.frame(r, 4.0, 1.0, p.line);
            }
            let ink = if k == now || self.look(&key).hot { p.ink } else { p.muted };
            self.c.text(text, r, if k == now { Font::Bold } else { Font::Body }, ink, Align::Center);
            let h = self.push(r, &key, move |ui| go(ui, k));
            (h.tip, h.name) = (tr(&format!("viewTip.{k}")).into(), text.into());
            at += w;
        }
        all
    }

    /// Lời nhắc hiện ở mọi tab: đang có chương trình lạ, hoặc phần mềm điều khiển từ xa.
    fn draw_banners(&mut self, page: Rect, mut y: f32) -> f32 {
        let names = |f: &dyn Fn(&Row) -> bool| {
            let mut l: Vec<&str> = self.st.rows.iter().filter(|r| f(r)).map(|r| if r.title.is_empty() { &*r.name } else { &*r.title }).collect();
            l.sort_unstable();
            l.dedup();
            l.join(", ")
        };
        let risk = names(&|r| level(&r.risk) != Level::Calm);
        // Kẻ lừa đảo hay nhờ nạn nhân tự cài phần mềm điều khiển từ xa, nên phải nhắc khi nó đang chạy.
        let remote = names(&|r| r.cat == Cat::Remote);
        if !risk.is_empty() && risk != self.hidden_risk && !matches!(self.tab, Safety | Check) {
            y = self.banner(page, y, &tf!("riskOn", risk), "risk", |ui| ui.go(Safety), move |ui| ui.hidden_risk = risk.clone());
        }
        if !remote.is_empty() && remote != self.hidden_remote {
            let show = |ui: &mut Ui| {
                ui.filter.insert(Procs, "remote");
                ui.go(Procs);
            };
            y = self.banner(page, y, &tf!("remoteOn", remote), "remote", show, move |ui| ui.hidden_remote = remote.clone());
        }
        y
    }

    fn banner(&mut self, page: Rect, y: f32, text: &str, key: &str, show: impl Fn(&mut Ui) + 'static, hide: impl Fn(&mut Ui) + 'static) -> f32 {
        let p = self.p;
        let (a, b) = (tr("show"), tr("hide"));
        let (wa, wb) = (self.c.gear.width(a, Font::Body), self.c.gear.width(b, Font::Body));
        let r = rect(page.x + 18.0, y, page.w - 32.0, 0.0);
        let w = r.w - wa - wb - 62.0;
        let h = self.c.gear.height(text, Font::Body, w).max(20.0) + 16.0;
        self.c.round(rect(r.x, y, r.w, h), 5.0, p.warn_bg);
        self.c.para(text, r.x + 14.0, y + 8.0, w, Font::Body, p.warn);
        let x = r.right() - 14.0 - wa - wb - 16.0;
        self.link(a, x, y + 8.0, 200.0, p.warn, &format!("{key}:show"), show);
        self.link(b, x + wa + 16.0, y + 8.0, 200.0, p.warn, &format!("{key}:hide"), hide);
        y + h + 10.0
    }

    // ---- Lệnh ----

    pub fn path_of(&self, l: &Line) -> Str {
        match self.tab {
            Procs | Details => self.st.rows[l.first].path.clone(),
            Boot => self.lists.startup.as_ref().unwrap()[l.first].path.clone(),
            _ => l.icon.clone(),
        }
    }

    /// Vì sao công tắc của dòng này không bấm được. None là bấm được.
    pub fn blocked(&self, l: &Line) -> Option<&'static str> {
        match self.tab {
            Boot if self.lists.startup.as_ref()?[l.first].from == "wmi" => Some(tr("errors.viewonly")),
            Tasks if self.lists.tasks.as_ref()?[l.first].locked => Some(tr("errors.core")),
            Services => {
                let x = &self.lists.services.as_ref()?[l.first];
                if x.locked {
                    Some(tr("errors.core"))
                } else if x.protected {
                    Some(tr("errors.protected"))
                } else if x.state == "pending" {
                    Some(tr("errors.slow"))
                } else if x.state == "stopped" && x.start == "disabled" {
                    Some(tr("errors.off"))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub fn commands(&self, l: Option<&Line>) -> Vec<(Cmd, bool)> {
        let path = l.is_some_and(|l| !self.path_of(l).is_empty());
        match self.tab {
            Procs | Details => {
                let items = l.map_or(&[][..], |l| &l.items);
                let rows = &self.st.rows;
                if items.iter().any(|i| is_wsl(&rows[*i])) {
                    return vec![(Wsl, true), (Reveal, path)];
                }
                let frozen = !items.is_empty() && items.iter().all(|i| rows[*i].suspended);
                let can = !items.is_empty() && !items.iter().any(|i| rows[*i].locked);
                vec![(if frozen { Resume } else { Suspend }, can), (Stop, can), (Reveal, path)]
            }
            Boot => {
                let x = l.map(|l| &self.lists.startup.as_ref().unwrap()[l.first]);
                let flip = (if x.is_none_or(|x| x.enabled) { Disable } else { Enable }, l.is_some_and(|l| self.blocked(l).is_none()));
                // File không còn thì không có vị trí nào để mở.
                if x.is_some_and(|x| x.dead) { vec![flip, (Discard, true)] } else { vec![flip, (Reveal, path)] }
            }
            Tasks => {
                let on = l.is_none_or(|l| self.lists.tasks.as_ref().unwrap()[l.first].enabled);
                vec![(if on { Disable } else { Enable }, l.is_some_and(|l| self.blocked(l).is_none())), (Reveal, path)]
            }
            Services => {
                let x = l.map(|l| &self.lists.services.as_ref().unwrap()[l.first]);
                let may = x.is_some_and(|x| !x.locked && !x.protected);
                vec![
                    (if x.is_some_and(|x| x.state == "stopped") { Start } else { Halt }, l.is_some_and(|l| self.blocked(l).is_none())),
                    (Mode, may),
                    (GoProc, x.is_some_and(|x| x.pid > 0)),
                    (Reveal, path),
                ]
            }
            Safety => {
                let x = l.map(|l| &self.lists.safety.as_ref().unwrap().items[l.first]);
                let trusted = x.and_then(|x| x.risk.as_ref()).is_some_and(|r| r.trusted);
                vec![(if trusted { Untrust } else { Trust }, x.is_some()), (GoItem, x.is_some_and(|x| home_of(x.kind).is_some())), (Reveal, path)]
            }
            History => vec![(Undo, l.is_some_and(|l| !self.lists.history.as_ref().unwrap()[l.first].undone))],
            _ => vec![],
        }
    }

    pub fn context_menu(&mut self) {
        let Some(l) = self.picked() else { return };
        let mut list = self.commands(Some(&l));
        if self.tab == Hardware {
            return;
        }
        if self.tab != History {
            list.push((Copy, !self.path_of(&l).is_empty()));
        }
        if self.tab == Procs {
            list.push((GoDetails, true));
        }
        let asking = self.asking;
        let items =
            list.into_iter().map(|(c, on)| MenuItem { text: tr(c.parts().0).into(), on: on && !asking, ticked: None, go: Rc::new(move |ui| ui.run(c)) });
        self.show_menu(self.mouse, items.collect());
    }

    pub fn flip(&mut self) {
        let Some(l) = self.picked() else { return };
        if self.asking || !matches!(self.tab, Boot | Services | Tasks) {
            return;
        }
        if let Some(why) = self.blocked(&l) {
            return self.say(why);
        }
        let c = self.commands(Some(&l))[0].0;
        self.run(c);
    }

    pub fn run(&mut self, c: Cmd) {
        let Some(l) = self.picked() else { return };
        if !matches!(c, Copy | GoDetails) && !self.commands(Some(&l)).contains(&(c, true)) {
            return;
        }
        let name = l.name.clone();
        match c {
            Stop => self.send(Act::Stop, &l.items, name),
            Suspend => self.send(Act::Suspend, &l.items, name),
            Resume => self.send(Act::Resume, &l.items, name),
            Wsl => self.stop_wsl(),
            Enable => self.change("enable", self.kind(), l_id(self, &l), "on", name),
            Disable => self.change("disable", self.kind(), l_id(self, &l), "off", name),
            Discard => self.change("discard", "entry", l_id(self, &l), "gone", name),
            Start => self.change("start", "run", l.key, "running", name),
            Halt => self.change("halt", "run", l.key, "stopped", name),
            Mode => {
                let x = &self.lists.services.as_ref().unwrap()[l.first];
                let now = if x.start == "trigger" { "manual" } else { x.start };
                let running = x.state == "running";
                let at = self.hits.iter().find(|h| h.key == hash("cmd:mode")).map_or(self.mouse, |h| pt(h.r.x, h.r.bottom() + 4.0));
                let items = ["auto", "delayed", "manual", "disabled"].map(|k| {
                    let (id, name) = (l.key.clone(), name.clone());
                    MenuItem {
                        text: tr(&format!("state.{k}")).into(),
                        on: k != now,
                        ticked: Some(k == now),
                        go: Rc::new(move |ui| ui.change_mode(id.clone(), k, name.clone(), running && k == "disabled")),
                    }
                });
                self.show_menu(at, items.into());
            }
            Undo => {
                let id = self.lists.history.as_ref().unwrap()[l.first].id;
                self.act(move |a| a.undo(id), move |_, _| tf!("undoneOne", name));
            }
            Trust | Untrust => {
                let on = c == Trust;
                let key = self.lists.safety.as_ref().unwrap().items[l.first].risk.as_ref().unwrap().key.clone();
                self.act(move |a| a.set_trust(&key, on), move |_, _| tf!(if on { "did.trust" } else { "did.untrust" }, name));
            }
            GoItem => {
                let x = self.lists.safety.as_ref().unwrap().items[l.first].clone();
                self.go_item(x.kind, &x.place);
            }
            GoProc => {
                let pid = self.lists.services.as_ref().unwrap()[l.first].pid;
                if let Some(id) = self.st.rows.iter().find(|r| r.id.pid == pid).map(|r| r.id) {
                    self.jump(Details, &id.to_string());
                }
            }
            GoDetails => {
                let id = self.st.rows[l.first].id;
                self.jump(Details, &id.to_string());
            }
            Reveal => self.reveal(self.path_of(&l)),
            Copy => {
                let path = self.path_of(&l);
                if window::copy(self.hwnd, &path) {
                    self.say(tr("copied"));
                }
            }
        }
    }

    pub fn reveal(&mut self, path: Str) {
        self.work(
            move |a| a.src.reveal(&path),
            |ui, r| {
                if let Err(e) = r {
                    ui.say(tr(&format!("errors.{}", e.code())));
                }
            },
        );
    }

    /// Tới đúng mục ở tab có nút dừng hoặc tắt nó.
    pub fn go_item(&mut self, kind: &str, place: &str) {
        let Some(t) = home_of(kind) else { return };
        if t != Boot {
            return if t.procs() || self.has(t) {
                self.jump(t, place);
            } else {
                let place = place.to_string();
                self.tab = t;
                self.load_then(t, move |ui| ui.jump(t, &place));
            };
        }
        let id = place.to_string();
        self.tab = t;
        self.load_then(t, move |ui| {
            let key = ui.lists.startup.as_ref().and_then(|l| l.iter().find(|s| *s.id == *id).map(startup_key));
            ui.go(t);
            if let Some(k) = key {
                ui.jump(t, &k);
            }
        });
    }

    fn kind(&self) -> &'static str {
        if self.tab == Tasks { "task" } else { "startup" }
    }

    pub fn send(&mut self, act: Act, items: &[usize], name: String) {
        let mut ids: Vec<(i64, Id)> = items.iter().map(|i| (self.st.rows[*i].started, self.st.rows[*i].id)).collect();
        ids.sort();
        let ids: Vec<Id> = ids.into_iter().map(|x| x.1).collect();
        let key = match act {
            Act::Stop => "did.stop",
            Act::Suspend => "did.suspend",
            Act::Resume => "did.resume",
        };
        self.act(move |a| a.process(act, &ids), move |_, _| tf!(key, name));
    }

    pub fn stop_wsl(&mut self) {
        self.act(|a| a.turn_off_linux(), |_, _| tr("did.wsl").into());
    }

    pub fn change(&mut self, did: &'static str, kind: &'static str, id: String, to: &'static str, name: String) {
        self.act(move |a| a.change(kind, &id, to), move |_, _| tf!(&format!("did.{did}"), name));
    }

    /// still: dịch vụ đang chạy mà bị vô hiệu hóa thì vẫn còn chạy, phải nói rõ.
    fn change_mode(&mut self, id: String, to: &'static str, name: String, still: bool) {
        self.act(
            move |a| a.change("mode", &id, to),
            move |_, _| {
                let done = tf!("did.mode", name);
                if still { format!("{done}. {}", tr("stillRuns")) } else { done }
            },
        );
    }
}

fn l_id(ui: &Ui, l: &Line) -> String {
    match ui.tab {
        Boot => ui.lists.startup.as_ref().unwrap()[l.first].id.to_string(),
        _ => l.key.clone(),
    }
}

fn home_of(kind: &str) -> Option<Tab> {
    Some(match kind {
        "proc" => Details,
        "svc" => Services,
        "startup" => Boot,
        "tasks" => Tasks,
        _ => return None,
    })
}

/// Đổi biểu tượng của Windows thành ảnh vẽ được. Trả về cạnh và dữ liệu.
pub fn pixels(icon: &Icon) -> Option<(u32, Vec<u8>)> {
    unsafe {
        let mut info: IconInfo = std::mem::zeroed();
        if GetIconInfo(icon.0, &mut info) == 0 {
            return None;
        }
        let (color, mask) = (Bitmap(info.color), Bitmap(info.mask));
        let mut b: BitmapSize = std::mem::zeroed();
        if color.0 == 0 || GetObjectW(color.0, size_of::<BitmapSize>() as i32, &mut b) == 0 || b.w <= 0 || b.w > 256 || b.w != b.h {
            return None;
        }
        let n = b.w as usize;
        let dc = GetDC(0);
        let read = |from: &Bitmap| {
            let mut out = vec![0u8; n * n * 4];
            let mut head = BitmapHeader { size: 40, w: n as i32, h: -(n as i32), planes: 1, bits: 32, ..Default::default() };
            (GetDIBits(dc, from.0, 0, n as u32, out.as_mut_ptr(), &mut head, 0) != 0).then_some(out)
        };
        let (data, hole) = (read(&color), read(&mask));
        ReleaseDC(0, dc);
        let mut data = data?;
        // Biểu tượng đời cũ không có độ đục, phần trong suốt nằm ở ảnh thứ hai.
        let old = data.chunks_exact(4).all(|p| p[3] == 0);
        for (i, p) in data.chunks_exact_mut(4).enumerate() {
            if old {
                p[3] = if hole.as_ref().is_some_and(|h| h[i * 4] != 0) { 0 } else { 255 };
            }
            let a = p[3] as u32;
            (0..3).for_each(|c| p[c] = (p[c] as u32 * a / 255) as u8);
        }
        Some((n as u32, data))
    }
}

struct Bitmap(H);
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}
