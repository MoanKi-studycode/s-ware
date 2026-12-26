//! Dòng lệnh, tài khoản, kết nối mạng của một tiến trình, và mở vị trí file.

use super::com::{APARTMENT, Com};
use super::ffi::*;
use super::procs::{QUERY, open_pid};
use super::sys::*;
use crate::model::{Conn, Fail};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

pub fn priority(h: &Handle) -> &'static str {
    match unsafe { GetPriorityClass(h.0) } {
        0x40 => "idle",
        0x4000 => "below",
        0x20 => "normal",
        0x8000 => "above",
        0x80 => "high",
        0x100 => "realtime",
        _ => "",
    }
}

/// Tài khoản, kiến trúc và quyền của tiến trình. Chỉ hỏi một lần lúc mới thấy tiến trình.
#[derive(Default)]
pub struct Identity {
    pub sid: String,
    pub arch: &'static str,
    pub elevated: bool,
}

pub fn identity(pid: u32) -> Identity {
    let mut out = Identity::default();
    let Some(h) = open_pid(pid, QUERY) else { return out };
    let (mut image, mut native) = (0, 0);
    if unsafe { IsWow64Process2(h.0, &mut image, &mut native) } != 0 {
        out.arch = match if image == 0 { native } else { image } {
            0x14c => "x86",
            0x8664 => "x64",
            0xAA64 => "arm64",
            0x1c4 => "arm",
            _ => "",
        };
    }
    if let Some(t) = token(h.0) {
        out.elevated = elevated(&t);
        out.sid = user_sid(&t);
    }
    out
}

fn token(process: H) -> Option<Handle> {
    const TOKEN_QUERY: u32 = 8;
    let mut t = 0;
    (unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut t) } != 0).then_some(Handle(t))
}

fn elevated(t: &Handle) -> bool {
    const TOKEN_ELEVATION: u32 = 20;
    let (mut on, mut n) = (0u32, 0);
    unsafe { GetTokenInformation(t.0, TOKEN_ELEVATION, (&raw mut on).cast(), 4, &mut n) != 0 && on != 0 }
}

/// S-ware đang chạy bằng quyền quản trị.
pub fn is_elevated() -> bool {
    token(unsafe { GetCurrentProcess() }).is_some_and(|t| elevated(&t))
}

fn user_sid(t: &Handle) -> String {
    const TOKEN_USER: u32 = 1;
    let mut buf = Blob::new(256);
    let mut n = 0;
    unsafe {
        if GetTokenInformation(t.0, TOKEN_USER, buf.ptr().cast(), buf.len() as u32, &mut n) == 0 {
            return String::new();
        }
        let mut s = std::ptr::null_mut();
        if ConvertSidToStringSidW(u64at(buf.bytes(), 0) as P, &mut s) == 0 {
            return String::new();
        }
        let out = from_ptr(s);
        LocalFree(s.cast());
        out
    }
}

/// Đổi mã tài khoản thành tên. Tài khoản của công ty có thể phải hỏi qua mạng nên chỉ gọi ở luồng nền.
pub fn account_name(sid: &str) -> Option<String> {
    let mut p = std::ptr::null_mut();
    let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
    let (mut n, mut m, mut kind) = (name.len() as u32, domain.len() as u32, 0);
    unsafe {
        if ConvertStringSidToSidW(wide(sid).as_ptr(), &mut p) == 0 {
            return None;
        }
        let ok = LookupAccountSidW(std::ptr::null(), p, name.as_mut_ptr(), &mut n, domain.as_mut_ptr(), &mut m, &mut kind);
        LocalFree(p);
        (ok != 0).then(|| from_wide(&name)).filter(|s| !s.is_empty())
    }
}

pub fn command_line(h: &Handle) -> String {
    const CLASS_COMMAND_LINE: u32 = 60;
    let mut buf = Blob::new(70 << 10);
    let mut n = 0;
    if unsafe { NtQueryInformationProcess(h.0, CLASS_COMMAND_LINE, buf.ptr().cast(), buf.len() as u32, &mut n) } != 0 || n < 16 {
        return String::new();
    }
    let b = buf.bytes();
    let at = (u64at(b, 8) as usize).wrapping_sub(b.as_ptr() as usize);
    let end = at.saturating_add(u16at(b, 0) as usize);
    let mut s = b.get(at..end).map_or(String::new(), decode);
    if let Some((cut, _)) = s.char_indices().nth(8 << 10) {
        s.truncate(cut);
        s.push('…');
    }
    s
}

// ---- Kết nối ----

/// Kết nối TCP rồi tới cổng UDP của một tiến trình.
pub fn connections(pid: u32) -> Vec<Conn> {
    let mut out = vec![];
    const TCP_BY_PROCESS: u32 = 5;
    const UDP_BY_PROCESS: u32 = 1;
    for v6 in [false, true] {
        let family = if v6 { 23 } else { 2 };
        if let Some(b) = table(|b, n| unsafe { GetExtendedTcpTable(b, n, 0, family, TCP_BY_PROCESS, 0) }) {
            parse_tcp(b.bytes(), v6, pid, &mut out);
        }
    }
    for v6 in [false, true] {
        let family = if v6 { 23 } else { 2 };
        if let Some(b) = table(|b, n| unsafe { GetExtendedUdpTable(b, n, 0, family, UDP_BY_PROCESS, 0) }) {
            parse_udp(b.bytes(), v6, pid, &mut out);
        }
    }
    out
}

fn table(ask: impl Fn(*mut u8, &mut u32) -> u32) -> Option<Blob> {
    let mut n = 64 << 10;
    for _ in 0..4 {
        let mut buf = Blob::new(n as usize);
        match ask(buf.ptr(), &mut n) {
            0 => return Some(buf),
            ERROR_INSUFFICIENT_BUFFER => n += 16 << 10,
            _ => return None,
        }
    }
    None
}

/// Địa chỉ ở byte thứ ip, cổng ở byte thứ port.
fn address(b: &[u8], v6: bool, ip: usize, port: usize) -> String {
    let port = u16::from_be_bytes([b[port], b[port + 1]]);
    if v6 {
        let ip: [u8; 16] = b[ip..ip + 16].try_into().unwrap();
        SocketAddr::from((Ipv6Addr::from(ip), port)).to_string()
    } else {
        let ip: [u8; 4] = b[ip..ip + 4].try_into().unwrap();
        SocketAddr::from((Ipv4Addr::from(ip), port)).to_string()
    }
}

/// Đọc MIB_TCPTABLE_OWNER_PID, hoặc bản IPv6 của nó.
fn parse_tcp(b: &[u8], v6: bool, pid: u32, out: &mut Vec<Conn>) {
    let row = if v6 { 56 } else { 24 };
    for r in b.get(4..).unwrap_or(&[]).chunks_exact(row).take(u32at(b, 0) as usize) {
        let state = match u32at(r, if v6 { 48 } else { 0 }) {
            1 => "closed",
            2 => "listen",
            3 | 4 => "syn",
            5 => "established",
            6..=12 => "closing",
            _ => continue,
        };
        if u32at(r, row - 4) != pid {
            continue;
        }
        let (local, remote) = if v6 { ((0, 20), (24, 44)) } else { ((4, 8), (12, 16)) };
        out.push(Conn {
            local: address(r, v6, local.0, local.1),
            remote: if state == "listen" { String::new() } else { address(r, v6, remote.0, remote.1) },
            state,
        });
    }
}

/// Đọc MIB_UDPTABLE_OWNER_PID, hoặc bản IPv6 của nó. UDP không có khái niệm kết nối nên Windows chỉ biết cổng đang mở, không
/// biết đang nói chuyện với ai.
fn parse_udp(b: &[u8], v6: bool, pid: u32, out: &mut Vec<Conn>) {
    let (row, port) = if v6 { (28, 20) } else { (12, 4) };
    for r in b.get(4..).unwrap_or(&[]).chunks_exact(row).take(u32at(b, 0) as usize) {
        if u32at(r, row - 4) == pid {
            out.push(Conn { local: address(r, v6, 0, port), remote: String::new(), state: "udp" });
        }
    }
}

/// Mở thư mục chứa file trong File Explorer và chọn sẵn file đó.
pub fn reveal(path: &str) -> Result<(), Fail> {
    let _com = Com::start(APARTMENT);
    let parse = |path: &str| {
        let mut item = std::ptr::null_mut();
        unsafe { SHParseDisplayName(wide(path).as_ptr(), 0, &mut item, 0, std::ptr::null_mut()) };
        item
    };
    let mut item = parse(path);
    if item.is_null() {
        item = parse(dir_of(path)); // file đã bị xóa hoặc tên có ký tự lạ: vẫn mở được thư mục
    }
    if item.is_null() {
        return Err(Fail::Gone);
    }
    let r = unsafe { SHOpenFolderAndSelectItems(item, 0, 0, 0) };
    unsafe { CoTaskMemFree(item) };
    if r != 0 { Err(Fail::Denied) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn(local: &str, remote: &str, state: &'static str) -> Conn {
        Conn { local: local.into(), remote: remote.into(), state }
    }

    #[test]
    fn tcp_table() {
        let row = |state: u32, pid: u32, port: u16| {
            let mut b = vec![0u8; 24];
            b[..4].copy_from_slice(&state.to_le_bytes());
            b[4..8].copy_from_slice(&[127, 0, 0, 1]);
            b[8..10].copy_from_slice(&port.to_be_bytes());
            b[12..16].copy_from_slice(&[8, 8, 8, 8]);
            b[16..18].copy_from_slice(&443u16.to_be_bytes());
            b[20..].copy_from_slice(&pid.to_le_bytes());
            b
        };
        // Windows báo nhiều dòng hơn vùng nhớ thật có.
        let buf = [vec![9, 0, 0, 0], row(5, 10, 5000), row(2, 10, 80), row(5, 11, 1), row(99, 10, 1)].concat();
        let mut got = vec![];
        parse_tcp(&buf, false, 10, &mut got);
        assert_eq!(got, [conn("127.0.0.1:5000", "8.8.8.8:443", "established"), conn("127.0.0.1:80", "", "listen")]);
        let mut six = vec![0u8; 60];
        (six[0], six[4 + 15], six[4 + 48], six[4 + 52]) = (1, 1, 2, 10);
        six[24..26].copy_from_slice(&135u16.to_be_bytes());
        got.clear();
        parse_tcp(&six, true, 10, &mut got);
        assert_eq!(got, [conn("[::1]:135", "", "listen")]);
        for n in 0..buf.len() {
            parse_tcp(&buf[..n], false, 10, &mut got);
        }
    }

    #[test]
    fn udp_table() {
        let mut four = vec![0u8; 4 + 2 * 12];
        four[0] = 9;
        four[4..8].copy_from_slice(&[127, 0, 0, 1]);
        four[8..10].copy_from_slice(&5353u16.to_be_bytes());
        (four[12], four[4 + 12 + 8]) = (10, 11);
        let mut got = vec![];
        parse_udp(&four, false, 10, &mut got);
        assert_eq!(got, [conn("127.0.0.1:5353", "", "udp")]);
        let mut six = vec![0u8; 4 + 28];
        (six[0], six[4 + 15], six[4 + 24]) = (1, 1, 10);
        six[24..26].copy_from_slice(&500u16.to_be_bytes());
        got.clear();
        parse_udp(&six, true, 10, &mut got);
        assert_eq!(got, [conn("[::1]:500", "", "udp")]);
        for n in 0..six.len() {
            parse_udp(&six[..n], true, 10, &mut got);
        }
    }
}
