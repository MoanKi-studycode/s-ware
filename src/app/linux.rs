//! Tắt máy ảo WSL.

use super::{App, bullets, clip};
use crate::engine::checkup::is_wsl;
use crate::lang::{bytes, tr};
use crate::model::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Nhớ câu trả lời trong nửa phút, vì mỗi lần hỏi là một lần chạy wsl.exe.
#[derive(Default)]
pub struct Cache(Mutex<Option<(Instant, Option<Vec<String>>)>>);

/// Thời gian chờ Windows trả lại RAM, mili giây. Đủ cho vài lần lấy mẫu.
pub static VM_WAIT: AtomicU64 = AtomicU64::new(15_000);

impl App {
    /// Các bản Linux đang chạy; None là không hỏi được.
    pub fn linux_now(&self) -> Option<Vec<String>> {
        let mut c = self.linux.0.lock().unwrap();
        if let Some((at, names)) = &*c
            && at.elapsed() < Duration::from_secs(30)
        {
            return names.clone();
        }
        let names = self.src.linux().ok();
        *c = Some((Instant::now(), names.clone()));
        names
    }

    fn released(&self, vm: Id) -> bool {
        let wait = Duration::from_millis(VM_WAIT.load(Relaxed));
        let end = Instant::now() + wait;
        while self.state().rows.iter().any(|r| r.id == vm) {
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(wait / 50);
        }
        true
    }

    /// Trả về số RAM lấy lại được. Tiến trình giữ RAM của máy ảo thuộc về Windows nên không dừng thẳng được, phải nhờ wsl.exe.
    ///
    /// Có khi Linux đã tắt hết mà Windows vẫn giữ RAM. Khi đó S-ware hỏi thêm một lần rồi khởi động lại dịch vụ WSL, và nói thật
    /// nếu vẫn không được.
    pub fn turn_off_linux(&self) -> Result<u64, Fail> {
        let vm = self.state().rows.iter().find(|r| is_wsl(r)).cloned().ok_or(Fail::Gone)?;
        let forget = || *self.linux.0.lock().unwrap() = None;
        forget(); // hỏi lại ngay trước khi tắt, để hộp xác nhận nêu đúng thứ sẽ bị dừng
        let size = bytes(vm.mem as f64);
        let mut text = tf!("say.linuxAsk", size) + "\n\n";
        match self.linux_now() {
            None => {}
            Some(names) if names.is_empty() => text += &format!("{}\n", tr("say.linuxNone")),
            Some(names) => text += &format!("{}\n{}\n", tr("say.linuxStops"), bullets(&names, 12)),
        }
        let apps = self.names_of(&vm.vm_for);
        if !apps.is_empty() {
            text += &format!("{}\n{}\n", tr("say.linuxApps"), bullets(&apps, 12));
        }
        self.confirm(tr("say.linuxOff"), &format!("{}\n\n{}", text.trim(), tr("say.linuxNote")))?;
        let r = self.src.stop_linux().and_then(|()| {
            if self.released(vm.id) {
                return Ok(vm.mem);
            }
            self.confirm(tr("say.linuxHeld"), &tf!("say.linuxHeldAsk", size)).map_err(|_| Fail::Held)?;
            self.restart_wsl()?;
            if self.released(vm.id) { Ok(vm.mem) } else { Err(Fail::Held) }
        });
        forget();
        r
    }

    /// Dừng rồi chạy lại dịch vụ WSL trong một lần xin quyền. Bản WSL đi kèm Windows cũ dùng tên thứ hai.
    fn restart_wsl(&self) -> Result<(), Fail> {
        for name in ["WSLService", "LxssManager"] {
            let mut list = match self.src.plan("run", name, "stopped") {
                Err(Fail::Gone) => continue,
                Err(_) => return Err(Fail::Held),
                Ok(l) => l,
            };
            let back: Vec<Change> = list.iter().rev().map(|c| Change { from: c.to.clone(), to: c.from.clone(), ..c.clone() }).collect();
            list.extend(back);
            return self.src.apply(&list).1;
        }
        Err(Fail::Held)
    }

    /// Tên hiện trên giao diện của các nhóm.
    pub fn names_of(&self, roots: &[Id]) -> Vec<String> {
        let mut out = vec![];
        for r in self.state().rows.iter().filter(|r| roots.contains(&r.id)) {
            let name = clip(crate::engine::slow::called(r));
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }
}
