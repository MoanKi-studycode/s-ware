//! Tab Quét và dọn: tìm file lạ, đo và dọn file thừa. Tab Dung lượng: đo xem thứ gì chiếm ổ đĩa.

use super::{App, clip};
use crate::engine::signs::stray_risk;
use crate::lang::{bytes, tr};
use crate::model::*;
use crate::win::clean::Stop;
use std::sync::Mutex;

/// Kết quả lần quét gần nhất. Chỉ dọn được những gì đã đo và đã hiện cho người dùng xem.
#[derive(Default)]
pub struct Found {
    sweeping: Mutex<()>, // mỗi lúc chỉ một lần quét hoặc dọn
    junk: Mutex<Vec<Junk>>,
    strays: Mutex<Vec<Stray>>,
}

impl App {
    pub fn junk(&self, stop: &Stop, seen: &dyn Fn(usize)) -> Result<Vec<Junk>, Fail> {
        let Ok(_one) = self.clean.sweeping.try_lock() else { return Err(Fail::Sweeping) };
        let list = self.src.junk(stop, seen)?;
        *self.clean.junk.lock().unwrap() = list.clone();
        Ok(list)
    }

    /// Đọc cả một ổ đĩa, nên cũng không chạy cùng lúc với việc quét hay dọn.
    pub fn space(&self, drive: &str, stop: &Stop, seen: &dyn Fn(u64, u64)) -> Result<Space, Fail> {
        let Ok(_one) = self.clean.sweeping.try_lock() else { return Err(Fail::Sweeping) };
        self.src.space(drive, stop, seen)
    }

    /// Xóa hẳn các loại file thừa đã chọn. Trả về số byte đã giải phóng.
    pub fn sweep(&self, kinds: &[&str], stop: &Stop) -> Result<u64, Fail> {
        let picked: Vec<Junk> = self.clean.junk.lock().unwrap().iter().filter(|x| kinds.contains(&x.kind) && x.bytes > 0).cloned().collect();
        if picked.is_empty() {
            return Err(Fail::Gone);
        }
        let Ok(_one) = self.clean.sweeping.try_lock() else { return Err(Fail::Sweeping) };
        let total: u64 = picked.iter().map(|x| x.bytes).sum();
        let lines: Vec<String> = picked.iter().map(|x| format!("- {}: {}", tr(&format!("say.junk.{}", x.kind)), bytes(x.bytes as f64))).collect();
        self.confirm(tr("say.clean"), &format!("{}\n\n{}\n\n{}", tf!("say.cleanAsk", bytes(total as f64)), lines.join("\n"), tr("say.cleanNote")))?;
        match self.src.clean(&picked, stop) {
            (0, Err(e)) => Err(e),
            (freed, _) => Ok(freed),
        }
    }

    /// Tìm file chạy được ở những chỗ mã độc hay nấp, kể cả thứ chưa từng chạy nên các tab khác không thấy.
    pub fn hunt(&self, stop: &Stop, seen: &dyn Fn(usize)) -> Result<Vec<Stray>, Fail> {
        let Ok(_one) = self.clean.sweeping.try_lock() else { return Err(Fail::Sweeping) };
        let mut out = self.src.hunt(stop, seen)?;
        out.iter_mut().for_each(|x| stray_risk(x, &|k| self.trusted(k)));
        out.retain(|x| super::lists::worth(&x.risk));
        out.sort_by_key(|x| -x.risk.as_ref().map_or(0, |r| r.score));
        self.labels.lock().unwrap()[1] = out.iter().filter_map(|x| Some((x.risk.as_ref()?.key.clone(), clip(&x.path)))).collect();
        *self.clean.strays.lock().unwrap() = out.clone();
        Ok(out)
    }

    /// Đưa một file vừa tìm thấy vào Thùng rác, để người dùng còn lấy lại được nếu nhầm.
    pub fn trash(&self, path: &str) -> Result<(), Fail> {
        let x = self.clean.strays.lock().unwrap().iter().find(|x| *x.path == *path).cloned().ok_or(Fail::Gone)?;
        self.confirm(tr("say.bin"), &tf!("say.binAsk", clip(path)))?;
        self.src.trash(&x)?;
        self.clean.strays.lock().unwrap().retain(|x| *x.path != *path);
        Ok(())
    }
}
