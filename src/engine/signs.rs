//! Bảng điểm và luật tĩnh: tên, đường dẫn, dòng lệnh, chữ ký, chỗ bám.

use super::text::*;
use crate::model::*;
use crate::sha;
use std::sync::Arc;

/// Ngưỡng của tổng điểm.
pub const SUSPICIOUS: i32 = 35;
pub const DANGEROUS: i32 = 70;

/// Cho biết người dùng đã bấm tin cậy mục nào.
pub type Trust<'a> = &'a dyn Fn(&str) -> bool;

/// Khóa, điểm, và có phải bằng chứng mà việc bấm "tin cậy" không xóa được hay không. Xếp cùng thứ tự với bảng điểm trong
/// README; test đối chiếu hai bên với nhau. Câu chữ hiện cho người dùng nằm trong phần ngôn ngữ, theo khóa.
pub const RULES: [(&str, i32, bool); 23] = [
    ("unsigned", 10, false),
    ("temp", 15, false),
    ("replaced", 20, false),
    ("relay", 20, false),
    ("busy", 25, false),
    ("lair", 25, false),
    ("stash", 25, false),
    ("resell", 25, false),
    ("dodge", 30, false),
    ("com", 30, false),
    ("sideload", 30, false),
    ("proxy", 40, false),
    ("fetch", 45, false),
    ("weakened", 50, false),
    ("hijack", 50, false),
    ("trick", 50, false),
    ("driver", 50, true),
    ("pasted", 60, false),
    ("posing", 60, false),
    ("concealed", 60, true),
    ("broken", 70, true),
    ("swapped", 70, true),
    ("fake", 80, true),
];

pub fn sign(key: &'static str, detail: &str) -> Sign {
    let (_, points, hard) = *RULES.iter().find(|r| r.0 == key).expect("luật không có trong bảng");
    const MOST: usize = 300;
    let mut short = clean(detail);
    if let Some((cut, _)) = short.char_indices().nth(MOST) {
        short.truncate(cut);
        short.push_str("...");
    }
    Sign { key, points, hard, detail: short }
}

/// Cộng điểm. Mục được người dùng tin cậy chỉ còn tính các dấu hiệu cứng. Không có dấu hiệu nào thì trả về None.
pub fn judge(key: &str, signs: Vec<Sign>, trusted: Trust) -> Option<Arc<Risk>> {
    if signs.is_empty() {
        return None;
    }
    let key = sha::hex(&sha::sha256(key.as_bytes())[..16]);
    let trusted = trusted(&key);
    let score = signs.iter().filter(|s| s.hard || !trusted).map(|s| s.points).sum::<i32>().min(100);
    let level = match score {
        DANGEROUS.. => Level::Danger,
        SUSPICIOUS.. => Level::Warn,
        _ => Level::Calm,
    };
    Some(Arc::new(Risk { key, score, level, trusted, signs }))
}

/// Gắn việc tin cậy với đúng nội dung file: file bị thay thì phải tin lại từ đầu.
pub fn file_key(path: &str, f: Option<&FileInfo>) -> String {
    match f {
        None => path.to_lowercase(),
        Some(f) => format!("{}|{}|{}", path.to_lowercase(), f.size, f.modified),
    }
}

pub fn genuine(system: bool, f: Option<&FileInfo>) -> bool {
    system && f.is_some_and(|f| f.official())
}

// ---- Dấu hiệu của file ----

/// Chỉ gồm các tên đặc trưng của Windows mà phần mềm khác không có lý do gì để dùng.
const SYSTEM_NAMES: &str = "svchost.exe csrss.exe smss.exe wininit.exe winlogon.exe lsass.exe lsaiso.exe dwm.exe conhost.exe sihost.exe \
    taskhostw.exe runtimebroker.exe spoolsv.exe ctfmon.exe fontdrvhost.exe dllhost.exe rundll32.exe regsvr32.exe explorer.exe services.exe \
    searchindexer.exe audiodg.exe wudfhost.exe werfault.exe taskmgr.exe userinit.exe wmiprvse.exe msmpeng.exe securityhealthservice.exe";

/// Phần mềm trả tiền để dùng đường mạng của bạn. Chúng có chữ ký hợp lệ, nhưng kẻ xấu hay lén cài vào máy người khác để
/// lấy tiền. Người dùng tự cài thì bấm tin cậy.
const SHARERS: &str = "honeygain pawns-cli iproyal earnapp packetstream peer2profit traffmonetizer repocket proxyrack infatica digitalpulse";

const TEMP_DIRS: [&str; 5] = [r"\appdata\local\temp\", r"\windows\temp\", r"\downloads\", r"\users\public\", r"\$recycle.bin\"];

pub fn file_signs(path: &str, f: Option<&FileInfo>) -> Vec<Sign> {
    let mut out = Vec::new();
    let (name, low) = (file_name(path), path.to_lowercase());
    if name.chars().any(turning) || doubled(name) {
        out.push(sign("trick", name));
    }
    let base = name.to_lowercase();
    if SHARERS.split(' ').any(|s| base.starts_with(s)) {
        out.push(sign("proxy", name));
    }
    let Some(f) = f else { return out };
    match f.sig.state {
        SigState::None | SigState::Untrusted => out.push(sign("unsigned", path)),
        SigState::Broken => out.push(sign("broken", path)),
        _ => {}
    }
    if f.official() {
        return out;
    }
    if f.sig.state != SigState::Unknown && among(SYSTEM_NAMES, &base) {
        out.push(sign("fake", path));
    }
    if TEMP_DIRS.iter().any(|d| low.contains(d)) {
        out.push(sign("temp", path));
    }
    out
}

/// Xét một file tìm thấy khi quét ổ đĩa. Không kiểm tra được chữ ký thì chỉ tính những gì tự thấy ở tên và nội dung.
pub fn stray_risk(x: &mut Stray, trusted: Trust) {
    let f = x.file.as_deref();
    let mut signs = file_signs(&x.path, f);
    if x.posing {
        signs.push(sign("posing", &x.path));
    }
    if f.is_some_and(|f| f.sig.state.loose()) {
        if x.lair {
            signs.push(sign("lair", &x.path));
        }
        if x.hidden {
            signs.push(sign("stash", &x.path));
        }
    }
    x.risk = judge(&format!("file|{}", file_key(&x.path, f)), signs, trusted);
}

// ---- Dịch vụ, tác vụ, mục khởi động ----

fn item_risk(kind: &str, id: &str, path: &str, cmd: &str, f: Option<&FileInfo>, trusted: Trust) -> Option<Arc<Risk>> {
    let mut signs = file_signs(path, f);
    if fetching(cmd) {
        signs.push(sign("fetch", cmd));
    }
    if signs.is_empty() {
        return None;
    }
    judge(&format!("{kind}|{id}|{cmd}|{}", file_key(path, f)), signs, trusted)
}

pub fn service_risk(s: &mut Service, trusted: Trust) {
    s.risk = item_risk("service", &s.name, &s.path, &s.command, s.file.as_deref(), trusted);
}

pub fn startup_risk(s: &mut Startup, trusted: Trust) {
    s.risk = item_risk("startup", &s.id, &s.path, &s.command, s.file.as_deref(), trusted);
}

/// Xét mọi lệnh của tác vụ và lấy lệnh có điểm cao nhất.
pub fn task_risk(t: &mut Task, trusted: Trust) {
    t.risk = None;
    for s in &t.steps {
        let r = item_risk("task", &t.path, &s.program, &s.command, s.file.as_deref(), trusted);
        if let Some(r) = r
            && t.risk.as_ref().is_none_or(|old| r.score > old.score)
        {
            t.risk = Some(r);
        }
    }
}

// ---- Những chỗ bám khác ----

/// Các công cụ mở được ngay ở màn hình đăng nhập. Gắn chương trình khác vào chúng là lối vào máy không cần mật khẩu.
const LOGIN_TOOLS: &str = "sethc.exe utilman.exe osk.exe magnify.exe narrator.exe displayswitch.exe atbroker.exe";

/// Các chuỗi có trong tên miền của phần mềm bảo mật và Windows Update. Không có tên miền thu thập số liệu, vì danh sách
/// chặn quảng cáo hay chặn chúng.
const GUARD_HOSTS: &str = "windowsupdate.com update.microsoft.com wdcp.microsoft.com definitionupdates.microsoft.com smartscreen.microsoft.com \
    virustotal.com malwarebytes.com kaspersky.com bitdefender.com eset.com avast.com avg.com avira.com norton.com symantec.com mcafee.com \
    trendmicro.com sophos.com f-secure.com drweb.com bkav.com cmccloud.vn hybrid-analysis.com any.run bleepingcomputer.com";

/// Các trang bảo mật bị file hosts chuyển hướng.
fn blocked(hosts: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in hosts.trim_start_matches('\u{feff}').lines() {
        let line = line.split('#').next().unwrap_or("").to_lowercase();
        for host in line.split_whitespace().skip(1) {
            let hit = |g: &str| host.strip_suffix(g).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
            if GUARD_HOSTS.split_ascii_whitespace().any(hit) {
                out.push(host.to_string());
            }
        }
    }
    out
}

/// Vùng loại trừ có rộng tới mức mã độc nào cũng núp được không. Loại trừ một thư mục mã nguồn cụ thể là việc bình thường
/// của lập trình viên.
fn broad(what: &str, value: &str) -> bool {
    let low = value.trim().to_lowercase();
    let low = low.trim_end_matches(['\\', '*']);
    match what {
        "extension" => return among("exe dll scr com bat cmd ps1 vbs js msi sys", low.trim_start_matches('.')),
        "process" => {
            return among(
                "powershell.exe pwsh.exe cmd.exe mshta.exe wscript.exe cscript.exe rundll32.exe regsvr32.exe msiexec.exe svchost.exe explorer.exe",
                file_name(low),
            );
        }
        _ => {}
    }
    if low.len() <= 2 {
        return true; // cả ổ đĩa
    }
    let parts: Vec<&str> = low.split('\\').collect();
    let last = parts[parts.len() - 1];
    match parts.len() {
        2 => among("windows users programdata temp", last) || last == "program files" || last == "program files (x86)",
        3 if parts[1] == "users" => true,
        _ => among("temp appdata roaming local locallow downloads desktop documents system32 syswow64 public", last),
    }
}

/// Xét một chỗ bám mà nguồn dữ liệu tìm thấy. Chưa kiểm tra xong chữ ký thì chưa kết luận.
pub fn finding_risk(x: &mut Finding, trusted: Trust) {
    let mut signs = Vec::new();
    let f = x.file.as_deref();
    match x.kind {
        "ifeo" | "winlogon" | "appinit" => {
            if x.kind == "ifeo" && among(LOGIN_TOOLS, &x.name) || !x.via.is_empty() {
                signs.push(sign("hijack", &x.value));
            } else if let Some(f) = f
                && !f.official()
            {
                // Process Explorer thay Task Manager, trình gỡ lỗi của Visual Studio thì có chữ ký.
                signs.push(sign(if f.sig.state.loose() { "hijack" } else { "replaced" }, &x.value));
            }
        }
        "com" if f.is_some_and(|f| f.sig.state.loose()) => signs.push(sign(if x.shadows { "hijack" } else { "com" }, &x.value)),
        "path" | "extension" | "process" if broad(x.kind, &x.value) => signs.push(sign("weakened", &x.value)),
        "policy" => signs.push(sign("weakened", &x.value)),
        "hosts" => {
            let list = blocked(&x.value);
            if !list.is_empty() {
                signs.push(sign("weakened", &list.join(", ")));
            }
            x.value = String::new();
        }
        // Windows cũng giấu vài dịch vụ của chính nó khỏi tài khoản thường.
        "service" if !x.via.is_empty() || f.is_some() && !genuine(x.system, f) => signs.push(sign("concealed", &x.place)),
        "task" => signs.push(sign("concealed", &x.place)),
        "driver" => match f {
            Some(f) if f.blocked => signs.push(sign("driver", &x.path)),
            Some(f) if f.sig.state == SigState::Broken => signs.push(sign("broken", &x.path)),
            _ => {}
        },
        "run" if fetching(&x.value) => signs.push(sign("pasted", &x.value)),
        _ => {}
    }
    if !signs.is_empty() && f.is_some() && !x.path.is_empty() && x.kind != "driver" {
        signs.extend(file_signs(&x.path, f).into_iter().filter(|s| s.hard || s.key == "trick"));
    }
    let key = format!("{}|{}|{}|{}|{}", x.kind, x.place, x.name, x.value, file_key(&x.path, f));
    x.risk = judge(&key, signs, trusted);
}
