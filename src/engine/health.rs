//! Ngưỡng cảnh báo phần cứng. Chọn cao hơn mức nóng bình thường khi máy làm việc nặng, vì cảnh báo quá sớm thì người dùng sẽ
//! bỏ qua cả lúc nguy hiểm thật.

use crate::model::*;

const HOT_SSD: f64 = 75.0;
const HOT_HDD: f64 = 60.0;
const HOT_GPU: f64 = 95.0;
const WORN_OUT: i64 = 90; // phần trăm tuổi thọ ổ đã dùng
/// Từ đây nên bắt đầu để ý, khi còn đủ thời gian chọn ổ mới và chép dữ liệu thong thả.
const WORN_MOSTLY: i64 = 60;
const ENDS_SOON: i64 = 365; // ngày
const BATTERY_TIRED: u64 = 70; // phần trăm dung lượng còn lại so với lúc mới
const BATTERY_DEAD: u64 = 40;
const MANY_RESETS: i64 = 3; // card đồ họa treo rồi được Windows khởi động lại, trong 30 ngày

fn known(p: &mut Part, ok: bool) {
    if ok && p.state == "unknown" {
        p.state = "good";
    }
}

fn flag(p: &mut Part, when: bool, state: &'static str, why: &'static str) {
    if when {
        p.why.push(why);
        let rank = |s: &str| ["watch", "warn", "bad"].iter().position(|x| *x == s);
        if rank(state) > rank(p.state) {
            p.state = state;
        }
    }
}

/// Xét từng phần cứng, sau khi đã ước tính tuổi thọ của ổ. Không có số liệu thì ghi "unknown", không coi là tốt.
pub fn health_of(h: &mut Health) {
    let faults: Vec<(String, i64)> = h.parts.iter().filter(|p| p.kind == "faults").map(|p| (p.id.clone(), p.count)).collect();
    let count = |id: &str| faults.iter().find(|f| f.0 == id).map_or(0, |f| f.1);
    let read = !faults.is_empty();
    for p in &mut h.parts {
        p.state = "unknown";
        p.why.clear();
        match p.kind {
            "disk" => disk(p),
            "battery" if p.design > 0 && p.full > 0 => {
                let left = 100 * p.full as u64 / p.design as u64;
                known(p, true);
                flag(p, left < BATTERY_DEAD, "bad", "dead");
                flag(p, (BATTERY_DEAD..BATTERY_TIRED).contains(&left), "warn", "tired");
            }
            "ram" => {
                known(p, read);
                flag(p, count("memory") > 0, "warn", "memory");
            }
            "gpu" => {
                known(p, p.temp > 0.0 || read);
                flag(p, p.temp >= HOT_GPU, "warn", "hot");
                flag(p, count("display") >= MANY_RESETS, "warn", "resets");
            }
            "faults" => {
                known(p, true);
                let why = match p.id.as_str() {
                    "display" => "display",
                    "memory" => "memory",
                    "disk" => "disk",
                    _ => "whea",
                };
                flag(p, p.count > 0 && (p.id != "display" || p.count >= MANY_RESETS), "warn", why);
            }
            _ => {}
        }
    }
}

fn disk(p: &mut Part) {
    const LOW_SPARE: u8 = 1;
    const UNRELIABLE: u8 = 4;
    const READ_ONLY: u8 = 8;
    known(p, !p.reported.is_empty() || p.wear.is_some());
    flag(p, p.reported == "bad" || p.critical & UNRELIABLE != 0, "bad", "failing");
    flag(p, p.critical & READ_ONLY != 0, "bad", "readonly");
    flag(p, p.critical & LOW_SPARE != 0 || p.spare_min > 0 && p.spare.is_some_and(|s| s < p.spare_min), "bad", "spare");
    flag(p, p.reported == "warn", "warn", "windows");
    flag(p, p.errors > 0, "warn", "errors");
    let wear = p.wear.unwrap_or(0);
    flag(p, wear >= WORN_OUT, "warn", "worn");
    flag(p, (WORN_MOSTLY..WORN_OUT).contains(&wear), "watch", "used");
    flag(p, wear < WORN_OUT && (1..=ENDS_SOON).contains(&p.left), "watch", "soon");
    flag(p, p.temp >= if p.media == "hdd" { HOT_HDD } else { HOT_SSD }, "warn", "hot");
}
