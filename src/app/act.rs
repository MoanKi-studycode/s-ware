//! Mọi việc làm thay đổi máy. Thứ tự luôn là: đọc lại từ Windows, hỏi người dùng, ghi đường về xuống đĩa, rồi mới làm.

use super::history::Entry;
use super::{App, bullets, clip};
use crate::engine::rules as sort;
use crate::lang::{maybe, title, tr};
use crate::model::*;
use crate::win::change::command_in;
use crate::win::sys::now_ms;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Stop,
    Suspend,
    Resume,
}

/// Đúng một mục mà người dùng đang trỏ vào, đọc lại từ Windows ngay trước khi hỏi.
#[derive(Clone, Default)]
struct Target {
    name: String,
    path: Str,
    cat: Cat,
    locked: bool,
    protected: bool,
}

impl Target {
    fn service(v: &Service) -> Target {
        Target { name: service_name(v), path: v.path.clone(), cat: v.cat, locked: v.locked, protected: v.protected }
    }

    fn open(self) -> Result<Target, Fail> {
        match (self.locked, self.protected) {
            (true, _) => Err(Fail::Core),
            (_, true) => Err(Fail::Protected),
            _ => Ok(self),
        }
    }
}

pub fn service_name(v: &Service) -> String {
    if v.display.is_empty() || v.display == v.name { v.name.to_string() } else { format!("{} ({})", v.display, v.name) }
}

/// Đọc mỗi danh sách một lần cho cả yêu cầu, để tắt 20 mục không phải đọc 20 lần.
struct Catalog<'a> {
    app: &'a App,
    lists: HashMap<&'static str, HashMap<String, Target>>,
}

impl<'a> Catalog<'a> {
    fn new(app: &'a App) -> Self {
        Catalog { app, lists: HashMap::new() }
    }

    fn list(&mut self, kind: &str) -> Result<&HashMap<String, Target>, Fail> {
        let kind = match kind {
            "startup" | "entry" => "startup",
            "task" => "task",
            "run" | "mode" => "run",
            _ => return Err(Fail::Gone),
        };
        if !self.lists.contains_key(kind) {
            let src = &self.app.src;
            let list = match kind {
                "startup" => src
                    .startup()?
                    .iter_mut()
                    .map(|v| {
                        sort::startup(v);
                        (v.id.to_string(), Target { name: v.name.to_string(), path: v.path.clone(), cat: v.cat, ..Default::default() })
                    })
                    .collect(),
                "task" => src
                    .tasks()?
                    .iter_mut()
                    .map(|v| {
                        sort::task(v);
                        (
                            v.path.to_string(),
                            Target { name: v.path.to_string(), path: v.main.program.clone(), cat: v.main.cat, locked: v.locked, protected: false },
                        )
                    })
                    .collect(),
                _ => src
                    .services()?
                    .iter_mut()
                    .map(|v| {
                        sort::service(v);
                        (v.name.to_string(), Target::service(v))
                    })
                    .collect(),
            };
            self.lists.insert(kind, list);
        }
        Ok(&self.lists[kind])
    }

    fn find(&mut self, kind: &str, id: &str) -> Result<Target, Fail> {
        self.list(kind)?.get(id).cloned().ok_or(Fail::Gone)
    }

    /// Tên các dịch vụ bị kéo theo. Có phần lõi trong đó thì từ chối cả việc.
    fn others(&mut self, plan: &[Change], id: &str) -> Result<Vec<String>, Fail> {
        let mut out = vec![];
        for c in plan.iter().filter(|c| c.id != id) {
            let t = self.list("run")?.get(&c.id).cloned().unwrap_or_else(|| Target { name: c.id.clone(), ..Default::default() });
            if t.locked || t.protected {
                return Err(Fail::Needed);
            }
            out.push(t.name);
        }
        Ok(out)
    }
}

impl App {
    /// Đếm riêng byte gửi và byte nhận. Việc này cần một S-ware khác chạy bằng quyền quản trị suốt lúc bật, nên phải nói trước.
    pub fn split_traffic(&self, on: bool) -> Result<(), Fail> {
        if on {
            self.confirm(tr("say.split"), tr("say.splitAsk"))?;
        }
        self.src.split(on)
    }

    /// Chỉ đọc, nhưng cần một S-ware khác chạy bằng quyền quản trị, nên cũng phải nói trước.
    pub fn look_deeper(&self) -> Result<(), Fail> {
        self.confirm(tr("say.deep"), tr("say.deepAsk"))?;
        self.src.look_deeper()
    }

    /// Dừng, tạm dừng hoặc cho chạy tiếp các tiến trình.
    pub fn process(&self, act: Act, ids: &[Id]) -> Result<(), Fail> {
        let (ask, note) = match act {
            Act::Stop => (tr("say.stop"), tr("say.stopNote")),
            Act::Suspend => (tr("say.suspend"), tr("say.suspendNote")),
            Act::Resume => (tr("say.resume"), tr("say.resumeNote")),
        };
        let st = self.state();
        // Tiến trình con tắt trong lúc người dùng bấm là chuyện thường.
        let targets: Vec<&Row> = ids.iter().filter_map(|id| st.rows.iter().find(|r| r.id == *id)).collect();
        if targets.is_empty() {
            return Err(Fail::Gone);
        }
        if targets.iter().any(|r| r.locked) {
            return Err(Fail::Locked);
        }
        self.confirm(&tf!("say.program", ask), &(question(ask, &targets) + note))?;
        let (mut done, mut first) = (0, None);
        for t in &targets {
            let r = match act {
                Act::Stop => self.src.stop(t.id),
                Act::Suspend => self.src.suspend(t.id),
                Act::Resume => self.src.resume(t.id),
            };
            match r {
                Ok(()) => done += 1,
                Err(Fail::Gone) => {} // tắt theo tiến trình chính
                Err(e) => first = first.or(Some(e)),
            }
        }
        match first {
            Some(e) => Err(e),
            None if done == 0 => Err(Fail::Gone),
            None => Ok(()),
        }
    }

    /// Bật, tắt hoặc đổi một mục.
    pub fn change(&self, kind: &str, id: &str, to: &str) -> Result<(), Fail> {
        let title = maybe(&format!("say.titles.{kind}.{to}")).ok_or(Fail::Gone)?;
        let mut lists = Catalog::new(self);
        let t = lists.find(kind, id)?.open()?;
        let plan = self.src.plan(kind, id, to)?;
        let others = lists.others(&plan, id)?;
        let entry = Entry { title: title.into(), name: clip(&t.name), changes: plan, ..Default::default() };
        self.perform(title, &(ask(title, &t, &others) + &note(kind, to, t.cat)), entry)
    }

    /// Tắt nhiều mục với một lần hỏi, và ghi thành một dòng nhật ký để hoàn tác được cả loạt. items gồm loại (startup, svc) và mã.
    pub fn batch(&self, items: &[(&'static str, Str)]) -> Result<(), Fail> {
        const MOST: usize = 60;
        const OFF: [(&str, &str); 3] = [("startup", "off"), ("mode", "manual"), ("run", "stopped")];
        let mut steps: [Vec<Change>; 3] = Default::default();
        let (mut names, mut security, mut lists) = (vec![], false, Catalog::new(self));
        for (kind, id) in items.iter().take(MOST) {
            let ways = if *kind == "startup" { 0..1 } else { 1..3 };
            let t = match lists.find(OFF[ways.start].0, id) {
                Err(Fail::Gone) => continue, // vừa được gỡ hoặc tắt ở chỗ khác
                t => t?.open()?,
            };
            let mut touched = false;
            for i in ways {
                let plan = match self.src.plan(OFF[i].0, id, OFF[i].1) {
                    Err(Fail::Same | Fail::Gone) => continue,
                    p => p?,
                };
                names.extend(lists.others(&plan, id)?.iter().map(|o| tf!("say.alsoStops", o)));
                for c in plan {
                    if !steps[i].iter().any(|o| o.id == c.id) {
                        steps[i].push(c);
                        touched = true;
                    }
                }
            }
            if touched {
                security |= t.cat == Cat::Security;
                names.push(t.name);
            }
        }
        // Dừng dịch vụ xếp cuối, vì chỉ bước này có thể bị dịch vụ từ chối và làm dở cả loạt.
        let all = steps.concat();
        if all.is_empty() {
            return Err(Fail::Same);
        }
        let title = tr("say.titles.batch.off");
        let mut text = tf!("say.batchAsk", names.len()) + "\n\n" + &bullets(&names, 18) + "\n";
        if security {
            text += &format!("{}\n\n", tr("say.security"));
        }
        text += &format!("{} {}", tr("say.admin"), tr("say.canUndo"));
        self.perform(title, &text, Entry { title: title.into(), name: clip(&summary(&names)), changes: all, ..Default::default() })
    }

    /// Hỏi người dùng, ghi trạng thái cũ xuống đĩa rồi mới thay đổi. Nhờ vậy dù S-ware bị tắt ngang giữa chừng thì vẫn còn
    /// đường hoàn tác.
    fn perform(&self, title: &str, text: &str, e: Entry) -> Result<(), Fail> {
        self.confirm(title, text)?;
        let changes = e.changes.clone();
        let id = self.history.add(e)?;
        self.autoruns.own(&changes, now_ms());
        let (done, r) = self.src.apply(&changes);
        self.history.finish(id, done, &r);
        if r.is_err() && done > 0 {
            return Err(Fail::Partial);
        }
        r?;
        self.autoruns.handled(&changes);
        Ok(())
    }

    /// Đưa một thay đổi về trạng thái cũ, theo thứ tự ngược lại.
    pub fn undo(&self, id: i64) -> Result<(), Fail> {
        let e = self.history.get(id).filter(|e| !e.undone).ok_or(Fail::Gone)?;
        let back: Vec<Change> = e.changes.iter().rev().map(|c| Change { from: c.to.clone(), to: c.from.clone(), ..c.clone() }).collect();
        const MOST: usize = 20; // dài hơn thì hộp thoại tràn khỏi màn hình
        let mut text = tf!("say.undoAsk", title(&e.title)) + "\n\n";
        // Nhật ký nằm trong thư mục của người dùng nên chương trình khác sửa được. Nêu đúng mục sẽ bị đổi, không dựa vào
        // tên đã lưu.
        for c in back.iter().take(MOST) {
            text += &format!("{}: {}\n", clip(&c.id), describe(c));
        }
        if back.len() > MOST {
            text += &(tf!("say.moreItems", back.len() - MOST) + "\n");
        }
        self.confirm(tr("say.undo"), &format!("{text}\n{}", tr("say.admin")))?;
        self.allowed(&back)?;
        self.autoruns.own(&back, now_ms());
        match self.src.apply(&back) {
            (_, Ok(())) => {
                self.history.undone(id);
                Ok(())
            }
            (done, Err(e)) => Err(if done > 0 && e != Fail::Changed { Fail::Partial } else { e }),
        }
    }

    /// Chặn việc mượn nút Hoàn tác để đổi phần lõi của Windows bằng một nhật ký bị sửa.
    fn allowed(&self, list: &[Change]) -> Result<(), Fail> {
        let mut lists = Catalog::new(self);
        // Mục đã xóa thì không còn trong danh sách nào, và thêm lại nó không tắt gì của Windows.
        for c in list.iter().filter(|c| c.to != "running" && c.to != "on" && c.kind != "entry") {
            if lists.find(&c.kind, &c.id)?.locked {
                return Err(Fail::Core);
            }
        }
        Ok(())
    }
}

fn describe(c: &Change) -> String {
    let (kind, state) = (&*c.kind, &*c.to);
    match kind {
        // Lấy dòng lệnh từ chính dữ liệu sắp được ghi, để người dùng thấy đúng thứ sẽ chạy.
        "entry" => command_in(state).map_or_else(|| tr("say.dropEntry").into(), |cmd| tf!("say.addEntry", clip(&cmd))),
        "startup" => tr("say.pastStartup").into(),
        "mode" => tf!("say.startType", maybe(&format!("say.startTypes.{state}")).unwrap_or("?")),
        _ => maybe(&format!("say.states.{state}")).unwrap_or("?").into(),
    }
}

fn note(kind: &str, to: &str, cat: Cat) -> String {
    let on = to == "on" || to == "running";
    let mut parts = vec![];
    if !on && cat == Cat::Security {
        parts.push(tr("say.security"));
    }
    if on && cat == Cat::Unknown {
        parts.push(tr("say.unknown"));
    }
    parts.extend(maybe(&format!("say.notes.{kind}.{to}")));
    parts.push(tr("say.admin"));
    parts.join("\n\n") + " " + tr("say.canUndo")
}

fn ask(title: &str, t: &Target, others: &[String]) -> String {
    const MOST: usize = 12;
    let mut b = format!("{title}?\n\n{}\n", clip(&t.name));
    if !t.path.is_empty() && *t.path != *t.name {
        b += &(clip(&t.path) + "\n");
    }
    if !others.is_empty() {
        b += &format!("\n{}\n", tr("say.dependents"));
        for name in others.iter().take(MOST) {
            b += &format!("- {}\n", clip(name));
        }
        if others.len() > MOST {
            b += &(tf!("say.moreOthers", others.len() - MOST) + "\n");
        }
    }
    b + "\n"
}

/// Liệt kê đúng những gì sắp bị tác động, kể cả khi yêu cầu trộn nhiều chương trình.
fn question(ask: &str, targets: &[&Row]) -> String {
    const MOST: usize = 6;
    let mut paths: Vec<String> = vec![];
    for t in targets {
        let path = if t.path.is_empty() { tf!("say.noPath", t.name) } else { t.path.to_string() };
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let t = targets[0];
    let name = if t.title.is_empty() { t.name.to_string() } else { format!("{} ({})", t.title, t.name) };
    let mut b = if paths.len() > 1 { tf!("say.programs", ask, paths.len()) } else { format!("{ask} {}", clip(&name)) };
    b += "?\n\n";
    for p in paths.iter().take(MOST) {
        b += &(clip(p) + "\n");
    }
    if paths.len() > MOST {
        b += &(tf!("say.morePrograms", paths.len() - MOST) + "\n");
    }
    b += &if targets.len() == 1 { format!("PID {}", t.id.pid) } else { tf!("say.processes", targets.len()) };
    b + "\n\n"
}

fn summary(names: &[String]) -> String {
    const MOST: usize = 3;
    let mut out = names[..names.len().min(MOST)].join(", ");
    if names.len() > MOST {
        out += " ";
        out += &tf!("say.moreItems", names.len() - MOST);
    }
    out
}
