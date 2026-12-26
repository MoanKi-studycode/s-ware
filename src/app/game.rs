//! Chế độ chơi game: tạm dừng những chương trình chạy nền mà người dùng đã chọn.

use super::store::{read_json, save};
use super::{App, bullets};
use crate::engine::game::{Sleeper, sleepers};
use crate::json::{Json, obj};
use crate::lang::tr;
use crate::model::*;
use crate::win::sys::now_ms;
use std::path::PathBuf;
use std::sync::Mutex;

/// Danh sách đang tạm dừng được ghi xuống đĩa trước khi tạm dừng: S-ware có bị tắt ngang thì lần mở sau vẫn biết phải cho cái gì
/// chạy lại.
#[derive(Clone, Default)]
struct Memory {
    picks: Vec<String>, // đường dẫn viết thường
    frozen: Vec<(Id, String)>,
    since: i64,
}

pub struct Game {
    file: Option<PathBuf>,
    busy: Mutex<()>,
    m: Mutex<Memory>,
}

const MOST_PICKS: usize = 100;

/// Những gì tab Kiểm tra máy cần để hiện chế độ này.
#[derive(Clone, Debug, Default)]
pub struct GameView {
    pub since: i64,
    pub names: Vec<String>,          // đang tạm dừng
    pub items: Vec<(Sleeper, bool)>, // chương trình và đã được chọn hay chưa
}

impl GameView {
    pub fn on(&self) -> bool {
        !self.names.is_empty()
    }
}

impl Game {
    pub fn open(file: Option<PathBuf>) -> Game {
        let v = read_json(&file);
        let frozen = v.get("frozen").list().iter().filter_map(|x| Some((Id::parse(x.get("id").str())?, x.get("name").str().into())));
        let m = Memory { picks: v.get("picks").list().iter().map(|p| p.str().into()).collect(), frozen: frozen.collect(), since: v.get("since").int() };
        Game { file, busy: Mutex::new(()), m: Mutex::new(m) }
    }

    /// Đổi rồi ghi xuống đĩa. Không ghi được thì giữ như cũ.
    fn update(&self, f: impl FnOnce(&mut Memory)) -> Result<(), Fail> {
        let mut m = self.m.lock().unwrap();
        let mut next = m.clone();
        f(&mut next);
        let frozen: Vec<Json> = next.frozen.iter().map(|(id, name)| obj([("id", id.to_string().into()), ("name", name.into())])).collect();
        let picks: Vec<Json> = next.picks.iter().map(Json::from).collect();
        save(&self.file, obj([("picks", picks.into()), ("frozen", frozen.into()), ("since", next.since.into())])).map_err(|_| Fail::Unsaved)?;
        *m = next;
        Ok(())
    }

    pub fn on(&self) -> bool {
        !self.m.lock().unwrap().frozen.is_empty()
    }
}

impl App {
    pub fn game_now(&self) -> GameView {
        let m = self.game.m.lock().unwrap().clone();
        let mut names: Vec<String> = vec![];
        for (_, name) in m.frozen {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let items = sleepers(&self.state().rows).into_iter().map(|x| {
            let picked = m.picks.contains(&x.path.to_lowercase());
            (x, picked)
        });
        GameView { since: m.since, names, items: items.collect() }
    }

    /// Chọn hoặc bỏ chọn một chương trình. Chưa tác động gì nên không cần hỏi.
    pub fn pick(&self, path: &str, on: bool) -> Result<(), Fail> {
        if on && !sleepers(&self.state().rows).iter().any(|x| *x.path == *path) {
            return Err(Fail::Gone);
        }
        let key = path.to_lowercase();
        self.game.update(|m| {
            m.picks.retain(|p| *p != key);
            if on && m.picks.len() < MOST_PICKS {
                m.picks.push(key);
            }
        })
    }

    /// Bật hoặc tắt sau khi hỏi người dùng. Trả về tên những chương trình không làm được.
    pub fn set_game(&self, on: bool) -> Result<Vec<String>, Fail> {
        let Ok(_one) = self.game.busy.try_lock() else { return Err(Fail::Busy) };
        let view = self.game_now();
        if !on {
            if !view.on() {
                return Ok(vec![]);
            }
            self.confirm(tr("say.gameOff"), &format!("{}\n\n{}", tr("say.gameOffAsk"), bullets(&view.names, 15)))?;
            return Ok(self.release());
        }
        if view.on() {
            return Err(Fail::Same);
        }
        let chosen: Vec<Sleeper> = view.items.into_iter().filter(|x| x.1).map(|x| x.0).collect();
        if chosen.is_empty() {
            return Err(Fail::NoPick);
        }
        let names: Vec<&Str> = chosen.iter().map(|x| &x.name).collect();
        self.confirm(tr("say.gameOn"), &format!("{}\n\n{}\n{}", tr("say.gameOnAsk"), bullets(&names, 15), tr("say.gameNote")))?;
        let plan: Vec<(Id, String)> = chosen.iter().flat_map(|x| x.ids.iter().map(|id| (*id, x.name.to_string()))).collect();
        // Không ghi được đường về thì không đi.
        self.game.update(|m| (m.frozen, m.since) = (plan.clone(), now_ms())).map_err(|_| Fail::History)?;
        let (mut done, mut left) = (vec![], vec![]);
        for x in plan {
            match self.src.suspend(x.0) {
                Ok(()) => done.push(x),
                Err(Fail::Gone) => {}
                Err(_) if left.contains(&x.1) => {}
                Err(_) => left.push(x.1),
            }
        }
        _ = self.game.update(|m| m.frozen = done);
        Ok(left)
    }

    /// Cho chạy lại mọi thứ mà chế độ này đã tạm dừng. Gọi cả khi S-ware thoát, vì sau đó không còn ai làm việc này. Tiến trình
    /// đã tắt thì bỏ qua; mã tiến trình kèm giờ tạo nên không thể nhầm sang chương trình khác.
    pub fn release(&self) -> Vec<String> {
        let frozen = self.game.m.lock().unwrap().frozen.clone();
        if frozen.is_empty() {
            return vec![];
        }
        let stuck: Vec<_> = frozen.into_iter().filter(|x| !matches!(self.src.resume(x.0), Ok(()) | Err(Fail::Gone))).collect();
        let mut left: Vec<String> = stuck.iter().map(|x| x.1.clone()).collect();
        left.dedup();
        _ = self.game.update(|m| {
            if stuck.is_empty() {
                m.since = 0;
            }
            m.frozen = stuck;
        });
        left
    }
}
