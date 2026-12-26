//! Nhật ký thay đổi trên đĩa, để còn hoàn tác được sau khi mở lại S-ware hoặc khởi động lại máy.

use super::store::write_file;
use crate::json::{Json, obj};
use crate::model::{Change, Fail};
use crate::win::sys::{local_time, now_ms};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Một thay đổi đã làm, đủ để trả máy về trạng thái cũ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub at: i64, // mili giây Unix
    pub title: String,
    pub name: String,
    pub changes: Vec<Change>,
    pub undone: bool,
}

impl Entry {
    fn to_json(&self) -> Json {
        let changes: Vec<Json> = self.changes.iter().map(Change::to_json).collect();
        obj([
            ("id", self.id.into()),
            ("at", self.at.into()),
            ("title", (&self.title).into()),
            ("name", (&self.name).into()),
            ("changes", changes.into()),
            ("undone", self.undone.into()),
        ])
    }
    fn from_json(v: &Json) -> Entry {
        Entry {
            id: v.get("id").int(),
            at: v.get("at").int(),
            title: v.get("title").str().into(),
            name: v.get("name").str().into(),
            changes: v.get("changes").list().iter().map(Change::from_json).collect(),
            undone: v.get("undone").bool(),
        }
    }
}

pub struct History {
    file: Option<PathBuf>, // None thì chỉ giữ trong RAM
    all: Mutex<Vec<Entry>>,
}

const MOST: usize = 200;

fn save(file: &Option<PathBuf>, all: &[Entry]) -> std::io::Result<()> {
    let Some(file) = file else { return Ok(()) };
    write_file(file, &Json::from(all.iter().map(Entry::to_json).collect::<Vec<_>>()).to_string())
}

impl History {
    /// Đọc nhật ký cũ. File hỏng được đổi tên giữ lại chứ không ghi đè, vì trong đó có thể còn trạng thái cần để hoàn tác.
    pub fn open(file: Option<PathBuf>) -> std::io::Result<History> {
        let mut all = vec![];
        if let Some(path) = &file {
            match std::fs::read(path) {
                Ok(b) => match String::from_utf8(b).ok().and_then(|s| Json::parse(&s)) {
                    Some(Json::List(l)) => all = l.iter().map(Entry::from_json).collect(),
                    Some(Json::Null) => {}
                    _ => keep_broken(path)?,
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(History { file, all: Mutex::new(all) })
    }

    pub fn add(&self, mut e: Entry) -> Result<i64, Fail> {
        let mut all = self.all.lock().unwrap();
        (e.id, e.at) = (all.iter().map(|x| x.id).max().unwrap_or(0) + 1, now_ms());
        let id = e.id;
        let mut next = all.clone();
        next.push(e);
        let extra = next.len().saturating_sub(MOST);
        next.drain(..extra);
        save(&self.file, &next).map_err(|_| Fail::History)?;
        *all = next;
        Ok(id)
    }

    /// Bỏ các bước chưa làm được. Không rõ đã làm tới đâu thì giữ nguyên: lúc hoàn tác, bước nào chưa làm sẽ tự được bỏ qua vì
    /// đã ở trạng thái cũ.
    pub fn finish(&self, id: i64, done: usize, r: &Result<(), Fail>) {
        if matches!(r, Ok(()) | Err(Fail::Slow)) {
            return;
        }
        let mut all = self.all.lock().unwrap();
        let Some(i) = all.iter().position(|e| e.id == id) else { return };
        if done == 0 {
            all.remove(i);
        } else {
            all[i].changes.truncate(done);
        }
        _ = save(&self.file, &all);
    }

    pub fn undone(&self, id: i64) {
        let mut all = self.all.lock().unwrap();
        for e in all.iter_mut().filter(|e| e.id == id) {
            e.undone = true;
        }
        _ = save(&self.file, &all);
    }

    pub fn get(&self, id: i64) -> Option<Entry> {
        self.all.lock().unwrap().iter().find(|e| e.id == id).cloned()
    }

    /// Mới nhất trước.
    pub fn list(&self) -> Vec<Entry> {
        self.all.lock().unwrap().iter().rev().cloned().collect()
    }
}

fn keep_broken(path: &Path) -> std::io::Result<()> {
    let t = local_time(now_ms());
    let mut to = path.as_os_str().to_owned();
    to.push(format!(".hong-{:04}{:02}{:02}-{:02}{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second));
    std::fs::rename(path, to)
}

#[cfg(test)]
mod tests {
    use super::super::store::scratch;
    use super::*;

    #[test]
    fn survives_a_restart() {
        let dir = scratch("history").join("S-ware");
        let file = dir.join("thay-doi.json");
        let h = History::open(Some(file.clone())).unwrap();
        let c = Change { kind: "startup".into(), id: "user|Zalo".into(), from: "-".into(), to: "03".into() };
        let entry = |id| Entry { id, changes: vec![c.clone()], ..Default::default() };
        *h.all.lock().unwrap() = (1..MOST as i64 + 5).map(entry).collect();
        h.add(Entry { title: "Tắt".into(), ..entry(0) }).unwrap();
        h.undone(MOST as i64);
        let again = History::open(Some(file.clone())).unwrap();
        let l = again.list();
        assert_eq!((l.len(), &l[0].changes[0], l[0].id, l[5].undone), (MOST, &c, MOST as i64 + 5, true));
        assert_eq!(again.add(entry(0)), Ok(MOST as i64 + 6), "mã không được dùng lại");
        // Nhật ký của bản cũ, viết bằng Go.
        std::fs::write(&file, "[\n {\n  \"id\": 7,\n  \"at\": 1735000000000,\n  \"title\": \"Tắt khi đăng nhập\",\n  \"name\": \"Zalo\",\n  \"changes\": [\n   {\"kind\":\"startup\",\"id\":\"user|Zalo\",\"from\":\"-\",\"to\":\"03\"}\n  ]\n }\n]").unwrap();
        let old = History::open(Some(file.clone())).unwrap().get(7).unwrap();
        assert_eq!((old.name.as_str(), old.changes, old.undone), ("Zalo", vec![c], false));
        // File hỏng phải được giữ lại, vì trong đó có thể còn trạng thái cần để hoàn tác.
        std::fs::write(&file, "{hỏng").unwrap();
        assert!(History::open(Some(file)).unwrap().list().is_empty());
        let kept = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".hong-")).count();
        assert_eq!(kept, 1);
    }
}
