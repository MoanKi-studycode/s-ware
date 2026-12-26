//! Ước tính bao lâu nữa ổ hết tuổi thọ mà nhà sản xuất tính, dựa vào lượng ghi mỗi ngày trên chính máy này.

use crate::model::Part;

/// Số liệu của một ổ trong một ngày.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub at: i64, // mili giây Unix
    pub written: u64,
    pub wear: i64, // phần trăm đã dùng
}

pub const WEAR_DAYS: f64 = 30.0; // ước tính theo chừng này ngày gần nhất
pub const WEAR_MIN: f64 = 7.0; // ít hơn thì một ngày chép phim cũng làm lệch hẳn kết quả

/// Ổ chỉ báo độ hao theo từng phần trăm tròn. Mới hao một hai phần trăm thì con số tính ra sai gấp đôi là chuyện thường.
const CLEAR: i64 = 5;
const MOST_DAYS: f64 = 36500.0;

pub fn lifespan(p: &mut Part, past: &[Reading], now: i64) {
    (p.daily, p.days, p.left, p.left_on) = (0, 0, 0, 0);
    let Some(wear) = p.wear.filter(|_| p.kind == "disk" && p.written > 0) else { return };
    let known = (CLEAR..100).contains(&wear);
    if known {
        p.left_on = p.hours * (100 - wear) as u64 / wear as u64;
    }
    // Cũ trước.
    for r in past {
        let days = (now - r.at) as f64 / 86_400_000.0;
        if days > WEAR_DAYS + 1.0 || days <= 0.0 || r.written > p.written {
            continue;
        }
        p.days = days as i64;
        if days < WEAR_MIN {
            return;
        }
        p.daily = ((p.written - r.written) as f64 / days) as u64;
        break;
    }
    if known && p.daily > 0 {
        let left = p.written as f64 * (100 - wear) as f64 / wear as f64;
        p.left = ((left / p.daily as f64).min(MOST_DAYS) as i64).max(1);
    }
}
