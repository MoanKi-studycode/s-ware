//! Nhờ Windows đánh thức khi có mục tự chạy được thêm hoặc bớt, thay vì đọc lại hàng trăm dịch vụ và tác vụ liên tục.

use super::ffi::*;
use super::paths::{COMMON_STARTUP, STARTUP, folder};
use super::reg::Key;
use super::services::SERVICES;
use super::startup::{APPROVED, RUN, RUN32};
use super::sys::wide;
use std::time::Duration;

pub const TASK_TREE: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tree";

struct Watch {
    kind: &'static str,
    event: H,
    key: Option<Key>, // None nếu là thư mục
    subtree: i32,
    filter: u32,
}

const NAMES: u32 = 1;
const VALUES: u32 = 4;

impl Watch {
    fn registry(kind: &'static str, root: H, path: &str, subtree: i32, filter: u32) -> Option<Watch> {
        const AGNOSTIC: u32 = 0x1000_0000; // không gắn với luồng đã gọi
        let key = Key::open(root, path)?;
        let event = unsafe { CreateEventW(0, 0, 0, std::ptr::null()) };
        let w = Watch { kind, event, key: Some(key), subtree, filter: filter | AGNOSTIC };
        (event != 0 && w.arm()).then_some(w)
    }

    fn folder(kind: &'static str, id: &Guid) -> Option<Watch> {
        let dir = folder(id);
        let event = if dir.is_empty() { INVALID } else { unsafe { FindFirstChangeNotificationW(wide(&dir).as_ptr(), 0, NAMES) } };
        (event != INVALID).then_some(Watch { kind, event, key: None, subtree: 0, filter: 0 })
    }

    /// Xin báo cho lần đổi kế tiếp. false khi khóa vừa bị xóa.
    fn arm(&self) -> bool {
        match &self.key {
            Some(k) => unsafe { RegNotifyChangeKeyValue(k.0, self.subtree, self.filter, self.event, 1) == 0 },
            None => unsafe { FindNextChangeNotification(self.event) != 0 },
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
    let mut all: Vec<Watch> = all.into_iter().flatten().collect();
    while !all.is_empty() {
        const FOREVER: u32 = u32::MAX;
        let events: Vec<H> = all.iter().map(|w| w.event).collect();
        let i = unsafe { WaitForMultipleObjects(events.len() as u32, events.as_ptr(), 0, FOREVER) } as usize;
        let Some(w) = all.get(i) else { return };
        changed(w.kind);
        std::thread::sleep(Duration::from_secs(1)); // bộ cài ghi hàng chục khóa liền nhau
        if !w.arm() {
            all.swap_remove(i);
        }
    }
}
