//! Đổi số liệu thành chữ để đọc, theo cách viết của thứ tiếng đang dùng.

use crate::lang::{maybe, number, tr, vietnamese};
use crate::model::*;
use crate::win::sys::{local_time, now_ms};

pub fn whole(v: impl Into<f64>) -> String {
    number(v.into(), 0)
}

pub fn clock(s: i64) -> String {
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn days(s: i64) -> String {
    if s >= 86400 { tf!("days", s / 86400, clock(s % 86400)) } else { clock(s) }
}

fn date(ms: i64) -> String {
    let t = local_time(ms);
    if vietnamese() { format!("{:02}/{:02}/{}", t.day, t.month, t.year) } else { format!("{}-{:02}-{:02}", t.year, t.month, t.day) }
}

/// Ngày giờ đầy đủ.
pub fn when(ms: i64) -> String {
    let t = local_time(ms);
    let hour = format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second);
    if vietnamese() { format!("{hour} {}", date(ms)) } else { format!("{} {hour}", date(ms)) }
}

/// Ngày ghi trong driver, dạng 2026-07-22.
pub fn day_of(iso: &str) -> String {
    match iso.split('-').collect::<Vec<_>>()[..] {
        [y, m, d] if vietnamese() => format!("{d}/{m}/{y}"),
        _ => iso.into(),
    }
}

pub fn hour(ms: i64) -> String {
    let t = local_time(ms);
    format!("{:02}:{:02}", t.hour, t.minute)
}

/// Giờ phút, kèm ngày nếu không phải hôm nay.
pub fn stamp(ms: i64) -> String {
    let (t, now) = (local_time(ms), local_time(now_ms()));
    if (t.year, t.month, t.day) == (now.year, now.month, now.day) {
        return hour(ms);
    }
    if vietnamese() { format!("{} {:02}/{:02}", hour(ms), t.day, t.month) } else { format!("{:02}-{:02} {}", t.month, t.day, hour(ms)) }
}

pub fn month(ms: i64) -> String {
    let t = local_time(ms);
    tf!("monthYear", t.month, t.year)
}

/// Nửa đêm đầu ngày chứa ms.
pub fn midnight(ms: i64) -> i64 {
    let t = local_time(ms);
    ms - ((t.hour as i64 * 60 + t.minute as i64) * 60 + t.second as i64) * 1000 - t.ms as i64
}

pub fn weekday(ms: i64) -> String {
    let t = local_time(ms);
    let name = tr(&format!("weekday.{}", t.weekday));
    if vietnamese() { format!("{name}, {}/{}", t.day, t.month) } else { format!("{name}, {}-{:02}", t.month, t.day) }
}

pub fn cat_key(c: Cat) -> &'static str {
    match c {
        Cat::Pending => "pending",
        Cat::Unknown => "unknown",
        Cat::Core => "core",
        Cat::Security => "security",
        Cat::Remote => "remote",
        Cat::Windows => "windows",
        Cat::Background => "background",
        Cat::App => "app",
    }
}
pub fn cat(c: Cat) -> &'static str {
    tr(&format!("cat.{}", cat_key(c)))
}

pub fn by_key(b: By) -> &'static str {
    match b {
        By::You => "you",
        By::Logon => "logon",
        By::Service => "service",
        By::Task => "task",
        By::Windows => "windows",
        By::Gone => "gone",
    }
}

pub fn sig_key(s: SigState) -> &'static str {
    match s {
        SigState::Valid => "valid",
        SigState::None => "none",
        SigState::Broken => "broken",
        SigState::Untrusted => "untrusted",
        SigState::Unknown => "unknown",
    }
}

pub fn grade(r: &Risk) -> &'static str {
    match r.level {
        Level::Danger => tr("level.danger"),
        Level::Warn => tr("level.warn"),
        Level::Calm if r.trusted => tr("trusted"),
        Level::Calm => tr("level.calm"),
    }
}

/// Tên dễ hiểu của tiến trình Windows.
pub fn about(name: &str) -> Option<&'static str> {
    maybe(&format!("about.{}", name.to_lowercase()))
}

/// Mất gì khi tắt một dịch vụ của Windows. Dịch vụ theo người dùng có thêm đuôi _ và mã phiên.
pub fn lose(service: &str) -> Option<&'static str> {
    let low = service.to_lowercase();
    let base = match low.rsplit_once('_') {
        Some((a, b)) if !b.is_empty() && b.bytes().all(|c| c.is_ascii_hexdigit()) => a,
        _ => &low,
    };
    maybe(&format!("lose.{base}"))
}

/// File không còn trên đĩa: mã 2 và 3 của Windows.
pub fn missing(f: &FileInfo) -> bool {
    matches!(f.sig.code, 2 | 3)
}

/// Chữ ở cột Nhà phát hành, và có đáng để ý không: None là chữ mờ, Some(true) là cảnh báo.
pub fn publisher(path: &str, locked: bool, sig: Option<(SigState, &str, bool)>) -> (String, Option<bool>) {
    if path.is_empty() {
        return (
            if locked {
                tr("kernel")
            } else if sig.is_some() {
                tr("noFile")
            } else {
                ""
            }
            .into(),
            None,
        );
    }
    match sig {
        None => (tr("checking").into(), None),
        Some((SigState::Valid, signer, _)) => (signer.into(), Some(false)),
        Some((_, _, true)) => (tr("missing").into(), Some(true)),
        Some((s, ..)) => (tr(&format!("sig.{}", sig_key(s))).into(), Some(true)),
    }
}
pub fn publisher_of(path: &str, file: &Option<std::sync::Arc<FileInfo>>) -> (String, Option<bool>) {
    publisher(path, false, file.as_ref().map(|f| (f.sig.state, &*f.sig.signer, missing(f))))
}

#[test]
fn lose_ignores_session_suffix() {
    assert!(lose("Spooler").is_some() && lose("Spooler_4f3a1") == lose("Spooler"));
}
