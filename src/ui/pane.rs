//! Bảng chi tiết bên phải: mọi thứ S-ware biết về mục đang chọn, và vì sao nó bị chấm điểm.

use super::Tab::*;
use super::fmt::*;
use super::lines::*;
use super::theme::{Tone, of_start};
use super::*;
use crate::engine::checkup::is_wsl;
use crate::engine::text::file_name;
use crate::lang::{bits, bytes, maybe, percent, speed, title};

struct Field {
    k: String,
    v: String,
    tone: Option<Tone>,
    links: Vec<(String, Go)>,
}

fn f(k: &str, v: impl Into<String>) -> Field {
    Field { k: k.into(), v: v.into(), tone: None, links: vec![] }
}
fn chip(k: &str, v: &str, tone: Tone) -> Field {
    Field { tone: Some(tone), ..f(k, v) }
}

struct Part2 {
    title: String,
    list: Vec<Field>,
    wide: bool, // nhãn nằm trên, chữ nằm dưới, cho những đoạn dài
}
fn part(title: &str, list: Vec<Field>) -> Part2 {
    Part2 { title: title.into(), list, wide: false }
}

fn yes(b: bool) -> &'static str {
    tr(if b { "yes" } else { "no" })
}

impl Ui {
    /// Hỏi riêng thêm về tiến trình đang chọn, vì những thứ này đọc chậm nên không nằm trong lần lấy mẫu.
    pub fn ask_more(&mut self) {
        if !self.tab.procs() {
            return;
        }
        let Some(l) = self.grid().and_then(|g| g.line()) else { return };
        let id = self.st.rows[l.first].id;
        if self.more.as_ref().is_some_and(|m| m.0 == id && m.2.elapsed().as_millis() < 3900) {
            return;
        }
        let old = self.more.take().filter(|m| m.0 == id).and_then(|m| m.1);
        self.more = Some((id, old, Instant::now()));
        self.work(
            move |a| a.detail(id),
            move |ui, r| {
                if let (Some(m), Ok(d)) = (&mut ui.more, r)
                    && m.0 == id
                {
                    m.1 = Some(Rc::new(d));
                    ui.redraw();
                }
            },
        );
    }

    pub fn draw_pane(&mut self, r: Rect) {
        let Some(l) = self.picked() else { return };
        let p = self.p;
        let top = self.area(PANE, r);
        let (x, w) = (r.x + 18.0, r.w - 36.0);
        let mut y = r.y + 14.0 - top;
        // Đầu bảng: biểu tượng, tên, nút đóng.
        let mut left = x;
        if !matches!(self.tab, Hardware | History) {
            self.portrait(&l, rect(x, y, 32.0, 32.0));
            left += 44.0;
        }
        let room = x + w - left - 34.0;
        let mut h = self.c.para(&l.name, left, y, room, Font::Head, p.ink);
        let sub = self.about_line(&l);
        if !sub.is_empty() {
            h += 1.0 + self.c.para(&sub, left, y + h + 1.0, room, Font::Body, p.muted);
        }
        let b = rect(x + w - 26.0, y - 2.0, 28.0, 28.0);
        if self.look("close").hot {
            self.c.round(b, 5.0, p.hover);
        }
        self.c.glyph("M5 5l8 8M13 5l-8 8", b.x + 5.0, b.y + 5.0, 18.0, p.ink);
        self.push(b, "close", |ui| {
            let t = ui.tab;
            ui.grids.get_mut(&t).unwrap().sel = None;
        })
        .name = tr("d.close").into();
        y += h.max(34.0);

        let hint = self.hint_line(&l);
        if !hint.is_empty() {
            y += 12.0;
            let h = self.c.gear.height(&hint, Font::Body, w - 20.0) + 16.0;
            self.c.round(rect(x, y, w, h), 5.0, p.hover);
            self.c.para(&hint, x + 10.0, y + 8.0, w - 20.0, Font::Body, p.ink);
            y += h;
        }
        let mut n = 0;
        for part in self.parts(&l) {
            y += 18.0;
            y += self.c.para(&part.title, x, y, w, Font::Bold, p.ink) + 5.0;
            for v in part.list {
                n += 1;
                let key = format!("field:{n}");
                if part.wide || v.k.is_empty() {
                    if !v.k.is_empty() {
                        y += self.c.para(&v.k, x, y, w, Font::Bold, p.ink) + 2.0;
                    }
                    y += self.field(&key, &v, x, y, w) + if part.wide { 10.0 } else { 3.0 };
                } else {
                    let a = self.c.para(&v.k, x, y, 112.0, Font::Body, p.muted);
                    let b = self.field(&key, &v, x + 124.0, y, w - 124.0);
                    y += a.max(b) + 5.0;
                }
            }
        }
        self.area_end(PANE, y + top - r.y + 24.0);
    }

    fn field(&mut self, key: &str, v: &Field, x: f32, y: f32, w: f32) -> f32 {
        let p = self.p;
        if let Some(t) = v.tone {
            let ink = p.tone(t);
            if !v.v.is_empty() {
                self.tag(&v.v, x, y + 10.0, w, ink, alpha(ink, 0.14));
            }
            return 22.0;
        }
        let mut h = 0.0;
        if !v.v.is_empty() {
            h = self.c.gear.height(&v.v, Font::Body, w);
            let r = rect(x, y, w, h);
            if self.look(key).hot {
                self.c.round(r.inset(-4.0, -2.0), 4.0, p.hover);
            }
            self.c.para(&v.v, x, y, w, Font::Body, p.ink);
            let text = v.v.clone();
            let hit = self.push(r, key, move |ui| {
                if window::copy(ui.hwnd, &text) {
                    ui.say(tr("copiedValue"));
                }
            });
            (hit.stop, hit.tip) = (false, tr("copyValue").into());
        }
        // Các nút chữ xếp ngang, hết chỗ thì xuống dòng.
        let (mut at, mut row) = (x, y + if h > 0.0 { h + 4.0 } else { 0.0 });
        for (i, (text, go)) in v.links.iter().enumerate() {
            let need = self.c.gear.width(text, Font::Body);
            if at > x && at + need > x + w {
                (at, row) = (x, row + 24.0);
            }
            let go = go.clone();
            at += self.link(text, at, row, w, p.accent, &format!("{key}:{i}"), move |ui| go(ui)) + 14.0;
        }
        if v.links.is_empty() { h } else { row + 22.0 - y }
    }

    fn about_line(&self, l: &Line) -> String {
        match self.tab {
            Procs | Details => {
                let r = &self.st.rows[l.first];
                match about_of(r) {
                    "" => r.name.to_string(),
                    a => a.into(),
                }
            }
            Tasks => match &*self.lists.tasks.as_ref().unwrap()[l.first].about {
                "" => l.sub.clone(),
                a => a.into(),
            },
            Safety => String::new(), // dấu hiệu nằm ngay bên dưới, đầy đủ hơn
            _ => l.sub.clone(),
        }
    }

    fn hint_line(&self, l: &Line) -> String {
        let of = |c: Cat| maybe(&format!("hint.{}", cat_key(c))).unwrap_or("").to_string();
        let inline = || format!("{}. {}", tr("inline"), tr("hint.unknown"));
        match self.tab {
            Procs | Details => {
                let rows = &self.st.rows;
                if l.items.iter().any(|i| is_wsl(&rows[*i])) {
                    tr("wslHint").into()
                } else if l.items.iter().any(|i| rows[*i].locked) {
                    tr("locked").into()
                } else {
                    of(rows[l.first].cat)
                }
            }
            Safety => match level(&self.lists.safety.as_ref().unwrap().items[l.first].risk) {
                Level::Danger => tr("safetyHint.danger"),
                Level::Warn => tr("safetyHint.warn"),
                Level::Calm => tr("safetyHint.calm"),
            }
            .into(),
            Hardware => {
                let x = &self.lists.hardware.as_ref().unwrap().parts[l.first];
                if x.state == "unknown" {
                    tr("hw.unsure").into()
                } else if x.why.is_empty() {
                    tr(&format!("hw.fine.{}", x.kind)).into()
                } else {
                    x.why.iter().map(|k| tr(&format!("hw.why.{k}"))).collect::<Vec<_>>().join("\n")
                }
            }
            Boot => {
                let x = &self.lists.startup.as_ref().unwrap()[l.first];
                if x.from == "store" && x.path.is_empty() {
                    String::new()
                } else if x.dead {
                    tr("deadHint").into()
                } else if x.inline {
                    inline()
                } else {
                    of(x.cat)
                }
            }
            Tasks => {
                let x = &self.lists.tasks.as_ref().unwrap()[l.first];
                if x.main.inline { inline() } else { of(x.main.cat) }
            }
            Services => {
                let x = &self.lists.services.as_ref().unwrap()[l.first];
                if x.protected {
                    tr("protectedItem").into()
                } else if x.cat == Cat::Windows
                    && let Some(s) = lose(&x.name)
                {
                    s.into()
                } else {
                    of(x.cat)
                }
            }
            _ => String::new(),
        }
    }

    fn parts(&self, l: &Line) -> Vec<Part2> {
        let mut out = if self.tab.procs() { self.about_proc(l) } else { self.about_item(l) };
        if let Some(r) = self.risk_of(l).0 {
            let list = r
                .signs
                .iter()
                .map(|s| {
                    let hard = if s.hard { format!(", {}", tr("hard")) } else { String::new() };
                    let why = tf!(&format!("sign.{}.why", s.key), s.detail);
                    f(&format!("{} ({}{hard})", tr(&format!("sign.{}", s.key)), tf!("points", s.points)), why)
                })
                .collect();
            out.insert(0, Part2 { title: tr("signs").into(), list, wide: true });
        }
        out
    }

    fn file_facts(&self, file: &Option<Arc<FileInfo>>, path: &Str, cmd: &str) -> Vec<Field> {
        let mut out = vec![f(tr("d.path"), if path.is_empty() { tr("d.noPath").to_string() } else { path.to_string() })];
        if !path.is_empty() {
            let (a, b) = (path.clone(), path.clone());
            out[0].links = vec![
                (tr("reveal").into(), Rc::new(move |ui: &mut Ui| ui.reveal(a.clone())) as Go),
                (
                    tr("copy").into(),
                    Rc::new(move |ui: &mut Ui| {
                        if window::copy(ui.hwnd, &b) {
                            ui.say(tr("copied"));
                        }
                    }),
                ),
            ];
        }
        if !cmd.is_empty() {
            out.push(f(tr("d.cmd"), cmd));
        }
        let Some(i) = file.as_ref().filter(|_| !path.is_empty()) else {
            if !path.is_empty() {
                out.push(f(tr("d.sig"), tr("checking")));
            }
            return out;
        };
        let s = &i.sig;
        let posing = || matches!(s.signer.to_lowercase().as_str(), "microsoft corporation" | "microsoft windows");
        out.push(f(
            tr("d.sig"),
            if missing(i) {
                tr("missing")
            } else if s.state != SigState::Valid {
                tr(&format!("sigLong.{}", sig_key(s.state)))
            } else if s.package {
                tr("sigPackage")
            } else if s.microsoft {
                tr("sigMicrosoft")
            } else if posing() {
                tr("sigFake")
            } else {
                tr("sigValid")
            },
        ));
        let mut add = |k: &str, v: &str| {
            if !v.is_empty() {
                out.push(f(tr(k), v))
            }
        };
        add("d.signer", &s.signer);
        add("d.pkg", &i.package);
        add("d.version", &i.version);
        add("d.company", &i.company);
        if i.size > 0 {
            add("d.size", &bytes(i.size as f64));
            add("d.modified", &when(i.modified));
        }
        out
    }

    fn about_proc(&self, l: &Line) -> Vec<Part2> {
        let rows = &self.st.rows;
        let r = &rows[l.first];
        let d = self.more.as_ref().filter(|m| m.0 == r.id).and_then(|m| m.1.clone());
        let sum = |g: fn(&Row) -> f64| l.items.iter().map(|i| g(&rows[*i])).sum::<f64>();
        let mut used = vec![
            f("CPU", percent(l.cpu)),
            f(tr("col.mem"), bytes(l.mem)),
            f(tr("d.ws"), bytes(sum(|r| r.working as f64))),
            f(tr("d.commit"), bytes(sum(|r| r.commit as f64))),
            f(tr("col.disk"), l.disk.map_or(tr("d.noDisk").into(), percent)),
            f(tr("d.read"), speed(sum(|r| r.read as f64))),
            f(tr("d.write"), speed(sum(|r| r.write as f64))),
            f(tr("col.net"), bits(l.net)),
            f(tr("col.thr"), whole(sum(|r| r.threads as f64))),
            f(tr("col.hnd"), whole(sum(|r| r.handles as f64))),
            f(tr("col.time"), clock(sum(|r| r.cpu_time as f64) as i64)),
        ];
        let flow = l.items.iter().filter_map(|i| rows[*i].flow).reduce(|a, b| (a.0 + b.0, a.1 + b.1));
        let at = used.iter().position(|x| x.k == tr("col.net")).unwrap() + 1;
        let both = |on: bool| {
            let done = if on { "did.split" } else { "did.unsplit" };
            let go: Go = Rc::new(move |ui| ui.act(move |a| a.split_traffic(on), move |_, _| tr(done).into()));
            Field { links: vec![(tr(if on { "d.split" } else { "d.unsplit" }).into(), go)], ..f(tr("d.ways"), "") }
        };
        match flow {
            None => used.insert(at, both(true)),
            Some((up, down)) => _ = used.splice(at..at, [f(tr("d.up"), bits(up as f64)), f(tr("d.down"), bits(down as f64)), both(false)]),
        }
        let many = l.items.len() > 1;
        if many {
            used.insert(0, f(tr("d.count"), whole(l.items.len() as f64)));
        }
        let mut out = vec![part(tr("d.use"), used)];
        if many {
            let mut kin: Vec<(String, usize, f64, f64)> = vec![];
            for i in &l.items {
                let (r, name) = (&rows[*i], name_of(&rows[*i]));
                match kin.iter_mut().find(|k| k.0 == name) {
                    Some(k) => (k.1, k.2, k.3) = (k.1 + 1, k.2 + r.mem as f64, k.3 + r.cpu),
                    None => kin.push((name, 1, r.mem as f64, r.cpu)),
                }
            }
            kin.sort_by(|a, b| b.2.total_cmp(&a.2));
            if kin.len() > 1 {
                let show = |(name, n, mem, cpu): (String, usize, f64, f64)| {
                    f(&if n > 1 { format!("{name} ({n})") } else { name }, format!("{}, CPU {}", bytes(mem), percent(cpu)))
                };
                out.push(part(tr("d.kin"), kin.into_iter().take(12).map(show).collect()));
            }
        }
        let empty = Rc::new(Detail::default());
        let more = d.as_ref().unwrap_or(&empty);
        out.push(part(tr("d.file"), self.file_facts(&more.file, &r.path, &more.command)));

        let state = if l.items.iter().any(|i| rows[*i].hung) {
            "hung"
        } else if l.items.iter().all(|i| rows[*i].suspended) {
            "suspended"
        } else {
            "running"
        };
        let mut list = vec![f("PID", r.id.pid.to_string()), f(tr("col.state"), tr(state))];
        if let Some(w) = l.items.iter().map(|i| &rows[*i].window).find(|w| !w.is_empty()) {
            list.push(f(tr("d.window"), &**w));
        }
        if !r.services.is_empty() {
            list.push(f(tr("d.services"), &*r.services));
        }
        match r.parent.and_then(|id| rows.iter().find(|x| x.id == id)) {
            Some(q) => {
                let id = q.id.to_string();
                let text = format!("{} (PID {})", if q.title.is_empty() { &q.name } else { &q.title }, q.id.pid);
                list.push(Field { links: vec![(text, Rc::new(move |ui| ui.jump(Details, &id)))], ..f(tr("d.parent"), "") });
            }
            None => list.push(f(tr("d.parent"), tr("d.parentGone"))),
        }
        if r.root == r.id {
            list.push(f(tr("col.by"), tr(&format!("byLong.{}", by_key(r.by)))));
        }
        if r.started > 0 {
            list.push(f(tr("d.started"), when(r.started)));
        }
        if !r.user.is_empty() {
            list.push(f(tr("col.user"), &*r.user));
            list.push(f(tr("col.admin"), yes(r.elevated)));
        }
        if !r.arch.is_empty() {
            list.push(f(tr("col.arch"), r.arch));
        }
        if !more.priority.is_empty() {
            list.push(f(tr("d.prio"), tr(&format!("prio.{}", more.priority))));
        }
        if let Some(names) = &more.linux {
            list.push(f(tr("d.linux"), if names.is_empty() { tr("d.noLinux").into() } else { names.join(", ") }));
        }
        out.push(part(tr("d.proc"), list));
        if d.is_some() {
            const MOST: usize = 30;
            let mut conns: Vec<&Conn> = more.conns.iter().collect();
            conns.sort_by_key(|c| c.remote.is_empty());
            let mut list: Vec<Field> = conns
                .iter()
                .take(MOST)
                .map(|c| f("", format!("{} {}", if c.remote.is_empty() { &c.local } else { &c.remote }, tr(&format!("tcp.{}", c.state)))))
                .collect();
            if conns.is_empty() {
                list.push(f("", tr("d.noNet")));
            } else if conns.len() > MOST {
                list.push(f("", tf!("d.more", conns.len() - MOST)));
            }
            out.push(part(tr("d.net"), list));
        }
        out
    }

    fn about_item(&self, l: &Line) -> Vec<Part2> {
        let head = self.tab.name();
        match self.tab {
            History => {
                let x = &self.lists.history.as_ref().unwrap()[l.first];
                let word = |s: &str| maybe(&format!("state.{s}")).map_or_else(|| s.to_string(), String::from);
                let steps: Vec<String> = x
                    .changes
                    .iter()
                    .map(|c| {
                        let what = if c.kind == "startup" || c.kind == "entry" { title(&x.title) } else { format!("{}, {}", word(&c.from), word(&c.to)) };
                        format!("{}: {what}", c.id)
                    })
                    .collect();
                let undone = if x.undone { chip(tr("col.undone"), tr("undone"), Tone::Off) } else { chip(tr("col.undone"), tr("canUndo"), Tone::On) };
                vec![part(head, vec![f(tr("col.what"), title(&x.title)), f(tr("col.at"), when(x.at)), undone, f(tr("changedTo"), steps.join("\n"))])]
            }
            Hardware => vec![self.about_part(&self.lists.hardware.as_ref().unwrap().parts[l.first])],
            Safety => {
                let x = &self.lists.safety.as_ref().unwrap().items[l.first];
                let r = x.risk.as_ref().unwrap();
                let mut list = vec![
                    f(tr("col.kind"), tr(&format!("kind.{}", x.kind))),
                    chip(tr("col.level"), super::fmt::grade(r), r.level.into()),
                    f(tr("col.score"), r.score.to_string()),
                ];
                if x.kind != "proc" {
                    list.push(f(tr("col.from"), &*x.place));
                }
                if !x.value.is_empty() {
                    list.push(f(tr("d.cmd"), &*x.value));
                }
                let mut out = vec![part(head, list)];
                if !x.path.is_empty() {
                    let mut facts = self.file_facts(&x.file, &x.path, "");
                    if x.file.is_none() {
                        facts.truncate(1); // tiến trình: chữ ký đã nằm ở tab Chi tiết
                    }
                    out.push(part(tr("d.file"), facts));
                }
                out
            }
            Services => {
                let x = &self.lists.services.as_ref().unwrap()[l.first];
                let on = x.state != "stopped";
                let mut list = vec![f(tr("d.name"), &*x.name), chip(tr("col.state"), tr(&format!("svc.{}", x.state)), if on { Tone::On } else { Tone::Off })];
                list.push(if x.start.is_empty() {
                    f(tr("col.start"), tr("d.noPath"))
                } else {
                    chip(tr("col.start"), tr(&format!("startType.{}", x.start)), of_start(x.start))
                });
                if x.pid > 0 {
                    list.push(f("PID", x.pid.to_string()));
                }
                if !x.user.is_empty() {
                    list.push(f(tr("col.user"), &*x.user));
                }
                list.push(chip(tr("col.cat"), cat(x.cat), x.cat.into()));
                if !x.about.is_empty() && *x.about != l.sub {
                    list.push(f(tr("d.ownWords"), &*x.about));
                }
                vec![part(head, list), part(tr("d.file"), self.file_facts(&x.file, &x.path, &x.command))]
            }
            Tasks => {
                let x = &self.lists.tasks.as_ref().unwrap()[l.first];
                let state = if x.enabled && x.state == "ready" { tr("onNow") } else { tr(&format!("taskState.{}", x.state)) };
                let mut list = vec![
                    f(tr("d.where"), if l.sub.is_empty() { "\\" } else { &l.sub }),
                    chip(tr("col.state"), state, if x.enabled { Tone::On } else { Tone::Off }),
                    f(tr("col.when"), self.when_of(x)),
                    f(tr("col.last"), if x.last_run > 0 { when(x.last_run) } else { tr("never").into() }),
                ];
                if x.last_run > 0 {
                    list.push(f(tr("d.result"), if x.last_result == 0 { tr("d.good").into() } else { format!("0x{:X}", x.last_result) }));
                }
                if x.next_run > 0 {
                    list.push(f(tr("d.next"), when(x.next_run)));
                }
                if !x.user.is_empty() {
                    list.push(f(tr("col.user"), &*x.user));
                }
                list.push(f(tr("col.admin"), yes(x.elevated || &*x.user == "SYSTEM")));
                list.push(f(tr("d.hidden"), yes(x.hidden)));
                if !x.also.is_empty() {
                    list.push(f(tr("d.also"), x.also.iter().map(|s| &**s).collect::<Vec<_>>().join("\n")));
                }
                if !x.author.is_empty() {
                    list.push(f(tr("d.author"), &*x.author));
                }
                if !x.main.via.is_empty() {
                    list.push(f(tr("d.via"), via(&x.main.via, x.main.inline)));
                }
                list.push(chip(tr("col.cat"), cat(x.main.cat), x.main.cat.into()));
                vec![part(head, list), part(tr("d.file"), self.file_facts(&x.main.file, &x.main.program, &x.main.command))]
            }
            _ => {
                let x = &self.lists.startup.as_ref().unwrap()[l.first];
                let mut list = vec![
                    chip(tr("col.state"), tr(if x.enabled { "onNow" } else { "offNow" }), if x.enabled { Tone::On } else { Tone::Off }),
                    f(tr("col.from"), tr(&format!("from.{}", x.from))),
                ];
                if !x.via.is_empty() {
                    list.push(f(tr("d.via"), via(&x.via, x.inline)));
                }
                list.push(chip(tr("col.cat"), cat(x.cat), x.cat.into()));
                let file = match (x.from == "store", x.path.is_empty()) {
                    (true, true) => vec![f(tr("d.pkg"), &*x.command)],
                    (store, _) => self.file_facts(&x.file, &x.path, if store { "" } else { &x.command }),
                };
                vec![part(head, list), part(tr("d.file"), file)]
            }
        }
    }

    fn about_part(&self, x: &Part) -> Part2 {
        let mut list = vec![chip(tr("col.state"), tr(&format!("hw.state.{}", x.state)), super::grid::of_state(x.state))];
        let mut add = |k: &str, on: bool, v: String| {
            if on && !v.is_empty() {
                list.push(f(tr(&format!("hw.f.{k}")), v))
            }
        };
        let disk = x.kind == "disk";
        add("kind", true, maybe(&format!("hw.media.{}", x.media)).unwrap_or(x.media).into());
        add("model", true, x.model.clone());
        add("maker", true, x.maker.clone());
        add("slot", true, x.slot.clone());
        add("memory", x.kind == "gpu" && x.size > 0, bytes(x.size as f64));
        if x.kind != "gpu" && x.size > 0 {
            list.push(f(tr("d.size"), bytes(x.size as f64)));
        }
        let mut add = |k: &str, on: bool, v: String| {
            if on && !v.is_empty() {
                list.push(f(tr(&format!("hw.f.{k}")), v))
            }
        };
        add("temp", x.temp > 0.0, tf!("hw.degrees", whole(x.temp)));
        if let Some(l) = life(x) {
            add("wear", true, percent(l));
        }
        if let Some(s) = x.spare {
            add("spare", true, percent(s as f64));
        }
        add("written", x.written > 0, bytes(x.written as f64));
        add("read", x.read > 0, bytes(x.read as f64));
        if let Some(wear) = x.wear.filter(|_| disk) {
            // Bao lâu nữa ổ hết tuổi thọ. Chưa đủ ngày theo dõi thì chỉ nói theo giờ bật máy, và nói rõ là đang theo dõi.
            add("daily", x.daily > 0, tf!("hw.perDay", bytes(x.daily as f64), x.days));
            let end = month(self.st.now.at + x.left * 86_400_000);
            if x.left > 3650 {
                add("ends", true, tr("hw.long").into());
            } else if x.left >= 60 {
                add("ends", true, tf!("hw.about.m", x.left / 30, end));
            } else if x.left > 0 {
                add("ends", true, tf!("hw.about.d", x.left, end));
            } else if x.left_on > 0 {
                add("ends", true, format!("{} {}", tf!("hw.leftOn", whole(x.left_on as f64)), tf!("hw.watching", x.days)));
            } else if wear < 5 {
                add("ends", true, tr("hw.tooNew").into());
            }
        }
        add("hours", x.hours > 0, tf!("hw.hours", whole(x.hours as f64)));
        add("unsafe", x.unsafe_offs > 0, tf!("hw.times", whole(x.unsafe_offs as f64)));
        add("errors", x.bus == "nvme", tf!("hw.times", whole(x.errors as f64)));
        if let Some(c) = x.charge {
            add("charge", true, percent(c as f64));
        }
        add("power", !x.power.is_empty(), tr(&format!("hw.power.{}", if x.power.is_empty() { "using" } else { x.power })).into());
        let wh = |v: u32| tf!("hw.wh", crate::lang::number(v as f64 / 1000.0, 1));
        add("full", x.full > 0, wh(x.full));
        add("design", x.design > 0, wh(x.design));
        add("cycles", x.cycles > 0, tf!("hw.times", x.cycles));
        add("speed", x.speed > 0, tf!("hw.mts", x.speed));
        add("rated", x.rated > 0, tf!("hw.mts", x.rated));
        add("driver", true, x.driver.clone());
        add("date", !x.driver_date.is_empty(), day_of(&x.driver_date));
        add("fan", x.fan > 0, tf!("hw.rpm", whole(x.fan)));
        add("count", x.kind == "faults", tf!("hw.times", x.count));
        add("last", x.last > 0, when(x.last));
        part(tr(&format!("hw.kind.{}", x.kind)), list)
    }
}

fn via(name: &str, inline: bool) -> String {
    let s = tf!("via", file_name(name));
    if inline { format!("{s}. {}", tr("inline")) } else { s }
}
