//! Số liệu CPU, RAM, ổ đĩa, mạng và card đồ họa.

use super::ffi::*;
use super::reg::Key;
use super::sys::*;
use crate::model::{CoreTime, Disk, Fail, Hardware, Net, Sample};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Phần không đổi khi máy đang chạy.
pub fn hardware() -> Hardware {
    let mut hw = Hardware::default();
    if let Some(k) = Key::open(HKLM, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") {
        hw.cpu = k.text("ProcessorNameString").split_whitespace().collect::<Vec<_>>().join(" ").into();
        hw.mhz = k.number("~MHz");
    }
    const ENTRY: usize = 32; // SYSTEM_LOGICAL_PROCESSOR_INFORMATION bản 64 bit
    let mut buf = Blob::new(64 << 10);
    let mut n = buf.len() as u32;
    if unsafe { GetLogicalProcessorInformation(buf.ptr(), &mut n) } != 0 {
        // Loại 0 là RelationProcessorCore.
        hw.cores = buf.bytes()[..n as usize].chunks_exact(ENTRY).filter(|e| u32at(e, 8) == 0).count();
    }
    hw
}

/// Điền số liệu chung của máy.
pub fn totals(out: &mut Sample, cores: &mut Blob) -> Result<(), Fail> {
    let [mut idle, mut kernel, mut user] = [FileTime::default(); 3];
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return Err(os_fail("GetSystemTimes"));
    }
    out.cpu_idle = idle.get() as i64;
    out.cpu_total = (kernel.get() + user.get()) as i64; // thời gian "kernel" đã gồm cả lúc rảnh

    let mut ms = MemoryStatus { length: size_of::<MemoryStatus>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut ms) } == 0 {
        return Err(os_fail("GlobalMemoryStatusEx"));
    }
    (out.mem_total, out.mem_used) = (ms.total_phys, ms.total_phys - ms.avail_phys);

    let mut p = PerfInfo { size: size_of::<PerfInfo>() as u32, ..Default::default() };
    if unsafe { K32GetPerformanceInfo(&mut p, p.size) } != 0 {
        let bytes = |pages: usize| (pages * p.page) as u64;
        (out.commit, out.commit_limit, out.cached) = (bytes(p.commit), bytes(p.commit_limit), bytes(p.cache));
        (out.paged, out.non_paged) = (bytes(p.paged), bytes(p.non_paged));
        (out.handles, out.threads) = (p.handles, p.threads);
    }
    out.uptime = unsafe { GetTickCount64() } as i64 / 1000;

    // SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: rảnh, nhân, người dùng, rồi các trường khác.
    const CLASS_CORES: u32 = 8;
    const ENTRY: usize = 48;
    let mut n = 0;
    out.cores.clear();
    if unsafe { NtQuerySystemInformation(CLASS_CORES, cores.ptr().cast(), cores.len() as u32, &mut n) } == 0 {
        let used = cores.len().min(n as usize);
        out.cores.extend(
            cores.bytes()[..used]
                .chunks_exact(ENTRY)
                .map(|b| CoreTime { idle: u64at(b, 0) as i64, total: (u64at(b, 8) + u64at(b, 16)) as i64 }),
        );
    }
    out.hw.threads = out.cores.len();
    Ok(())
}

// ---- Ổ đĩa ----

pub struct OpenDisk {
    pub h: Handle,
    pub info: Disk,
}

pub fn control(h: &Handle, code: u32, input: &[u8], out: &mut [u8]) -> usize {
    let mut n = 0;
    let ok = unsafe { DeviceIoControl(h.0, code, input.as_ptr(), input.len() as u32, out.as_mut_ptr(), out.len() as u32, &mut n, 0) };
    if ok == 0 { 0 } else { n as usize }
}

pub fn find_disks() -> Vec<OpenDisk> {
    const GET_NUMBER: u32 = 0x2D1080;
    const GET_GEOMETRY: u32 = 0x700A0;
    const GET_PROPERTY: u32 = 0x2D1400;
    // Quyền truy cập 0: chỉ hỏi thông số, không đọc được dữ liệu và không cần quyền quản trị.
    let device = |name: String| open_file(&format!(r"\\.\{name}"), 0, 0);
    let mut letters: HashMap<u32, Vec<String>> = HashMap::new();
    let mut buf = vec![0u8; 1024];
    for name in drive_letters() {
        // STORAGE_DEVICE_NUMBER: loại thiết bị, số ổ, số phân vùng. Loại 7 là ổ đĩa.
        if let Some(h) = device(name.clone())
            && control(&h, GET_NUMBER, &[], &mut buf) >= 12
            && u32at(&buf, 0) == 7
        {
            letters.entry(u32at(&buf, 4)).or_default().push(name);
        }
    }
    let mut out = vec![];
    for n in 0..32 {
        let Some(h) = device(format!("PhysicalDrive{n}")) else { continue };
        let mut name = n.to_string(); // giao diện tự thêm chữ "Ổ"
        if let Some(l) = letters.get(&n) {
            name += &format!(" ({})", l.join(" "));
        }
        let mut info = Disk { name: name.into(), ..Default::default() };
        if control(&h, GET_GEOMETRY, &[], &mut buf) >= 32 {
            info.size = u64at(&buf, 24);
        }
        buf.fill(0);
        let got = control(&h, GET_PROPERTY, &[0; 12], &mut buf);
        if got >= 28 {
            info.model = format!("{} {}", ascii_at(&buf[..got], 12), ascii_at(&buf[..got], 16)).trim().into();
        }
        out.push(OpenDisk { h, info });
    }
    out
}

/// Đọc chuỗi mà vị trí của nó được ghi tại byte thứ field.
fn ascii_at(b: &[u8], field: usize) -> String {
    let at = u32at(b, field) as usize;
    let s = if at == 0 { &[] } else { b.get(at..).unwrap_or(&[]) };
    let end = s.iter().position(|c| *c == 0).unwrap_or(0);
    String::from_utf8_lossy(&s[..end]).trim().into()
}

/// Giữ sẵn handle của các ổ. Việc dò ổ chạy ở luồng nền vì ổ ngoài có thể đang ngủ.
#[derive(Default)]
pub struct Disks(Mutex<Vec<OpenDisk>>);

impl Disks {
    pub fn watch(self: Arc<Self>) {
        loop {
            let found = find_disks();
            let old = std::mem::replace(&mut *self.0.lock().unwrap(), found);
            drop(old);
            std::thread::sleep(Duration::from_secs(60));
        }
    }

    pub fn read(&self, out: &mut Vec<Disk>) {
        const PERFORMANCE: u32 = 0x70020;
        out.clear();
        for o in &*self.0.lock().unwrap() {
            let mut p = DiskPerf::default();
            let bytes = unsafe { std::slice::from_raw_parts_mut((&raw mut p).cast::<u8>(), size_of::<DiskPerf>()) };
            if control(&o.h, PERFORMANCE, &[], bytes) != 0 {
                out.push(Disk { read: p.read as u64, write: p.written as u64, idle: p.idle, clock: p.clock, ..o.info.clone() });
            }
        }
    }
}

// ---- Mạng ----

// Vị trí các trường trong MIB_IF_ROW2 bản 64 bit.
const IF_ROW: usize = 1352;
const IF_ALIAS: usize = 28;
const IF_DESC: usize = 542;
const IF_TYPE: usize = 1128;
const IF_FLAGS: usize = 1152;
const IF_STATUS: usize = 1156;
const IF_SPEED: usize = 1200;
const IF_RECV: usize = 1208;
const IF_SENT: usize = 1280;
const IF_NAME_BYTES: usize = 514;

pub fn read_nets(out: &mut Vec<Net>) {
    out.clear();
    let mut table = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table) != 0 || table.is_null() {
            return;
        }
        let n = *(table as *const u32) as usize;
        parse_nets(std::slice::from_raw_parts((table as *const u8).add(8), n * IF_ROW), out);
        FreeMibTable(table);
    }
}

/// Chỉ lấy card mạng thật đang có kết nối, bỏ các lớp ảo của Windows.
fn parse_nets(b: &[u8], out: &mut Vec<Net>) {
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    const UP: u32 = 1;
    const WIFI: u32 = 71;
    let name = |r: &[u8], at| text_z(&r[at..at + IF_NAME_BYTES]).into();
    out.extend(b.chunks_exact(IF_ROW).filter(|r| r[IF_FLAGS] & (HARDWARE | FILTER) == HARDWARE && u32at(r, IF_STATUS) == UP).map(|r| Net {
        name: name(r, IF_ALIAS),
        model: name(r, IF_DESC),
        wifi: u32at(r, IF_TYPE) == WIFI,
        speed: u64at(r, IF_SPEED),
        recv: u64at(r, IF_RECV),
        sent: u64at(r, IF_SENT),
    }));
}

// ---- Card đồ họa ----

/// Phần trăm card đồ họa của từng tiến trình. Bộ đếm của Windows trả lời chậm nên hỏi ở luồng nền.
#[derive(Default)]
pub struct Gpu(Mutex<HashMap<u32, f64>>);

impl Gpu {
    pub fn of(&self, pid: u32) -> f64 {
        *self.0.lock().unwrap().get(&pid).unwrap_or(&0.0)
    }

    pub fn watch(self: Arc<Self>) {
        let (mut query, mut counter) = (0, 0);
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0
                || PdhAddEnglishCounterW(query, wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(), 0, &mut counter) != 0
            {
                return; // máy không có card đồ họa hỗ trợ bộ đếm này
            }
        }
        let mut buf = Blob::new(0);
        loop {
            if let Some(uses) = read_counter(query, counter, &mut buf) {
                *self.0.lock().unwrap() = gpu_loads(uses);
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    }
}

fn read_counter(query: H, counter: H, buf: &mut Blob) -> Option<Vec<(String, f64)>> {
    const DOUBLE_NO_CAP: u32 = 0x200 | 0x8000;
    const MORE_DATA: u32 = 0x8000_07D2;
    let (mut size, mut count) = (0, 0);
    unsafe {
        if PdhCollectQueryData(query) != 0
            || PdhGetFormattedCounterArrayW(counter, DOUBLE_NO_CAP, &mut size, &mut count, std::ptr::null_mut()) != MORE_DATA
        {
            return None;
        }
        if size as usize > buf.len() {
            *buf = Blob::new((size + size / 4) as usize);
        }
        size = buf.len() as u32;
        if PdhGetFormattedCounterArrayW(counter, DOUBLE_NO_CAP, &mut size, &mut count, buf.ptr()) != 0 {
            return None;
        }
        let n = (count as usize).min(buf.len() / size_of::<CounterItem>());
        let items = std::slice::from_raw_parts(buf.ptr() as *const CounterItem, n);
        Some(items.iter().filter(|i| i.status <= 1 && i.value > 0.0).map(|i| (buf.text(i.name as u64), i.value)).collect())
    }
}

/// Cộng theo từng loại việc (3D, tính toán, video...) rồi lấy loại cao nhất, giống Task Manager. Tên có dạng
/// "pid_1234_luid_0x..._phys_0_eng_3_engtype_3D".
fn gpu_loads(uses: Vec<(String, f64)>) -> HashMap<u32, f64> {
    let mut sums: HashMap<(u32, &str), f64> = HashMap::new();
    for (name, v) in &uses {
        if let Some((pid, rest)) = name.strip_prefix("pid_").and_then(|r| r.split_once('_'))
            && let Ok(pid) = pid.parse()
        {
            *sums.entry((pid, rest.split_once("engtype_").map_or("", |(_, k)| k))).or_default() += v;
        }
    }
    let mut out = HashMap::new();
    for ((pid, _), v) in sums {
        let most: &mut f64 = out.entry(pid).or_default();
        *most = most.max(v.min(100.0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_cards() {
        let card = |name: &str, flags: u8, status: u32| {
            let mut b = vec![0u8; IF_ROW];
            let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
            let u = |s: String| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
            put(IF_ALIAS, &u(name.into()));
            put(IF_DESC, &u(format!("Card {name}")));
            put(IF_TYPE, &71u32.to_le_bytes());
            put(IF_FLAGS, &[flags]);
            put(IF_STATUS, &status.to_le_bytes());
            put(IF_SPEED, &1000u64.to_le_bytes());
            put(IF_RECV, &7u64.to_le_bytes());
            put(IF_SENT, &8u64.to_le_bytes());
            b
        };
        let buf = [card("Wi-Fi", 1, 1), card("Rút dây", 1, 2), card("Lớp lọc", 3, 1), card("Ảo", 0, 1), vec![0; 40]].concat();
        let mut got = vec![];
        parse_nets(&buf, &mut got);
        assert_eq!(got.len(), 1);
        let n = &got[0];
        assert_eq!((&*n.name, &*n.model, n.wifi, n.speed, n.recv, n.sent), ("Wi-Fi", "Card Wi-Fi", true, 1000, 7, 8));
    }

    #[test]
    fn gpu_takes_busiest_engine() {
        let uses = [
            ("pid_10_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 30.0),
            ("pid_10_luid_0x0_0x1_phys_0_eng_1_engtype_3D", 20.0),
            ("pid_10_luid_0x0_0x1_phys_0_eng_2_engtype_VideoDecode", 40.0),
            ("pid_11_luid_0x0_0x1_phys_0_eng_0_engtype_Compute_0", 170.0),
            ("la_lung", 5.0),
            ("pid_x_engtype_3D", 5.0),
        ];
        let got = gpu_loads(uses.map(|(n, v)| (n.to_string(), v)).into());
        assert_eq!(got, HashMap::from([(10, 50.0), (11, 100.0)]));
    }
}
