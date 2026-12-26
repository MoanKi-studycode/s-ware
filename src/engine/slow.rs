//! Nhật ký máy nặng trả lời câu "lúc nãy máy chậm là do cái gì", sau khi mọi thứ đã yên trở lại. Ngưỡng đặt ở mức người dùng
//! thật sự thấy chậm, vì ghi quá nhiều thì không ai đọc.

use super::{Engine, round1};
use crate::model::*;
use std::collections::HashMap;

const HOLD: i64 = 30_000; // nặng liên tục chừng này mới ghi
const CALM: i64 = 15_000; // nhẹ lại chừng này mới coi là hết
const AGAIN: i64 = 5 * 60_000; // đợt kéo dài thì ghi lại chừng này một lần, phòng khi máy treo hẳn
const GAP: i64 = 30_000; // hai lần đo cách nhau quá xa: máy vừa ngủ, không tính là vẫn nặng
const SHOWN: usize = 3;
const TOO_LOW: f64 = 0.1; // chương trình góp dưới một phần mười so với kẻ nặng nhất thì không nêu tên

const KINDS: [(&str, f64, f64); 3] = [("cpu", 85.0, 70.0), ("mem", 92.0, 88.0), ("disk", 95.0, 80.0)];

/// Một đợt nặng đang theo dõi. Mốc bằng 0 là chưa có.
#[derive(Default)]
pub struct Strain {
    since: i64,
    calm: i64,
    saved: i64,
    last: i64,
    peak: f64,
    ticks: f64,
    sums: HashMap<Id, Culprit>,
}

impl Engine {
    pub(super) fn slow(&mut self, at: i64, st: &mut State) {
        let disk = st.now.busiest_disk();
        let hidden = Hidden::of(st);
        for ((kind, on, off), (x, now)) in KINDS.iter().zip(self.strains.iter_mut().zip([self.cpu, st.now.mem, disk])) {
            if x.since != 0 && at - x.last > GAP {
                x.end(kind, st);
            }
            if x.since == 0 {
                if now < *on {
                    continue;
                }
                x.since = at;
            } else if now >= *off {
                x.calm = 0;
            } else {
                if x.calm == 0 {
                    x.calm = at;
                } else if at - x.calm >= CALM {
                    x.end(kind, st);
                }
                continue;
            }
            (x.last, x.peak) = (at, x.peak.max(now));
            x.blame(kind, &st.rows, &hidden);
            if at - x.since >= HOLD && (x.saved == 0 || at - x.saved >= AGAIN) {
                x.saved = at;
                st.slow.push(x.episode(kind, true));
            }
        }
    }
}

/// Phần việc của ổ đĩa không thuộc về tiến trình nào xem được. Dịch vụ của hệ thống hay làm ổ bận nhất lại là thứ Windows không cho
/// xem, nên bỏ qua chúng thì nhật ký sẽ đổ lỗi cho chương trình khác.
struct Hidden {
    busy: f64,
    bytes: f64,
}

impl Hidden {
    fn of(st: &State) -> Hidden {
        let known: f64 = st.rows.iter().filter_map(|r| r.disk).sum();
        Hidden { busy: (st.now.busiest_disk() - known).max(0.0), bytes: st.now.disks.iter().map(|d| d[1] + d[2]).sum() }
    }

    /// Nhiều nhất là chừng này: số byte của nó có thể gồm cả thứ không đi qua ổ đĩa.
    fn guess(&self, r: &Row) -> f64 {
        if self.bytes <= 0.0 { 0.0 } else { self.busy * ((r.read + r.write) as f64 / self.bytes).min(1.0) }
    }
}

impl Strain {
    fn end(&mut self, kind: &str, st: &mut State) {
        if self.saved != 0 {
            st.slow.push(self.episode(kind, false));
        }
        *self = Strain::default();
    }

    /// Cộng phần của từng nhóm chương trình vào đợt này.
    fn blame(&mut self, kind: &str, rows: &[Row], hidden: &Hidden) {
        self.ticks += 1.0;
        let mut names: Option<HashMap<Id, &Row>> = None;
        for r in rows {
            let v = match kind {
                "mem" => r.mem as f64,
                "disk" => r.disk.unwrap_or_else(|| hidden.guess(r)),
                _ => r.cpu,
            };
            if v <= 0.0 {
                continue;
            }
            let c = self.sums.entry(r.root).or_insert_with(|| {
                let face = names.get_or_insert_with(|| faces(rows))[&r.root];
                Culprit { name: called(face).to_string(), path: face.path.to_string(), value: 0.0 }
            });
            c.value += v;
        }
    }

    fn episode(&self, kind: &str, live: bool) -> Episode {
        // Một chương trình đóng rồi mở lại là hai nhóm, nhưng người dùng chỉ thấy một cái tên.
        let mut same: HashMap<(&str, &str), f64> = HashMap::new();
        for c in self.sums.values() {
            *same.entry((&c.name, &c.path)).or_default() += c.value / self.ticks;
        }
        let mut top: Vec<Culprit> = same.into_iter().map(|((n, p), v)| Culprit { name: n.into(), path: p.into(), value: round1(v) }).collect();
        top.sort_by(|a, b| b.value.total_cmp(&a.value).then_with(|| a.name.cmp(&b.name)));
        let least = top.first().map_or(0.0, |c| c.value * TOO_LOW);
        top.retain(|c| c.value > 0.0 && c.value >= least);
        top.truncate(SHOWN);
        Episode { kind: kind.into(), start: self.since, end: self.last, peak: round1(self.peak), live, top }
    }
}

/// Chọn tiến trình đại diện cho từng nhóm: ứng dụng có cửa sổ, nhưng chỉ khi cùng người ký với chương trình đứng đầu, để thứ
/// lạ không mượn được tên của ứng dụng khác.
pub fn faces(rows: &[Row]) -> HashMap<Id, &Row> {
    let mut heads: HashMap<Id, &Row> = HashMap::with_capacity(128);
    for r in rows {
        let h = heads.entry(r.root).or_insert(r);
        if h.id != r.root && (r.id == r.root || r.id.start < h.id.start) {
            *h = r;
        }
    }
    let mut short: HashMap<Id, &Row> = HashMap::new();
    for r in rows {
        let h = heads[&r.root];
        if !h.window.is_empty() || h.signer.is_empty() || r.signer != h.signer {
            continue;
        }
        let old = short.get(&r.root);
        let better = if !r.window.is_empty() {
            old.is_none_or(|o| o.window.is_empty())
        } else {
            old.is_none() && !r.title.is_empty() && h.title.strip_prefix(&*r.title).is_some_and(|rest| rest.starts_with(' '))
        };
        if better {
            short.insert(r.root, r);
        }
    }
    heads.extend(short);
    heads
}

/// Tên hiện cho người dùng. Tên do file tự khai chỉ có mặt trong title khi chữ ký hợp lệ.
pub fn called(r: &Row) -> &Str {
    if r.title.is_empty() { &r.name } else { &r.title }
}
