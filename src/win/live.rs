//! Test chạm vào Windows thật: dừng tiến trình, đổi dịch vụ, sửa bộ nhớ của tiến trình con, xóa Thùng rác.
//!
//! Chỉ chạy trên máy ảo của GitHub, vì máy đó dùng xong là xóa: `cargo test live -- --ignored --test-threads=1`.

use super::change::*;
use super::clean::bin_size;
use super::deep::{image_base, inspect_process, read_memory};
use super::detail::is_elevated;
use super::ffi::{H, W, dll};
use super::identity::inspect;
use super::paths::{LOCAL, folder};
use super::procs::{open_process, resume, stop, suspend};
use super::sys::*;
use super::tasks;
use super::{Machine, Sampler};
use crate::app::store::scratch;
use crate::model::*;
use std::fs;
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread::sleep;
use std::time::{Duration, Instant};

// Khai báo ở đây chứ không ở ffi.rs: bản phát hành không bao giờ được ghi vào bộ nhớ của chương trình khác.
dll!("kernel32" {
    pub fn LoadLibraryExW(path: W, file: H, flags: u32) -> H;
    pub fn VirtualProtectEx(h: H, at: usize, n: usize, to: u32, old: *mut u32) -> i32;
    pub fn WriteProcessMemory(h: H, at: usize, from: *const u8, n: usize, done: usize) -> i32;
});

pub fn on_ci() {
    assert!(std::env::var("GITHUB_ACTIONS").is_ok_and(|v| v == "true") && is_elevated(), "chỉ chạy trên máy ảo của GitHub");
}

/// Chạy công cụ có sẵn của Windows, để đối chiếu bằng thứ không phải mã của S-ware.
pub fn tool(name: &str, args: &[&str]) -> String {
    let out = Command::new(format!(r"{}\{name}", *SYS_DIR)).args(args).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{name} {args:?}\n{text}{}", String::from_utf8_lossy(&out.stderr));
    text
}

/// Dọn thứ test đã tạo, kể cả khi test hỏng giữa chừng.
pub struct Undo(&'static str, Vec<String>);

impl Undo {
    pub fn new(name: &'static str, args: &[&str]) -> Undo {
        Undo(name, args.iter().map(|a| a.to_string()).collect())
    }
}

impl Drop for Undo {
    fn drop(&mut self) {
        _ = Command::new(format!(r"{}\{}", *SYS_DIR, self.0)).args(&self.1).output();
    }
}

fn reverse(list: &[Change]) -> Vec<Change> {
    list.iter().rev().map(|c| Change { from: c.to.clone(), to: c.from.clone(), ..c.clone() }).collect()
}

fn go(list: &[Change]) {
    let (n, r) = apply(list);
    assert_eq!((n, r), (list.len(), Ok(())), "{list:?}");
}

/// Làm một thay đổi, kiểm tra nó có tác dụng, hoàn tác, rồi so nguyên trạng bằng công cụ của Windows.
fn round_trip(kind: &str, id: &str, to: &str, look: &dyn Fn() -> String) {
    let before = look();
    let steps = plan(kind, id, to).unwrap();
    go(&steps);
    assert_ne!(look(), before, "{kind} {id} {to} không có tác dụng");
    assert_eq!(plan(kind, id, to).err(), Some(Fail::Same));
    go(&reverse(&steps));
    assert_eq!(look(), before, "{kind} {id} chưa về nguyên trạng");
}

#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_undo_startup() {
    on_ci();
    const NAME: &str = "S-ware test";
    let m = Machine::new();
    for (hive, id) in [("HKCU", format!("user|{NAME}")), ("HKLM", format!("machine|{NAME}"))] {
        let run = format!(r"{hive}\Software\Microsoft\Windows\CurrentVersion\Run");
        let _undo = Undo::new("reg.exe", &["delete", &run, "/v", NAME, "/f"]);
        tool("reg.exe", &["add", &run, "/v", NAME, "/d", &format!(r"{}\notepad.exe", *SYS_DIR), "/f"]);
        round_trip("startup", &id, "off", &|| slot(&id).unwrap().get());
        assert!(m.startup().iter().any(|s| *s.id == *id && s.enabled), "không thấy {id} trong danh sách");
        // Có người đổi sau khi S-ware đọc: phải dừng lại.
        let steps = plan("startup", &id, "off").unwrap();
        let other = Change { kind: "startup".into(), id: id.clone(), from: ABSENT.into(), to: "030000000000000000000001".into() };
        go(std::slice::from_ref(&other));
        assert_eq!(apply(&steps).1, Err(Fail::Changed));
        go(&reverse(&[other]));
    }
}

#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_removed_entry() {
    on_ci();
    const NAME: &str = "S-ware test cu";
    let gone = format!(r"{}\s-ware-khong-co.exe -min", *SYS_DIR);
    let m = Machine::new();
    let _kept = Undo::new("reg.exe", &["delete", r"HKLM\SOFTWARE\S-ware", "/f"]);
    for (hive, id) in [("HKCU", format!("user|{NAME}")), ("HKLM", format!("machine|{NAME}"))] {
        let run = format!(r"{hive}\Software\Microsoft\Windows\CurrentVersion\Run");
        let _undo = Undo::new("reg.exe", &["delete", &run, "/v", NAME, "/f"]);
        let write = |data: &str| tool("reg.exe", &["add", &run, "/v", NAME, "/t", "REG_EXPAND_SZ", "/d", data, "/f"]);
        // Chương trình còn trên máy thì không xóa được, kể cả khi giao diện bị qua mặt.
        write(&format!(r"{}\notepad.exe", *SYS_DIR));
        assert_eq!(apply(&plan("entry", &id, "gone").unwrap()).1, Err(Fail::Changed), "{id}");
        write(&gone);
        assert!(m.startup().iter().any(|s| *s.id == *id && s.dead), "{id} phải được coi là đã hỏng");
        let steps = plan("entry", &id, "gone").unwrap();
        round_trip("entry", &id, "gone", &|| tool("reg.exe", &["query", &run]));
        // Hoàn tác xong thì bản sao cũng hết, nên không thêm lại được bằng một nhật ký bịa.
        go(&steps);
        let mut fake = reverse(&steps);
        fake[0].to = format!("{}41004100", fake[0].to);
        let r = apply(&fake).1;
        assert_eq!(r, if hive == "HKLM" { Err(Fail::Gone) } else { Ok(()) }, "phần chung của máy chỉ nhận đúng thứ đã xóa");
    }
}

#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_undo_task() {
    on_ci();
    const NAME: &str = r"\S-ware test";
    let program = format!(r"{}\notepad.exe", *SYS_DIR);
    let _undo = Undo::new("schtasks.exe", &["/delete", "/tn", NAME, "/f"]);
    tool("schtasks.exe", &["/create", "/tn", NAME, "/tr", &program, "/sc", "once", "/st", "23:59", "/f"]);
    round_trip("task", NAME, "off", &|| tool("schtasks.exe", &["/query", "/tn", NAME, "/xml"]));
    assert_eq!(plan("task", r"\Không có", "off").err(), Some(Fail::Gone));
    assert_eq!(tasks::is_on(NAME), Ok(true));
    let all = Machine::new().tasks().unwrap();
    let x = all.iter().find(|x| *x.path == *NAME).expect("không thấy tác vụ vừa tạo");
    assert!(x.steps.len() == 1 && x.steps[0].program.eq_ignore_ascii_case(&program) && x.triggers[0] == "time", "{x:?}");
}

#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_undo_service() {
    on_ci();
    // Đổi kiểu khởi động trên một dịch vụ do chính test tạo ra.
    const OWN: &str = "S-ware-test";
    const MODES: [&str; 4] = ["auto", "delayed", "manual", "disabled"];
    let _undo = Undo::new("sc.exe", &["delete", OWN]);
    tool("sc.exe", &["create", OWN, "binPath=", &format!(r"{}\svchost.exe -k S-ware-test", *SYS_DIR), "start=", "auto"]);
    let config = || tool("reg.exe", &["query", &format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{OWN}")]);
    round_trip("mode", OWN, "manual", &config);
    round_trip("mode", OWN, "disabled", &config);
    for from in MODES {
        if mode_of(OWN) != Ok(from) {
            set_mode(OWN, from).unwrap();
        }
        for to in MODES.into_iter().filter(|to| *to != from) {
            let steps = plan("mode", OWN, to).unwrap();
            go(&steps);
            assert_eq!(mode_of(OWN), Ok(to));
            go(&reverse(&steps));
            assert_eq!(mode_of(OWN), Ok(from), "hoàn tác {to}");
        }
    }

    const NAME: &str = "Spooler";
    tool("sc.exe", &["config", NAME, "start=", "demand"]);
    // Spooler thuộc một nhóm khởi động theo thứ tự nên Windows không cho nó chạy trễ.
    assert_eq!(apply(&plan("mode", NAME, "delayed").unwrap()).1, Err(Fail::NoDelay));
    assert_eq!(mode_of(NAME), Ok("manual"), "đổi không được thì phải còn nguyên");
    tool("sc.exe", &["config", NAME, "start=", "auto"]);
    if !is_running(NAME).unwrap() {
        set_running(NAME, true).unwrap();
    }
    round_trip("run", NAME, "stopped", &|| is_running(NAME).unwrap().to_string());

    // Dịch vụ đang bị vô hiệu hóa thì Windows không cho chạy, phải nói rõ lý do.
    let mut steps = plan("run", NAME, "stopped").unwrap();
    steps.extend(plan("mode", NAME, "disabled").unwrap());
    go(&steps);
    assert_eq!(apply(&plan("run", NAME, "running").unwrap()).1, Err(Fail::Off));
    go(&reverse(&steps));
    assert!(dependents("RpcSs").unwrap().len() >= 5);
    assert_eq!(plan("run", "Khong co dich vu nay", "stopped").err(), Some(Fail::Gone));
}

#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_audit() {
    on_ci();
    const NAME: &str = "S-ware-hidden";
    const IFEO: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\s-ware-test.exe";
    let m = Machine::new();
    let look = || {
        let a = m.audit().unwrap();
        let service = a.findings.iter().any(|f| f.kind == "service" && *f.name == *NAME);
        (service, a.findings.iter().any(|f| f.kind == "ifeo" && *f.name == *"s-ware-test.exe" && f.path.ends_with(r"\notepad.exe")))
    };
    let notepad = format!(r"{}\notepad.exe", *SYS_DIR);
    let _service = Undo::new("sc.exe", &["delete", NAME]);
    let _key = Undo::new("reg.exe", &["delete", IFEO, "/f"]);
    tool("sc.exe", &["create", NAME, "binPath=", &notepad]);
    tool("reg.exe", &["add", IFEO, "/v", "Debugger", "/d", &notepad, "/f"]);
    assert_eq!(look(), (false, true), "dịch vụ chưa giấu bị báo, hoặc không thấy IFEO");
    // Cách giấu dịch vụ mà mã độc hay dùng: cấm mọi tài khoản hỏi trạng thái.
    let deny =
        "D:(D;;DCLCWPDTSD;;;IU)(D;;DCLCWPDTSD;;;SU)(D;;DCLCWPDTSD;;;BA)(A;;CCLCSWLOCRRC;;;IU)(A;;CCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPWPDTLOCRRC;;;SY)";
    tool("sc.exe", &["sdset", NAME, deny]);
    assert!(look().0, "không thấy dịch vụ bị giấu");
}

/// Windows phải báo ngay khi có mục được thêm, cho cả ba loại.
#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_autoruns() {
    on_ci();
    const NAME: &str = "S-ware canh";
    const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let (to, from) = channel();
    std::thread::spawn(move || super::watch::autoruns(|kind| _ = to.send(kind)));
    sleep(Duration::from_secs(2)); // chờ luồng canh đăng ký xong
    let notepad = format!(r"{}\notepad.exe", *SYS_DIR);
    let all: [(&str, &'static str, &[&str], &[&str]); 3] = [
        ("startup", "reg.exe", &["add", RUN, "/v", NAME, "/d", "notepad.exe", "/f"], &["delete", RUN, "/v", NAME, "/f"]),
        ("service", "sc.exe", &["create", "SwareCanh", "binPath=", &notepad, "start=", "demand"], &["delete", "SwareCanh"]),
        ("task", "schtasks.exe", &["/create", "/tn", NAME, "/tr", "notepad.exe", "/sc", "once", "/st", "23:59", "/f"], &["/delete", "/tn", NAME, "/f"]),
    ];
    for (kind, exe, add, del) in all {
        let _undo = Undo::new(exe, del);
        tool(exe, add);
        let end = Instant::now() + Duration::from_secs(20);
        // Windows của máy ảo cũng tự đổi loại khác trong lúc này, nên chờ tới đúng loại.
        while from.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap_or_else(|_| panic!("thêm {kind} mà Windows không báo")) != kind {}
    }
}

#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_trash() {
    on_ci();
    let dir = scratch("trash");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("la.exe");
    fs::write(&path, "nội dung").unwrap();
    let meta = fs::metadata(&path).unwrap();
    let modified = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let stray = |size: i64| Stray {
        path: path.to_string_lossy().into(),
        file: Some(Arc::new(FileInfo { size, modified, ..Default::default() })),
        ..Default::default()
    };
    let m = Machine::new();
    assert_eq!(m.trash(&stray(1)), Err(Fail::Changed), "file đã đổi từ lúc quét thì phải để yên");
    assert!(path.exists());
    let before = bin_size().0;
    m.trash(&stray(meta.len() as i64)).unwrap();
    assert!(!path.exists() && bin_size().0 > before, "file phải nằm trong Thùng rác để còn lấy lại được");
    let (bytes, files) = bin_size();
    let bin = |files| [Junk { kind: "bin", bytes, files, ..Default::default() }];
    assert_eq!(m.clean(&bin(files + 1), &Default::default()), (0, Err(Fail::Stale)), "Thùng rác khác lúc quét thì phải để yên");
    assert_eq!(bin_size(), (bytes, files));
    let (freed, r) = m.clean(&bin(files), &Default::default());
    assert!(freed > 0 && r.is_ok() && bin_size().0 == 0, "{freed} {r:?}");
}

/// Không phải test: bản sao của file test chạy hàm này để làm "chương trình lạ" cho các test bên dưới.
#[test]
#[ignore = "do test khác gọi"]
fn child() {
    if let Ok(dll) = std::env::var("SWARE_TEST_DLL") {
        if !dll.is_empty() {
            unsafe { LoadLibraryExW(wide(&dll).as_ptr(), 0, 0) };
        }
        sleep(Duration::from_secs(60));
    }
}

struct Pet(Child);

impl Pet {
    fn new(exe: &std::path::Path, dll: &str) -> Pet {
        let c = Command::new(exe).args(["--exact", "win::live::child", "--ignored"]).env("SWARE_TEST_DLL", dll).spawn().unwrap();
        sleep(Duration::from_secs(1));
        Pet(c)
    }
}

impl Drop for Pet {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

fn find(s: &mut Sampler, pid: u32) -> Option<Proc> {
    s.sample().unwrap().procs.iter().find(|p| p.id.pid == pid).cloned()
}

/// Cho một bản sao của file test nạp DLL đặt bên cạnh, rồi sửa phần đầu của nó trong bộ nhớ như mã độc hay làm.
#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_deep() {
    on_ci();
    let dir = std::path::PathBuf::from(folder(&LOCAL)).join("s-ware-test");
    fs::create_dir_all(&dir).unwrap();
    let (exe, dll) = (dir.join("con.exe"), dir.join("canh.dll"));
    fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    fs::copy(format!(r"{}\version.dll", *SYS_DIR), &dll).unwrap();
    let pet = Pet::new(&exe, &dll.to_string_lossy());
    let id = find(&mut Machine::new().sampler(), pet.0.id()).expect("không thấy tiến trình con").id;
    let nt = Drives::load().nt(&exe.to_string_lossy());
    let (side, swapped) = inspect_process(id, &nt);
    assert!(side.len() == 1 && side[0].ends_with(r"\canh.dll") && !swapped, "{side:?} {swapped}");

    const INSPECT_AND_WRITE: u32 = 0x0400 | 0x0010 | 0x0008 | 0x0020;
    const WRITE_COPY: u32 = 0x08;
    let h = open_process(id, INSPECT_AND_WRITE).unwrap();
    let image = image_base(&h).unwrap();
    let mut head = vec![0; 4096];
    assert!(read_memory(&h, image, &mut head));
    let at = image + u32at(&head, 60) as usize + 8;
    let (stamp, mut old) = ([1u8, 2, 3, 4], 0);
    unsafe {
        VirtualProtectEx(h.0, at, 4, WRITE_COPY, &mut old);
        assert_ne!(WriteProcessMemory(h.0, at, stamp.as_ptr(), 4, 0), 0);
    }
    assert!(inspect_process(id, &nt).1, "không nhận ra phần đang chạy đã bị thay");
    drop(pet);
    _ = fs::remove_dir_all(dir);
}

#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_sample() {
    on_ci();
    let m = Machine::new();
    let mut s = m.sampler();
    let me = find(&mut s, std::process::id()).unwrap();
    assert!(me.path.eq_ignore_ascii_case(&std::env::current_exe().unwrap().to_string_lossy()) && !me.system && me.locked && me.mem > 0, "{me:?}");
    let x = s.sample().unwrap();
    assert!(x.cpu_total > 0 && x.cpu_idle <= x.cpu_total && x.mem_used > 0 && x.mem_used < x.mem_total);
    assert!(!x.hw.cpu.is_empty() && x.hw.cores > 0 && !x.cores.is_empty() && x.commit > 0 && x.uptime > 0);
    let core: Vec<_> = x.procs.iter().filter(|p| ["lsass.exe", "csrss.exe", "services.exe"].contains(&&*p.name.to_ascii_lowercase())).collect();
    assert!(core.len() >= 3 && core.iter().all(|p| p.system && p.locked), "{core:?}");
}

/// Chỉ đọc: chữ ký và dịch vụ của máy đang chạy test.
#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_identity() {
    on_ci();
    let nt = |path: &str| Drives::load().nt(path);
    let kernel = inspect(&nt(&format!(r"{}\kernel32.dll", *SYS_DIR)), None);
    assert!(kernel.sig.state == SigState::Valid && kernel.sig.microsoft, "{kernel:?}");
    let me = inspect(&nt(&std::env::current_exe().unwrap().to_string_lossy()), None);
    assert!(me.sig.state == SigState::None && !me.sig.microsoft, "{me:?}");
    let list = Machine::new().services().unwrap();
    let rpc = list.iter().find(|s| *s.name == *"RpcSs").unwrap();
    assert!(list.len() > 50 && rpc.state == "running" && rpc.system && rpc.path.eq_ignore_ascii_case(&format!(r"{}\rpcss.dll", *SYS_DIR)), "{rpc:?}");
}

#[test]
#[ignore = "chỉ chạy trên máy ảo của GitHub"]
fn live_actions() {
    on_ci();
    let mut pet = Pet::new(&std::env::current_exe().unwrap(), "");
    let mut s = Machine::new().sampler();
    let id = find(&mut s, pet.0.id()).filter(|p| !p.suspended).unwrap().id;
    let stale = Id { start: id.start - 1, ..id };
    for f in [stop, suspend, resume] {
        assert_eq!(f(stale), Err(Fail::Gone), "PID đúng nhưng thời điểm tạo sai phải bị từ chối");
    }
    let me = find(&mut s, std::process::id()).unwrap().id;
    assert_eq!(stop(me), Err(Fail::Locked), "không được tự dừng mình");
    for (f, want) in [(suspend as fn(Id) -> _, true), (resume, false)] {
        f(id).unwrap();
        sleep(Duration::from_millis(100));
        assert_eq!(find(&mut s, id.pid).map(|p| p.suspended), Some(want));
    }
    stop(id).unwrap();
    pet.0.wait().unwrap();
    assert_eq!(stop(id), Err(Fail::Gone));
}
