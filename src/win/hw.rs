//! Tình trạng ổ đĩa, pin, RAM, card đồ họa và lỗi phần cứng. Chỉ đọc, và chỉ dùng những gì tài khoản thường được xem.

use super::com::{Com, MULTI_THREADED, wmi};
use super::ffi::*;
use super::perf::{control, find_disks};
use super::reg::Key;
use super::sys::*;
use super::xml::Node;
use crate::model::{Health, Part};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Phần ít đổi mà đọc lâu: nhật ký lỗi và đánh giá của Windows về ổ đĩa.
#[derive(Default)]
struct Slow {
    faults: Option<Vec<Part>>, // None khi không đọc được nhật ký
    states: HashMap<String, DriveState>,
}

#[derive(Default, Clone, Copy)]
struct DriveState {
    media: &'static str,
    state: &'static str,
}

static SLOW: Mutex<Option<(Instant, Slow)>> = Mutex::new(None);

pub fn health() -> Health {
    let mut keep = SLOW.lock().unwrap();
    if keep.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(300)) {
        *keep = Some((Instant::now(), Slow { faults: read_faults(), states: drive_states() }));
    }
    let slow = &keep.as_ref().unwrap().1;
    let mut parts = drives_health(&slow.states);
    parts.extend(batteries());
    parts.extend(memory_sticks());
    parts.extend(graphics());
    parts.extend(slow.faults.iter().flatten().cloned());
    Health { parts, blind: if slow.faults.is_none() { vec!["events"] } else { vec![] } }
}

// ---- Ổ đĩa ----

const QUERY_PROPERTY: u32 = 0x2D1400; // IOCTL_STORAGE_QUERY_PROPERTY

fn drives_health(states: &HashMap<String, DriveState>) -> Vec<Part> {
    let one = |d: super::perf::OpenDisk| {
        let number = d.info.name.split(' ').next().unwrap_or("");
        let s = states.get(number).copied().unwrap_or_default();
        let mut p = Part {
            kind: "disk",
            id: format!("disk{number}"),
            name: d.info.name.to_string(),
            model: d.info.model.to_string(),
            size: d.info.size,
            media: s.media,
            reported: s.state,
            ..Default::default()
        };
        match nvme_log(&d.h) {
            Some(log) => parse_nvme(&log, &mut p),
            None => p.temp = drive_temperature(&d.h),
        }
        p
    };
    find_disks().into_iter().map(one).collect()
}

/// Trang "SMART / Health" của ổ NVMe. None nếu ổ dùng chuẩn khác.
fn nvme_log(h: &Handle) -> Option<Vec<u8>> {
    const PROTOCOL_PROPERTY: u32 = 50;
    const NVME: u32 = 3;
    const LOG_PAGE: u32 = 2;
    const HEALTH: u32 = 2;
    const HEAD: usize = 8;
    const SPEC: usize = 40;
    const SIZE: usize = 512;
    let mut input = vec![0u8; HEAD + SPEC + SIZE];
    for (at, v) in [(0, PROTOCOL_PROPERTY), (8, NVME), (12, LOG_PAGE), (16, HEALTH), (24, SPEC as u32), (28, SIZE as u32)] {
        input[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    let mut out = vec![0; input.len()];
    (control(h, QUERY_PROPERTY, &input, &mut out) >= out.len()).then(|| out.split_off(HEAD + SPEC))
}

/// Đọc trang nhật ký 02h của chuẩn NVMe.
fn parse_nvme(b: &[u8], p: &mut Part) {
    const UNIT: u64 = 512_000;
    const MOST: u64 = i64::MAX as u64;
    if b.len() < 176 {
        return;
    }
    // Số 128 bit; phần cao luôn bằng 0 ở ổ thật.
    let number = |at| if u64at(b, at + 8) != 0 { MOST } else { u64at(b, at).min(MOST) };
    let data = |at| number(at).min(MOST / UNIT) * UNIT;
    let kelvin = u16at(b, 1);
    if kelvin > 0 {
        p.temp = kelvin as f64 - 273.0;
    }
    (p.bus, p.critical) = ("nvme", b[0]);
    (p.wear, p.spare, p.spare_min) = (Some(b[5] as i64), Some(b[3] as i64), b[4] as i64);
    (p.read, p.written) = (data(32), data(48));
    (p.hours, p.unsafe_offs, p.errors) = (number(128), number(144), number(160));
}

fn drive_temperature(h: &Handle) -> f64 {
    const TEMPERATURE_PROPERTY: u8 = 52;
    const OFF_COUNT: usize = 12;
    const OFF_TEMP: usize = 26;
    let mut input = [0u8; 12];
    input[0] = TEMPERATURE_PROPERTY;
    let mut out = [0u8; 256];
    if control(h, QUERY_PROPERTY, &input, &mut out) < OFF_TEMP + 2 || u16at(&out, OFF_COUNT) == 0 {
        return 0.0;
    }
    match u16at(&out, OFF_TEMP) as i16 {
        t @ 1..150 => t as f64,
        _ => 0.0,
    }
}

/// Đánh giá của chính Windows. Ổ SATA chỉ cho quản trị viên đọc số liệu chi tiết, nên với tài khoản thường đây là nguồn duy
/// nhất.
fn drive_states() -> HashMap<String, DriveState> {
    let _com = Com::start(MULTI_THREADED);
    let names = ["DeviceId", "HealthStatus", "MediaType"];
    let list = wmi(r"root\Microsoft\Windows\Storage", "SELECT * FROM MSFT_PhysicalDisk", &names).unwrap_or_default();
    let state = |r: &super::com::Record| DriveState {
        media: match r.number("MediaType") {
            Some(3) => "hdd",
            Some(4) => "ssd",
            _ => "",
        },
        state: match r.number("HealthStatus") {
            Some(0) => "good",
            Some(1) => "warn",
            Some(2) => "bad",
            _ => "",
        },
    };
    list.iter().map(|r| (r.text("DeviceId").to_string(), state(r))).collect()
}

// ---- Pin ----

fn batteries() -> Vec<Part> {
    const CLASS: Guid = Guid(0x72631e54, 0x78a4, 0x11d0, [0xbc, 0xf7, 0, 0xaa, 0, 0xb7, 0xb3, 0x2a]);
    let mut out: Vec<Part> = interfaces(&CLASS).iter().filter_map(|p| battery(&open_file(p, READ, 0)?)).collect();
    for (i, p) in out.iter_mut().enumerate() {
        p.id = format!("battery{i}");
    }
    out
}

fn interfaces(class: &Guid) -> Vec<String> {
    let mut n = 0;
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut n, class, std::ptr::null(), 0) != 0 || n < 2 {
            return vec![];
        }
        let mut buf = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(class, std::ptr::null(), buf.as_mut_ptr(), n, 0) != 0 {
            return vec![];
        }
        buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

fn battery(h: &Handle) -> Option<Part> {
    const QUERY_TAG: u32 = 0x294040;
    const QUERY_INFO: u32 = 0x294044;
    const QUERY_STATUS: u32 = 0x29404C;
    const INFO: u8 = 0;
    const NAME: u8 = 4;
    let mut tag = [0u8; 4];
    if control(h, QUERY_TAG, &[0; 4], &mut tag) != 4 || tag == [0; 4] {
        return None; // khe pin trống
    }
    let ask = |level: u8| {
        let input = [&tag[..], &[level, 0, 0, 0, 0, 0, 0, 0]].concat();
        let mut out = vec![0; 512];
        let n = control(h, QUERY_INFO, &input, &mut out);
        out.truncate(n);
        out
    };
    let mut status = [0u8; 16];
    let n = control(h, QUERY_STATUS, &[&tag[..], &[0; 16]].concat(), &mut status); // BATTERY_WAIT_STATUS, không chờ
    let mut p = parse_battery(&ask(INFO), &status[..n])?;
    p.name = text_z(&[&ask(NAME)[..], &[0, 0]].concat());
    Some(p)
}

/// Đọc BATTERY_INFORMATION và BATTERY_STATUS.
fn parse_battery(info: &[u8], status: &[u8]) -> Option<Part> {
    const SYSTEM: u32 = 0x8000_0000;
    const RELATIVE: u32 = 0x4000_0000;
    const PLUGGED: u32 = 1;
    const CHARGING: u32 = 4;
    let caps = u32at(info, 0);
    if info.len() < 36 || caps & SYSTEM == 0 {
        return None; // pin của chuột, tai nghe, bộ lưu điện
    }
    let mut p = Part { kind: "battery", cycles: u32at(info, 32), ..Default::default() };
    let full = u32at(info, 16);
    if caps & RELATIVE == 0 {
        // Có loại chỉ báo phần trăm, không báo dung lượng thật.
        (p.design, p.full) = (u32at(info, 12), full);
    }
    if status.len() >= 8 {
        let (state, left) = (u32at(status, 0), u32at(status, 4) as u64);
        if full > 0 && left <= full as u64 * 2 {
            p.charge = Some((100 * left / full as u64).min(100) as i64);
        }
        p.power = if state & CHARGING != 0 {
            "charging"
        } else if state & PLUGGED != 0 {
            "plugged"
        } else {
            "using"
        };
    }
    Some(p)
}

// ---- RAM ----

fn memory_sticks() -> Vec<Part> {
    const RAW_SMBIOS: u32 = 0x5253_4D42; // "RSMB"
    let n = unsafe { GetSystemFirmwareTable(RAW_SMBIOS, 0, std::ptr::null_mut(), 0) };
    if n == 0 || n > 1 << 20 {
        return vec![];
    }
    let mut buf = vec![0; n as usize];
    let got = unsafe { GetSystemFirmwareTable(RAW_SMBIOS, 0, buf.as_mut_ptr(), n) };
    if got == 0 || got > n { vec![] } else { parse_smbios(&buf) }
}

/// Lấy các thanh RAM (loại 17) từ bảng do nhà sản xuất mainboard ghi.
fn parse_smbios(raw: &[u8]) -> Vec<Part> {
    const MEMORY_DEVICE: u8 = 17;
    const END: u8 = 127;
    let mut out: Vec<Part> = vec![];
    let mut b = raw.get(8..).unwrap_or(&[]);
    while b.len() >= 4 {
        let (kind, size) = (b[0], b[1] as usize);
        if size < 4 || size > b.len() || kind == END {
            break;
        }
        // Sau phần cố định là các chuỗi, kết thúc bằng hai số 0 liền nhau.
        let mut texts = vec![];
        let mut rest = &b[size..];
        while rest.first().is_some_and(|c| *c != 0) {
            let Some(end) = rest.iter().position(|c| *c == 0) else { return out };
            texts.push(String::from_utf8_lossy(&rest[..end]).trim().to_string());
            rest = &rest[end + 1..];
        }
        let text = |at: usize| if at < size { texts.get((b[at] as usize).wrapping_sub(1)).cloned().unwrap_or_default() } else { String::new() };
        if kind == MEMORY_DEVICE && size >= 0x15 {
            let bytes = match u16at(b, 0x0C) as u64 {
                0x7FFF if size >= 0x20 => ((u32at(b, 0x1C) & 0x7FFF_FFFF) as u64) << 20,
                0xFFFF => 0, // không rõ
                n if n & 0x8000 != 0 => (n & 0x7FFF) << 10,
                n => n << 20,
            };
            if bytes > 0 {
                // Khe trống thì bỏ qua.
                let mut p = Part { kind: "ram", id: format!("ram{}", out.len()), size: bytes, slot: text(0x10), ..Default::default() };
                p.media = match b[0x12] {
                    24 => "DDR3",
                    26 => "DDR4",
                    27 => "LPDDR",
                    28 => "LPDDR2",
                    29 => "LPDDR3",
                    30 => "LPDDR4",
                    34 => "DDR5",
                    35 => "LPDDR5",
                    _ => "",
                };
                if size >= 0x1B {
                    (p.rated, p.maker, p.model) = (u16at(b, 0x15) as u32, text(0x17), text(0x1A));
                }
                if p.maker.starts_with("0x") {
                    p.maker.clear(); // có hãng chỉ ghi mã số, người dùng không đọc được
                }
                if size >= 0x22 {
                    p.speed = u16at(b, 0x20) as u32;
                }
                out.push(p);
            }
        }
        b = rest.get(if texts.is_empty() { 2 } else { 1 }..).unwrap_or(&[]);
    }
    out
}

// ---- Card đồ họa ----

struct Adapter(u32);

impl Drop for Adapter {
    fn drop(&mut self) {
        unsafe { D3DKMTCloseAdapter(&self.0) };
    }
}

impl Adapter {
    /// Hỏi driver của card đồ họa một loại thông tin.
    unsafe fn ask<T>(&self, kind: u32, mut out: T) -> Option<T> {
        let mut q = AdapterQuery { handle: self.0, kind, data: (&raw mut out).cast(), size: size_of::<T>() as u32 };
        (unsafe { D3DKMTQueryAdapterInfo(&mut q) } == 0).then_some(out)
    }
    /// Nhiệt độ và tốc độ quạt, bằng 0 khi driver không cho biết.
    fn performance(&self) -> (f64, u32) {
        const PERF_DATA: u32 = 62;
        let Some(p) = (unsafe { self.ask(PERF_DATA, AdapterPerf::default()) }) else { return (0.0, 0) };
        let t = p.temperature as f64 / 10.0;
        (if t < 150.0 { t } else { 0.0 }, p.fan)
    }
}

/// Các card đồ họa thật.
fn adapters() -> Vec<Adapter> {
    const ADAPTER_TYPE: u32 = 15;
    const SOFTWARE: u32 = 1 << 2;
    const PARAVIRTUAL: u32 = 1 << 6;
    let mut list = [AdapterInfo::default(); 32];
    let mut arg = AdapterList { count: list.len() as u32, list: list.as_mut_ptr() };
    if unsafe { D3DKMTEnumAdapters2(&mut arg) } != 0 {
        return vec![];
    }
    let all = list[..(arg.count as usize).min(list.len())].iter().map(|a| Adapter(a.handle));
    all.filter(|a| unsafe { a.ask(ADAPTER_TYPE, 0u32) }.is_some_and(|k| k & (SOFTWARE | PARAVIRTUAL) == 0)).collect()
}

/// Nhiệt độ của card đồ họa nóng nhất.
pub fn gpu_temperature() -> f64 {
    adapters().iter().map(|a| a.performance().0).fold(0.0, f64::max)
}

fn graphics() -> Vec<Part> {
    const SEGMENT_SIZE: u32 = 3;
    const REGISTRY_INFO: u32 = 8;
    let drivers = display_drivers();
    let mut out: Vec<Part> = vec![];
    for a in adapters() {
        let Some(names) = (unsafe { a.ask(REGISTRY_INFO, [[0u16; 260]; 4]) }) else { continue };
        let name = from_wide(&names[0]);
        // Một card có thể hiện nhiều lần, mỗi lần cho một loại việc.
        if name.is_empty() || out.iter().any(|p| p.name == name) {
            continue;
        }
        let mut p = drivers.get(&name).cloned().unwrap_or_default();
        (p.kind, p.id, p.name) = ("gpu", format!("gpu{}", out.len()), name);
        p.size = unsafe { a.ask(SEGMENT_SIZE, [0u64; 3]) }.map_or(0, |m| m[0]);
        (p.temp, p.fan) = a.performance();
        out.push(p);
    }
    out
}

/// Phiên bản, ngày và hãng của từng driver màn hình, theo tên card.
fn display_drivers() -> HashMap<String, Part> {
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let Some(root) = Key::open(HKLM, CLASS) else { return HashMap::new() };
    let one = |k: Key| {
        let part =
            Part { driver: k.text("DriverVersion"), maker: k.text("ProviderName"), driver_date: iso_date(&k.text("DriverDate")), ..Default::default() };
        (k.text("DriverDesc"), part)
    };
    root.keys().iter().filter_map(|n| Key::open(root.0, n)).map(one).filter(|(n, _)| !n.is_empty()).collect()
}

/// "3-21-2025" sang "2025-03-21".
fn iso_date(s: &str) -> String {
    let n: Vec<u32> = s.split('-').filter_map(|x| x.parse().ok()).collect();
    match n[..] {
        [m @ 1..=12, d @ 1..=31, y] => format!("{y:04}-{m:02}-{d:02}"),
        _ => String::new(),
    }
}

// ---- Lỗi phần cứng Windows đã ghi lại ----

/// Đếm lỗi trong 30 ngày. None khi không đọc được nhật ký.
fn read_faults() -> Option<Vec<Part>> {
    const RECENT: &str = "TimeCreated[timediff(@SystemTime) <= 2592000000]";
    [
        ("whea", "Provider[@Name='Microsoft-Windows-WHEA-Logger'] and (Level=1 or Level=2 or Level=3) and EventID!=46 and EventID!=47"),
        ("memory", "Provider[@Name='Microsoft-Windows-WHEA-Logger'] and (EventID=46 or EventID=47)"),
        ("storage", "Provider[@Name='disk'] and (EventID=7 or EventID=52)"),
        ("display", "Provider[@Name='Display'] and EventID=4101"),
    ]
    .into_iter()
    .map(|(id, filter)| {
        let (count, last) = count_events(&format!("*[System[{filter} and {RECENT}]]"))?;
        Some(Part { kind: "faults", id: id.into(), count, last, ..Default::default() })
    })
    .collect()
}

fn count_events(query: &str) -> Option<(i64, i64)> {
    const CHANNEL_NEWEST_FIRST: u32 = 1 | 0x200;
    const MOST: i64 = 1000;
    let (mut count, mut last) = (0, 0);
    unsafe {
        let q = EvtQuery(0, wide("System").as_ptr(), wide(query).as_ptr(), CHANNEL_NEWEST_FIRST);
        if q == 0 {
            return None;
        }
        while count < MOST {
            let mut list: [H; 32] = [0; 32];
            let mut n = 0;
            if EvtNext(q, list.len() as u32, list.as_mut_ptr(), 2000, 0, &mut n) == 0 || n == 0 {
                break;
            }
            for h in &list[..(n as usize).min(list.len())] {
                if count == 0 {
                    last = event_time(*h);
                }
                count += 1;
                EvtClose(*h);
            }
        }
        EvtClose(q);
    }
    Some((count, last))
}

fn event_time(h: H) -> i64 {
    const AS_XML: u32 = 1;
    let mut buf = Blob::new(64 << 10);
    let (mut used, mut props) = (0, 0);
    if unsafe { EvtRender(0, h, AS_XML, buf.len() as u32, buf.ptr(), &mut used, &mut props) } == 0 {
        return 0;
    }
    let doc = Node::parse(&text_z(buf.bytes()));
    doc.as_ref().and_then(|d| d.at("System/TimeCreated")).and_then(|t| parse_time(t.attr("SystemTime"))).unwrap_or(0)
}

/// Đọc "2026-01-02T03:04:05.1234567Z".
fn parse_time(s: &str) -> Option<i64> {
    let n = |from: usize, to: usize| s.get(from..to)?.parse::<u16>().ok();
    let ms = s.get(19..).and_then(|r| r.strip_prefix('.')).map_or(0, |f| format!("{:0<3.3}", f.trim_end_matches('Z')).parse().unwrap_or(0));
    utc_ms(n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?, ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvme() {
        let mut b = vec![0u8; 512];
        (b[0], b[3], b[4], b[5]) = (1, 8, 10, 104);
        b[1..3].copy_from_slice(&316u16.to_le_bytes());
        for (at, v) in [(32, 1000u64), (48, 2000), (128, 17212), (144, 143), (160, 5)] {
            b[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        let mut p = Part::default();
        parse_nvme(&b, &mut p);
        assert_eq!((p.critical, p.temp, p.wear, p.spare, p.spare_min), (1, 43.0, Some(104), Some(8), 10));
        assert_eq!((p.read, p.written, p.hours, p.unsafe_offs, p.errors), (512_000_000, 1_024_000_000, 17212, 143, 5));
        // Ổ trả về toàn 0xFF: số phải bị chặn lại, không được tràn thành số nhỏ.
        parse_nvme(&[0xFF; 512], &mut p);
        assert!(p.written > 1 << 60);
        let mut none = Part::default();
        parse_nvme(&b[..100], &mut none);
        assert_eq!(none.wear, None, "trang nhật ký bị cắt cụt mà vẫn có số");
    }

    #[test]
    fn battery_info() {
        let put = |b: &mut [u8], at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let (mut info, mut status) = (vec![0u8; 36], vec![0u8; 16]);
        for (at, v) in [(0, 0x8000_0000), (12, 50000), (16, 43000), (32, 212)] {
            put(&mut info, at, v);
        }
        put(&mut status, 0, 1 | 4);
        put(&mut status, 4, 21500);
        let p = parse_battery(&info, &status).unwrap();
        assert_eq!((p.design, p.full, p.cycles, p.charge, p.power), (50000, 43000, 212, Some(50), "charging"));
        put(&mut status, 4, u32::MAX); // BATTERY_UNKNOWN_CAPACITY
        assert_eq!(parse_battery(&info, &status).unwrap().charge, None, "không biết lượng pin mà vẫn hiện phần trăm");
        put(&mut info, 0, 0xC000_0000);
        let p = parse_battery(&info, &[]).unwrap();
        assert_eq!((p.design, p.full), (0, 0), "pin chỉ báo phần trăm thì không được coi là dung lượng thật");
        put(&mut info, 0, 0);
        assert!(parse_battery(&info, &status).is_none(), "pin của thiết bị ngoài không phải pin máy");
        assert!(parse_battery(&[], &[]).is_none());
    }

    #[test]
    fn smbios_memory() {
        let stick = |size: u16, extended: u32, slot: &str| {
            let mut b = vec![0u8; 0x22];
            (b[0], b[1], b[0x10], b[0x12], b[0x17], b[0x1A]) = (17, 0x22, 1, 26, 2, 3);
            b[0x0C..0x0E].copy_from_slice(&size.to_le_bytes());
            b[0x15..0x17].copy_from_slice(&3600u16.to_le_bytes());
            b[0x1C..0x20].copy_from_slice(&extended.to_le_bytes());
            b[0x20..].copy_from_slice(&3200u16.to_le_bytes());
            b.extend(format!("{slot}\0Hãng\0Mã 1  \0\0").bytes());
            b
        };
        let raw = [
            vec![0; 8],
            vec![1, 4, 0, 0, 0, 0], // một mục không có chuỗi
            stick(16384, 0, "A1"),
            stick(0, 0, "A2"), // khe trống
            stick(0x7FFF, 65536, "B1"),
            vec![127, 4, 0, 0, 0, 0],
        ]
        .concat();
        let got = parse_smbios(&raw);
        assert_eq!(got.len(), 2);
        let p = &got[0];
        assert_eq!((p.size, p.slot.as_str(), p.media, p.speed, p.rated), (16 << 30, "A1", "DDR4", 3200, 3600));
        assert_eq!((p.maker.as_str(), p.model.as_str()), ("Hãng", "Mã 1"));
        assert_eq!((got[1].size, got[1].slot.as_str()), (64 << 30, "B1"));
        for n in 0..raw.len() {
            parse_smbios(&raw[..n]); // bảng hỏng không được làm sập chương trình
        }
    }

    #[test]
    fn dates() {
        assert_eq!(iso_date("3-21-2025"), "2025-03-21");
        assert_eq!((iso_date("21-3-2025"), iso_date("")), (String::new(), String::new()));
        assert_eq!(parse_time("2026-12-26T03:04:05.6789123Z"), Some(1_798_254_245_678));
        assert_eq!(parse_time("2026-12-26T03:04:05Z"), Some(1_798_254_245_000));
        assert_eq!(parse_time("hôm qua"), None);
    }
}
