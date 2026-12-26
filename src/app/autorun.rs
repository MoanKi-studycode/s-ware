//! Nhớ những gì đã biết là tự chạy, để nhận ra thứ mới, kể cả thứ được thêm vào lúc S-ware đang tắt.

use super::store::{read_json, save};
use crate::engine::autorun::{Autorun, Seen, fresh};
use crate::json::{Json, obj};
use crate::model::{Cat, Change};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

pub const KINDS: [&str; 3] = ["startup", "service", "task"];
const FORGET: i64 = 30 * 86_400_000;
const NEWS: usize = 50;
const MINE: i64 = 60_000;

/// Một mục vừa tự thêm mình vào chỗ tự chạy.
#[derive(Clone, Debug)]
pub struct News {
    pub item: Autorun,
    pub at: i64,
}

#[derive(Default)]
struct Memory {
    known: HashMap<String, Seen>,
    ready: HashSet<&'static str>, // loại đã đọc lần đầu; lần đầu thì ghi nhớ chứ không báo
    news: Vec<News>,
    mine: HashMap<String, i64>, // mục người dùng vừa bật bằng chính S-ware
}

pub struct Autoruns {
    file: Option<PathBuf>,
    m: Mutex<Memory>,
}

fn kind_of(name: &str) -> Option<&'static str> {
    KINDS.into_iter().find(|k| *k == name)
}

/// Đổi loại thay đổi thành loại mục tự chạy.
fn of_change(kind: &str) -> Option<&'static str> {
    match kind {
        "startup" | "entry" => Some("startup"),
        "task" => Some("task"),
        "mode" => Some("service"),
        _ => None,
    }
}

const CATS: [(Cat, &str); 4] = [(Cat::Unknown, "unknown"), (Cat::Remote, "remote"), (Cat::Background, "background"), (Cat::App, "app")];

impl Autoruns {
    /// File hỏng thì học lại từ đầu, tối đa là lỡ một lần báo.
    pub fn open(file: Option<PathBuf>) -> Autoruns {
        let v = read_json(&file);
        let known = v
            .get("known")
            .map()
            .iter()
            .map(|(k, s)| (k.clone(), Seen { mark: s.get("m").str().into(), signer: s.get("s").str().into(), gone: s.get("g").int() }));
        let news = v.get("news").list().iter().filter_map(|n| {
            let cat = CATS.iter().find(|(_, c)| *c == n.get("cat").str()).map_or(Cat::Unknown, |c| c.0);
            let item = Autorun {
                kind: kind_of(n.get("kind").str())?,
                id: n.get("id").str().into(),
                name: n.get("name").str().into(),
                path: n.get("path").str().into(),
                cat,
                ..Default::default()
            };
            Some(News { item, at: n.get("at").int() })
        });
        let ready = v.get("ready").map().iter().filter(|(_, on)| on.bool()).filter_map(|(k, _)| kind_of(k));
        let m = Memory { known: known.collect(), ready: ready.collect(), news: news.collect(), mine: HashMap::new() };
        Autoruns { file, m: Mutex::new(m) }
    }

    /// Không ghi được thì lần mở sau báo lại, không hại gì.
    fn save(&self, m: &Memory) {
        let known: BTreeMap<_, _> = m.known.iter().collect();
        let known = known.into_iter().map(|(k, s)| (k.clone(), obj([("m", (&s.mark).into()), ("s", (&s.signer).into()), ("g", s.gone.into())])));
        let news = m.news.iter().map(|n| {
            let cat = CATS.iter().find(|c| c.0 == n.item.cat).map_or("unknown", |c| c.1);
            obj([
                ("kind", n.item.kind.into()),
                ("id", (&*n.item.id).into()),
                ("name", (&n.item.name).into()),
                ("path", (&*n.item.path).into()),
                ("cat", cat.into()),
                ("at", n.at.into()),
            ])
        });
        let ready = KINDS.iter().filter(|k| m.ready.contains(*k)).map(|k| (k.to_string(), true.into()));
        _ = save(&self.file, obj([("known", Json::Map(known.collect())), ("ready", Json::Map(ready.collect())), ("news", Json::List(news.collect()))]));
    }

    /// Cập nhật những gì đã biết về một loại và trả về phần mới.
    pub fn learn(&self, kind: &'static str, now: &[Autorun], at: i64) -> Vec<Autorun> {
        let mut guard = self.m.lock().unwrap();
        let m = &mut *guard;
        let first = m.ready.insert(kind);
        let mut found = if first { vec![] } else { fresh(now, &m.known, at) };
        found.retain(|x| m.mine.get(&x.key()).is_none_or(|t| at - t > MINE));
        let mut changed = first || !found.is_empty();
        let mut here = HashSet::new();
        for x in now {
            let (key, v) = (x.key(), Seen { mark: x.mark.clone(), signer: x.signer.to_string(), gone: 0 });
            if m.known.get(&key) != Some(&v) {
                m.known.insert(key.clone(), v);
                changed = true;
            }
            here.insert(key);
        }
        let ours = |key: &str| key.strip_prefix(kind).is_some_and(|r| r.starts_with('|'));
        m.known.retain(|key, v| {
            if !ours(key) || here.contains(key) {
                return true;
            }
            if v.gone == 0 {
                (v.gone, changed) = (at, true);
            }
            let keep = at - v.gone <= FORGET;
            changed |= !keep;
            keep
        });
        // Mục đã bị tắt hoặc gỡ thì không còn là tin nữa.
        let n = m.news.len();
        m.news.retain(|x| x.item.kind != kind || here.contains(&x.item.key()));
        changed |= n != m.news.len();
        for x in &found {
            m.news.retain(|old| old.item.key() != x.key());
            m.news.push(News { item: x.clone(), at });
        }
        let extra = m.news.len().saturating_sub(NEWS);
        m.news.drain(..extra);
        if changed {
            self.save(m);
        }
        found
    }

    /// Đánh dấu những mục do chính người dùng bật qua S-ware, để không báo lại cho họ việc họ vừa làm.
    pub fn own(&self, list: &[Change], at: i64) {
        let mut m = self.m.lock().unwrap();
        m.mine.retain(|_, t| at - *t <= MINE);
        for c in list {
            if let Some(kind) = of_change(&c.kind) {
                m.mine.insert(format!("{kind}|{}", c.id), at);
            }
        }
    }

    /// Bỏ khỏi danh sách tin những mục người dùng vừa tự xử lý, không đợi tới lần đọc lại.
    pub fn handled(&self, list: &[Change]) {
        let mut m = self.m.lock().unwrap();
        let n = m.news.len();
        m.news.retain(|x| !list.iter().any(|c| of_change(&c.kind) == Some(x.item.kind) && c.id == *x.item.id));
        if n != m.news.len() {
            self.save(&m);
        }
    }

    /// Mới nhất trước.
    pub fn news(&self) -> Vec<News> {
        self.m.lock().unwrap().news.iter().rev().cloned().collect()
    }

    pub fn dismiss(&self) {
        let mut m = self.m.lock().unwrap();
        if !m.news.is_empty() {
            m.news.clear();
            self.save(&m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::store::scratch;
    use super::*;

    #[test]
    fn only_new_things_are_news() {
        let file = Some(scratch("autoruns").join("tu-chay.json"));
        const AT: i64 = 1_800_000_000_000;
        let items = |ids: &[&str]| -> Vec<Autorun> {
            ids.iter()
                .map(|id| Autorun { kind: "startup", id: (*id).into(), name: id.to_string(), mark: id.to_string(), cat: Cat::App, ..Default::default() })
                .collect()
        };
        let names = |l: Vec<Autorun>| l.iter().map(|a| a.id.to_string()).collect::<Vec<_>>();
        let change = |kind: &str, id: &str| [Change { kind: kind.into(), id: id.into(), from: "off".into(), to: "on".into() }];
        assert!(Autoruns::open(file.clone()).learn("startup", &items(&["cũ"]), AT).is_empty(), "lần đầu chỉ được ghi nhớ");
        let a = Autoruns::open(file.clone()); // thứ mới xuất hiện lúc S-ware đang tắt
        assert_eq!(names(a.learn("startup", &items(&["cũ", "mới"]), AT)), ["mới"]);
        assert!(a.learn("startup", &items(&["cũ", "mới"]), AT).is_empty(), "không được báo hai lần");
        a.own(&change("startup", "tự bật"), AT);
        assert!(a.learn("startup", &items(&["cũ", "mới", "tự bật"]), AT + 5000).is_empty(), "người dùng vừa bật bằng S-ware mà vẫn báo");
        assert!(a.learn("service", &[], AT).is_empty());
        a.handled(&change("task", "mới"));
        let again = Autoruns::open(file).news();
        assert_eq!(
            (again.len(), &*again[0].item.id, again[0].item.cat, again[0].at),
            (1, "mới", Cat::App, AT),
            "đọc hay xử lý loại khác không được làm mất tin"
        );
        a.learn("startup", &items(&["cũ"]), AT);
        assert!(a.news().is_empty(), "mục đã tắt thì không còn là tin");
        assert_eq!(names(a.learn("startup", &items(&["cũ", "mới"]), AT + 3_600_000)), ["mới"], "tự bật lại sau khi bị tắt phải được báo");
        a.handled(&change("startup", "mới"));
        assert!(a.news().is_empty(), "người dùng vừa tắt nó nên không còn là tin");
    }
}
