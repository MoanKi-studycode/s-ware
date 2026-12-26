//! Danh sách mục người dùng đã bấm tin cậy.

use super::App;
use super::store::write_file;
use crate::json::{Json, obj};
use crate::lang::tr;
use crate::model::Fail;
use crate::win::sys::now_ms;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::RwLock;

pub struct Trust {
    file: Option<PathBuf>,
    all: RwLock<BTreeMap<String, (String, i64)>>, // khóa -> tên và lúc bấm
}

impl Trust {
    pub fn open(file: Option<PathBuf>) -> std::io::Result<Trust> {
        let text = match file.as_ref().map(std::fs::read) {
            Some(Ok(b)) => String::from_utf8(b).unwrap_or_default(),
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => String::new(),
        };
        // Hỏng thì chỉ phải bấm tin cậy lại.
        let v = Json::parse(&text).unwrap_or_default();
        let all = v.map().iter().map(|(k, v)| (k.clone(), (v.get("name").str().into(), v.get("at").int()))).collect();
        Ok(Trust { file, all: RwLock::new(all) })
    }

    pub fn has(&self, key: &str) -> bool {
        self.all.read().unwrap().contains_key(key)
    }

    /// Không lưu được thì trả về như cũ: giao diện không được nói khác với những gì còn lại sau khi mở lại.
    pub fn set(&self, key: &str, name: &str, on: bool) -> Result<(), Fail> {
        let mut all = self.all.write().unwrap();
        let mut next = all.clone();
        if on {
            next.insert(key.into(), (name.into(), now_ms()));
        } else {
            next.remove(key);
        }
        if let Some(file) = &self.file {
            let list = next.iter().map(|(k, (name, at))| (k.clone(), obj([("name", name.into()), ("at", (*at).into())])));
            write_file(file, &Json::Map(list.collect()).to_string()).map_err(|_| Fail::History)?;
        }
        *all = next;
        Ok(())
    }
}

impl App {
    /// Tin cậy hoặc thôi tin cậy một mục đang hiện trong tab An toàn hoặc tab Quét và dọn.
    pub fn set_trust(&self, key: &str, on: bool) -> Result<(), Fail> {
        let label = self.labels.lock().unwrap().iter().find_map(|l| l.get(key).cloned()).ok_or(Fail::Gone)?;
        if on {
            // Thôi tin cậy chỉ làm S-ware cảnh báo trở lại nên không cần hỏi.
            self.confirm(tr("say.trust"), &tf!("say.trustAsk", label))?;
        }
        self.trust.set(key, &label, on)
    }
}
