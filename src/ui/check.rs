//! Tab Kiểm tra máy: có gì lạ, thứ gì đang làm máy nặng, thứ gì tắt được, chế độ chơi game và nhật ký 7 ngày.

use super::Tab::*;
use super::fmt::*;
use super::lines::*;
use super::theme::Tone;
use super::*;
use crate::app::act::Act;
use crate::app::autorun::News;
use crate::app::game::GameView;
use crate::engine::text::file_name;
use crate::lang::{bits, bytes, percent, speed};

#[derive(Default)]
pub struct Check {
    marked: HashSet<(&'static str, Str)>, // mục đã chọn để tắt cùng lúc
    day: i64,                             // ngày đang xem trong nhật ký máy nặng
}

/// Một dòng của trang: biểu tượng, lời giải thích, vài con số và các nút.
#[derive(Default)]
pub struct Entry1 {
    pub key: String,
    pub path: Str,
    pub name: String,
    pub tag: Option<(String, Tone)>,
    pub text: String,
    pub facts: Vec<(String, String)>,
    pub buttons: Vec<Button>,
    pub pick: Option<(bool, Go)>,
}

pub struct Button {
    text: String,
    main: bool,
    go: Go,
}
pub fn does(text: &str, main: bool, go: impl Fn(&mut Ui) + 'static) -> Button {
    Button { text: text.into(), main, go: Rc::new(go) }
}

/// Mỗi nhóm dấu hiệu trong bảng "đã kiểm tra gì", kèm những chỗ không đọc được làm nó thiếu.
const PROBES: [(&str, &[&str], &[&str]); 8] = [
    ("names", &["fake", "trick"], &[]),
    ("files", &["broken", "temp"], &[]),
    ("inject", &["swapped", "sideload"], &[]),
    ("miner", &["busy", "dodge"], &[]),
    ("relay", &["relay", "resell", "proxy"], &[]),
    ("hooks", &["hijack", "replaced", "com", "concealed", "fetch", "pasted"], &["ifeo", "tasks", "tasklist", "startup", "services"]),
    ("driver", &["driver"], &["drivers"]),
    ("guard", &["weakened"], &["exclusions", "hosts"]),
];

use crate::app::lists::Safety as Safe;

const DAY: i64 = 86_400_000;

impl Ui {
    pub fn load_check(&mut self) {
        if !self.loading.insert(Check) {
            return;
        }
        self.load(Safety);
        self.loaded_at = Instant::now();
        self.work(App::report, |ui, r| {
            ui.loading.remove(&Check);
            match r {
                Ok(v) => {
                    ui.check.marked.retain(|k| v.check.spare.iter().any(|x| (x.kind, x.id.clone()) == *k));
                    ui.lists.report = Some(Rc::new(v));
                }
                Err(e) if ui.tab == Check => ui.say(tr(&format!("errors.{}", e.code()))),
                Err(_) => {}
            }
            ui.redraw();
        });
    }

    pub fn draw_check(&mut self, r: Rect) {
        let p = self.p;
        let (Some(rep), Some(safe)) = (self.lists.report.clone(), self.lists.safety.clone()) else {
            self.c.para(tr("check.first"), r.x + 18.0, r.y + 36.0, r.w - 36.0, Font::Body, p.muted);
            return;
        };
        let top = self.area(VIEW, r);
        let (x, w) = (r.x + 18.0, (r.w - 42.0).min(1000.0));
        let mut y = r.y + 6.0 - top;
        let mut alarms: Vec<&Finding> = safe.items.iter().filter(|x| level(&x.risk) != Level::Calm).collect();
        alarms.sort_by_key(|x| -x.risk.as_ref().map_or(0, |r| r.score));
        let c = &rep.check;
        let verdict = match (alarms.len(), c.heavy.len()) {
            (0, 0) => tr("check.calm").to_string(),
            (0, n) => tf!("check.busy", n),
            (n, _) => tf!("check.alarm", n),
        };
        let basis = if c.span < 20 {
            tr("check.measuring").to_string()
        } else if c.span < 60 {
            tf!("check.basis.s", c.span)
        } else {
            tf!("check.basis.m", (c.span + 30) / 60)
        };
        y = self.verdict(x, y, w, &verdict, &basis, !alarms.is_empty(), tr("check.again"), "again", Ui::load_check);

        if !rep.news.is_empty() {
            y = self.news_part(x, y, w, &rep.news);
        }
        y = self.heading(x, y, w, tr("check.bad"), &Self::seen_note(&safe));
        let rows = alarms.iter().map(|x| self.alarm(x)).collect();
        y = self.entries(x, y, w, rows);
        y = self.probes(x, y, w, &safe);

        y = self.heading(x, y, w, tr("check.heavy"), tr("check.heavyNote"));
        if c.heavy.is_empty() {
            y = self.fine(x, y, w, tr(if c.span < 20 { "check.measuring" } else { "check.noHeavy" }));
        } else {
            let rows = c.heavy.iter().filter_map(|h| self.heavy(h, &c.linux)).collect();
            y = self.entries(x, y, w, rows);
        }
        y = self.spare_part(x, y, w, &c.spare);
        y = self.game_part(x, y, w, &rep.game);
        y = self.slow_part(x, y, w, &rep.slow);
        if rep.news.is_empty() {
            y = self.news_part(x, y, w, &rep.news);
        }
        self.area_end(VIEW, y + top - r.y + 34.0);
    }

    // ---- Các mảnh dùng chung với tab Quét và dọn ----

    #[allow(clippy::too_many_arguments)]
    pub fn verdict(&mut self, x: f32, y: f32, w: f32, title: &str, note: &str, bad: bool, button: &str, key: &str, go: impl Fn(&mut Ui) + 'static) -> f32 {
        let p = self.p;
        let bw = self.c.gear.width(button, Font::Body) + 28.0;
        let y = y + 18.0;
        let mut h = self.c.para(title, x, y, w - bw - 20.0, Font::Hero, if bad { p.danger } else { p.ink }) + 4.0;
        h += self.c.para(note, x, y + h, (w - bw - 20.0).min(620.0), Font::Body, p.muted);
        self.button(button, x + w - bw, y + (h - 32.0) / 2.0, Style::Solid, true, key, go);
        y + h + 20.0
    }

    pub fn heading(&mut self, x: f32, y: f32, w: f32, title: &str, note: &str) -> f32 {
        self.heading_in(x, y, w, title, note, w)
    }

    /// Như `heading`, nhưng chữ chỉ rộng tới room để chừa chỗ cho thứ nằm bên phải.
    pub fn heading_in(&mut self, x: f32, y: f32, w: f32, title: &str, note: &str, room: f32) -> f32 {
        self.c.hline(x, y, w, self.p.line);
        let mut y = y + 20.0;
        y += self.c.para(title, x, y, room, Font::Head, self.p.ink);
        if !note.is_empty() {
            y += 4.0 + self.c.para(note, x, y + 4.0, room.min(640.0), Font::Body, self.p.muted);
        }
        y + 8.0
    }

    pub fn fine(&mut self, x: f32, y: f32, w: f32, text: &str) -> f32 {
        y + 4.0 + self.c.para(text, x, y + 4.0, w.min(640.0), Font::Body, self.p.ink) + 14.0
    }

    pub fn entries(&mut self, x: f32, mut y: f32, w: f32, rows: Vec<Entry1>) -> f32 {
        let g = self.c.gear.clone();
        let width = |b: &Button| g.width(&b.text, Font::Body) + 28.0;
        let does: f32 = rows.iter().map(|r| r.buttons.iter().map(|b| width(b) + 4.0).sum::<f32>()).fold(0.0, f32::max);
        let count = rows.iter().map(|r| r.facts.len()).max().unwrap_or(0);
        // Các con số xếp thẳng cột giữa các dòng.
        let cols: Vec<f32> = (0..count)
            .map(|i| rows.iter().filter_map(|r| r.facts.get(i)).map(|f| g.width(&f.0, Font::Small).max(g.width(&f.1, Font::Bold))).fold(48.0, f32::max) + 18.0)
            .collect();
        let facts: f32 = cols.iter().sum();
        let wide = w - 60.0 - facts - does > 300.0;
        for (i, e) in rows.into_iter().enumerate() {
            let p = self.p;
            if i > 0 {
                self.c.hline(x, y, w, p.line);
            }
            let mut left = x;
            if e.pick.is_some() {
                left += 33.0;
            }
            let ico = left;
            left += 40.0;
            let room = if wide { x + w - left - facts - does - 16.0 } else { x + w - left - if facts < w * 0.45 { facts } else { 0.0 } };
            let name_h = 20.0;
            let text_h = g.height(&e.text, Font::Body, room.min(520.0));
            let h = (name_h + text_h).max(36.0) + 22.0 + if wide || e.buttons.is_empty() { 0.0 } else { 38.0 };
            let visible = rect(x, y, w, h).meet(&self.clip).h > 0.0;
            if visible {
                let mid = y + 11.0 + (name_h + text_h).max(36.0) / 2.0;
                if let Some((on, go)) = e.pick {
                    self.checkbox(x, mid, on, true, &format!("pick:{}", e.key), &tf!("batch.pick", e.name), move |ui| go(ui));
                }
                self.icon(&e.path, rect(ico, mid - 12.0, 24.0, 24.0), p.muted);
                let ty = mid - (name_h + text_h) / 2.0;
                let tag = e.tag.as_ref().map_or(0.0, |t| g.width(&t.0, Font::Body) + 22.0);
                let nw = g.width(&e.name, Font::Bold).min(room - tag);
                self.c.text(&e.name, rect(left, ty, nw + 1.0, name_h), Font::Bold, p.ink, Align::Left);
                if let Some((t, tone)) = &e.tag {
                    let (ink, back) = match tone {
                        Tone::Danger => (p.surface, p.danger),
                        Tone::Warn => (p.warn, p.warn_bg),
                        t => (p.tone(*t), alpha(p.tone(*t), 0.14)),
                    };
                    self.tag(t, left + nw + 8.0, ty + 10.0, tag, ink, back);
                }
                self.c.para(&e.text, left, ty + name_h, room.min(520.0), Font::Body, p.muted);
                let mut fx = if wide { x + w - does - facts } else { x + w - facts };
                if wide || facts < w * 0.45 {
                    for (f, cw) in e.facts.iter().zip(&cols) {
                        self.c.text(&f.0, rect(fx, mid - 18.0, *cw, 17.0), Font::Small, p.muted, Align::Left);
                        self.c.text(&f.1, rect(fx, mid - 1.0, *cw - 10.0, 20.0), Font::Bold, p.ink, Align::Left);
                        fx += cw;
                    }
                }
                let total: f32 = e.buttons.iter().map(|b| width(b) + 4.0).sum::<f32>() - 4.0;
                let (mut bx, by) =
                    if wide { (x + w - total, mid - 16.0) } else { (left - if e.buttons.first().is_some_and(|b| b.main) { 0.0 } else { 14.0 }, y + h - 41.0) };
                for b in e.buttons {
                    let go = b.go.clone();
                    let style = if b.main { Style::Line } else { Style::Plain };
                    bx += self.button(&b.text, bx, by, style, true, &format!("{}:{}", e.key, b.text), move |ui| go(ui)) + 4.0;
                }
            }
            y += h;
        }
        y + 6.0
    }

    // ---- Dấu hiệu mã độc ----

    fn alarm(&self, x: &Finding) -> Entry1 {
        let r = x.risk.as_ref().unwrap();
        let running = (x.kind == "proc").then(|| self.st.rows.iter().find(|r| *r.id.to_string() == *x.place)).flatten();
        let name = running.map_or(finding_name(x), |r| if r.title.is_empty() { &r.name } else { &r.title });
        let key = finding_key(x);
        let place = key.clone();
        Entry1 {
            name: name.into(),
            key,
            path: x.path.clone(),
            tag: Some((super::fmt::grade(r).into(), r.level.into())),
            text: r.signs.iter().map(|s| tr(&format!("sign.{}", s.key))).collect::<Vec<_>>().join(". "),
            facts: vec![(tr("hw.f.kind").into(), tr(&format!("kind.{}", x.kind)).into()), (tr("col.score").into(), r.score.to_string())],
            buttons: vec![does(tr("check.see"), true, move |ui| ui.jump(Safety, &place))],
            pick: None,
        }
    }

    fn probes(&mut self, x: f32, y: f32, w: f32, safe: &Safe) -> f32 {
        let (y, partial) = self.probe_list(x, y, w, safe);
        if !partial {
            return y;
        }
        let y = self.fine(x, y - 6.0, w, tr("check.blind"));
        y + self.deeper(x, y, w)
    }

    /// Đã xét bao nhiêu thứ, để người dùng biết kết quả dựa trên đâu.
    pub fn seen_note(safe: &Safe) -> String {
        let n = safe.seen.map(|n| whole(n as f64));
        if safe.pending { tr("check.stillChecking").into() } else { tf!("check.seen", n[0], n[1], n[2], n[3]) }
    }

    /// Từng nhóm dấu hiệu đã tìm và kết quả. Trả về chỗ vẽ tiếp, và còn nhóm nào chưa xem được hết không.
    pub fn probe_list(&mut self, x: f32, y: f32, w: f32, safe: &Safe) -> (f32, bool) {
        let p = self.p;
        let alarms: Vec<&Finding> = safe.items.iter().filter(|x| level(&x.risk) != Level::Calm).collect();
        let across = if w >= 860.0 { 2 } else { 1 };
        let each = (w + 40.0) / across as f32;
        let rows = PROBES.len().div_ceil(across);
        let y = y + 4.0;
        let mut partial = false;
        for (i, (k, signs, blind)) in PROBES.iter().enumerate() {
            let hits = alarms.iter().filter(|x| x.risk.as_ref().is_some_and(|r| r.signs.iter().any(|s| signs.contains(&s.key)))).count();
            let missing = blind.iter().any(|b| safe.blind.contains(b));
            partial |= hits == 0 && missing;
            let (mark, state, ink, back) = if hits > 0 {
                ("!", tf!("check.hits", hits), p.bg, p.danger)
            } else if missing {
                ("?", tr("check.state.part").into(), p.warn, p.warn_bg)
            } else if safe.pending {
                ("…", tr("check.state.wait").into(), p.accent, p.select)
            } else {
                ("", tr("check.state.ok").into(), p.accent, p.select)
            };
            let (cx, cy) = (x + (i % across) as f32 * each, y + (i / across) as f32 * 30.0);
            self.c.dot(pt(cx + 9.0, cy + 15.0), 9.0, back);
            if mark.is_empty() {
                self.c.glyph(shell::TICK, cx + 3.5, cy + 9.5, 11.0, ink);
            } else {
                self.c.text(mark, rect(cx, cy + 6.0, 18.0, 17.0), Font::SmallBold, ink, Align::Center);
            }
            let cw = each - 40.0;
            self.c.text(tr(&format!("check.probe.{k}")), rect(cx + 28.0, cy, cw - 140.0, 30.0), Font::Body, p.ink, Align::Left);
            self.c.text(
                &state,
                rect(cx + cw - 140.0, cy, 140.0, 30.0),
                if hits > 0 { Font::Bold } else { Font::Body },
                if hits > 0 { p.danger } else { p.muted },
                Align::Right,
            );
        }
        (y + rows as f32 * 30.0 + 12.0, partial)
    }

    // ---- Đang làm máy nặng ----

    fn see_group(&mut self, root: Id) {
        self.filter.remove(&Procs);
        self.jump(Procs, &root.to_string());
    }

    fn heavy(&self, h: &Heavy, linux: &Option<Vec<String>>) -> Option<Entry1> {
        let g = self.group(h.root)?;
        let rows = &self.st.rows;
        let first = &rows[g.first];
        let show = |k: &str| match k {
            "cpu" => ("CPU".into(), percent(h.cpu)),
            "gpu" => ("GPU".into(), percent(h.gpu)),
            "disk" => (tr("col.disk").into(), percent(h.disk)),
            "net" => (tr("col.net").into(), bits(h.net)),
            _ => ("RAM".into(), bytes(h.mem as f64)),
        };
        let mut why = h.why.clone();
        if !why.contains(&"mem") {
            why.push("mem");
        }
        let users = self.group_names(&h.users);
        let root = h.root;
        let mut buttons = vec![match h.users.first().copied() {
            Some(user) if !users.is_empty() => does(&tf!("check.seeUser", users), false, move |ui| ui.see_group(user)),
            _ => does(tr("check.seeGroup"), false, move |ui| ui.see_group(root)),
        }];
        let locked = g.items.iter().any(|i| rows[*i].locked);
        let mut e = Entry1 { key: root.to_string(), facts: why.into_iter().map(show).collect(), ..Default::default() };
        if h.say == "wsl" {
            buttons.push(does(tr("wsl"), true, |ui| ui.stop_wsl()));
            let mut text: Vec<String> = vec![if users.is_empty() { tr("check.vmText.unknown").into() } else { tf!("check.vmText.uses", users) }];
            match linux {
                Some(l) if l.is_empty() => text.push(tr("check.vmText.off").into()),
                Some(l) => text.push(tf!("check.vmText.running", l.join(", "))),
                None => {}
            }
            e.path = h.users.first().and_then(|u| self.group(*u)).map(|g| rows[g.first].path.clone()).unwrap_or_default();
            e.name = if users.is_empty() { tr("check.vmName.none").into() } else { tf!("check.vmName", users) };
            (e.text, e.buttons) = (text.join(" "), buttons);
            return Some(e);
        }
        if !locked && matches!(h.say, "yours" | "idle" | "unknown") {
            let name = g.name.clone();
            buttons.push(does(tr("stop"), h.say != "yours", move |ui| ui.stop_group(root, name.clone())));
        }
        let about = about_of(first);
        let say = tr(&format!("check.say.{}", h.say));
        (e.path, e.name, e.buttons) = (first.path.clone(), g.name, buttons);
        e.text = if about.is_empty() { say.into() } else { format!("{about}. {say}") };
        Some(e)
    }

    fn stop_group(&mut self, root: Id, name: String) {
        if let Some(g) = self.group(root) {
            self.send(Act::Stop, &g.items, name);
        }
    }

    // ---- Tắt được cho nhẹ máy ----

    fn spare(&self, x: &Spare) -> Entry1 {
        let why = if x.why == "optional" { lose(&x.id) } else { None };
        let mut text = vec![why.unwrap_or(tr(&format!("check.why.{}", if x.kind == "startup" { "startup" } else { x.why }))).to_string()];
        if x.open {
            text.push(tr("check.open").into());
        }
        if x.shared > 0 {
            text.push(tf!("check.shared", x.shared));
        }
        let change = |did: &'static str, kind: &'static str, to: &'static str| {
            let (id, name) = (x.id.to_string(), x.name.to_string());
            move |ui: &mut Ui| ui.change(did, kind, id.clone(), to, name.clone())
        };
        let mut buttons = vec![];
        if x.kind == "startup" {
            buttons.push(does(tr("check.noAuto"), true, change("disable", "startup", "off")));
        } else if x.start != "manual" {
            buttons.push(does(tr("check.manual"), true, change("mode", "mode", "manual")));
        }
        if x.kind == "svc" {
            buttons.push(does(tr("check.stopNow"), x.start == "manual", change("halt", "run", "stopped")));
        } else if let Some(g) = x.root.and_then(|r| self.group(r))
            && !g.items.iter().any(|i| self.st.rows[*i].locked)
        {
            let (root, name) = (x.root.unwrap(), g.name);
            buttons.push(does(tr("check.stopNow"), false, move |ui| ui.stop_group(root, name.clone())));
        }
        let mut facts = vec![(tr("hw.f.kind").to_string(), tr(&format!("kind.{}", x.kind)).to_string())];
        if x.mem > 0 {
            facts.push(("RAM".into(), bytes(x.mem as f64)));
            facts.push(("CPU".into(), percent(x.cpu)));
        }
        let k = (x.kind, x.id.clone());
        let on = self.check.marked.contains(&k);
        let flip: Go = Rc::new(move |ui| {
            if !ui.check.marked.remove(&k) {
                ui.check.marked.insert(k.clone());
            }
        });
        Entry1 {
            key: format!("{}{}", x.kind, x.id),
            path: x.path.clone(),
            name: x.name.to_string(),
            tag: None,
            text: text.join(" "),
            facts,
            buttons,
            pick: Some((on, flip)),
        }
    }

    fn spare_part(&mut self, x: f32, y: f32, w: f32, list: &[Spare]) -> f32 {
        // Ứng dụng đang mở thì tắt tự chạy cũng chưa giải phóng gì.
        let total = |some: &mut dyn Iterator<Item = &Spare>| bytes(some.map(|x| if x.open { 0.0 } else { x.mem as f64 }).sum());
        if list.is_empty() {
            let y = self.heading(x, y, w, tr("check.spare"), "");
            return self.fine(x, y, w, tr("check.noSpare"));
        }
        let mut y = self.heading(x, y, w, tr("check.spare"), &tf!("check.spareNote", total(&mut list.iter())));
        let rows = list.iter().map(|x| self.spare(x)).collect();
        y = self.entries(x, y, w, rows);
        let on: Vec<&Spare> = list.iter().filter(|x| self.check.marked.contains(&(x.kind, x.id.clone()))).collect();
        let n = on.len();
        let items: Vec<(&'static str, Str)> = on.iter().map(|x| (x.kind, x.id.clone())).collect();
        let gain = total(&mut on.into_iter());
        let text = if n > 0 { tf!("batch.off", n) } else { tr("batch.none").into() };
        let mut bx =
            x + self.button(&text, x, y + 6.0, Style::Solid, n > 0, "batch", move |ui| {
                let items = items.clone();
                ui.act(
                    move |a| a.batch(&items),
                    move |ui, _| {
                        ui.check.marked.clear();
                        tf!("batch.done", n)
                    },
                );
            }) + 8.0;
        let all = n == list.len();
        let keys: Vec<_> = list.iter().map(|x| (x.kind, x.id.clone())).collect();
        bx += self.button(tr(if all { "batch.clear" } else { "batch.all" }), bx, y + 6.0, Style::Plain, true, "all", move |ui| {
            ui.check.marked = if all { HashSet::new() } else { keys.iter().cloned().collect() };
        }) + 8.0;
        if n > 0 {
            self.c.text(&tf!("batch.gain", gain), rect(bx, y + 6.0, x + w - bx, 32.0), Font::Body, self.p.muted, Align::Left);
        }
        y + 54.0
    }

    // ---- Mới tự chạy ----

    fn newcomer(&self, n: &News) -> Entry1 {
        let x = &n.item;
        let (tab, kind, to, did) = match x.kind {
            "startup" => (Boot, "startup", "off", "disable"),
            "service" => (Services, "mode", "manual", "mode"),
            _ => (Tasks, "task", "off", "disable"),
        };
        let (id, name) = (x.id.to_string(), x.name.to_string());
        let (at, place) = (
            x.id.to_string(),
            match tab {
                Boot => "startup",
                Services => "svc",
                _ => "tasks",
            },
        );
        Entry1 {
            key: format!("new{}{}", x.kind, x.id),
            path: x.path.clone(),
            name: x.name.to_string(),
            tag: (x.cat == Cat::Unknown).then(|| (cat(Cat::Unknown).into(), Tone::Warn)),
            text: format!("{} {}", tr(&format!("news.why.{}", x.kind)), tf!("news.at", stamp(n.at))),
            facts: vec![(tr("hw.f.kind").into(), tr(&format!("news.kind.{}", x.kind)).into())],
            buttons: vec![
                does(tr("check.noAuto"), true, move |ui| ui.change(did, kind, id.clone(), to, name.clone())),
                does(tr("show"), false, move |ui| ui.go_item(place, &at)),
            ],
            pick: None,
        }
    }

    fn news_part(&mut self, x: f32, y: f32, w: f32, list: &[News]) -> f32 {
        let mut y = self.heading(x, y, w, tr("news.title"), tr(if list.is_empty() { "news.none" } else { "news.note" }));
        let rows = list.iter().map(|n| self.newcomer(n)).collect();
        y = self.entries(x, y, w, rows) + 4.0;
        let mut bx = x;
        if !list.is_empty() {
            bx += self.button(tr("news.seen"), x, y, Style::Line, true, "seen", |ui| {
                ui.app.autoruns.dismiss();
                ui.load_check();
            }) + 14.0;
        }
        let on = self.app.prefs.get("tell.new") != "off";
        self.flip_text(bx, y, tr("news.tell"), on, "tell", move |ui| ui.save("tell.new", if on { "off" } else { "on" }));
        y + 46.0
    }

    /// Công tắc có chữ bên cạnh, bấm vào chữ cũng được.
    fn flip_text(&mut self, x: f32, y: f32, text: &str, on: bool, key: &str, go: impl Fn(&mut Ui) + 'static) {
        let hot = self.look(key).hot;
        self.switch(x + 4.0, y + 16.0, on, true, hot);
        let w = self.c.gear.width(text, Font::Body);
        self.c.text(text, rect(x + 48.0, y, w + 2.0, 32.0), Font::Body, self.p.ink, Align::Left);
        self.push(rect(x, y, w + 54.0, 32.0), key, go).name = text.into();
    }

    // ---- Chế độ chơi game ----

    fn play(&mut self, on: bool) {
        self.act(
            move |a| a.set_game(on),
            move |_, left: Vec<String>| {
                if left.is_empty() { tr(if on { "game.isOn" } else { "game.isOff" }).into() } else { tf!("game.left", left.join(", ")) }
            },
        );
    }

    fn game_part(&mut self, x: f32, y: f32, w: f32, g: &GameView) -> f32 {
        let p = self.p;
        if g.on() {
            let y = self.heading(x, y, w, tr("game.title"), "");
            let title = tf!("game.now", g.names.len(), stamp(g.since));
            let names = g.names.join(", ");
            let bw = self.c.gear.width(tr("game.stop"), Font::Body) + 28.0;
            let room = w - bw - 56.0;
            let h = 20.0 + self.c.gear.height(&names, Font::Body, room) + 24.0;
            self.c.fill(rect(x, y + 4.0, w, h), p.select);
            self.c.fill(rect(x, y + 4.0, 4.0, h), p.accent);
            self.c.text(&title, rect(x + 20.0, y + 16.0, room, 20.0), Font::Bold, p.ink, Align::Left);
            self.c.para(&names, x + 20.0, y + 36.0, room, Font::Body, p.ink);
            self.button(tr("game.stop"), x + w - bw - 16.0, y + 4.0 + (h - 32.0) / 2.0, Style::Solid, true, "game", |ui| ui.play(false));
            return y + h + 20.0;
        }
        let mut y = self.heading(x, y, w, tr("game.title"), tr("game.note"));
        if g.items.is_empty() {
            y = self.fine(x, y, w, tr("game.none"));
        }
        let across = ((w + 28.0) / 318.0).floor().max(1.0);
        let each = (w + 28.0) / across;
        for (i, (s, on)) in g.items.iter().enumerate() {
            let (cx, cy) = (x + (i as f32 % across) * each, y + (i as f32 / across).floor() * 34.0);
            let r = rect(cx, cy, each - 28.0, 34.0);
            let key = format!("game:{}", s.path);
            if self.look(&key).hot {
                self.c.round(r, 5.0, p.hover);
            }
            let twin = g.items.iter().filter(|o| o.0.name == s.name).count() > 1;
            let name = if twin { format!("{} ({})", s.name, file_name(&s.path)) } else { s.name.to_string() };
            let (path, now) = (s.path.clone(), *on);
            let go = move |ui: &mut Ui| ui.pick(path.clone(), !now);
            self.checkbox(r.x + 6.0, cy + 17.0, *on, true, &key, &name, go.clone());
            self.icon(&s.path, rect(r.x + 33.0, cy + 7.0, 20.0, 20.0), p.muted);
            let mem = bytes(s.mem as f64);
            let mw = self.c.gear.width(&mem, Font::Small);
            self.c.text(&name, rect(r.x + 63.0, cy, r.w - 80.0 - mw, 34.0), Font::Body, p.ink, Align::Left);
            self.c.text(&mem, rect(r.x, cy, r.w - 6.0, 34.0), Font::Small, p.muted, Align::Right);
            let tip = s.path.to_string();
            let h = self.push(r, &key, go);
            (h.stop, h.tip) = (false, tip);
        }
        y += (g.items.len() as f32 / across).ceil() * 34.0 + 10.0;
        let n = g.items.iter().filter(|x| x.1).count();
        let text = if n > 0 { tf!("game.start", n) } else { tr("game.pickFirst").into() };
        let bw = self.button(&text, x, y, Style::Solid, n > 0, "game", |ui| ui.play(true));
        self.beside(x + bw + 14.0, y, x + w, tr("game.missing"))
    }

    /// Lời ghi chú nằm cạnh nút. Trả về cạnh dưới.
    pub fn beside(&mut self, x: f32, y: f32, right: f32, text: &str) -> f32 {
        let w = (right - x).min(620.0);
        let h = self.c.gear.height(text, Font::Body, w);
        self.c.para(text, x, y + ((32.0 - h) / 2.0).max(0.0), w, Font::Body, self.p.muted);
        y + h.max(32.0) + 16.0
    }

    fn pick(&mut self, path: Str, on: bool) {
        if let Some(r) = &mut self.lists.report
            && let Some(x) = Rc::make_mut(r).game.items.iter_mut().find(|x| x.0.path == path)
        {
            x.1 = on;
        }
        self.work(
            move |a| a.pick(&path, on),
            |ui, r| {
                if let Err(e) = r {
                    ui.say(tr(&format!("errors.{}", e.code())));
                    ui.load_check();
                }
            },
        );
    }

    // ---- Nhật ký máy nặng ----

    fn slow_part(&mut self, x: f32, y: f32, w: f32, list: &[Episode]) -> f32 {
        let p = self.p;
        let mut y = self.heading(x, y, w, tr("slow.title"), tr("slow.note"));
        if list.is_empty() {
            return self.fine(x, y, w, tr("slow.none"));
        }
        let today = midnight(self.st.now.at.max(crate::win::sys::now_ms()));
        let next = |day: i64| midnight(day + DAY * 3 / 2); // cộng nửa ngày để ngày đổi giờ không làm lệch
        let days: Vec<i64> = (0..7).map(|i| midnight(today - i * DAY + DAY / 2)).collect();
        let on = |day: i64| list.iter().filter(|e| e.start < next(day) && e.end >= day).collect::<Vec<_>>();
        if !days.contains(&self.check.day) || on(self.check.day).is_empty() {
            self.check.day = days.iter().copied().find(|d| !on(*d).is_empty()).unwrap_or(today);
        }
        let tone = |kind: &str| match kind {
            "cpu" => p.cpu,
            "mem" => p.mem,
            _ => p.disk,
        };
        let (gutter, tail) = (150.0, 62.0);
        let track = rect(x + gutter, 0.0, w - gutter - tail, 20.0);
        y += 6.0;
        for i in 0..5 {
            let text = format!("{}h", i * 6);
            let at = track.x + track.w * i as f32 / 4.0;
            let align = [Align::Left, Align::Center, Align::Center, Align::Center, Align::Right][i];
            let left = [at, at - 30.0, at - 30.0, at - 30.0, at - 60.0][i];
            self.c.text(&text, rect(left, y, 60.0, 17.0), Font::Small, p.muted, align);
        }
        y += 19.0;
        for (i, day) in days.iter().copied().enumerate() {
            let some = on(day);
            let r = rect(x, y, w, 28.0);
            let key = format!("day:{i}");
            let shown = day == self.check.day;
            if shown || !some.is_empty() && self.look(&key).hot {
                self.c.round(r, 5.0, if shown { p.select } else { p.hover });
            }
            let name = match i {
                0 => tr("slow.today").into(),
                1 => tr("slow.yesterday").into(),
                _ => weekday(day),
            };
            let ink = if some.is_empty() { p.muted } else { p.ink };
            self.c.text(&name, rect(x + 8.0, y, gutter - 14.0, 28.0), if shown { Font::Bold } else { Font::Body }, ink, Align::Left);
            (0..5).for_each(|k| self.c.vline(track.x + track.w * k as f32 / 4.0, y + 4.0, 20.0, p.line));
            let long = (next(day) - day) as f32;
            for e in &some {
                let (a, b) = (e.start.max(day), e.end.min(next(day)));
                let lane = match e.kind.as_str() {
                    "cpu" => 2.0,
                    "mem" => 8.0,
                    _ => 14.0,
                };
                let wide = ((b - a) as f32 / long * track.w).max(4.0);
                self.c.round(rect(track.x + (a - day) as f32 / long * track.w, y + 4.0 + lane, wide, 4.0), 2.0, tone(&e.kind));
            }
            let count = if some.is_empty() { tr("slow.quiet").into() } else { tf!("slow.count", some.len()) };
            self.c.text(&count, rect(track.right() + 10.0, y, tail - 10.0, 28.0), Font::Small, ink, Align::Left);
            if !some.is_empty() {
                self.push(r, &key, move |ui| ui.check.day = day).name = format!("{name}: {count}");
            }
            y += 28.0;
        }
        y += 8.0;
        let mut lx = track.x;
        for k in ["cpu", "mem", "disk"] {
            let text = tr(&format!("slow.kind.{k}"));
            self.c.round(rect(lx, y + 7.0, 14.0, 4.0), 2.0, tone(k));
            let tw = self.c.gear.width(text, Font::Small);
            self.c.text(text, rect(lx + 21.0, y, tw + 2.0, 18.0), Font::Small, p.muted, Align::Left);
            lx += tw + 41.0;
        }
        y += 28.0;
        // Bảng các đợt trong ngày đang chọn.
        let cols = [x + 8.0, x + 132.0, x + 272.0, x + 352.0];
        for (i, cx) in cols.iter().enumerate() {
            self.c.text(tr(&format!("slow.cols.{i}")), rect(*cx, y, 260.0, 24.0), Font::Body, p.muted, Align::Left);
        }
        y += 27.0;
        for e in on(self.check.day) {
            self.c.hline(x, y, w, p.line);
            let (a, b) = (hour(e.start), hour(e.end));
            let span = if e.live {
                tf!("slow.live", a)
            } else if a == b {
                a
            } else {
                format!("{a}–{b}")
            };
            self.c.text(&span, rect(cols[0], y, 120.0, 34.0), Font::Body, p.ink, Align::Left);
            self.c.round(rect(cols[1], y + 15.0, 14.0, 4.0), 2.0, tone(&e.kind));
            self.c.text(tr(&format!("slow.kind.{}", e.kind)), rect(cols[1] + 21.0, y, 116.0, 34.0), Font::Body, p.ink, Align::Left);
            self.c.text(&percent(e.peak), rect(cols[2], y, 70.0, 34.0), Font::Body, p.ink, Align::Left);
            if e.top.is_empty() {
                self.c.text(tr("slow.nobody"), rect(cols[3], y, x + w - cols[3], 34.0), Font::Body, p.ink, Align::Left);
            }
            let (mut wx, mut lines) = (cols[3], 1.0);
            for c in &e.top {
                let v = match e.kind.as_str() {
                    "cpu" => percent(c.value),
                    "mem" => bytes(c.value),
                    // Bản trước ghi số byte mỗi giây, và nhật ký giữ 7 ngày nên vẫn có thể còn.
                    _ if c.value > 100.0 => speed(c.value),
                    _ => percent(c.value),
                };
                let (nw, vw) = (self.c.gear.width(&c.name, Font::Bold).min(200.0), self.c.gear.width(&v, Font::Body));
                if wx > cols[3] && wx + nw + vw + 32.0 > x + w {
                    (wx, y, lines) = (cols[3], y + 26.0, lines + 1.0);
                }
                self.icon(&c.path.as_str().into(), rect(wx, y + 8.0, 18.0, 18.0), p.muted);
                self.c.text(&c.name, rect(wx + 24.0, y, nw + 1.0, 34.0), Font::Bold, p.ink, Align::Left);
                self.c.text(&v, rect(wx + nw + 30.0, y, vw + 2.0, 34.0), Font::Body, p.muted, Align::Left);
                wx += nw + vw + 48.0;
            }
            y += 34.0;
        }
        y + 14.0
    }
}
