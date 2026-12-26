//! Bảng danh sách: cột, sắp xếp, vẽ từng dòng đang nhìn thấy, chọn bằng chuột và bàn phím.

use super::Tab::*;
use super::fmt::*;
use super::lines::*;
use super::shell::Cmd;
use super::theme::{Tone, of_start};
use super::*;
use crate::lang::{bits, bytes, percent, title};
use std::cmp::Ordering;

pub const ROW: f32 = 32.0;
const TWO: f32 = 48.0;
const SECTION: f32 = 42.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum C {
    Name,
    State,
    By,
    Pub,
    Started,
    Pid,
    Cpu,
    Gpu,
    Mem,
    Disk,
    Net,
    User,
    Time,
    Thr,
    Hnd,
    Arch,
    Admin,
    About,
    Flip,
    Now,
    Cat,
    From,
    Path,
    When,
    Last,
    Level,
    Score,
    Kind,
    Life,
    Temp,
    Note,
    What,
    At,
    Undone,
    Start,
}

/// keep là thứ tự nhường chỗ khi bảng hẹp: số nhỏ ẩn trước, 0 không bao giờ ẩn.
struct Col {
    c: C,
    w: f32,
    keep: u8,
    num: bool,
}

const fn col(c: C, w: f32, keep: u8) -> Col {
    Col { c, w, keep, num: false }
}
const fn num(c: C, w: f32, keep: u8) -> Col {
    Col { c, w, keep, num: true }
}

const PROCS: &[Col] = &[
    col(C::Name, 0.0, 0),
    col(C::State, 108.0, 1),
    col(C::By, 142.0, 3),
    col(C::Pub, 150.0, 2),
    num(C::Started, 92.0, 1),
    num(C::Pid, 66.0, 1),
    num(C::Cpu, 68.0, 0),
    num(C::Gpu, 60.0, 2),
    num(C::Mem, 80.0, 0),
    num(C::Disk, 84.0, 4),
    num(C::Net, 108.0, 4),
];
const DETAILS: &[Col] = &[
    col(C::Name, 0.0, 0),
    num(C::Pid, 66.0, 9),
    col(C::State, 108.0, 6),
    col(C::User, 100.0, 7),
    num(C::Cpu, 68.0, 0),
    num(C::Mem, 80.0, 0),
    num(C::Time, 114.0, 5),
    num(C::Thr, 64.0, 2),
    num(C::Hnd, 74.0, 1),
    col(C::Arch, 84.0, 3),
    col(C::Admin, 118.0, 4),
    col(C::About, 200.0, 8),
];
const STARTUP: &[Col] = &[
    col(C::Name, 0.0, 0),
    col(C::Flip, 140.0, 0),
    col(C::Now, 130.0, 5),
    col(C::Pub, 170.0, 4),
    col(C::Cat, 178.0, 3),
    col(C::From, 190.0, 2),
    col(C::Path, 220.0, 1),
];
const SERVICES: &[Col] = &[
    col(C::Name, 0.0, 0),
    num(C::Pid, 66.0, 2),
    col(C::Flip, 140.0, 0),
    col(C::Start, 146.0, 2),
    col(C::Cat, 178.0, 2),
    col(C::Pub, 190.0, 1),
    col(C::User, 170.0, 1),
];
const TASKS: &[Col] =
    &[col(C::Name, 0.0, 0), col(C::Flip, 140.0, 0), col(C::When, 150.0, 3), col(C::Last, 150.0, 1), col(C::Cat, 178.0, 4), col(C::Pub, 170.0, 2)];
const SAFETY: &[Col] = &[col(C::Name, 0.0, 0), col(C::Level, 120.0, 0), num(C::Score, 70.0, 0), col(C::Kind, 210.0, 1)];
const HARDWARE: &[Col] = &[col(C::Name, 0.0, 0), col(C::State, 160.0, 0), num(C::Life, 128.0, 0), num(C::Temp, 92.0, 0), col(C::Note, 260.0, 1)];
const HISTORY: &[Col] = &[col(C::Name, 0.0, 0), col(C::What, 190.0, 0), num(C::At, 150.0, 0), col(C::Undone, 170.0, 1)];

fn cols(t: Tab) -> &'static [Col] {
    match t {
        Procs => PROCS,
        Details => DETAILS,
        Boot => STARTUP,
        Services => SERVICES,
        Tasks => TASKS,
        Safety => SAFETY,
        Hardware => HARDWARE,
        _ => HISTORY,
    }
}

fn key(c: C) -> &'static str {
    match c {
        C::Name => "name",
        C::State | C::Flip => "state",
        C::By => "by",
        C::Pub => "pub",
        C::Started => "started",
        C::Pid => "pid",
        C::Cpu => "cpu",
        C::Gpu => "gpu",
        C::Mem => "mem",
        C::Disk => "disk",
        C::Net => "net",
        C::User => "user",
        C::Time => "time",
        C::Thr => "thr",
        C::Hnd => "hnd",
        C::Arch => "arch",
        C::Admin => "admin",
        C::About => "about",
        C::Now => "now",
        C::Cat => "cat",
        C::From => "from",
        C::Path => "path",
        C::When => "when",
        C::Last => "last",
        C::Level => "level",
        C::Score => "score",
        C::Kind => "kind",
        C::Life => "life",
        C::Temp => "temp",
        C::Note => "note",
        C::What => "what",
        C::At => "at",
        C::Undone => "undone",
        C::Start => "start",
    }
}

#[derive(Default)]
pub struct Grid {
    pub sort: Option<C>,
    pub down: bool,
    pub open: HashSet<String>,
    pub sel: Option<String>,
    pub lines: Rc<Vec<Line>>,
    at: HashMap<String, usize>,
    body: Rect,
}

impl Grid {
    pub fn new(t: Tab, saved: &str) -> Grid {
        let mut g = Grid::default();
        (g.sort, g.down) = match t {
            Safety => (Some(C::Score), true),
            History => (Some(C::At), true),
            Hardware => (None, false),
            _ => (Some(C::Name), false),
        };
        if let Some((k, way)) = saved.split_once(' ')
            && let Some(c) = cols(t).iter().find(|c| key(c.c) == k)
        {
            (g.sort, g.down) = (Some(c.c), way == "down");
        }
        g
    }

    pub fn line(&self) -> Option<&Line> {
        self.lines.get(*self.at.get(self.sel.as_ref()?)?)
    }
}

/// Nội dung một ô.
enum Cell {
    Text(String),
    Faint(String),
    Alert(String),
    Chip(String, Tone),
    Flip(bool, String),
    Heat(String, u8),
}

enum Val {
    Num(f64),
    Text(String),
}

fn step(v: f64, at: [f64; 4]) -> u8 {
    at.iter().filter(|x| v >= **x).count() as u8
}

fn plain((text, look): (String, Option<bool>)) -> Cell {
    match look {
        None => Cell::Faint(text),
        Some(false) => Cell::Text(text),
        Some(true) => Cell::Alert(text),
    }
}

impl Ui {
    pub fn grid(&self) -> Option<&Grid> {
        self.grids.get(&self.tab)
    }

    pub fn picked(&self) -> Option<Line> {
        self.grid()?.line().cloned()
    }

    fn state_of(&self, items: &[usize]) -> (&'static str, bool) {
        let rows = &self.st.rows;
        if items.iter().any(|i| rows[*i].hung) {
            (tr("hung"), true)
        } else if !items.is_empty() && items.iter().all(|i| rows[*i].suspended) {
            (tr("suspended"), false)
        } else {
            ("", false)
        }
    }

    fn cell(&self, c: C, l: &Line) -> Cell {
        use Cell::*;
        if self.tab.procs() {
            let r = &self.st.rows[l.first];
            let total = self.st.machine.mem_total.max(1) as f64;
            return match c {
                C::Cpu => Heat(percent(l.cpu), step(l.cpu, [0.5, 3.0, 10.0, 30.0])),
                C::Gpu => Heat(if l.gpu > 0.0 { percent(l.gpu) } else { String::new() }, step(l.gpu, [0.5, 5.0, 20.0, 50.0])),
                C::Mem => Heat(bytes(l.mem), step(100.0 * l.mem / total, [0.4, 1.5, 5.0, 15.0])),
                C::Disk => match l.disk {
                    Some(v) => Heat(if v > 0.0 { percent(v) } else { "0".into() }, step(v, [0.1, 2.0, 10.0, 40.0])),
                    None => Heat("–".into(), 0),
                },
                C::Net => Heat(if l.net > 0.0 { bits(l.net) } else { String::new() }, step(l.net, [1e4, 1.25e5, 1.25e6, 1.25e7])),
                C::State => match self.state_of(&l.items) {
                    (s, true) => Alert(s.into()),
                    (s, false) => Text(s.into()),
                },
                C::By if l.depth > 0 => Text(String::new()),
                C::By => Chip(tr(&format!("by.{}", by_key(r.by))).into(), r.by.into()),
                C::Pub => plain(publisher(&r.path, r.locked, r.sig.map(|s| (s, &*r.signer, false)))),
                C::Started => Text(if r.started > 0 { stamp(r.started) } else { String::new() }),
                C::Pid => Text(if l.items.len() > 1 { String::new() } else { r.id.pid.to_string() }),
                C::User => Text(r.user.to_string()),
                C::Time => Text(clock(r.cpu_time)),
                C::Thr => Text(whole(r.threads)),
                C::Hnd => Text(whole(r.handles)),
                C::Arch => Text(r.arch.into()),
                C::Admin => Text(
                    if r.elevated {
                        tr("yes")
                    } else if r.user.is_empty() {
                        ""
                    } else {
                        tr("no")
                    }
                    .into(),
                ),
                C::About => Text(match about_of(r) {
                    "" => r.title.to_string(),
                    a => a.into(),
                }),
                _ => Text(String::new()),
            };
        }
        match self.tab {
            Boot => {
                let x = &self.lists.startup.as_ref().unwrap()[l.first];
                match c {
                    C::Flip => Flip(x.enabled, tr(if x.enabled { "onNow" } else { "offNow" }).into()),
                    C::Now if x.inline || x.path.is_empty() => Text(String::new()),
                    C::Now if x.dead => Chip(tr("deadNow").into(), Tone::Warn),
                    C::Now if self.running_now(x) => Chip(tr("running").into(), Tone::On),
                    C::Now => Chip(tr("notRunning").into(), Tone::Off),
                    C::Pub => plain(self.startup_pub(l.first)),
                    C::Cat => Chip(cat(x.cat).into(), x.cat.into()),
                    C::From => Text(tr(&format!("from.{}", x.from)).into()),
                    _ => Text(x.path.to_string()),
                }
            }
            Services => {
                let x = &self.lists.services.as_ref().unwrap()[l.first];
                match c {
                    C::Pid => Text(if x.pid > 0 { x.pid.to_string() } else { String::new() }),
                    C::Flip => Flip(x.state != "stopped", tr(&format!("svc.{}", x.state)).into()),
                    C::Start if x.start.is_empty() => Text(String::new()),
                    C::Start => Chip(tr(&format!("startType.{}", x.start)).into(), of_start(x.start)),
                    C::Cat => Chip(cat(x.cat).into(), x.cat.into()),
                    C::Pub => plain(publisher_of(&x.path, &x.file)),
                    _ => Text(x.user.to_string()),
                }
            }
            Tasks => {
                let x = &self.lists.tasks.as_ref().unwrap()[l.first];
                match c {
                    C::Flip => Flip(
                        x.enabled,
                        tr(if !x.enabled {
                            "offNow"
                        } else if x.state == "running" {
                            "running"
                        } else {
                            "onNow"
                        })
                        .into(),
                    ),
                    C::When => Text(self.when_of(x)),
                    C::Last if x.last_run > 0 => Text(when(x.last_run)),
                    C::Last => Faint(tr("never").into()),
                    C::Cat => Chip(cat(x.main.cat).into(), x.main.cat.into()),
                    _ if x.main.inline => Alert(tf!("via", x.main.via)),
                    _ => plain(publisher_of(&x.main.program, &x.main.file)),
                }
            }
            Safety => {
                let x = &self.lists.safety.as_ref().unwrap().items[l.first];
                let r = x.risk.as_ref().unwrap();
                match c {
                    C::Level => Chip(super::fmt::grade(r).into(), r.level.into()),
                    C::Score => Text(r.score.to_string()),
                    _ => Text(tr(&format!("kind.{}", x.kind)).into()),
                }
            }
            Hardware => {
                let x = &self.lists.hardware.as_ref().unwrap().parts[l.first];
                match c {
                    C::State => Chip(tr(&format!("hw.state.{}", x.state)).into(), of_state(x.state)),
                    C::Life => Text(life(x).map_or(String::new(), percent)),
                    C::Temp => Text(if x.temp > 0.0 { tf!("hw.degrees", whole(x.temp)) } else { String::new() }),
                    _ => Text(part_note(x)),
                }
            }
            _ => {
                let x = &self.lists.history.as_ref().unwrap()[l.first];
                match c {
                    C::What => Text(title(&x.title)),
                    C::At => Text(when(x.at)),
                    _ if x.undone => Chip(tr("undone").into(), Tone::Off),
                    _ => Chip(tr("canUndo").into(), Tone::On),
                }
            }
        }
    }

    pub fn when_of(&self, x: &Task) -> String {
        if x.triggers.is_empty() {
            return tr("whenNone").into();
        }
        x.triggers.iter().map(|k| tr(&format!("when.{k}"))).collect::<Vec<_>>().join(", ")
    }

    fn value(&self, c: C, l: &Line) -> Val {
        use Val::*;
        if c == C::Name {
            return Text(l.name.clone());
        }
        if self.tab.procs() {
            let r = &self.st.rows[l.first];
            match c {
                C::Cpu => return Num(l.cpu),
                C::Gpu => return Num(l.gpu),
                C::Mem => return Num(l.mem),
                C::Disk => return Num(l.disk.unwrap_or(-1.0)),
                C::Net => return Num(l.net),
                C::Started => return Num(r.started as f64),
                C::Pid => return Num(if l.items.len() > 1 { 0.0 } else { r.id.pid as f64 }),
                C::Time => return Num(r.cpu_time as f64),
                C::Thr => return Num(r.threads as f64),
                C::Hnd => return Num(r.handles as f64),
                _ => {}
            }
        }
        match (self.tab, c) {
            (Services, C::Pid) => return Num(self.lists.services.as_ref().unwrap()[l.first].pid as f64),
            (Tasks, C::Last) => return Num(self.lists.tasks.as_ref().unwrap()[l.first].last_run as f64),
            (Safety, C::Score) => return Num(self.lists.safety.as_ref().unwrap().items[l.first].risk.as_ref().unwrap().score as f64),
            (Hardware, C::Life) => return Num(life(&self.lists.hardware.as_ref().unwrap().parts[l.first]).unwrap_or(101.0)),
            (Hardware, C::Temp) => return Num(self.lists.hardware.as_ref().unwrap().parts[l.first].temp),
            (History, C::At) => return Num(self.lists.history.as_ref().unwrap()[l.first].at as f64),
            _ => {}
        }
        match self.cell(c, l) {
            Cell::Text(s) | Cell::Faint(s) | Cell::Alert(s) | Cell::Chip(s, _) | Cell::Flip(_, s) | Cell::Heat(s, _) => Text(s),
        }
    }

    pub fn arrange(&self, g: &Grid, list: &mut Vec<Line>) {
        let Some(c) = g.sort else { return };
        let mut keyed: Vec<(Val, Line)> = std::mem::take(list).into_iter().map(|l| (self.value(c, &l), l)).collect();
        keyed.sort_by(|(x, a), (y, b)| {
            let o = match (x, y) {
                (Val::Num(x), Val::Num(y)) => x.total_cmp(y),
                (Val::Text(x), Val::Text(y)) => collate(x, y),
                _ => Ordering::Equal,
            };
            if g.down { o.reverse() } else { o }.then_with(|| collate(&a.name, &b.name)).then_with(|| a.key.cmp(&b.key))
        });
        *list = keyed.into_iter().map(|x| x.1).collect();
        // Đang rê chuột trên bảng thì giữ nguyên thứ tự, để dòng không chạy mất đúng lúc bấm.
        if self.inside && g.body.has(self.mouse) {
            list.sort_by_key(|l| g.at.get(&l.key).copied().unwrap_or(usize::MAX));
        }
    }

    /// Tính lại các dòng nếu số liệu, bộ lọc hoặc cách xếp vừa đổi.
    pub fn rebuild(&mut self) {
        if !std::mem::take(&mut self.dirty) || !self.tab.listed() {
            return;
        }
        let lines = self.lines_now();
        let g = self.grids.get_mut(&self.tab).unwrap();
        g.at = lines.iter().enumerate().map(|(i, l)| (l.key.clone(), i)).collect();
        g.lines = Rc::new(lines);
        if g.sel.as_ref().is_some_and(|k| !g.at.contains_key(k)) {
            g.sel = None;
        }
        self.ask_more();
    }

    pub fn stale(&mut self) {
        self.dirty = true;
        self.redraw();
    }

    fn sort_by(&mut self, c: C) {
        let t = self.tab;
        let g = self.grids.get_mut(&t).unwrap();
        if g.sort == Some(c) {
            g.down = !g.down;
        } else {
            (g.sort, g.down) = (Some(c), cols(t).iter().any(|x| x.c == c && x.num) && c != C::Pid);
        }
        g.at.clear(); // người dùng vừa bảo xếp lại, nên không giữ thứ tự cũ
        let v = format!("{} {}", key(c), if g.down { "down" } else { "up" });
        self.save(&format!("sort.{}", t.key()), &v);
        self.stale();
    }

    pub fn select(&mut self, k: &str) {
        self.grids.get_mut(&self.tab).unwrap().sel = Some(k.into());
        self.more = None;
        self.ask_more();
        self.redraw();
    }

    pub fn toggle(&mut self, k: &str) {
        let g = self.grids.get_mut(&self.tab).unwrap();
        if g.at.get(k).is_none_or(|i| g.lines[*i].items.len() < 2 || g.lines[*i].leaf) {
            return;
        }
        if !g.open.remove(k) {
            g.open.insert(k.into());
        }
        self.stale();
    }

    fn head_tall(&self) -> f32 {
        if self.tab == Procs { 52.0 } else { 32.0 }
    }

    /// Cuộn để thấy dòng đang chọn.
    pub fn reveal_line(&mut self, center: bool) {
        let Some(g) = self.grid() else { return };
        let Some(at) = g.sel.as_ref().and_then(|k| g.at.get(k)) else { return };
        let y: f32 = g.lines[..*at].iter().map(tall).sum();
        let (now, h) = self.scrolled(VIEW);
        let room = if h > 0.0 { h } else { self.size.1 - 180.0 };
        if center {
            self.scroll_to(VIEW, y - room / 2.0);
        } else {
            self.scroll_to(VIEW, now.min(y).max(y + tall(&g.lines[*at]) - room));
        }
    }

    pub fn grid_key(&mut self, vk: u32) -> bool {
        let g = self.grid().unwrap();
        let keys: Vec<&Line> = g.lines.iter().filter(|l| l.section.is_none()).collect();
        let at = keys.iter().position(|l| Some(&l.key) == g.sel.as_ref());
        let last = keys.len() as i64 - 1;
        let now = at.map_or(-1, |i| i as i64);
        let go = match vk {
            40 => now + 1,
            38 => now - 1,
            36 => 0,
            35 => last,
            34 => now + 15,
            33 => now - 15,
            37 | 39 | 13 | 32 | 46 => {
                let Some(l) = at.map(|i| keys[i]) else { return false };
                let (k, open) = (l.key.clone(), g.open.contains(&l.key));
                match vk {
                    39 if !open => self.toggle(&k),
                    37 if open => self.toggle(&k),
                    46 => self.run(Cmd::Stop),
                    32 => self.flip(),
                    _ => {}
                }
                return true;
            }
            _ => return false,
        };
        if last >= 0 {
            let k = keys[go.clamp(0, last) as usize].key.clone();
            self.select(&k);
            self.reveal_line(false);
        }
        true
    }

    // ---- Vẽ ----

    pub fn draw_grid(&mut self, r: Rect) {
        let t = self.tab;
        let p = self.p;
        // Ẩn bớt cột phụ để cột Tên luôn đọc được.
        let mut show: Vec<&Col> = cols(t).iter().collect();
        let want = if matches!(t, Procs | Services) { 330.0 } else { 230.0 };
        let used = |show: &[&Col]| show.iter().map(|c| c.w).sum::<f32>();
        while r.w - used(&show) < want {
            let Some(i) = (0..show.len()).filter(|i| show[*i].keep > 0).min_by_key(|i| show[*i].keep) else { break };
            show.remove(i);
        }
        let first = (r.w - used(&show)).max(80.0);
        let mut x = r.x;
        let slots: Vec<(C, bool, f32, f32)> = show
            .iter()
            .map(|c| {
                let w = if c.c == C::Name { first } else { c.w };
                x += w;
                (c.c, c.num, x - w, w)
            })
            .collect();
        let stateless = t.procs() && !slots.iter().any(|s| s.0 == C::State);

        let head = self.head_tall();
        self.draw_head(rect(r.x, r.y, r.w, head), &slots);
        let body = rect(r.x, r.y + head, r.w, r.h - head);
        self.grids.get_mut(&t).unwrap().body = body;
        let lines = self.grid().unwrap().lines.clone();
        let top = self.area(VIEW, body);
        let mut y = 0.0;
        for l in lines.iter() {
            let h = tall(l);
            if y + h > top && y < top + body.h {
                let row = rect(body.x, body.y + y - top, body.w, h);
                match l.section {
                    Some(tone) => self.c.text(&l.name, rect(row.x + 18.0, row.y + 12.0, row.w - 28.0, 28.0), Font::Section, p.tone(tone), Align::Left),
                    None => self.draw_row(row, l, &slots, stateless),
                }
            }
            y += h;
        }
        if lines.is_empty() {
            let text = if !self.has(t) {
                tr("empty.loading")
            } else if t == Safety && self.lists.safety.as_ref().is_some_and(|s| s.items.is_empty()) {
                tr(if self.lists.safety.as_ref().unwrap().pending { "checking" } else { "clean" })
            } else if t == History && self.lists.history.as_ref().is_some_and(|l| l.is_empty()) {
                tr("empty.changes")
            } else {
                tr("empty.none")
            };
            y += 40.0 + self.c.para(text, body.x + 18.0, body.y + 36.0 - top, (body.w - 36.0).min(640.0), Font::Body, p.muted);
        }
        if t == Safety
            && let Some(s) = self.lists.safety.clone()
        {
            // Danh sách thường trống, nên nói rõ đã tìm những gì thay vì để cả trang trắng.
            let (x, w, at) = (body.x + 18.0, (body.w - 42.0).min(1000.0), body.y + y + 18.0 - top);
            let from = self.heading(x, at, w, tr("safetySeen"), &Self::seen_note(&s));
            y += self.probe_list(x, from, w, &s).0 - at + 18.0;
        }
        let blind: &[&str] = match t {
            Safety => self.lists.safety.as_ref().map_or(&[], |s| &s.blind),
            Hardware => self.lists.hardware.as_ref().map_or(&[], |s| &s.blind),
            _ => &[],
        };
        if !blind.is_empty() {
            let mut names: Vec<&str> = vec![];
            for b in blind.iter().map(|k| tr(&format!("blind.{k}"))) {
                if !names.contains(&b) {
                    names.push(b);
                }
            }
            let text = tf!("blindNote", names.join(", "));
            y += 14.0;
            y += self.c.para(&text, body.x + 18.0, body.y + y - top, (body.w - 36.0).min(760.0), Font::Body, p.muted) + 14.0;
        }
        if t == Safety {
            y += self.deeper(body.x + 18.0, body.y + y - top, (body.w - 36.0).min(760.0));
        }
        self.area_end(VIEW, y);
    }

    /// Nút xem nốt những chỗ cần quyền quản trị. Trả về chiều cao đã dùng, 0 khi không còn gì để xem.
    pub fn deeper(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let Some(s) = self.lists.safety.as_ref() else { return 0.0 };
        let (deep, hidden) = (s.deep, s.blind.iter().any(|b| matches!(*b, "exclusions" | "tasks")));
        if deep == 0 && !hidden {
            return 0.0;
        }
        let mut h = 0.0;
        if deep > 0 {
            h = self.c.para(&tf!("deepAt", when(deep)), x, y, w, Font::Body, self.p.muted) + 10.0;
        }
        let text = tr(if deep > 0 { "deepAgain" } else { "deepLook" });
        self.button(text, x, y + h, Style::Line, true, "deeper", |ui| ui.act(App::look_deeper, |_, _| tr("did.deep").into()));
        h + 48.0
    }

    fn draw_head(&mut self, r: Rect, slots: &[(C, bool, f32, f32)]) {
        let p = self.p;
        let (sort, down) = self.grid().map(|g| (g.sort, g.down)).unwrap();
        for (c, num, x, w) in slots.iter().copied() {
            let k = format!("sort:{}", key(c));
            let cell = rect(x, r.y, w, r.h);
            if self.look(&k).hot {
                self.c.fill(cell, p.hover);
            }
            let sorted = sort == Some(c);
            let mut text = tr(&format!("col.{}", key(c))).to_string();
            if sorted {
                text += if down { " ▾" } else { " ▴" };
            }
            let pad = if c == C::Name { 18.0 } else { 10.0 };
            let align = if num { Align::Right } else { Align::Left };
            let inner = rect(x + pad, r.bottom() - 28.0, w - pad - 10.0, 24.0);
            self.c.text(&text, inner, Font::Body, if sorted { p.ink } else { p.muted }, align);
            if self.tab == Procs
                && let Some(total) = self.total(c)
            {
                self.c.text(&total, rect(inner.x, r.y + 4.0, inner.w, 24.0), Font::Total, p.ink, align);
            }
            let tip = crate::lang::maybe(&format!("tip.{}", key(c))).unwrap_or("");
            let h = self.push(cell, &k, move |ui| ui.sort_by(c));
            (h.tip, h.name) = (tip.into(), text);
        }
        self.c.hline(r.x, r.bottom() - 1.0, r.w, p.line);
    }

    /// Số chung của cả máy, đặt ở đầu cột như Task Manager.
    fn total(&self, c: C) -> Option<String> {
        Some(match c {
            C::Cpu => percent(self.st.cpu),
            C::Mem => percent(self.st.now.mem),
            C::Disk => percent(self.st.now.busiest_disk()),
            C::Net => bits(self.st.now.nets.iter().map(|n| n[0] + n[1]).sum()),
            _ => return None,
        })
    }

    fn draw_row(&mut self, r: Rect, l: &Line, slots: &[(C, bool, f32, f32)], stateless: bool) {
        let p = self.p;
        let k = format!("row:{}", l.key);
        let selected = self.grid().unwrap().sel.as_ref() == Some(&l.key);
        let flip_key = format!("flip:{}", l.key);
        let twist_key = format!("twist:{}", l.key);
        let hot = self.look(&k).hot || self.look(&flip_key).hot || self.look(&twist_key).hot;
        let back = if selected {
            Some(p.select)
        } else if hot {
            Some(p.hover)
        } else {
            None
        };
        if let Some(b) = back {
            self.c.fill(r, b);
        }
        let (a, b, c) = (l.key.clone(), l.key.clone(), l.key.clone());
        let name = l.name.clone();
        let h = self.push(r, &k, move |ui| ui.select(&a));
        (h.stop, h.name) = (false, name);
        h.twice = Some(Rc::new(move |ui| ui.toggle(&b)));
        h.alt = Some(Rc::new(move |ui| {
            ui.select(&c);
            ui.context_menu();
        }));
        for (c, num, x, w) in slots.iter().copied() {
            let cell = rect(x, r.y, w, r.h);
            if c == C::Name {
                self.draw_name(cell, l, stateless, &twist_key);
                continue;
            }
            let inner = cell.inset(10.0, 0.0);
            let align = if num { Align::Right } else { Align::Left };
            match self.cell(c, l) {
                Cell::Heat(s, level) => {
                    if back.is_none() {
                        self.c.fill(cell, mix(p.heat, p.surface, [0.07, 0.16, 0.28, 0.42, 0.58][level as usize]));
                    }
                    self.c.text(&s, inner, Font::Body, p.ink, align);
                }
                Cell::Text(s) => {
                    self.c.text(&s, inner, Font::Body, p.ink, align);
                    self.long(inner, &s, &k, c);
                }
                Cell::Faint(s) => self.c.text(&s, inner, Font::Body, p.muted, align),
                Cell::Alert(s) => {
                    self.c.text(&s, inner, Font::Body, p.warn, align);
                    self.long(inner, &s, &k, c);
                }
                Cell::Chip(s, tone) if !s.is_empty() => {
                    let ink = p.tone(tone);
                    self.tag(&s, inner.x, r.y + r.h / 2.0, inner.w, ink, alpha(ink, 0.14));
                }
                Cell::Chip(..) => {}
                Cell::Flip(on, s) => {
                    let blocked = self.blocked(l);
                    self.switch(inner.x, r.y + r.h / 2.0, on, blocked.is_none(), self.look(&flip_key).hot);
                    let ink = if on { p.on } else { p.muted };
                    self.c.text(&s, rect(inner.x + 43.0, r.y, inner.w - 43.0, r.h), if on { Font::Bold } else { Font::Body }, ink, Align::Left);
                    let key = l.key.clone();
                    let name = format!("{}: {s}", l.name);
                    let h = self.push(inner, &flip_key, move |ui| {
                        ui.select(&key);
                        ui.flip();
                    });
                    (h.stop, h.name) = (false, name);
                    h.tip = blocked.unwrap_or(tr(if on { "flipOff" } else { "flipOn" })).into();
                }
            }
        }
        self.c.hline(r.x, r.bottom() - 1.0, r.w, p.veil);
    }

    /// Chữ bị cắt bớt thì rê chuột vào sẽ thấy đủ.
    fn long(&mut self, r: Rect, s: &str, row: &str, c: C) {
        if s.len() as f32 * 5.0 > r.w && self.pointed(r).is_some() && self.c.gear.width(s, Font::Body) > r.w {
            self.tip_on(row, s);
            _ = c;
        }
    }

    /// Gắn lời nhắc cho vùng bấm đã có của dòng, để vẫn bấm được vào dòng đó.
    fn tip_on(&mut self, k: &str, s: &str) {
        let key = hash(k);
        if let Some(h) = self.hits.iter_mut().rev().find(|h| h.key == key) {
            h.tip = s.into();
        }
    }

    fn draw_name(&mut self, r: Rect, l: &Line, stateless: bool, twist: &str) {
        let p = self.p;
        let mid = r.y + r.h / 2.0;
        let mut x = r.x + 12.0 + l.depth as f32 * 26.0;
        let many = l.items.len() > 1 && !l.leaf;
        if many {
            let open = self.grid().unwrap().open.contains(&l.key);
            let b = rect(x, mid - 9.0, 18.0, 18.0);
            if self.look(twist).hot {
                self.c.round(b, 3.0, p.line);
            }
            self.c.glyph(if open { "M5 7l4 4 4-4" } else { "M7 5l4 4-4 4" }, b.x, b.y, 18.0, p.muted);
            let key = l.key.clone();
            let h = self.push(b, twist, move |ui| ui.toggle(&key));
            (h.stop, h.name) = (false, tr("expand").into());
        }
        x += 26.0;
        if self.tab != Hardware && self.tab != History {
            let size = if l.two { 20.0 } else { 16.0 };
            self.portrait(l, rect(x, mid - size / 2.0, size, size));
            x += size + if l.two { 12.0 } else { 8.0 };
        }
        // Dòng hai tầng: tên ở trên, câu giải thích ở dưới.
        let below = rect(x, mid, r.right() - 10.0 - x, 20.0);
        let (r, mid) = if l.two { (rect(r.x, mid - 21.0, r.w, 22.0), mid - 10.0) } else { (r, mid) };
        let end = r.right() - 10.0;
        let count = if many { format!("({})", l.items.len()) } else { String::new() };
        // Nhãn cảnh báo, và trạng thái khi cột Trạng thái không còn chỗ.
        let mut tags: Vec<(&str, Color, Color)> = vec![];
        if self.tab != Safety {
            let (risk, first) = self.risk_of(l);
            let lv = risk.as_ref().map_or(Level::Calm, |r| r.level);
            let inner = lv != Level::Calm && !first;
            let text = match (lv, inner) {
                (Level::Danger, true) => tr("inside.danger"),
                (Level::Warn, true) => tr("inside.warn"),
                (Level::Danger, _) => tr("level.danger"),
                (Level::Warn, _) => tr("level.warn"),
                _ if self.remote(l) => tr("remoteTag"),
                _ => "",
            };
            if !text.is_empty() {
                tags.push(if lv == Level::Danger { (text, p.surface, p.danger) } else { (text, p.warn, p.warn_bg) });
            }
        }
        if stateless {
            let s = self.state_of(&l.items).0;
            if !s.is_empty() {
                tags.push((s, p.warn, p.warn_bg));
            }
        }
        let g = self.c.gear.clone();
        let extra = if count.is_empty() { 0.0 } else { g.width(&count, Font::Body) + 8.0 } + tags.iter().map(|t| g.width(t.0, Font::Body) + 22.0).sum::<f32>();
        let w = g.width(&l.name, Font::Body).min((end - x - extra).max(40.0));
        self.c.text(&l.name, rect(x, r.y, w, r.h), Font::Body, p.ink, Align::Left);
        x += w + 8.0;
        if many {
            let w = g.width(&count, Font::Body);
            self.c.text(&count, rect(x, r.y, w, r.h), Font::Body, p.muted, Align::Left);
            x += w + 8.0;
        }
        for (text, ink, back) in tags {
            x += self.tag(text, x, mid, (end - x).max(0.0), ink, back) + 8.0;
        }
        if l.two {
            self.c.text(&l.sub, below, Font::Body, p.muted, Align::Left);
        } else if end - x > 30.0 {
            self.c.text(&l.sub, rect(x, r.y, end - x, r.h), Font::Body, p.muted, Align::Left);
        }
        if self.pointed(r).is_some() || l.two && self.pointed(below).is_some() {
            let whole = if l.sub.is_empty() { l.name.clone() } else { format!("{}\n{}", l.name, l.sub) };
            self.tip_on(&format!("row:{}", l.key), &whole);
        }
    }

    /// Biểu tượng của một dòng. Dịch vụ của Windows không có biểu tượng riêng nên dùng hình theo loại việc.
    pub fn portrait(&mut self, l: &Line, r: Rect) {
        let p = self.p;
        match self.tab {
            Services => {
                let x = &self.lists.services.as_ref().unwrap()[l.first];
                let ink = p.tone(x.cat.into());
                match svc::picture(x) {
                    Some(d) => self.c.glyph(d, r.x, r.y, r.w, ink),
                    None => self.icon_or(&l.icon, r, ink, Some(svc::GEAR)),
                }
            }
            Procs | Details => {
                let empty = p.tone(self.st.rows[l.first].cat.into());
                self.icon(&l.icon, r, empty);
            }
            _ => self.icon(&l.icon, r, p.muted),
        }
    }

    /// Điểm cao nhất trong dòng, và nó có phải của chính tiến trình đại diện không.
    pub fn risk_of(&self, l: &Line) -> (Option<Arc<Risk>>, bool) {
        match self.tab {
            Procs | Details => {
                let w = worst(&self.st.rows, &l.items).cloned();
                let own = self.st.rows[l.first].risk.as_ref().zip(w.as_ref()).is_some_and(|(a, b)| Arc::ptr_eq(a, b));
                (w, own)
            }
            Boot => (self.lists.startup.as_ref().unwrap()[l.first].risk.clone(), true),
            Services => (self.lists.services.as_ref().unwrap()[l.first].risk.clone(), true),
            Tasks => (self.lists.tasks.as_ref().unwrap()[l.first].risk.clone(), true),
            Safety => (self.lists.safety.as_ref().unwrap().items[l.first].risk.clone(), true),
            _ => (None, true),
        }
    }

    fn remote(&self, l: &Line) -> bool {
        match self.tab {
            Procs | Details => l.items.iter().any(|i| self.st.rows[*i].cat == Cat::Remote),
            Boot => self.lists.startup.as_ref().unwrap()[l.first].cat == Cat::Remote,
            Services => self.lists.services.as_ref().unwrap()[l.first].cat == Cat::Remote,
            Tasks => self.lists.tasks.as_ref().unwrap()[l.first].main.cat == Cat::Remote,
            _ => false,
        }
    }
}

pub fn of_state(s: &str) -> Tone {
    match s {
        "good" => Tone::On,
        "watch" => Tone::Olive,
        "warn" => Tone::Warn,
        "bad" => Tone::Danger,
        _ => Tone::Off,
    }
}

fn tall(l: &Line) -> f32 {
    if l.section.is_some() {
        SECTION
    } else if l.two {
        TWO
    } else {
        ROW
    }
}
