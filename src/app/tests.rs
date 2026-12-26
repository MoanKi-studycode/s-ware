//! Kiểm tra mọi việc có tác động: phải hỏi trước, phải ghi đường về trước, và phải từ chối đúng lúc. Dùng một máy giả chỉ ghi lại
//! những gì được yêu cầu.

use super::act::Act;
use super::source::{Sampling, Source};
use super::store::scratch;
use super::*;
use crate::win::clean::Stop;
use crate::win::window::Icon;
use std::sync::atomic::AtomicBool;

type Log = Arc<Mutex<Vec<String>>>;

#[derive(Default)]
struct Data {
    services: Vec<Service>,
    startup: Vec<Startup>,
    findings: Vec<Finding>,
    junk: Vec<Junk>,
    strays: Vec<Stray>,
    linux: Vec<String>,
    needs: Vec<&'static str>,       // dịch vụ bị kéo theo khi dừng
    refuse: Option<Fail>,           // plan từ chối
    fail_at: Option<(usize, Fail)>, // apply hỏng ở bước này
    no_sleep: Vec<Id>,
    history: Option<PathBuf>, // đếm số file nhật ký đã có khi apply được gọi
    saved_first: bool,
}

#[derive(Clone, Default)]
struct Fake {
    d: Arc<Mutex<Data>>,
    did: Log,
}

impl Fake {
    fn note(&self, s: String) {
        self.did.lock().unwrap().push(s);
    }
}

struct Never(Sample);
impl Sampling for Never {
    fn sample(&mut self) -> Result<&Sample, Fail> {
        Ok(&self.0)
    }
}

impl Source for Fake {
    fn sampler(&self) -> Box<dyn Sampling> {
        Box::new(Never(Sample::default()))
    }
    fn detail(&self, _: Id) -> Result<Detail, Fail> {
        Err(Fail::Gone)
    }
    fn services(&self) -> Result<Vec<Service>, Fail> {
        Ok(self.d.lock().unwrap().services.clone())
    }
    fn startup(&self) -> Result<Vec<Startup>, Fail> {
        Ok(self.d.lock().unwrap().startup.clone())
    }
    fn tasks(&self) -> Result<Vec<Task>, Fail> {
        Ok(vec![])
    }
    fn audit(&self) -> Result<Audit, Fail> {
        Ok(Audit { findings: self.d.lock().unwrap().findings.clone(), blind: vec!["exclusions"], ..Default::default() })
    }
    fn health(&self) -> Result<Health, Fail> {
        Ok(Health::default())
    }
    fn gpu_temperature(&self) -> f64 {
        0.0
    }
    fn icon(&self, _: &str, _: i32) -> Option<Icon> {
        None
    }
    fn reveal(&self, _: &str) -> Result<(), Fail> {
        Ok(())
    }
    fn stop(&self, id: Id) -> Result<(), Fail> {
        self.note(format!("stop {id}"));
        Ok(())
    }
    fn suspend(&self, id: Id) -> Result<(), Fail> {
        if self.d.lock().unwrap().no_sleep.contains(&id) {
            return Err(Fail::Denied);
        }
        self.note(format!("suspend {id}"));
        Ok(())
    }
    fn resume(&self, id: Id) -> Result<(), Fail> {
        self.note(format!("resume {id}"));
        Ok(())
    }
    fn plan(&self, kind: &str, id: &str, to: &str) -> Result<Vec<Change>, Fail> {
        let d = self.d.lock().unwrap();
        if let Some(e) = &d.refuse {
            return Err(e.clone());
        }
        let one = |id: &str| Change { kind: kind.into(), id: id.into(), from: "cũ".into(), to: to.into() };
        let needs = d.needs.iter().filter(|_| kind == "run");
        Ok(needs.map(|n| one(n)).chain([one(id)]).collect())
    }
    fn apply(&self, list: &[Change]) -> (usize, Result<(), Fail>) {
        let mut d = self.d.lock().unwrap();
        d.saved_first = d.history.as_ref().is_some_and(|f| f.exists());
        for (i, c) in list.iter().enumerate() {
            if let Some((at, e)) = &d.fail_at
                && *at == i
            {
                return (i, Err(e.clone()));
            }
            self.note(format!("{} {} {}", c.kind, c.id, c.to));
        }
        (list.len(), Ok(()))
    }
    fn autoruns(&self, _: &dyn Fn(&'static str)) {}
    fn junk(&self, _: &Stop, _: &dyn Fn(usize)) -> Result<Vec<Junk>, Fail> {
        Ok(self.d.lock().unwrap().junk.clone())
    }
    fn hunt(&self, _: &Stop, _: &dyn Fn(usize)) -> Result<Vec<Stray>, Fail> {
        Ok(self.d.lock().unwrap().strays.clone())
    }
    fn clean(&self, list: &[Junk], _: &Stop) -> (u64, Result<(), Fail>) {
        self.note(format!("clean {}", list.iter().map(|x| x.kind).collect::<Vec<_>>().join(" ")));
        (1, Ok(()))
    }
    fn trash(&self, x: &Stray) -> Result<(), Fail> {
        self.note(format!("trash {}", x.path));
        Ok(())
    }
    fn volumes(&self) -> Vec<Volume> {
        vec![]
    }
    fn space(&self, _: &str, _: &Stop, _: &dyn Fn(u64, u64)) -> Result<Space, Fail> {
        Err(Fail::Gone)
    }
    fn settings(&self, _: &str) -> Result<(), Fail> {
        Ok(())
    }
    fn linux(&self) -> Result<Vec<String>, Fail> {
        Ok(self.d.lock().unwrap().linux.clone())
    }
    fn stop_linux(&self) -> Result<(), Fail> {
        self.note("linux off".into());
        Ok(())
    }
    fn split(&self, on: bool) -> Result<(), Fail> {
        self.note(format!("split {on}"));
        Ok(())
    }
    fn look_deeper(&self) -> Result<(), Fail> {
        self.note("deeper".into());
        Ok(())
    }
}

struct Fixture {
    app: Arc<App>,
    src: Fake,
    asked: Log,
    told: Log,
    yes: Arc<AtomicBool>,
}

impl Fixture {
    fn new(dir: Option<PathBuf>) -> Fixture {
        let (src, asked, told, yes) = (Fake::default(), Log::default(), Log::default(), Arc::new(AtomicBool::new(true)));
        let (a, y, t) = (asked.clone(), yes.clone(), told.clone());
        let ask: Ask = Box::new(move |title, text| {
            a.lock().unwrap().push(format!("{title}\n{text}"));
            y.load(Relaxed)
        });
        let tell: Tell = Box::new(move |_, text, tab| t.lock().unwrap().push(format!("{tab}: {text}")));
        let app = Arc::new(App::new(Box::new(src.clone()), dir, ask, tell).unwrap());
        Fixture { app, src, asked, told, yes }
    }
    fn did(&self) -> Vec<String> {
        std::mem::take(&mut self.src.did.lock().unwrap())
    }
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
    fn data(&self) -> std::sync::MutexGuard<'_, Data> {
        self.src.d.lock().unwrap()
    }
    fn rows(&self, rows: Vec<Row>) {
        let usage = vec![Usage::default(); rows.len()];
        self.app.publish(State { ready: true, rows, usage, ..Default::default() });
    }
}

fn signed(microsoft: bool) -> Option<Arc<FileInfo>> {
    let sig = Signature { state: SigState::Valid, signer: "Microsoft Windows".into(), microsoft, ..Default::default() };
    Some(Arc::new(FileInfo { sig, ..Default::default() }))
}

fn unsigned() -> Option<Arc<FileInfo>> {
    Some(Arc::new(FileInfo { size: 5, sig: Signature { state: SigState::None, ..Default::default() }, ..Default::default() }))
}

fn manage(dir: Option<PathBuf>) -> Fixture {
    let f = Fixture::new(dir);
    let sys = |name: &str, display: &str, file: &str| Service {
        name: name.into(),
        display: display.into(),
        path: format!(r"C:\Windows\System32\{file}").into(),
        system: true,
        file: signed(true),
        ..Default::default()
    };
    let guard = |name: &str, protected, ms| Service {
        name: name.into(),
        display: name.into(),
        path: r"C:\AV\av.exe".into(),
        guard: true,
        protected,
        file: signed(ms),
        ..Default::default()
    };
    f.data().services = vec![
        sys("Spooler", "Print Spooler", "spoolsv.exe"),
        sys("RpcSs", "Remote Procedure Call", "rpcss.dll"),
        Service { file: None, ..sys("LSM", "Chưa kiểm tra xong", "lsm.dll") },
        guard("WinDefend", true, true),
        guard("AV", false, false),
        sys("Fax", "Fax", "fxssvc.exe"),
    ];
    f.data().startup =
        vec![Startup { id: "user|Zalo".into(), name: "Zalo".into(), path: r"C:\Zalo.exe".into(), from: "user", file: signed(false), ..Default::default() }];
    f
}

#[test]
fn change_asks_then_records() {
    let dir = scratch("change");
    let f = manage(Some(dir.clone()));
    f.data().needs = vec!["Fax"];
    f.data().history = Some(dir.join("thay-doi.json"));
    assert_eq!(f.app.change("run", "Spooler", "stopped"), Ok(()));
    let q = f.asked();
    assert!(
        q.len() == 1 && ["Print Spooler (Spooler)", "Fax", "spoolsv.exe"].iter().all(|w| q[0].contains(w)),
        "hộp thoại phải nêu dịch vụ và phần bị kéo theo: {q:?}"
    );
    assert!(f.data().saved_first, "trạng thái cũ phải được lưu trước khi thay đổi");
    assert_eq!(f.did(), ["run Fax stopped", "run Spooler stopped"]);
    assert_eq!(f.app.undo(1), Ok(()));
    assert_eq!(f.did(), ["run Spooler cũ", "run Fax cũ"], "hoàn tác phải đi ngược thứ tự và trả về trạng thái cũ");
    assert_eq!(f.app.undo(1), Err(Fail::Gone), "không hoàn tác hai lần");
}

#[test]
fn change_refusals() {
    let f = manage(None);
    for (kind, id, to, want) in [
        ("run", "RpcSs", "stopped", Fail::Core),
        ("run", "LSM", "stopped", Fail::Core), // chưa kiểm tra xong chữ ký thì vẫn phải khóa
        ("mode", "WinDefend", "disabled", Fail::Protected),
        ("run", "KhongCo", "stopped", Fail::Gone),
        ("startup", "user|Zalo", "xoa", Fail::Gone),
        ("xoa", "user|Zalo", "off", Fail::Gone),
        ("run", "Spooler", "auto", Fail::Gone),
    ] {
        assert_eq!(f.app.change(kind, id, to), Err(want), "{kind} {id} {to}");
    }
    f.data().needs = vec!["RpcSs"];
    assert_eq!(f.app.change("run", "Spooler", "stopped"), Err(Fail::Needed), "không được kéo theo phần lõi");
    f.data().needs.clear();
    f.data().refuse = Some(Fail::Same);
    assert_eq!(f.app.change("run", "Spooler", "stopped"), Err(Fail::Same));
    assert!(f.asked().is_empty() && f.did().is_empty() && f.app.history.list().is_empty(), "việc bị từ chối không được hỏi, làm hay ghi lại");
    f.data().refuse = None;
    f.yes.store(false, Relaxed);
    assert_eq!(f.app.change("startup", "user|Zalo", "off"), Err(Fail::Cancelled));
    assert!(f.did().is_empty() && f.app.history.list().is_empty(), "bấm Không thì không có gì xảy ra");
    f.yes.store(true, Relaxed);
    f.asked();
    f.app.change("run", "AV", "stopped").unwrap();
    assert!(f.asked()[0].contains("CẢNH BÁO"), "tắt phần bảo vệ phải có cảnh báo mạnh");
}

#[test]
fn change_that_fails() {
    let f = manage(None);
    f.data().fail_at = Some((0, Fail::Declined));
    assert_eq!(f.app.change("run", "Spooler", "stopped"), Err(Fail::Declined));
    assert!(f.app.history.list().is_empty(), "chưa làm gì thì không có gì để hoàn tác");
    f.data().needs = vec!["Fax"];
    f.data().fail_at = Some((1, Fail::Refused));
    assert_eq!(f.app.change("run", "Spooler", "stopped"), Err(Fail::Partial));
    let l = f.app.history.list();
    assert!(l.len() == 1 && l[0].changes.len() == 1 && l[0].changes[0].id == "Fax", "chỉ ghi phần đã làm: {l:?}");
    f.data().fail_at = Some((0, Fail::Slow));
    assert_eq!(f.app.change("run", "Spooler", "stopped"), Err(Fail::Slow));
    assert_eq!(f.app.history.list()[0].changes.len(), 2, "không rõ kết quả thì giữ đủ đường về");
}

#[test]
fn nothing_happens_without_a_way_back() {
    let dir = scratch("blocked");
    std::fs::create_dir_all(&dir).unwrap();
    let f = manage(Some(dir.join("S-ware")));
    std::fs::write(dir.join("S-ware"), "đây là file, không phải thư mục").unwrap();
    assert_eq!(f.app.change("startup", "user|Zalo", "off"), Err(Fail::History));
    assert!(f.did().is_empty());
}

#[test]
fn undo_ignores_a_forged_history() {
    let f = manage(None);
    // Chương trình khác sửa file nhật ký để nút Hoàn tác tắt phần lõi của Windows.
    let changes = vec![Change { kind: "mode".into(), id: "RpcSs".into(), from: "disabled".into(), to: "auto".into() }];
    let id = f.app.history.add(history::Entry { title: "Tắt khi đăng nhập".into(), name: "Zalo".into(), changes, ..Default::default() }).unwrap();
    assert_eq!(f.app.undo(id), Err(Fail::Core));
    assert!(f.did().is_empty() && f.asked()[0].contains("RpcSs"), "hộp thoại phải nêu đúng mục sẽ bị đổi");
}

#[test]
fn batch_is_one_question_and_one_undo() {
    let f = manage(None);
    let items = |l: &[(&'static str, &str)]| l.iter().map(|(k, id)| (*k, Str::from(*id))).collect::<Vec<_>>();
    assert_eq!(f.app.batch(&items(&[("svc", "Spooler"), ("startup", "user|Zalo"), ("svc", "Fax"), ("svc", "KhongCo")])), Ok(()));
    let q = f.asked();
    assert!(q.len() == 1 && ["Print Spooler", "Zalo", "Fax"].iter().all(|w| q[0].contains(w)), "{q:?}");
    // Dừng dịch vụ xếp cuối, vì đó là bước duy nhất hay bị từ chối.
    assert_eq!(f.did(), ["startup user|Zalo off", "mode Spooler manual", "mode Fax manual", "run Spooler stopped", "run Fax stopped"]);
    let l = f.app.history.list();
    assert_eq!((l.len(), l[0].changes.len()), (1, 5), "cả loạt phải là một dòng nhật ký");
    f.app.undo(l[0].id).unwrap();
    let did = f.did();
    assert!(did.len() == 5 && did[4] == "startup user|Zalo cũ", "{did:?}");
    f.asked();
    for (l, want) in
        [(vec![("startup", "user|Zalo"), ("svc", "RpcSs")], Fail::Core), (vec![("svc", "WinDefend")], Fail::Protected), (vec![("svc", "KhongCo")], Fail::Same)]
    {
        assert_eq!(f.app.batch(&items(&l)), Err(want));
    }
    assert!(f.asked().is_empty() && f.did().is_empty());
}

#[test]
fn processes() {
    let f = Fixture::new(None);
    let row = |pid, name: &str, locked| Row { id: Id { pid, start: 1 }, name: name.into(), path: format!(r"C:\{name}").into(), locked, ..Default::default() };
    f.rows(vec![row(1, "a.exe", false), row(2, "b\u{202e}.exe", false), row(3, "lsass.exe", true)]);
    let ids = |l: &[u32]| l.iter().map(|pid| Id { pid: *pid, start: 1 }).collect::<Vec<_>>();
    assert_eq!(f.app.process(Act::Stop, &ids(&[1, 3])), Err(Fail::Locked));
    assert_eq!(f.app.process(Act::Stop, &[Id { pid: 1, start: 2 }]), Err(Fail::Gone), "PID được cấp lại cho chương trình khác");
    assert!(f.asked().is_empty());
    assert_eq!(f.app.process(Act::Stop, &ids(&[1, 2, 9])), Ok(()));
    assert_eq!(f.did(), ["stop 1-1", "stop 2-1"]);
    let q = f.asked();
    assert!(q[0].contains("a.exe") && q[0].contains("b\u{fffd}.exe") && !q[0].contains('\u{202e}'), "{q:?}");
    f.yes.store(false, Relaxed);
    assert_eq!(f.app.process(Act::Suspend, &ids(&[1])), Err(Fail::Cancelled));
    assert!(f.did().is_empty());
}

#[test]
fn one_question_at_a_time() {
    let f = Fixture::new(None);
    let _open = f.app.asking.lock().unwrap();
    f.rows(vec![Row { id: Id { pid: 1, start: 1 }, name: "a".into(), ..Default::default() }]);
    assert_eq!(f.app.process(Act::Stop, &[Id { pid: 1, start: 1 }]), Err(Fail::Busy));
    assert!(f.did().is_empty());
}

fn player(dir: Option<PathBuf>) -> (Fixture, Id, Id) {
    let f = Fixture::new(dir);
    let (one, two) = (Id { pid: 31, start: 1 }, Id { pid: 32, start: 2 });
    let row =
        |id: Id, name: &str, cat| Row { id, root: id, name: name.into(), path: format!(r"C:\{name}").into(), cat, user: "An".into(), ..Default::default() };
    f.rows(vec![row(one, "dongbo.exe", Cat::App), row(two, "Tai.exe", Cat::App), row(Id { pid: 9, start: 1 }, "explorer.exe", Cat::Windows)]);
    (f, one, two)
}

#[test]
fn game_mode() {
    let dir = scratch("game");
    let (f, one, two) = player(Some(dir.clone()));
    assert_eq!(f.app.set_game(true), Err(Fail::NoPick));
    assert_eq!(f.app.pick(r"C:\explorer.exe", true), Err(Fail::Gone), "phần của Windows không được chọn");
    for p in [r"C:\dongbo.exe", r"C:\Tai.exe"] {
        f.app.pick(p, true).unwrap();
    }
    f.data().no_sleep = vec![two];
    assert_eq!(f.app.set_game(true), Ok(vec!["Tai.exe".into()]));
    assert_eq!(f.did(), [format!("suspend {one}")]);
    assert!(f.app.game.on() && f.asked()[0].contains("dongbo.exe"));
    // S-ware bị tắt ngang: lần mở sau vẫn biết phải cho cái gì chạy lại.
    let again = Fixture::new(Some(dir.clone()));
    again.app.release();
    assert_eq!(again.did(), [format!("resume {one}")]);
    assert!(!again.app.game.on());
    let after = player(Some(dir)).0;
    assert!(!after.app.game.on() && after.app.game_now().items.iter().filter(|x| x.1).count() == 2, "lựa chọn phải còn");
}

#[test]
fn game_mode_saves_before_suspending() {
    let dir = scratch("game-blocked");
    let (f, ..) = player(Some(dir.clone()));
    f.app.pick(r"C:\dongbo.exe", true).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, "").unwrap();
    assert_eq!(f.app.set_game(true), Err(Fail::History));
    assert!(f.did().is_empty(), "không lưu được đường về mà vẫn tạm dừng");
}

#[test]
fn clean_only_what_was_shown() {
    let f = Fixture::new(None);
    let stop = Stop::new(false);
    assert_eq!(f.app.sweep(&["temp"], &stop), Err(Fail::Gone), "chưa đo mà đã xóa");
    let junk = |kind, bytes| Junk { kind, bytes, ..Default::default() };
    f.data().junk = vec![junk("temp", 3 << 30), junk("bin", 5 << 20), junk("crash", 0)];
    assert_eq!(f.app.junk(&stop, &|_| ()).unwrap().len(), 3);
    f.app.sweep(&["temp", "crash", r"C:\Windows"], &stop).unwrap();
    let q = f.asked();
    assert!(f.did() == ["clean temp"] && q[0].contains("3,0 GB") && !q[0].contains("Thùng rác:"), "{q:?}");
    f.yes.store(false, Relaxed);
    assert_eq!(f.app.sweep(&["temp"], &stop), Err(Fail::Cancelled));
    assert!(f.did().is_empty());
}

#[test]
fn hunt_and_trash() {
    let f = Fixture::new(None);
    let stray = |path: &str, posing| Stray { path: path.into(), posing, file: unsigned(), ..Default::default() };
    const DIR: &str = r"C:\Users\An\Downloads\";
    let at = |n: &str| format!("{DIR}{n}");
    f.data().strays = vec![stray(&at("caidat.exe"), false), stray(&at("anh.jpg"), true), stray(&at("a\u{202e}gpj.exe"), false)];
    let list = f.app.hunt(&Stop::new(false), &|_| ()).unwrap();
    assert_eq!(list.len(), 2, "bộ cài không ký vừa tải về không đáng báo: {list:?}");
    for path in [at("caidat.exe").as_str(), r"C:\Windows\System32\cmd.exe"] {
        assert_eq!(f.app.trash(path), Err(Fail::Gone), "{path}");
    }
    assert!(f.asked().is_empty());
    assert_eq!(f.app.trash(&at("anh.jpg")), Ok(()));
    assert_eq!(f.did(), [format!("trash {}", at("anh.jpg"))]);
    // Mục tìm thấy khi quét cũng bấm tin cậy được, và lần quét sau không cảnh báo nữa.
    let key = &list.iter().find(|x| x.path.ends_with("anh.jpg")).unwrap().risk.as_ref().unwrap().key;
    assert_eq!(f.app.set_trust(key, true), Ok(()));
}

#[test]
fn safety_and_trust() {
    let dir = scratch("trust");
    let f = manage(Some(dir.clone()));
    let run = |v: &str| Finding { kind: "run", place: "HKCU".into(), value: v.into(), ..Default::default() };
    f.data().findings = vec![run("mshta https://example.com/\u{202e}a"), run("notepad")];
    let item = |n: &str, exe: &str| Startup {
        id: format!("user|{n}").into(),
        name: n.into(),
        command: exe.into(),
        path: exe.into(),
        file: unsigned(),
        ..Default::default()
    };
    f.data().startup = vec![item("a", r"C:\x\lsass.exe"), item("b", r"C:\x\b.exe")];
    let got = f.app.safety().unwrap();
    assert_eq!((got.items.len(), got.blind[0]), (2, "exclusions"), "chỉ hai mục đáng xem, và phải nói chỗ chưa kiểm tra được: {got:?}");
    let level = |i: usize, s: &lists::Safety| (s.items[i].kind, level(&s.items[i].risk));
    assert_eq!([level(0, &got), level(1, &got)], [("run", Level::Warn), ("startup", Level::Danger)]);
    let keys: Vec<String> = got.items.iter().map(|x| x.risk.as_ref().unwrap().key.clone()).collect();

    assert_eq!(f.app.set_trust("không có", true), Err(Fail::Gone));
    f.yes.store(false, Relaxed);
    assert_eq!(f.app.set_trust(&keys[0], true), Err(Fail::Cancelled));
    assert!(!f.app.trusted(&keys[0]));
    f.yes.store(true, Relaxed);
    keys.iter().for_each(|k| f.app.set_trust(k, true).unwrap());
    let q = f.asked();
    assert!(q[2].contains(r"C:\x\lsass.exe") && !q[1].contains('\u{202e}'), "phải nêu đúng mục được tin cậy: {q:?}");
    let got = f.app.safety().unwrap();
    assert_eq!([level(0, &got).1, level(1, &got).1], [Level::Calm, Level::Danger], "tin cậy xóa được dấu hiệu thường, không xóa được bằng chứng cứng");
    assert!(got.items[0].risk.as_ref().unwrap().trusted);
    assert!(Fixture::new(Some(dir.clone())).app.trusted(&keys[0]), "phải nhớ sau khi mở lại");
    f.app.set_trust(&keys[0], false).unwrap();
    assert!(!f.app.trusted(&keys[0]) && f.asked().is_empty(), "bỏ tin cậy phải có tác dụng ngay, không cần hỏi");
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, "").unwrap();
    assert_eq!(f.app.set_trust(&keys[0], true), Err(Fail::History));
    assert!(!f.app.trusted(&keys[0]), "không lưu được thì không được nói là đã tin cậy");
}

#[test]
fn telling_about_new_things() {
    let f = Fixture::new(None);
    let bad = rules::Autorun { kind: "startup", name: "a\u{202e}b".to_string() + &"x".repeat(200), cat: Cat::Unknown, ..Default::default() };
    f.app.tell_new(&[]);
    f.app.tell_new(std::slice::from_ref(&bad));
    let told = f.told.lock().unwrap().clone();
    assert!(
        told.len() == 1 && told[0].starts_with("check: ") && !told[0].contains('\u{202e}') && told[0].contains("...") && told[0].contains("chưa xác nhận"),
        "{told:?}"
    );
    f.app.prefs.set("tell.new", "off");
    f.app.tell_new(&[bad]);
    assert_eq!(f.told.lock().unwrap().len(), 1, "đã tắt thông báo mà vẫn báo");
}

#[test]
fn report_offers_only_what_runs() {
    let f = manage(None);
    let path = r"C:\Program Files\A\a.exe";
    let svc = |name: &str, state, pid| Service {
        name: name.into(),
        display: name.into(),
        state,
        start: "auto",
        path: path.into(),
        pid,
        file: signed(false),
        ..Default::default()
    };
    f.data().services = vec![svc("Kho", "running", 50), svc("Tat", "stopped", 0)];
    let id = Id { pid: 50, start: 1 };
    f.rows(vec![Row { id, root: id, name: "a.exe".into(), services: "Kho".into(), mem: 300 << 20, ..Default::default() }]);
    let r = f.app.report().unwrap();
    assert!(r.check.spare.len() == 1 && *r.check.spare[0].id == *"Kho" && r.check.spare[0].mem == 300 << 20, "{:?}", r.check.spare);
    assert!(f.asked().is_empty() && f.did().is_empty(), "kiểm tra không được hỏi hay làm gì");
}

#[test]
fn looking_deeper_asks_first() {
    let f = Fixture::new(None);
    f.yes.store(false, Relaxed);
    assert_eq!(f.app.look_deeper(), Err(Fail::Cancelled));
    assert!(f.did().is_empty() && f.asked().len() == 1);
    f.yes.store(true, Relaxed);
    assert_eq!((f.app.look_deeper(), f.did()), (Ok(()), vec!["deeper".to_string()]));
}

/// Nhật ký bị chương trình khác sửa thì hộp hỏi vẫn phải nói đúng dòng lệnh sắp được thêm lại.
#[test]
fn undoing_a_removed_entry_shows_the_command() {
    let f = Fixture::new(None);
    let command = r"D:\cu\UniKeyNT.exe -min";
    let raw: Vec<u8> = [1, 0, 0, 0].into_iter().chain(command.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let was = crate::sha::hex(&raw);
    let c = Change { kind: "entry".into(), id: "user|UniKey".into(), from: was.clone(), to: "-".into() };
    let id = f.app.history.add(super::history::Entry { title: "Xóa".into(), name: "Tên bịa".into(), changes: vec![c], ..Default::default() }).unwrap();
    assert_eq!(f.app.undo(id), Ok(()));
    let asked = f.asked().join(" ");
    assert!(asked.contains(command) && asked.contains("user|UniKey"), "{asked}");
    assert_eq!(f.did(), [format!("entry user|UniKey {was}")]);
}

#[test]
fn splitting_traffic() {
    let f = Fixture::new(None);
    f.yes.store(false, Relaxed);
    assert_eq!(f.app.split_traffic(true), Err(Fail::Cancelled));
    assert!(f.did().is_empty() && f.asked().len() == 1, "chưa đồng ý thì không được xin quyền quản trị");
    assert_eq!(f.app.split_traffic(false), Ok(()));
    assert!(f.asked().is_empty(), "tắt đi thì không cần hỏi");
    f.yes.store(true, Relaxed);
    assert_eq!(f.app.split_traffic(true), Ok(()));
    assert_eq!(f.did(), ["split false", "split true"]);
}

#[test]
fn turning_off_wsl() {
    let f = Fixture::new(None);
    linux::VM_WAIT.store(100, Relaxed);
    assert_eq!(f.app.turn_off_linux(), Err(Fail::Gone));
    let docker = Row { id: Id { pid: 1, start: 1 }, name: "Docker Desktop.exe".into(), title: "Docker Desktop".into(), path: "x".into(), ..Default::default() };
    let vm = Row { id: Id { pid: 9, start: 9 }, name: "vmmemWSL".into(), mem: 4 << 30, vm_for: vec![docker.id], ..Default::default() };
    f.rows(vec![docker.clone(), vm]);
    f.data().linux = vec!["Ubuntu".into()];
    f.yes.store(false, Relaxed);
    assert_eq!(f.app.turn_off_linux(), Err(Fail::Cancelled));
    let q = f.asked();
    assert!(f.did().is_empty() && q.len() == 1 && q[0].contains("Ubuntu") && q[0].contains("Docker Desktop"), "hộp xác nhận phải nêu thứ sẽ bị dừng: {q:?}");
    // Linux tắt mà Windows không trả RAM: phải hỏi thêm rồi mới khởi động lại dịch vụ, và không được báo là đã xong.
    f.yes.store(true, Relaxed);
    assert_eq!(f.app.turn_off_linux(), Err(Fail::Held));
    let did = f.did();
    assert!(f.asked().len() == 2 && did[0] == "linux off" && did[1] == "run WSLService stopped", "{did:?}");
    assert!(f.app.history.list().is_empty(), "khởi động lại dịch vụ không phải thay đổi cần hoàn tác");
    linux::VM_WAIT.store(5000, Relaxed);
    let app = f.app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        app.publish(State { ready: true, rows: vec![docker], ..Default::default() });
    });
    assert_eq!((f.app.turn_off_linux(), f.asked().len()), (Ok(4 << 30), 1));
}
