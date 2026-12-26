//! Luật hành vi theo thời gian: bận kéo dài, né Task Manager.

use super::signs::*;
use super::text::among;
use super::{Engine, Track};
use crate::model::*;
use std::collections::HashMap;
use std::sync::Arc;

const MINUTE: i64 = 60_000;
const BUSY_CPU: f64 = 15.0; // phần trăm của cả máy
const BUSY_GPU: f64 = 50.0; // phần trăm của card đồ họa
pub const BUSY_FOR: i64 = 5 * MINUTE; // tổng thời gian bận trước khi coi là kéo dài
const DODGE_FOR: i64 = 20_000;
pub const RELAY_RATE: f64 = (20 << 10) as f64; // byte mỗi giây
pub const RELAY_FOR: i64 = 10 * MINUTE; // lâu hơn hẳn một lần tải bản cập nhật thông thường
const MIRROR: f64 = 0.7; // chiều nhỏ phải bằng từng này phần của chiều lớn
const DODGES: u32 = 2; // một lần có thể chỉ là trùng hợp với lúc công việc vừa xong

/// Các công cụ mà trình đào coin hay né.
const WATCHERS: &str = "taskmgr.exe procexp.exe procexp64.exe procexp64a.exe processhacker.exe systeminformer.exe perfmon.exe resmon.exe";

/// Cách một chương trình phản ứng khi người dùng mở Task Manager. Nhớ theo đường dẫn, vì có loại tắt hẳn rồi tự chạy lại.
#[derive(Default)]
pub struct Habit {
    before: Load, // mức tải ngay trước khi mở
    until: i64,
    waiting: bool,
    drops: u32,
}

#[derive(Clone, Copy, Default)]
pub struct Load {
    pub cpu: f64,
    pub gpu: f64,
}

impl Load {
    pub fn heavy(self) -> bool {
        self.cpu >= BUSY_CPU || self.gpu >= BUSY_GPU
    }
}

/// Cộng dồn thời gian bận. Nghỉ thì trừ dần thay vì về 0 ngay, để loại chạy ngắt quãng không thoát.
pub fn worn(sum: i64, active: bool, dt: i64, most: i64) -> i64 {
    let dt = dt.min(10_000); // máy vừa ngủ dậy thì khoảng này không có nghĩa
    if active { (sum + dt).min(most) } else { (sum - 2 * dt).max(0) }
}

/// Có đang chuyển tiếp dữ liệu của người khác không: nhận vào bao nhiêu thì gửi ra gần bấy nhiêu. Tải về, tải lên và đồng bộ đều
/// lệch hẳn về một chiều.
pub fn mirrored(up: f64, down: f64) -> bool {
    up + down >= RELAY_RATE && up.min(down) >= MIRROR * up.max(down)
}

/// Người dùng có đang thấy chương trình này không: chính nó hoặc chương trình đã mở nó có cửa sổ. Trò chơi, trình dựng
/// phim và lệnh chạy trong cửa sổ dòng lệnh đều thuộc trường hợp này.
pub fn shown<'a>(mut p: &'a Proc, procs: &'a [Proc], index: &HashMap<u32, usize>) -> bool {
    for _ in 0..8 {
        if !p.window.is_empty() {
            return true;
        }
        let Some(up) = index.get(&p.parent).map(|i| &procs[*i]) else { return false };
        if up.id == p.id || up.id.start > p.id.start || among("explorer.exe services.exe svchost.exe", &up.name) {
            return false;
        }
        p = up;
    }
    false
}

/// DLL không có chữ ký được tin mà một chương trình có chữ ký đã nạp từ chính thư mục của nó.
fn planted(p: &Proc) -> Option<&Module> {
    if !p.file.as_ref()?.valid() {
        return None;
    }
    p.side.iter().find(|m| m.file.as_ref().is_some_and(|f| f.sig.state.loose()))
}

impl Engine {
    /// Chụp lại mức tải đúng lúc công cụ theo dõi vừa mở, dùng số liệu của nhịp trước.
    pub(super) fn before(&mut self, s: &Sample) {
        let open = s.procs.iter().any(|p| among(WATCHERS, &p.name));
        let was = std::mem::replace(&mut self.watching, open);
        if !open || was {
            return;
        }
        let mut loads: HashMap<Str, Load> = HashMap::new();
        for t in self.procs.values() {
            if t.path.is_empty() || t.exempt || t.seen + 1 != self.turn {
                continue;
            }
            let l = loads.entry(t.path.clone()).or_default();
            *l = Load { cpu: l.cpu + t.cpu, gpu: l.gpu + t.gpu };
        }
        for (path, l) in loads.into_iter().filter(|(_, l)| l.heavy()) {
            let h = self.habits.entry(path).or_default();
            (h.before, h.until, h.waiting) = (l, s.at + DODGE_FOR, true);
        }
    }

    /// Xem tải có tụt sau khi mở không. now là tải tức thời theo đường dẫn, không lấy trung bình.
    pub(super) fn after(&mut self, at: i64, now: &HashMap<Str, Load>) {
        self.habits.retain(|path, h| {
            if !h.waiting {
                return true;
            }
            let l = now.get(path).copied().unwrap_or_default();
            const LEFT: f64 = 0.25;
            let (cpu, gpu) = (h.before.cpu, h.before.gpu);
            if (cpu < BUSY_CPU || l.cpu < cpu * LEFT) && (gpu < BUSY_GPU || l.gpu < gpu * LEFT) {
                h.drops += 1;
                h.waiting = false;
                return true;
            }
            at <= h.until // quá hạn mà vẫn chạy như thường thì không phải là né
        });
    }
}

/// Chấm điểm một tiến trình. Dùng lại kết quả cũ nếu không có gì đổi, để giao diện biết dòng đó vẫn thế.
pub(super) fn risk(p: &Proc, t: &Track, habits: &HashMap<Str, Habit>, trusted: Trust) -> Option<Arc<Risk>> {
    let raw: &str = if p.path.is_empty() { &p.name } else { &p.path };
    let f = p.file.as_deref();
    let mut signs = file_signs(raw, f);
    let loose = f.is_some_and(|f| f.sig.state.loose());
    if loose && !t.exempt && t.busy >= BUSY_FOR {
        signs.push(sign("busy", &(BUSY_FOR / MINUTE).to_string()));
    }
    // Ứng dụng có chữ ký cũng xét, vì phần mềm bán đường mạng thường có ký. Riêng nó thì chưa đủ để thành đáng ngờ.
    if f.is_some_and(|f| !f.sig.microsoft) && !t.exempt && t.mirror >= RELAY_FOR {
        signs.push(sign("resell", &(RELAY_FOR / MINUTE).to_string()));
    } else if loose && !t.exempt && t.relay >= RELAY_FOR {
        signs.push(sign("relay", &(RELAY_FOR / MINUTE).to_string()));
    }
    if !t.exempt
        && !t.path.is_empty()
        && let Some(h) = habits.get(&t.path)
        && h.drops >= DODGES
    {
        signs.push(sign("dodge", &h.drops.to_string()));
    }
    if p.swapped {
        signs.push(sign("swapped", raw));
    }
    let side = planted(p);
    if let Some(m) = side {
        signs.push(sign("sideload", &m.path));
    }
    if signs.is_empty() {
        return None;
    }
    let mut key = format!("file|{}", file_key(&p.path, f));
    if let Some(m) = side {
        // Tin ứng dụng không có nghĩa là tin mọi DLL được đặt cạnh nó sau này.
        key = format!("{key}|{}", file_key(&m.path, m.file.as_deref()));
    }
    let new = judge(&key, signs, trusted)?;
    match &t.risk {
        Some(old) if old.key == new.key && old.trusted == new.trusted && old.signs == new.signs => Some(old.clone()),
        _ => Some(new),
    }
}
