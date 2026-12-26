//! Giữ lịch sử và tính số liệu. Phần này không gọi hệ điều hành, nhờ vậy test được trên mọi máy.

pub mod autorun;
mod behavior;
pub mod checkup;
mod family;
pub mod game;
pub mod health;
pub mod places;
pub mod rules;
pub mod signs;
pub mod slow;
pub mod text;
pub mod wear;

#[cfg(test)]
mod tests;

use crate::model::*;
use behavior::{Habit, Load};
use std::collections::HashMap;
use std::sync::Arc;
use text::clean_str;

/// Độ dài trung bình trượt. Đủ dài để danh sách không nhảy thứ tự liên tục, đủ ngắn để thấy ngay một chương trình vừa
/// ngốn CPU.
const SMOOTH: f64 = 5000.0;

/// Mili giây từ 1601 (gốc thời gian của Windows) tới 1970 (gốc thời gian Unix).
const EPOCH_GAP: i64 = 11_644_473_600_000;

pub const HISTORY: usize = 90;

#[derive(Default)]
struct Track {
    cpu_time: Ticks,
    cpu: f64,
    read: u64,
    written: u64,
    rd: f64,
    wr: f64,
    disk: Option<(u64, f64)>, // số của lần chụp trước, và phần trăm
    sent: u64,                // tổng byte qua mạng ở lần chụp trước
    net: f64,                 // byte mỗi giây
    relay: i64,
    flow: Option<Flow>,
    mirror: i64, // thời gian gửi ra gần bằng nhận vào
    name: Str,
    path: Str,
    seen: u64,
    busy: i64, // thời gian bận đã cộng dồn
    gpu: f64,
    exempt: bool, // của Windows, hoặc người dùng đang thấy nó trên màn hình
    risk: Option<Arc<Risk>>,
    family: Option<family::Family>,
    usage: Usage,
}

/// Hai chiều mạng của một tiến trình, chỉ có khi người dùng bật việc tách.
#[derive(Clone, Copy)]
struct Flow {
    last: (u64, u64),
    up: f64, // byte mỗi giây
    down: f64,
}

/// Bộ đếm của lần chụp trước.
#[derive(Default)]
struct Counters {
    cores: Vec<CoreTime>,
    disks: Vec<Disk>,
    nets: Vec<Net>,
}

/// Biến các lần chụp liên tiếp thành phần trăm CPU. Chỉ gọi từ một luồng.
pub struct Engine {
    turn: u64,
    at: i64,
    idle: Ticks,
    total: Ticks,
    cpu: f64,
    last: Counters,
    hist: Vec<Arc<Point>>,
    procs: HashMap<Id, Track>,
    index: HashMap<u32, usize>, // PID -> vị trí trong lần chụp đang xét
    habits: HashMap<Str, Habit>,
    watching: bool, // công cụ theo dõi như Task Manager đang mở
    trusted: Box<dyn Fn(&str) -> bool + Send>,
    strains: [slow::Strain; 3],
}

impl Engine {
    pub fn new(trusted: impl Fn(&str) -> bool + Send + 'static) -> Self {
        Engine {
            turn: 0,
            at: 0,
            idle: 0,
            total: 0,
            cpu: 0.0,
            last: Counters::default(),
            hist: Vec::new(),
            procs: HashMap::new(),
            index: HashMap::new(),
            habits: HashMap::new(),
            watching: false,
            trusted: Box::new(trusted),
            strains: Default::default(),
        }
    }

    /// Nhận một lần chụp và trả về trạng thái mới.
    pub fn feed(&mut self, s: &Sample) -> State {
        let first = self.turn == 0;
        self.turn += 1;

        // Chia cho tổng thời gian CPU của máy thay vì đồng hồ treo tường: máy ngủ rồi thức dậy thì đồng hồ nhảy vài giờ còn
        // thời gian CPU thì không.
        let (total, idle, dt) = (s.cpu_total - self.total, s.cpu_idle - self.idle, s.at - self.at);
        let mut weight = 1.0 - (-(dt as f64) / SMOOTH).exp();
        if weight <= 0.0 || self.turn == 2 {
            weight = 1.0; // lần đo đầu tiên không có gì để trung bình cùng
        }
        let valid = !first && total > 0;
        let seconds = dt as f64 / 1000.0;
        let cpu_now = percent(total - idle, total);
        if valid {
            self.cpu += weight * (cpu_now - self.cpu);
        }
        let mut st = State { ready: valid || (!first && self.turn > 2), cpu: round1(self.cpu), ..Default::default() };
        st.rows.reserve(s.procs.len());
        self.machine(s, &mut st, valid, cpu_now, seconds);
        let disk_busy = st.now.busiest_disk();

        self.before(s);
        let mut loads: HashMap<Str, Load> = HashMap::new();
        self.index.clear();
        self.index.extend(s.procs.iter().enumerate().map(|(i, p)| (p.id.pid, i)));

        for p in &s.procs {
            let mut spent = p.cpu_time;
            let t = self.procs.entry(p.id).or_insert_with(|| Track {
                name: clean_str(&p.name),
                path: clean_str(&p.path),
                read: p.read,
                written: p.written,
                sent: p.net,
                // Tiến trình sinh ra giữa hai lần chụp: toàn bộ CPU của nó thuộc khoảng này.
                cpu: if valid { percent(p.cpu_time, total) } else { 0.0 },
                ..Default::default()
            });
            if t.seen > 0 {
                spent -= t.cpu_time;
                if valid {
                    t.cpu += weight * (percent(spent, total) - t.cpu);
                    t.rd += weight * (rate(p.read, t.read, seconds) - t.rd);
                    t.wr += weight * (rate(p.written, t.written, seconds) - t.wr);
                    t.net += weight * (rate(p.net, t.sent, seconds) - t.net);
                }
            }
            (t.cpu_time, t.read, t.written, t.sent) = (p.cpu_time, p.read, p.written, p.net);
            // Vừa bật thì lần này chỉ là mốc, chưa tính được tốc độ.
            t.flow = p.flow.map(|now| match t.flow {
                Some(f) if valid => Flow {
                    last: now,
                    up: f.up + weight * (rate(now.0, f.last.0, seconds) - f.up),
                    down: f.down + weight * (rate(now.1, f.last.1, seconds) - f.down),
                },
                Some(f) => Flow { last: now, ..f },
                None => Flow { last: now, up: 0.0, down: 0.0 },
            });
            t.disk = p.disk.map(|now| match t.disk {
                Some((last, v)) if valid => (now, v + weight * (disk_share(now, last, seconds).min(disk_busy) - v)),
                Some((_, v)) => (now, v),
                None => (now, 0.0),
            });
            (t.seen, t.gpu) = (self.turn, p.gpu);
            t.exempt = p.locked || signs::genuine(p.system, p.file.as_deref()) || behavior::shown(p, &s.procs, &self.index);
            if valid {
                if !t.path.is_empty() {
                    let l = loads.entry(t.path.clone()).or_default();
                    *l = Load { cpu: l.cpu + percent(spent, total), gpu: l.gpu + p.gpu };
                }
                t.busy = behavior::worn(t.busy, Load { cpu: t.cpu, gpu: t.gpu }.heavy(), dt, 2 * behavior::BUSY_FOR);
                t.relay = behavior::worn(t.relay, t.net >= behavior::RELAY_RATE, dt, 2 * behavior::RELAY_FOR);
                let passing = t.flow.is_some_and(|f| behavior::mirrored(f.up, f.down));
                t.mirror = behavior::worn(t.mirror, passing, dt, 2 * behavior::RELAY_FOR);
            }
            t.risk = behavior::risk(p, t, &self.habits, &self.trusted);
            if valid {
                checkup::add(&mut t.usage, dt, percent(spent, total), t.gpu, t.disk.map_or(0.0, |d| d.1), t.net);
            }
            st.usage.push(t.usage);

            let f = p.file.as_deref();
            st.rows.push(Row {
                id: p.id,
                // PID cha có thể đã được cấp cho chương trình khác. Cha thật luôn sinh trước con.
                parent: self.index.get(&p.parent).map(|i| s.procs[*i].id).filter(|up| *up != p.id && up.start <= p.id.start),
                name: t.name.clone(),
                path: t.path.clone(),
                system: p.system,
                locked: p.locked,
                cpu: round1(t.cpu),
                gpu: round1(p.gpu),
                mem: p.mem,
                working: p.working,
                commit: p.commit,
                read: t.rd as u64,
                write: t.wr as u64,
                disk: t.disk.map(|d| round1(d.1)),
                net: t.net as u64,
                flow: t.flow.map(|f| (f.up as u64, f.down as u64)),
                cpu_time: p.cpu_time / SECOND,
                threads: p.threads,
                handles: p.handles,
                suspended: p.suspended,
                hung: p.hung,
                user: clean_str(&p.user),
                arch: p.arch,
                elevated: p.elevated,
                window: clean_str(&p.window),
                services: clean_str(&p.services),
                title: f.filter(|f| f.valid()).map(|f| clean_str(&f.title)).unwrap_or_default(),
                signer: f.map(|f| clean_str(&f.sig.signer)).unwrap_or_default(),
                microsoft: f.is_some_and(|f| f.sig.microsoft),
                sig: f.map(|f| f.sig.state),
                cat: rules::of_proc(p),
                started: if p.id.start > 0 { (p.id.start / 10_000) as i64 - EPOCH_GAP } else { 0 },
                risk: t.risk.clone(),
                ..Default::default()
            });
        }

        self.families(s, &mut st.rows);
        family::vm_users(&mut st.rows);
        if valid {
            self.slow(s.at, &mut st);
            self.after(s.at, &loads);
        }
        let turn = self.turn;
        self.procs.retain(|_, t| t.seen == turn);
        (self.at, self.idle, self.total) = (s.at, s.cpu_idle, s.cpu_total);
        st
    }

    fn machine(&mut self, s: &Sample, st: &mut State, valid: bool, cpu: f64, seconds: f64) {
        st.machine = Machine {
            hw: s.hw.clone(),
            uptime: s.uptime,
            procs: s.procs.len(),
            threads: s.threads,
            handles: s.handles,
            mem_used: s.mem_used,
            mem_total: s.mem_total,
            commit: s.commit,
            commit_limit: s.commit_limit,
            cached: s.cached,
            paged: s.paged,
            non_paged: s.non_paged,
            disks: s.disks.iter().map(|d| DiskInfo { name: d.name.clone(), model: clean_str(&d.model), size: d.size }).collect(),
            nets: s.nets.iter().map(|n| NetInfo { name: clean_str(&n.name), model: clean_str(&n.model), wifi: n.wifi, speed: n.speed }).collect(),
        };
        let last = &self.last;
        let same = last.cores.len() == s.cores.len()
            && last.disks.iter().map(|d| &d.name).eq(s.disks.iter().map(|d| &d.name))
            && last.nets.iter().map(|n| &n.name).eq(s.nets.iter().map(|n| &n.name));

        if valid {
            let mut p = Point { at: s.at, cpu: round1(cpu), ..Default::default() };
            if s.mem_total > 0 {
                p.mem = round1(100.0 * s.mem_used as f64 / s.mem_total as f64);
            }
            if same {
                p.cores = s
                    .cores
                    .iter()
                    .zip(&last.cores)
                    .map(|(c, o)| {
                        let total = c.total - o.total;
                        round1(percent(total - (c.idle - o.idle), total)) as f32
                    })
                    .collect();
                p.disks = s
                    .disks
                    .iter()
                    .zip(&last.disks)
                    .map(|(d, o)| {
                        let clock = d.clock - o.clock;
                        let busy = if clock > 0 { round1((100.0 - 100.0 * (d.idle - o.idle) as f64 / clock as f64).clamp(0.0, 100.0)) } else { 0.0 };
                        [busy, rate(d.read, o.read, seconds).round(), rate(d.write, o.write, seconds).round()]
                    })
                    .collect();
                p.nets = s.nets.iter().zip(&last.nets).map(|(n, o)| [rate(n.recv, o.recv, seconds).round(), rate(n.sent, o.sent, seconds).round()]).collect();
            }
            st.now = Arc::new(p);
            if same {
                if self.hist.len() >= HISTORY {
                    self.hist.remove(0);
                }
                self.hist.push(st.now.clone());
            } else {
                self.hist.clear(); // vừa cắm hay rút thiết bị: đường cũ không còn thuộc về thiết bị ở cùng vị trí
            }
        }
        st.history = self.hist.clone();
        self.last = Counters { cores: s.cores.clone(), disks: s.disks.clone(), nets: s.nets.clone() };
    }
}

/// Chặn trong 0..100 vì hai bộ đếm của Windows không được đọc cùng một khoảnh khắc.
fn percent(part: Ticks, whole: Ticks) -> f64 {
    if part <= 0 || whole <= 0 { 0.0 } else { (100.0 * part as f64 / whole as f64).min(100.0) }
}

pub fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Phần trăm thời gian ổ đĩa làm việc cho một tiến trình. Windows giữ số này để tính pin và không ghi trong tài liệu. Đo trên hai
/// ổ NVMe với khối từ 4 KB tới 1 MB thì nó đi theo thời gian ổ làm việc, từ 1,2 tới 2 đơn vị mỗi micro giây, còn so với số byte
/// thì lệch tới 35 lần. Lấy mức cao nhất làm chuẩn để thà báo thấp hơn thật.
fn disk_share(now: u64, before: u64, seconds: f64) -> f64 {
    const PER_SECOND: f64 = 2e6;
    100.0 * rate(now, before, seconds) / PER_SECOND
}

/// Số byte mỗi giây giữa hai lần đọc bộ đếm.
fn rate(now: u64, before: u64, seconds: f64) -> f64 {
    if now <= before || seconds <= 0.0 { 0.0 } else { (now - before) as f64 / seconds }
}
