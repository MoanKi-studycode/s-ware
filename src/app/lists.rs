//! Các danh sách mà từng tab hiện ra, đã xếp nhóm và chấm điểm.

use super::act::service_name;
use super::autorun::News;
use super::game::GameView;
use super::{App, clip};
use crate::engine::signs::*;
use crate::engine::{checkup, health, rules as sort};
use crate::model::*;
use crate::win::sys::now_ms;
use std::collections::HashSet;
use std::sync::Arc;

/// Mọi dấu hiệu lạ trên máy.
#[derive(Clone, Debug, Default)]
pub struct Safety {
    pub items: Vec<Finding>,
    pub blind: Vec<&'static str>,
    pub pending: bool,
    pub deep: i64, // lúc soi thêm bằng quyền quản trị, 0 là chưa
    /// Đã xét bao nhiêu tiến trình, dịch vụ, mục khởi động và tác vụ, để người dùng biết "chưa thấy gì" dựa trên đâu.
    pub seen: [usize; 4],
}

/// Nội dung tab Kiểm tra máy, trừ phần dấu hiệu lạ.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub check: Checkup,
    pub news: Vec<News>,
    pub slow: Vec<Episode>,
    pub game: GameView,
}

/// Có nên đưa một mục vào tab An toàn không. Mục đã tin cậy vẫn hiện, để còn bỏ tin cậy được.
pub fn worth(r: &Option<Arc<Risk>>) -> bool {
    r.as_ref().is_some_and(|r| r.signs.iter().map(|s| s.points).sum::<i32>() >= SUSPICIOUS)
}

impl App {
    pub fn services(&self) -> Result<Vec<Service>, Fail> {
        let mut list = self.src.services()?;
        for v in &mut list {
            sort::service(v);
            service_risk(v, &|k| self.trusted(k));
        }
        Ok(list)
    }

    pub fn startup(&self) -> Result<Vec<Startup>, Fail> {
        let mut list = self.src.startup()?;
        for v in &mut list {
            sort::startup(v);
            startup_risk(v, &|k| self.trusted(k));
        }
        Ok(list)
    }

    pub fn tasks(&self) -> Result<Vec<Task>, Fail> {
        let mut list = self.src.tasks()?;
        for v in &mut list {
            sort::task(v);
            task_risk(v, &|k| self.trusted(k));
        }
        Ok(list)
    }

    pub fn hardware(&self) -> Result<Health, Fail> {
        let mut h = self.src.health()?;
        self.wear.fill(&mut h.parts, now_ms());
        health::health_of(&mut h);
        Ok(h)
    }

    pub fn detail(&self, id: Id) -> Result<Detail, Fail> {
        let mut d = self.src.detail(id)?;
        if self.state().rows.iter().any(|r| r.id == id && checkup::is_wsl(r)) {
            d.linux = self.linux_now();
        }
        Ok(d)
    }

    /// Lọc những thứ đang tốn máy và những thứ tắt được.
    pub fn report(&self) -> Result<Report, Fail> {
        let mut check = checkup::check(&self.state(), &self.services()?, &self.startup()?);
        if check.heavy.iter().any(|h| h.say == "wsl") {
            check.linux = self.linux_now();
        }
        Ok(Report { check, news: self.autoruns.news(), slow: self.slow.list(now_ms()), game: self.game_now() })
    }

    /// Gom mọi dấu hiệu lạ trên máy vào một danh sách.
    pub fn safety(&self) -> Result<Safety, Fail> {
        let audit = self.src.audit()?;
        let mut out = Safety { blind: audit.blind, deep: audit.deep, ..Default::default() };
        let mut once = HashSet::new();
        let st = self.state();
        out.seen[0] = st.rows.len();
        for r in &st.rows {
            out.pending |= r.sig.is_none() && !r.path.is_empty();
            if worth(&r.risk) && once.insert(r.risk.as_ref().unwrap().key.clone()) {
                out.items.push(Finding {
                    kind: "proc",
                    name: r.name.clone(),
                    place: r.id.to_string().into(),
                    path: r.path.clone(),
                    risk: r.risk.clone(),
                    system: r.system,
                    ..Default::default()
                });
            }
        }
        for mut f in audit.findings {
            finding_risk(&mut f, &|k| self.trusted(k));
            out.pending |= f.file.is_none() && !f.path.is_empty();
            if f.risk.is_some() {
                out.items.push(f);
            }
        }
        // Một danh sách đọc không được thì vẫn báo những gì đã tìm thấy, nhưng phải nói là còn thiếu.
        match self.services() {
            Err(_) => out.blind.push("services"),
            Ok(list) => {
                out.seen[1] = list.len();
                out.items.extend(list.into_iter().filter(|v| worth(&v.risk)).map(|v| Finding {
                    kind: "svc",
                    name: service_name(&v).into(),
                    place: v.name,
                    value: v.command.to_string(),
                    path: v.path,
                    file: v.file,
                    risk: v.risk,
                    ..Default::default()
                }));
            }
        }
        match self.startup() {
            Err(_) => out.blind.push("startup"),
            Ok(list) => {
                out.seen[2] = list.len();
                out.items.extend(list.into_iter().filter(|v| worth(&v.risk)).map(|v| Finding {
                    kind: "startup",
                    name: v.name,
                    place: v.id,
                    value: v.command.to_string(),
                    path: v.path,
                    file: v.file,
                    risk: v.risk,
                    ..Default::default()
                }));
            }
        }
        match self.tasks() {
            Err(_) => out.blind.push("tasklist"),
            Ok(list) => {
                out.seen[3] = list.len();
                out.items.extend(list.into_iter().filter(|v| worth(&v.risk)).map(|v| Finding {
                    kind: "tasks",
                    name: v.path.clone(),
                    place: v.path,
                    value: v.main.command.to_string(),
                    path: v.main.program,
                    file: v.main.file,
                    risk: v.risk,
                    ..Default::default()
                }));
            }
        }
        let label = |f: &Finding| {
            let what = [&*f.path, &f.value, &f.place].into_iter().find(|s| !s.is_empty()).unwrap_or("");
            Some((f.risk.as_ref()?.key.clone(), format!("{}\n{}", clip(&f.name), clip(what))))
        };
        self.labels.lock().unwrap()[0] = out.items.iter().filter_map(label).collect();
        Ok(out)
    }
}
