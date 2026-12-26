//! Ghi và đọc các file S-ware tự lưu, và lựa chọn của người dùng.

use crate::json::Json;
use crate::lang;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Ghi ra file tạm rồi đổi tên, để mất điện giữa chừng không làm hỏng file cũ.
pub fn write_file(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    // Phần mềm diệt virus thường giữ file vừa ghi trong chốc lát, nên bị từ chối một lần chưa phải là không ghi được.
    let end = Instant::now() + Duration::from_secs(1);
    loop {
        match std::fs::rename(&tmp, file) {
            Err(_) if Instant::now() < end => sleep(Duration::from_millis(20)),
            r => return r,
        }
    }
}

/// Đọc file đã lưu. Thiếu hoặc hỏng thì trả về Null.
pub fn read_json(file: &Option<PathBuf>) -> Json {
    file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| Json::parse(&s)).unwrap_or_default()
}

/// Ghi JSON. Không có file thì chỉ giữ trong RAM.
pub fn save(file: &Option<PathBuf>, v: Json) -> std::io::Result<()> {
    file.as_ref().map_or(Ok(()), |f| write_file(f, &v.to_string()))
}

pub const PREFS: &str = "cai-dat.json";
const MOST: usize = 40;

/// Lựa chọn của người dùng: ngôn ngữ, nền sáng hay tối, cột đang xếp...
pub struct Prefs {
    file: Option<PathBuf>,
    all: Mutex<BTreeMap<String, String>>,
}

fn fits(key: &str, value: &str) -> bool {
    let k = (1..=24).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_lowercase() || b == b'.');
    k && value.len() <= 40 && value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b' ')
}

impl Prefs {
    /// Không báo lỗi: file cài đặt hỏng thì dùng mặc định, không đáng để S-ware không chạy.
    pub fn open(file: Option<PathBuf>) -> Prefs {
        let saved = read_json(&file);
        let all = saved.map().iter().filter(|(k, v)| matches!(v, Json::Text(_)) && fits(k, v.str())).take(MOST);
        let all: BTreeMap<_, _> = all.map(|(k, v)| (k.clone(), v.str().to_string())).collect();
        Prefs { file, all: Mutex::new(all) }
    }

    pub fn get(&self, key: &str) -> String {
        self.all.lock().unwrap().get(key).cloned().unwrap_or_default()
    }

    /// Trả về false khi không ghi được xuống đĩa. Khóa hoặc giá trị không hợp lệ thì bỏ qua.
    pub fn set(&self, key: &str, value: &str) -> bool {
        let mut all = self.all.lock().unwrap();
        let room = all.contains_key(key) || all.len() < MOST;
        if !fits(key, value) || !room || key == "lang" && !lang::known(value) {
            return true;
        }
        all.insert(key.into(), value.into());
        save(&self.file, Json::Map(all.iter().map(|(k, v)| (k.clone(), v.into())).collect())).is_ok()
    }
}

/// Thư mục thử riêng cho từng test. Lần chạy sau dùng lại và xóa thư mục của lần trước, để thư mục tạm không đầy dần lên.
#[cfg(test)]
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("s-ware-test").join(name);
    _ = std::fs::remove_dir_all(&dir);
    _ = std::fs::remove_file(&dir); // có test đặt một file vào đúng chỗ này để việc lưu bị hỏng
    dir
}

#[test]
fn prefs_survive_and_refuse_junk() {
    let file = Some(scratch("prefs").join("S-ware").join(PREFS));
    let p = Prefs::open(file.clone());
    assert!(p.set("theme", "dark") && p.set("tray.show", "cpu net"));
    for (k, v) in [("KHÔNG", "x"), ("theme", "a\"b"), ("", "x"), ("lang", "fr"), ("theme", &"x".repeat(41))] {
        p.set(k, v);
    }
    let p = Prefs::open(file.clone());
    assert_eq!((p.get("theme"), p.get("tray.show"), p.get("lang")), ("dark".into(), "cpu net".into(), "".into()));
    for i in 0..100u8 {
        p.set(&format!("a{}{}", (b'a' + i % 26) as char, (b'a' + i / 26) as char), "1");
    }
    assert_eq!(p.all.lock().unwrap().len(), MOST);
    std::fs::write(file.as_ref().unwrap(), "{hỏng").unwrap();
    assert_eq!(Prefs::open(file).get("theme"), "");
}
