//! Bản Linux đang chạy trong WSL.

use super::ffi::HKCU;
use super::reg::Key;
use super::sys::run;
use crate::model::Fail;
use std::time::Duration;

/// Tên các bản Linux đang chạy trong máy ảo WSL của người dùng này. Rỗng nghĩa là đã tắt hết.
pub fn running() -> Result<Vec<String>, Fail> {
    const LXSS: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
    let Some(k) = Key::open(HKCU, LXSS) else { return Ok(vec![]) };
    let known: Vec<String> = k.keys().iter().filter_map(|id| Key::open(k.0, id)).map(|d| d.text("DistributionName")).collect();
    let out = run(Duration::from_secs(20), "wsl.exe", &["--list", "--running", "--quiet"])?;
    Ok(among_known(&String::from_utf8_lossy(&out), &known))
}

/// Chỉ nhận dòng trùng với một bản đã cài, vì có phiên bản wsl.exe in cả câu thông báo vào đây.
fn among_known(out: &str, known: &[String]) -> Vec<String> {
    out.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && known.contains(l)).collect()
}

/// Tắt mọi bản Linux và máy ảo WSL. Không cần quyền quản trị, dù phần bộ nhớ của máy ảo thuộc về Windows.
pub fn stop() -> Result<(), Fail> {
    run(Duration::from_secs(40), "wsl.exe", &["--shutdown"]).map(|_| ())
}

#[test]
fn known_names_only() {
    let known = ["Ubuntu".to_string(), "docker-desktop".into()];
    assert_eq!(among_known("Ubuntu\r\nThere are no running distributions.\r\n\r\ndocker-desktop\r\n", &known), known);
    assert!(among_known("", &known).is_empty());
}
