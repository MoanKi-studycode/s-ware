//! Nhờ Windows đánh thức khi có mục tự chạy được thêm hoặc bớt, thay vì đọc lại hàng trăm dịch vụ và tác vụ liên tục.

use super::ffi::*;
use super::paths::{COMMON_STARTUP, STARTUP, folder};
use super::reg::Key;
use super::services::SERVICES;
use super::startup::{APPROVED, RUN, RUN32};
use super::sys::{Handle, wide};
use std::time::Duration;

pub const TASK_TREE: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tree";

const NAMES: u32 = 1;
const VALUES: u32 = 4;

/// Khóa registry cần canh. Khóa có thể chưa tồn tại: tài khoản Windows mới chưa có khóa Run.
struct Spot {
    root: H,
    path: String,
    subtree: i32,
    filter: u32,
    /// Khóa đang canh, và sự kiện Windows bật khi khóa đó đổi. Khóa phải đóng trước sự kiện, vì đóng khóa cũng bật sự kiện.
    now: Option<(Key, Handle)>,
    at: String, // khác `path` khi đang canh khóa mẹ, chờ khóa thật xuất hiện
}

enum Watch {
    Registry(&'static str, Spot),
    Folder(&'static str, H),
}
use Watch::*;

impl Spot {
    /// Khóa cần canh, hoặc khóa mẹ gần nhất đang có.
    fn nearest(&self) -> Option<(Key, &str)> {
        let mut path = &*self.path;
        loop {
            match Key::open(self.root, path) {
                Some(k) => return Some((k, path)),
                None => path = path.rsplit_once('\\')?.0,
            }
        }
    }

    fn found(&self) -> bool {
        self.at == self.path
    }

    fn notify(&self) -> bool {
        const AGNOSTIC: u32 = 0x1000_0000; // không gắn với luồng đã gọi
        let (subtree, filter) = if self.found() { (self.subtree, self.filter) } else { (0, NAMES) };
        self.now.as_ref().is_some_and(|(k, e)| unsafe { RegNotifyChangeKeyValue(k.0, subtree, filter | AGNOSTIC, e.0, 1) == 0 })
    }

    fn arm(&mut self) -> bool {
        // Giữ nguyên khóa đang mở nếu được, để Windows còn nhớ những thay đổi xảy ra giữa hai lần xin.
        if self.found() && self.notify() {
            return true;
        }
        for _ in 0..5 {
            let Some((key, at)) = self.nearest() else { return false };
            let at = at.to_string();
            let event = unsafe { CreateEventW(0, 0, 0, std::ptr::null()) };
            if event == 0 {
                return false;
            }
            (self.now, self.at) = (Some((key, Handle(event))), at);
            // Khóa thật có thể xuất hiện ngay trước khi kịp canh khóa mẹ, nên phải nhìn lại.
            if self.notify() && self.nearest().is_some_and(|(_, at)| at == self.at) {
                return true;
            }
        }
        false
    }
}

impl Watch {
    fn registry(kind: &'static str, root: H, path: &str, subtree: i32, filter: u32) -> Option<Watch> {
        let mut spot = Spot { root, path: path.into(), subtree, filter, now: None, at: String::new() };
        spot.arm().then_some(Registry(kind, spot))
    }

    fn folder(kind: &'static str, id: &Guid) -> Option<Watch> {
        let dir = folder(id);
        let event = if dir.is_empty() { INVALID } else { unsafe { FindFirstChangeNotificationW(wide(&dir).as_ptr(), 0, NAMES) } };
        (event != INVALID).then_some(Folder(kind, event))
    }

    fn event(&self) -> H {
        match self {
            Registry(_, s) => s.now.as_ref().map_or(0, |n| n.1.0),
            Folder(_, h) => *h,
        }
    }

    /// Loại mục cần báo. None khi mới chỉ có khóa mẹ, vì khóa mẹ đổi thì chưa có mục nào tự chạy.
    fn news(&self) -> Option<&'static str> {
        match self {
            Registry(kind, s) => s.found().then_some(kind),
            Folder(kind, _) => Some(kind),
        }
    }

    /// Xin báo cho lần đổi kế tiếp.
    fn arm(&mut self) -> bool {
        match self {
            Registry(_, s) => s.arm(),
            Folder(_, h) => unsafe { FindNextChangeNotification(*h) != 0 },
        }
    }
}

/// Gọi changed với loại mục vừa đổi: startup, service hoặc task. Chạy mãi, nên gọi ở một luồng riêng.
pub fn autoruns(changed: impl Fn(&'static str)) {
    let mut all = vec![];
    for root in [HKCU, HKLM] {
        for path in [RUN, RUN32, &format!("{RUN}Once")] {
            all.push(Watch::registry("startup", root, path, 0, VALUES));
        }
        all.push(Watch::registry("startup", root, APPROVED, 1, VALUES));
    }
    all.push(Watch::registry("service", HKLM, SERVICES, 0, NAMES));
    all.push(Watch::registry("task", HKLM, TASK_TREE, 1, NAMES));
    all.extend([&STARTUP, &COMMON_STARTUP].map(|id| Watch::folder("startup", id)));
    follow(all.into_iter().flatten().collect(), changed);
}

fn follow(mut all: Vec<Watch>, changed: impl Fn(&'static str)) {
    while !all.is_empty() {
        const FOREVER: u32 = u32::MAX;
        let events: Vec<H> = all.iter().map(Watch::event).collect();
        let i = unsafe { WaitForMultipleObjects(events.len() as u32, events.as_ptr(), 0, FOREVER) } as usize;
        let Some(w) = all.get_mut(i) else { return };
        let told = w.news().inspect(|kind| changed(kind)).is_some();
        std::thread::sleep(Duration::from_secs(1)); // bộ cài ghi hàng chục khóa liền nhau
        if !w.arm() {
            all.swap_remove(i);
        } else if let Some(kind) = w.news().filter(|_| !told) {
            changed(kind); // khóa vừa được tạo, có thể đã có mục bên trong
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::live::{Undo, on_ci, tool};
    use std::sync::mpsc::channel;

    /// Khóa chưa có thì phải báo khi nó xuất hiện, kể cả sau khi bị xóa rồi tạo lại.
    #[test]
    #[ignore = "chỉ chạy trên máy ảo của GitHub"]
    fn live_missing_key() {
        on_ci();
        const TOP: &str = r"HKCU\Software\S-ware-thu";
        const KEY: &str = r"HKCU\Software\S-ware-thu\a\Run";
        let _undo = Undo::new("reg.exe", &["delete", TOP, "/f"]);
        let (to, from) = channel();
        let watch = Watch::registry("startup", HKCU, r"Software\S-ware-thu\a\Run", 0, VALUES).unwrap();
        assert_eq!(watch.news(), None);
        std::thread::spawn(move || follow(vec![watch], |kind| _ = to.send(kind)));
        for turn in ["tạo mới", "tạo lại"] {
            tool("reg.exe", &["add", KEY, "/v", "x", "/d", "notepad.exe", "/f"]);
            assert_eq!(from.recv_timeout(Duration::from_secs(15)), Ok("startup"), "{turn}");
            std::thread::sleep(Duration::from_secs(3)); // chờ canh lại khóa thật
            while from.try_recv().is_ok() {}
            tool("reg.exe", &["add", KEY, "/v", turn, "/d", "notepad.exe", "/f"]);
            assert_eq!(from.recv_timeout(Duration::from_secs(15)), Ok("startup"), "{turn}, thêm mục");
            std::thread::sleep(Duration::from_secs(3));
            tool("reg.exe", &["delete", TOP, "/f"]);
            std::thread::sleep(Duration::from_secs(3));
            while from.try_recv().is_ok() {}
        }
    }
}
