//! Biến số liệu thành từng dòng của bảng: gom nhóm, đặt tên, lọc theo bộ lọc và ô tìm kiếm.

use super::Tab::*;
use super::fmt::*;
use super::theme::Tone;
use super::*;
use crate::engine::checkup::is_wsl;
use crate::engine::text::file_name;
use crate::lang::{bytes, percent};

/// Một dòng của bảng. Số liệu gốc nằm trong trạng thái hoặc danh sách, ở đây chỉ giữ vị trí của nó.
#[derive(Clone, Default, Debug)]
pub struct Line {
    pub key: String,
    pub section: Option<Tone>, // dòng tiêu đề của một cụm
    pub name: String,
    pub sub: String,
    pub icon: Str,
    pub depth: u8,
    pub two: bool,         // sub nằm riêng ở dòng dưới, để đọc được cả câu
    pub leaf: bool,        // không mở thêm được
    pub items: Vec<usize>, // vị trí trong State::rows
    pub first: usize,      // tiến trình đại diện, hoặc vị trí trong danh sách của tab
    pub cpu: f64,
    pub gpu: f64,
    pub mem: f64,
    pub disk: Option<f64>,
    pub net: f64,
}

pub fn of_windows(c: Cat) -> bool {
    matches!(c, Cat::Windows | Cat::Core)
}

fn title(r: &Row) -> &str {
    if r.title.is_empty() { &r.name } else { &r.title }
}

/// Tên của một tiến trình, như người dùng gọi nó.
pub fn name_of(r: &Row) -> String {
    if !r.services.is_empty() && r.name.eq_ignore_ascii_case("svchost.exe") { tf!("svcHost", r.services) } else { title(r).into() }
}

pub fn about_of(r: &Row) -> &'static str {
    if is_wsl(r) {
        tr("wslIs")
    } else if r.system {
        about(&r.name).unwrap_or("")
    } else {
        ""
    }
}

/// File để lấy biểu tượng của một mục khởi động.
pub fn icon_of(x: &Startup) -> Str {
    if x.icon.is_empty() { x.path.clone() } else { x.icon.clone() }
}

fn file_of(r: &Row) -> String {
    if r.path.is_empty() { &r.name } else { &r.path }.to_lowercase()
}

/// Phần đáng lo nhất trong một dòng có nhiều tiến trình.
pub fn worst<'a>(rows: &'a [Row], items: &[usize]) -> Option<&'a Arc<Risk>> {
    items.iter().filter_map(|i| rows[*i].risk.as_ref()).max_by_key(|r| r.score)
}

pub fn startup_key(x: &Startup) -> String {
    format!("{}|{}|{}", x.from, x.command, x.name)
}

pub fn finding_key(x: &Finding) -> String {
    format!("{}{}{}", x.risk.as_ref().map_or("", |r| &r.key), x.kind, x.place)
}

pub fn finding_name(x: &Finding) -> &str {
    match x.kind {
        "run" => &x.value,
        "tasks" | "task" => file_name(&x.name),
        _ => &x.name,
    }
}

/// Ổ ghi vượt mức nhà sản xuất tính thì báo đã dùng hơn 100%, khi đó coi như còn 0.
pub fn life(x: &Part) -> Option<f64> {
    x.wear.map(|w| (100 - w).max(0) as f64)
}

pub fn part_name(x: &Part) -> String {
    match x.kind {
        "disk" => tf!("hw.disk", x.name),
        "faults" => tr(&format!("hw.faults.{}", x.id)).into(),
        "ram" => format!("RAM {}", x.slot),
        _ if x.name.is_empty() => tr(&format!("hw.kind.{}", x.kind)).into(),
        _ => x.name.clone(),
    }
}

pub fn part_note(x: &Part) -> String {
    let mut out: Vec<String> = vec![];
    let mut add = |on: bool, s: String| {
        if on {
            out.push(s)
        }
    };
    let size = bytes(x.size as f64);
    match x.kind {
        "disk" => {
            add(!x.media.is_empty(), tr(&format!("hw.media.{}", x.media)).into());
            add(true, size);
            if let Some(l) = life(x) {
                add(true, tf!("hw.worn", percent(l)));
            }
        }
        "battery" => {
            if let Some(c) = x.charge {
                add(true, percent(c as f64));
            }
            add(x.design > 0, tf!("hw.left", percent((100.0 * x.full as f64 / x.design.max(1) as f64).min(100.0))));
        }
        "ram" => {
            add(!x.media.is_empty(), x.media.into());
            add(true, size);
            add(x.speed > 0, tf!("hw.mts", x.speed));
        }
        "gpu" => {
            add(x.size > 0, size);
            add(!x.driver.is_empty(), format!("driver {}", x.driver));
        }
        _ => add(true, tf!("hw.times", x.count)),
    }
    out.join(", ")
}

/// Một nhóm chương trình đang chạy, để tab Kiểm tra máy gọi tên và ra lệnh.
pub struct Group {
    pub items: Vec<usize>,
    pub first: usize,
    pub name: String,
}

impl Ui {
    fn hits_query(&self, texts: &[&str]) -> bool {
        self.query.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(&self.query))
    }

    pub fn filter_of(&self, t: Tab) -> &'static str {
        self.filter.get(&t).copied().unwrap_or("all")
    }

    fn keeps_row(&self, r: &Row) -> bool {
        match self.filter_of(self.tab) {
            "all" => true,
            "active" => r.cpu >= 0.5 || r.gpu >= 0.5,
            "risky" => level(&r.risk) != Level::Calm,
            "other" => !of_windows(r.cat),
            "unsigned" => r.sig.is_some_and(|s| s != SigState::Valid),
            k => cat_key(r.cat) == k,
        }
    }

    fn chosen_rows(&self) -> Vec<usize> {
        let rows = &self.st.rows;
        (0..rows.len())
            .filter(|i| {
                let r = &rows[*i];
                self.keeps_row(r) && self.hits_query(&[&r.name, &r.title, &r.signer, &r.path, &r.window, &r.services, &r.user, &r.id.pid.to_string()])
            })
            .collect()
    }

    /// Cộng số liệu của các tiến trình có cùng khóa thành một dòng.
    fn gather(&self, list: &[usize], key: impl Fn(&Row) -> String) -> Vec<Line> {
        let mut out: Vec<Line> = vec![];
        let mut at: HashMap<String, usize> = HashMap::new();
        for i in list {
            let r = &self.st.rows[*i];
            let k = key(r);
            let n = *at.entry(k.clone()).or_insert_with(|| {
                out.push(Line { key: k, first: *i, ..Default::default() });
                out.len() - 1
            });
            let l = &mut out[n];
            if r.started < self.st.rows[l.first].started {
                l.first = *i;
            }
            l.items.push(*i);
            l.gpu = (l.gpu + r.gpu).min(100.0);
            l.cpu += r.cpu;
            l.mem += r.mem as f64;
            l.disk = r.disk.map_or(l.disk, |v| Some((l.disk.unwrap_or(0.0) + v).min(100.0)));
            l.net += r.net as f64;
        }
        // Nhóm có phần bị giấu mà phần xem được không làm gì thì không được nói là 0.
        for l in &mut out {
            l.disk = l.disk.filter(|v| *v > 0.0 || l.items.iter().all(|i| self.st.rows[*i].disk.is_some()));
        }
        out
    }

    /// Tiến trình đại diện cho nhóm. Nhiều ứng dụng được dịch vụ của chính hãng mở; khi đó người dùng nhận ra tên của ứng dụng có
    /// cửa sổ, không phải tên dịch vụ. Chỉ đổi khi cùng người ký, để thứ lạ không mượn được tên của ứng dụng khác.
    pub fn face(&self, items: &[usize], root: Id) -> usize {
        let rows = &self.st.rows;
        let head = items.iter().copied().find(|i| rows[*i].id == root).or(items.iter().copied().min_by_key(|i| rows[*i].started)).unwrap();
        let h = &rows[head];
        if !h.window.is_empty() || h.signer.is_empty() {
            return head;
        }
        let kin = || items.iter().copied().filter(|i| rows[*i].signer == h.signer);
        // Không có cửa sổ thì "Docker Desktop" vẫn dễ hiểu hơn trình khởi chạy "Docker Desktop Launcher" của nó.
        kin()
            .find(|i| !rows[*i].window.is_empty())
            .or_else(|| kin().find(|i| !rows[*i].title.is_empty() && h.title.strip_prefix(&*rows[*i].title).is_some_and(|rest| rest.starts_with(' '))))
            .unwrap_or(head)
    }

    pub fn group(&self, root: Id) -> Option<Group> {
        let items: Vec<usize> = (0..self.st.rows.len()).filter(|i| self.st.rows[*i].root == root).collect();
        if items.is_empty() {
            return None;
        }
        let first = self.face(&items, root);
        Some(Group { name: name_of(&self.st.rows[first]), items, first })
    }

    pub fn group_names(&self, roots: &[Id]) -> String {
        let mut names: Vec<String> = vec![];
        for g in roots.iter().filter_map(|r| self.group(*r)) {
            if !names.contains(&g.name) {
                names.push(g.name);
            }
        }
        names.join(", ")
    }

    fn sub(&self, l: &Line) -> String {
        let rows = &self.st.rows;
        let r = &rows[l.first];
        if !r.services.is_empty() && r.name.eq_ignore_ascii_case("svchost.exe") {
            return String::new();
        }
        if let Some(vm) = l.items.iter().find(|i| !rows[**i].vm_for.is_empty()) {
            return tf!("vmFor", self.group_names(&rows[*vm].vm_for));
        }
        if let Some(w) = l.items.iter().map(|i| &rows[*i].window).find(|w| !w.is_empty()) {
            return w.to_string();
        }
        match about_of(r) {
            "" if !r.title.is_empty() && !r.title.eq_ignore_ascii_case(&r.name) => r.name.to_string(),
            a => a.into(),
        }
    }

    /// Xếp tiến trình theo nhóm mà S-ware đã tính: chương trình bạn mở, cùng mọi thứ nó kéo theo. Đang tìm thì tách riêng từng
    /// chương trình khớp, nếu không kết quả sẽ núp trong một nhóm mang tên khác.
    fn programs(&self) -> Vec<Line> {
        let list = self.chosen_rows();
        let rows = &self.st.rows;
        let heads: HashMap<Id, usize> = rows.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
        let searching = !self.query.is_empty();
        let mut all = self.gather(&list, |r| if searching { format!("{}|{}", r.root, file_of(r)) } else { r.root.to_string() });
        for l in &mut all {
            let root = rows[l.first].root;
            if !searching {
                l.first = self.face(&l.items, root);
            }
            let r = &rows[l.first];
            (l.icon, l.name) = (r.path.clone(), name_of(r));
            l.sub = match heads.get(&root).map(|i| &rows[*i]).filter(|h| searching && file_of(h) != file_of(r)) {
                Some(h) => tf!("inFamily", name_of(h)),
                None => self.sub(l),
            };
        }
        all
    }

    /// Các dòng con: nhóm nhiều chương trình thì liệt kê từng chương trình, chương trình nhiều tiến trình thì mở thêm một tầng.
    fn within(&self, g: &Grid, p: &Line, out: &mut Vec<Line>) {
        if p.items.len() < 2 || p.leaf || !g.open.contains(&p.key) {
            return;
        }
        let rows = &self.st.rows;
        let leaf = |i: usize, depth: u8| {
            let r = &rows[i];
            let sub = [&*r.window, about_of(r), if r.title.is_empty() { "" } else { &r.name }].into_iter().find(|s| !s.is_empty()).unwrap_or("");
            Line { key: format!("{}>{}", p.key, r.id), depth, leaf: true, icon: r.path.clone(), name: name_of(r), sub: sub.into(), ..self.single(i) }
        };
        let mut parts = self.gather(&p.items, |r| format!("{}>{}", p.key, file_of(r)));
        if parts.len() < 2 {
            let mut list = p.items.iter().map(|i| leaf(*i, p.depth + 1)).collect();
            self.arrange(g, &mut list);
            out.append(&mut list);
            return;
        }
        for x in &mut parts {
            if x.items.len() > 1 {
                let r = &rows[x.first];
                (x.name, x.icon, x.depth) = (name_of(r), r.path.clone(), 1);
                x.sub = self.sub(x);
            } else {
                *x = leaf(x.first, 1);
            }
        }
        self.arrange(g, &mut parts);
        for x in parts {
            out.push(x.clone());
            self.within(g, &x, out);
        }
    }

    fn single(&self, i: usize) -> Line {
        let r = &self.st.rows[i];
        Line {
            key: r.id.to_string(),
            items: vec![i],
            first: i,
            cpu: r.cpu,
            gpu: r.gpu,
            mem: r.mem as f64,
            disk: r.disk,
            net: r.net as f64,
            ..Default::default()
        }
    }

    /// Xếp các nhóm theo lúc được mở, mới nhất trước. Hai nhóm mở cách nhau không quá 20 giây được coi là cùng lúc.
    fn moments(&self, mut all: Vec<Line>) -> Vec<(String, String, Vec<Line>)> {
        let rows = &self.st.rows;
        let boot = self.st.now.at - self.st.machine.uptime * 1000;
        let at = |l: &Line| rows[l.first].started;
        all.sort_by_key(|l| -at(l));
        let (mut logon, mut early) = (vec![], vec![]);
        let mut out: Vec<(i64, i64, Vec<Line>)> = vec![]; // từ lúc, tới lúc, các nhóm
        for l in all {
            let t = at(&l);
            if rows[l.first].by == By::Logon {
                logon.push(l);
            } else if t < boot + 120_000 {
                early.push(l);
            } else if let Some(last) = out.last_mut().filter(|m| m.0 - t <= 20_000) {
                last.0 = t;
                last.2.push(l);
            } else {
                out.push((t, t, vec![l]));
            }
        }
        let mut parts: Vec<_> = out.into_iter().map(|(from, till, l)| (format!(":t{till}"), tf!("moment", stamp(from)), l)).collect();
        parts.push((":logon".into(), tr("moments.logon").into(), logon));
        parts.push((":boot".into(), tr("moments.boot").into(), early));
        parts
    }

    fn lines_procs(&mut self) -> Vec<Line> {
        let all = self.programs();
        let rows = self.st.clone();
        // Nhóm có mục lạ bên trong được mở sẵn một lần, để người dùng thấy ngay mục nào.
        for l in &all {
            let inner = l.items.iter().any(|i| level(&rows.rows[*i].risk) != Level::Calm && *i != l.first);
            if inner && self.warned.insert(l.key.clone()) {
                self.grids.get_mut(&Procs).unwrap().open.insert(l.key.clone());
            }
        }
        let parts = if self.by_time {
            self.moments(all)
        } else {
            let mut three = [vec![], vec![], vec![]];
            for l in all {
                // Có lẫn một thứ không phải của Windows thì không được nằm trong mục Windows.
                let kind = if l.items.iter().any(|i| !rows.rows[*i].window.is_empty()) {
                    0
                } else if l.items.iter().all(|i| of_windows(rows.rows[*i].cat)) {
                    2
                } else {
                    1
                };
                three[kind].push(l);
            }
            three.into_iter().zip(["app", "bg", "windows"]).map(|(l, k)| (format!(":{k}"), tr(&format!("sections.{k}")).to_string(), l)).collect()
        };
        let g = &self.grids[&Procs];
        let mut out = vec![];
        for (key, name, mut part) in parts {
            if part.is_empty() {
                continue;
            }
            out.push(Line { key, name: tf!("sectionCount", name, part.len()), section: Some(Tone::Teal), ..Default::default() });
            self.arrange(g, &mut part);
            for p in part {
                out.push(p.clone());
                self.within(g, &p, &mut out);
            }
        }
        out
    }

    /// Chia danh sách thành hai nửa đang bật và đang tắt, để nhìn là biết ngay.
    fn halves(&self, t: Tab, list: Vec<(Line, bool)>) -> Vec<Line> {
        let g = &self.grids[&t];
        let (on, off): (Vec<_>, Vec<_>) = list.into_iter().partition(|x| x.1);
        let mut out = vec![];
        for (half, key, tone) in [(on, "on", Tone::On), (off, "off", Tone::Off)] {
            if half.is_empty() {
                continue;
            }
            let name = tf!("sectionCount", tr(&format!("halves.{}.{key}", t.key())), half.len());
            out.push(Line { key: format!(":{key}"), section: Some(tone), name, ..Default::default() });
            let mut half: Vec<Line> = half.into_iter().map(|x| x.0).collect();
            self.arrange(g, &mut half);
            out.append(&mut half);
        }
        out
    }

    pub fn lines_now(&mut self) -> Vec<Line> {
        let which = self.filter_of(self.tab);
        let sorted = |ui: &Ui, mut l: Vec<Line>| {
            ui.arrange(&ui.grids[&ui.tab], &mut l);
            l
        };
        match self.tab {
            Procs => self.lines_procs(),
            Details => {
                let list = self
                    .chosen_rows()
                    .into_iter()
                    .map(|i| {
                        let r = &self.st.rows[i];
                        Line { name: r.name.to_string(), icon: r.path.clone(), leaf: true, ..self.single(i) }
                    })
                    .collect();
                sorted(self, list)
            }
            Boot => {
                let Some(l) = self.lists.startup.clone() else { return vec![] };
                let list = l
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| match which {
                        "all" => true,
                        "on" => x.enabled,
                        "off" => !x.enabled,
                        k => cat_key(x.cat) == k,
                    })
                    .map(|(i, x)| {
                        let called = x.file.as_ref().map_or("", |f| f.called());
                        let (name, sub) = if called.is_empty() || x.from == "store" {
                            (&*x.name, "")
                        } else if called.eq_ignore_ascii_case(&x.name) {
                            (called, "")
                        } else {
                            (called, &*x.name)
                        };
                        (Line { key: startup_key(x), name: name.into(), sub: sub.into(), icon: icon_of(x), first: i, ..Default::default() }, x.enabled)
                    })
                    .filter(|(l, _)| {
                        self.hits_query(&[&l.name, &l.sub, &self.startup_pub(l.first).0, &self.lists.startup.as_ref().unwrap()[l.first].command, &l.icon])
                    });
                self.halves(Boot, list.collect())
            }
            Services => {
                let Some(l) = self.lists.services.clone() else { return vec![] };
                let list = l
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| match which {
                        "all" => true,
                        "running" => x.state == "running",
                        "other" => !of_windows(x.cat),
                        k => cat_key(x.cat) == k,
                    })
                    .filter(|(_, x)| {
                        let (pid, by) = (x.pid.to_string(), publisher_of(&x.path, &x.file).0);
                        self.hits_query(&[&x.display, &x.name, &by, &x.path, &x.command, &x.about, &svc::does(x), if x.pid > 0 { &pid } else { "" }])
                    })
                    .map(|(i, x)| {
                        let name = if x.display.is_empty() { &x.name } else { &x.display };
                        (
                            Line {
                                key: x.name.to_string(),
                                name: name.to_string(),
                                sub: svc::does(x),
                                two: true,
                                icon: x.path.clone(),
                                first: i,
                                ..Default::default()
                            },
                            x.state != "stopped",
                        )
                    });
                self.halves(Services, list.collect())
            }
            Tasks => {
                let Some(l) = self.lists.tasks.clone() else { return vec![] };
                let list = l
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| match which {
                        "all" => true,
                        "on" => x.enabled,
                        "off" => !x.enabled,
                        "hidden" => x.hidden,
                        "other" => !of_windows(x.main.cat),
                        k => cat_key(x.main.cat) == k,
                    })
                    .filter(|(_, x)| self.hits_query(&[&x.path, &publisher_of(&x.main.program, &x.main.file).0, &x.main.program, &x.main.command, &x.about]))
                    .map(|(i, x)| {
                        let name = file_name(&x.path);
                        let dir = &x.path[..x.path.len() - name.len()];
                        (
                            Line {
                                key: x.path.to_string(),
                                name: name.into(),
                                sub: dir.trim_end_matches('\\').into(),
                                icon: x.main.program.clone(),
                                first: i,
                                ..Default::default()
                            },
                            x.enabled,
                        )
                    });
                self.halves(Tasks, list.collect())
            }
            Safety => {
                let Some(s) = self.lists.safety.clone() else { return vec![] };
                let list = s
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| {
                        let r = x.risk.as_ref();
                        match which {
                            "danger" => level(&x.risk) == Level::Danger,
                            "warn" => level(&x.risk) == Level::Warn,
                            "trusted" => r.is_some_and(|r| r.trusted),
                            _ => true,
                        }
                    })
                    .map(|(i, x)| {
                        let signs = x.risk.iter().flat_map(|r| &r.signs).map(|s| tr(&format!("sign.{}", s.key))).collect::<Vec<_>>().join(". ");
                        Line { key: finding_key(x), name: finding_name(x).into(), sub: signs, icon: x.path.clone(), first: i, ..Default::default() }
                    })
                    .filter(|l| self.hits_query(&[&l.name, &l.sub, &l.icon]))
                    .collect();
                sorted(self, list)
            }
            Hardware => {
                let Some(h) = self.lists.hardware.clone() else { return vec![] };
                let list = h
                    .parts
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| which == "all" || matches!(x.state, "watch" | "warn" | "bad"))
                    .map(|(i, x)| {
                        let sub = if x.kind == "disk" { x.model.clone() } else { String::new() };
                        Line { key: x.id.clone(), name: part_name(x), sub, first: i, ..Default::default() }
                    })
                    .filter(|l| self.hits_query(&[&l.name, &l.sub, &part_note(&self.lists.hardware.as_ref().unwrap().parts[l.first])]))
                    .collect();
                sorted(self, list)
            }
            History => {
                let Some(l) = self.lists.history.clone() else { return vec![] };
                let list = l
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| which == "all" || !x.undone)
                    .filter(|(_, x)| self.hits_query(&[&x.name, crate::lang::title(&x.title).as_str()]))
                    .map(|(i, x)| Line { key: x.id.to_string(), name: x.name.clone(), first: i, ..Default::default() })
                    .collect();
                sorted(self, list)
            }
            _ => vec![],
        }
    }

    pub fn startup_pub(&self, i: usize) -> (String, Option<bool>) {
        let x = &self.lists.startup.as_ref().unwrap()[i];
        if x.path.is_empty() && x.from == "store" {
            (String::new(), None)
        } else if x.inline {
            (tf!("via", x.via), Some(true))
        } else {
            publisher_of(&x.path, &x.file)
        }
    }

    /// Mục khởi động đang bật chưa chắc đang chạy, và ngược lại. Nhiều ứng dụng khai báo một trình khởi chạy nằm cạnh chương trình
    /// thật; khi đó so theo thư mục và người ký.
    pub fn running_now(&self, x: &Startup) -> bool {
        if x.path.is_empty() {
            return false;
        }
        let path = x.path.to_lowercase();
        // Một gói Store là một ứng dụng, nên tính cả thư mục của gói.
        const STORE: &str = r"\windowsapps\";
        let pack = path.find(STORE).filter(|_| x.from == "store").and_then(|i| path[i + STORE.len()..].find('\\').map(|n| i + STORE.len() + n));
        let dir = &path[..pack.or(path.rfind('\\')).map_or(0, |i| i + 1)];
        let signer = x.file.as_ref().filter(|f| f.valid() && !x.system).map_or("", |f| &f.sig.signer);
        self.st
            .rows
            .iter()
            .any(|r| r.path.eq_ignore_ascii_case(&x.path) || !signer.is_empty() && *r.signer == *signer && r.path.to_lowercase().starts_with(dir))
    }
}
