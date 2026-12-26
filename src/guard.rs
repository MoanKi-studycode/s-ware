//! Canh các ranh giới an toàn ngay trong `cargo test`: người sửa mã biết mình vừa bước qua một ranh giới trước khi đẩy lên,
//! không phải chờ tới lúc có người đọc lại.
//!
//! Test hỏng ở đây không có nghĩa là mã sai. Nó có nghĩa là một nơi mới vừa xóa file, chạy chương trình hoặc đổi Windows, và
//! việc đó cần được xem kỹ rồi mới thêm vào danh sách.

use std::fs;
use std::path::Path;

/// Mã nguồn của bản phát hành: bỏ chú thích và phần test ở cuối mỗi file.
fn sources() -> Vec<(String, String)> {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut todo, mut out) = (vec![top.clone()], vec![]);
    while let Some(dir) = todo.pop() {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                todo.push(path);
                continue;
            }
            let name = path.strip_prefix(&top).unwrap().to_string_lossy().replace('\\', "/");
            if !name.ends_with(".rs") || ["guard.rs", "win/live.rs"].contains(&&*name) || name.ends_with("tests.rs") {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            let code = text.split("\n#[cfg(test)]\nmod ").next().unwrap();
            let code: Vec<&str> = code.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
            out.push((name, code.join("\n")));
        }
    }
    assert!(out.len() > 40, "chỉ thấy {} file", out.len());
    out
}

/// Các file có chứa một trong những chữ này, theo thứ tự tên.
fn users(all: &[(String, String)], words: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = all.iter().filter(|(_, code)| words.iter().any(|w| code.contains(w))).map(|(n, _)| n.clone()).collect();
    out.sort();
    out
}

#[test]
fn dangerous_calls_stay_where_they_are() {
    let all = sources();
    // app/store.rs chỉ xóa thư mục thử của test. Chỗ khai báo hàm của Windows không tính là chỗ dùng.
    let used: Vec<_> = all.iter().filter(|(n, _)| n != "win/ffi.rs").cloned().collect();
    for (what, words, want) in [
        (
            "xóa file",
            &["remove_file", "remove_dir", "SetFileInformationByHandle", "SHFileOperationW", "SHEmptyRecycleBinW"][..],
            &["app/store.rs", "win/clean.rs", "win/install.rs"][..],
        ),
        ("chạy chương trình", &["Command::new", "ShellExecute"], &["win/change.rs", "win/clean.rs", "win/install.rs", "win/sys.rs"]),
        ("ghi registry", &["RegSetValue", "RegDelete", "RegCreateKey"], &["win/change.rs", "win/install.rs"]),
        ("đổi dịch vụ", &["ChangeServiceConfig", "ControlService(", "StartServiceW"], &["win/change.rs"]),
        ("dừng tiến trình", &["TerminateProcess"], &["win/procs.rs"]),
        ("nghe sự kiện của nhân", &["StartTrace", "EnableTrace"], &["win/traffic.rs"]),
        ("đọc bộ nhớ của tiến trình khác", &["ReadProcessMemory", "ReadVirtualMemory"], &["win/deep.rs"]),
    ] {
        assert_eq!(users(&used, words), want, "{what}");
    }
}

#[test]
fn nothing_talks_to_the_network() {
    const WORDS: [&str; 10] =
        ["TcpStream", "TcpListener", "UdpSocket", "\"ws2_32\"", "\"winhttp\"", "\"wininet\"", "\"urlmon\"", "\"dnsapi\"", "\"webservices\"", "URLDownload"];
    assert_eq!(users(&sources(), &WORDS), [""; 0], "S-ware không mở cổng và không có kết nối nào");
}

#[test]
fn never_writes_into_other_processes() {
    const WORDS: [&str; 4] = ["WriteProcessMemory", "CreateRemoteThread", "VirtualAllocEx", "SetWindowsHookEx"];
    assert_eq!(users(&sources(), &WORDS), [""; 0]);
}

/// Giao diện phải đi qua src/app, nơi luôn hỏi người dùng trước.
#[test]
fn interface_asks_first() {
    let ui: Vec<_> = sources().into_iter().filter(|(n, _)| n.starts_with("ui/")).collect();
    for word in [
        "src.stop(",
        "src.suspend(",
        "src.resume(",
        "src.apply(",
        "src.clean(",
        "src.trash(",
        "src.stop_linux(",
        "src.split(",
        "src.look_deeper(",
        "win::change",
        "win::procs",
        "win::tasks",
    ] {
        assert_eq!(users(&ui, &[word]), [""; 0], "giao diện gọi thẳng {word}");
    }
}

#[test]
fn no_dependencies() {
    let lock = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock")).unwrap();
    assert_eq!(lock.matches("[[package]]").count(), 1, "thêm thư viện ngoài thì phải hỏi chủ dự án trước");
}
