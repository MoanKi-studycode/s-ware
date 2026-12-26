//! Máy Windows đang chạy: các luồng nền và việc chụp toàn máy.

use super::deep::inspect_process;
use super::detail::*;
use super::ffi::*;
use super::identity::Files;
use super::paths::Paths;
use super::procs::*;
use super::reg::Key;
use super::sys::*;
use super::traffic::Tap;
use super::window::{Shown, windows};
use super::{perf, services};
use crate::engine::text::among;
use crate::model::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

/// Phần không đổi trong suốt đời một tiến trình, chỉ hỏi Windows một lần.
#[derive(Default)]
pub struct Info {
    pub name: Str,
    pub path: Str,
    nt: String,
    system: bool,
    locked: bool,
    guard: bool,
    sid: String,
    arch: &'static str,
    elevated: bool,
    file: Option<Arc<FileInfo>>,
    seen: u64,
    look: Option<Instant>, // lần soi bộ nhớ kế tiếp
    side: Arc<Vec<Module>>,
    side_nt: Vec<String>,
    swapped: bool,
    disk: u64,
    net: u64,
    no_energy: bool, // tài khoản này không hỏi được, khỏi thử lại mỗi nhịp
}

#[derive(Default)]
struct Shared {
    known: HashMap<Id, Info>,
    names: HashMap<String, Str>, // mã tài khoản -> tên, trống khi đang hỏi
    services: HashMap<u32, Str>,
    guards: Vec<String>, // thư mục của phần mềm diệt virus
}

/// Gọi được từ mọi luồng.
pub struct Machine {
    shared: Mutex<Shared>,
    pub files: Arc<Files>,
    sids: SyncSender<String>,
    disks: Arc<perf::Disks>,
    gpu: Arc<perf::Gpu>,
    pub(super) deeper: Mutex<Option<Audit>>, // chỉ có khi người dùng đã soi bằng quyền quản trị
    tap: Mutex<Option<Tap>>,                 // chỉ có khi người dùng bật tách hai chiều mạng
    /// Không có ai đang nhìn S-ware. Suy ra từ nhịp lấy mẫu: có người xem thì 2 giây một lần, không thì 5 giây.
    quiet: Arc<AtomicBool>,
}

/// Phần chỉ dùng trong luồng lấy mẫu.
pub struct Sampler {
    m: Arc<Machine>,
    list: List,
    cores: Blob,
    usage: Blob,
    wins: HashMap<u32, Shown>,
    drives: Drives,
    turn: u64,
    out: Sample,
}

/// Tiến trình mà dừng hoặc treo sẽ làm hỏng phiên Windows. Chỉ xét khi file nằm đúng thư mục hệ thống, nếu không thì kẻ xấu
/// chỉ cần đặt tên svchost.exe là không ai dừng được.
const CORE: &str = "smss.exe csrss.exe wininit.exe winlogon.exe services.exe lsass.exe lsaiso.exe dwm.exe fontdrvhost.exe svchost.exe";

impl Machine {
    pub fn new() -> Arc<Machine> {
        let quiet = Arc::new(AtomicBool::new(true));
        let (sids, todo) = sync_channel::<String>(64);
        let names = [("S-1-5-18", "SYSTEM"), ("S-1-5-19", "LOCAL SERVICE"), ("S-1-5-20", "NETWORK SERVICE")];
        let m = Arc::new(Machine {
            shared: Mutex::new(Shared { names: names.map(|(k, v)| (k.into(), v.into())).into(), ..Default::default() }),
            files: Files::new(quiet.clone()),
            sids,
            disks: Arc::default(),
            gpu: Arc::default(),
            deeper: Mutex::default(),
            tap: Mutex::default(),
            quiet,
        });
        let (disks, gpu) = (m.disks.clone(), m.gpu.clone());
        spawn(move || disks.watch());
        spawn(move || gpu.watch());
        let me = m.clone();
        spawn(move || {
            for sid in todo {
                let name = account_name(&sid).unwrap_or_else(|| sid.clone());
                me.shared.lock().unwrap().names.insert(sid, name.into());
            }
        });
        for work in [Machine::watch_services, Machine::watch_guards, Machine::watch_deep] {
            let me = m.clone();
            spawn(move || work(&me));
        }
        m
    }

    pub fn sampler(self: &Arc<Self>) -> Sampler {
        Sampler {
            m: self.clone(),
            list: List::new(),
            cores: Blob::new(256 * 48),
            usage: Blob::new(512),
            wins: HashMap::new(),
            drives: Drives::load(),
            turn: 0,
            out: Sample { hw: perf::hardware(), ..Default::default() },
        }
    }

    /// Nhớ dịch vụ nào chạy trong tiến trình nào, để phân biệt các svchost.exe với nhau.
    fn watch_services(&self) {
        loop {
            if let Ok(list) = services::manager().and_then(|m| services::list(&m)) {
                let mut by: HashMap<u32, Vec<String>> = HashMap::new();
                for s in list.into_iter().filter(|s| s.pid != 0) {
                    by.entry(s.pid).or_default().push(s.display);
                }
                let names = by.into_iter().map(|(pid, mut l)| {
                    l.sort();
                    (pid, l.join(", ").into())
                });
                let names = names.collect();
                self.shared.lock().unwrap().services = names;
            }
            // Không ai xem thì một phút đọc lại một lần là đủ.
            for i in 0..12 {
                sleep(Duration::from_secs(5));
                if i >= 2 && !self.quiet.load(Ordering::Relaxed) {
                    break;
                }
            }
        }
    }

    fn watch_guards(&self) {
        loop {
            let dirs = guard_dirs(&Paths::new());
            {
                let mut s = self.shared.lock().unwrap();
                for i in s.known.values_mut() {
                    i.guard = in_guard(&dirs, &i.nt);
                }
                s.guards = dirs;
            }
            sleep(Duration::from_secs(600));
        }
    }

    /// Soi từng tiến trình một lần khi nó đã chạy được vài giây, rồi thỉnh thoảng soi lại. Mỗi lượt chỉ làm vài tiến trình để
    /// máy không bị giật.
    fn watch_deep(&self) {
        const SETTLE: Duration = Duration::from_secs(8);
        const AGAIN: Duration = Duration::from_secs(15 * 60);
        const BATCH: usize = 12;
        loop {
            let now = Instant::now();
            let mut jobs = vec![];
            for (id, i) in &mut self.shared.lock().unwrap().known {
                if i.locked || i.nt.is_empty() || id.pid == std::process::id() {
                    continue;
                }
                match i.look {
                    None => i.look = Some(now + SETTLE),
                    Some(at) if now >= at && jobs.len() < BATCH => {
                        i.look = Some(now + AGAIN);
                        jobs.push((*id, i.nt.clone()));
                    }
                    _ => {}
                }
            }
            for (id, nt) in jobs {
                let (side, swapped) = inspect_process(id, &nt);
                let drives = if side.is_empty() { Drives::default() } else { Drives::load() };
                if let Some(i) = self.shared.lock().unwrap().known.get_mut(&id) {
                    i.swapped = swapped;
                    if i.side_nt != side {
                        i.side = Arc::new(side.iter().map(|nt| Module { path: drives.dos(nt).into(), file: None }).collect());
                        i.side_nt = side;
                    }
                }
            }
            sleep(Duration::from_secs(2));
        }
    }

    /// Tên của một tài khoản. Trống khi còn đang hỏi.
    fn user_name(&self, names: &mut HashMap<String, Str>, sid: &str) -> Str {
        if sid.is_empty() {
            return "".into();
        }
        if let Some(name) = names.get(sid) {
            return name.clone();
        }
        if self.sids.try_send(sid.into()).is_ok() {
            names.insert(sid.into(), "".into());
        }
        "".into()
    }

    pub fn account(&self, sid: &str) -> Str {
        self.user_name(&mut self.shared.lock().unwrap().names, sid)
    }

    /// Những gì cần biết về file của một dịch vụ, tác vụ hoặc mục khởi động để xếp nhóm: file, nằm trong thư mục Windows,
    /// nằm trong thư mục của phần mềm diệt virus.
    pub fn origin(&self, p: &Paths, path: &str) -> (Option<Arc<FileInfo>>, bool, bool) {
        let nt = p.drives.nt(path);
        let guard = in_guard(&self.shared.lock().unwrap().guards, &nt);
        (self.files.of(&nt), in_system(&WINDOWS_NT, &nt), guard)
    }

    /// Có tiến trình nào mang tên file này không.
    pub fn running(&self, exe: &str) -> bool {
        self.shared.lock().unwrap().known.values().any(|i| i.name.eq_ignore_ascii_case(exe))
    }

    /// Có tiến trình nào đang chạy từ file này không.
    pub fn running_from(&self, path: &str) -> bool {
        let low = path.to_lowercase();
        self.shared.lock().unwrap().known.values().any(|i| i.path.to_lowercase() == low)
    }

    pub fn services(&self) -> Result<Vec<Service>, Fail> {
        let p = Paths::new();
        let mut list = services::all(&p)?;
        for s in &mut list {
            (s.file, s.system, s.guard) = self.origin(&p, &s.path);
        }
        Ok(list)
    }

    /// Bật hoặc tắt việc đếm riêng byte gửi và byte nhận. Bật thì Windows hỏi quyền quản trị.
    pub fn split(&self, on: bool) -> Result<(), Fail> {
        let tap = if on { Some(Tap::start()?) } else { None };
        *self.tap.lock().unwrap() = tap;
        Ok(())
    }

    /// Phần chỉ cần khi người dùng mở xem một tiến trình.
    pub fn detail(&self, id: Id) -> Result<Detail, Fail> {
        let (nt, locked) = self.shared.lock().unwrap().known.get(&id).map(|i| (i.nt.clone(), i.locked)).ok_or(Fail::Gone)?;
        let mut d = Detail { conns: connections(id.pid), file: self.files.get(&nt), ..Default::default() };
        // Dòng lệnh nằm trong bộ nhớ của tiến trình đó. Không đọc bộ nhớ của phần lõi Windows, nhất là lsass.exe.
        if !locked {
            match open_process(id, QUERY) {
                Ok(h) => (d.priority, d.command) = (priority(&h), command_line(&h)),
                Err(Fail::Gone) => return Err(Fail::Gone),
                Err(_) => {} // không đủ quyền thì vẫn hiện những gì có
            }
        }
        Ok(d)
    }
}

impl Sampler {
    pub fn sample(&mut self) -> Result<&Sample, Fail> {
        let m = self.m.clone();
        self.list.load()?;
        self.turn += 1;
        let now = now_ms();
        m.quiet.store(now - self.out.at > 3500, Ordering::Relaxed);
        self.out.at = now;
        self.out.procs.clear();
        windows(&mut self.wins);
        let none = Shown::default();
        let mut tap = m.tap.lock().unwrap();
        tap.take_if(|t| !t.alive()); // bên đếm đã thoát thì thà không có số còn hơn hiện số đứng im
        {
            let mut guard = m.shared.lock().unwrap();
            let Shared { known, names, services, guards } = &mut *guard;
            let Sampler { list, wins, drives, out, usage, turn, .. } = self;
            list.each(|p| {
                if p.id.pid == 0 {
                    return; // "System Idle Process" là thời gian rảnh, không phải chương trình
                }
                let i = known.entry(p.id).or_insert_with(|| describe(&p, drives, guards, &m.files));
                i.seen = *turn;
                if i.file.is_none() {
                    i.file = m.files.get(&i.nt);
                }
                if i.side.iter().any(|s| s.file.is_none()) {
                    let side = Arc::make_mut(&mut i.side);
                    for (s, nt) in side.iter_mut().zip(&i.side_nt).filter(|(s, _)| s.file.is_none()) {
                        s.file = m.files.get(nt);
                    }
                }
                traffic(p.id.pid, i, usage);
                let w = wins.get(&p.id.pid).unwrap_or(&none);
                out.procs.push(Proc {
                    id: p.id,
                    parent: p.parent,
                    name: i.name.clone(),
                    path: i.path.clone(),
                    system: i.system,
                    guard: i.guard,
                    locked: i.locked,
                    gpu: m.gpu.of(p.id.pid),
                    cpu_time: p.cpu as i64,
                    mem: p.mem,
                    working: p.working,
                    commit: p.commit,
                    read: p.read,
                    written: p.written,
                    disk: (!i.no_energy).then_some(i.disk),
                    net: i.net,
                    flow: tap.as_ref().map(|t| t.of(p.id.pid)),
                    threads: p.threads,
                    handles: p.handles,
                    suspended: p.suspended,
                    user: m.user_name(names, &i.sid),
                    arch: i.arch,
                    elevated: i.elevated,
                    window: w.title.clone(),
                    hung: w.hung,
                    services: services.get(&p.id.pid).cloned().unwrap_or_default(),
                    file: i.file.clone(),
                    side: i.side.clone(),
                    swapped: i.swapped,
                });
            })?;
            known.retain(|_, i| i.seen == *turn);
        }
        perf::totals(&mut self.out, &mut self.cores)?;
        m.disks.read(&mut self.out.disks);
        perf::read_nets(&mut self.out.nets);
        Ok(&self.out)
    }
}

fn describe(p: &Raw, drives: &mut Drives, guards: &[String], files: &Files) -> Info {
    let pid = p.id.pid;
    let mut i = Info { name: decode(p.name).into(), ..Default::default() };
    let nt = image_path(pid);
    if nt.starts_with(r"\Device\") {
        let mut path = drives.dos(&nt);
        if path == nt {
            *drives = Drives::load(); // có thể vừa cắm thêm ổ
            path = drives.dos(&nt);
        }
        files.recheck(&nt);
        i.path = path.into();
        i.nt = nt;
    }
    i.system = in_system(&WINDOWS_NT, &i.nt);
    i.guard = in_guard(guards, &i.nt);
    i.locked = pid == 4
        || p.parent == 4 && i.path.is_empty() // nhân Windows, Registry, Memory Compression
        || pid == std::process::id() // thoát S-ware bằng khay hệ thống
        || i.system && among(CORE, &i.name.to_lowercase());
    let who = identity(pid);
    (i.sid, i.arch, i.elevated) = (who.sid, who.arch, who.elevated);
    i
}

/// Hỏi tổng số byte một tiến trình đã gửi và nhận, và công ổ đĩa đã làm cho nó. Windows giữ sẵn các số này để tính pin, và là
/// cách duy nhất không cần quyền quản trị. Số byte mạng không tách riêng chiều gửi với chiều nhận.
fn traffic(pid: u32, i: &mut Info, buf: &mut Blob) {
    const CLASS_ENERGY: u32 = 76;
    const OFF_DISK: usize = 64;
    const OFF_NETWORK: usize = 88;
    const OFF_MOBILE: usize = 96;
    if i.no_energy {
        return;
    }
    let mut n = 0;
    let ok = open_pid(pid, QUERY).is_some_and(|h| unsafe { NtQueryInformationProcess(h.0, CLASS_ENERGY, buf.ptr().cast(), buf.len() as u32, &mut n) } == 0);
    if !ok || (n as usize) < OFF_MOBILE + 8 {
        i.no_energy = true;
        return;
    }
    i.disk = u64at(buf.bytes(), OFF_DISK);
    i.net = u64at(buf.bytes(), OFF_NETWORK) + u64at(buf.bytes(), OFF_MOBILE);
}

/// Thư mục của phần mềm diệt virus, dạng đường dẫn thiết bị viết thường, có dấu \ ở cuối.
fn guard_dirs(p: &Paths) -> Vec<String> {
    // Nơi Windows ghi các phần mềm diệt virus đã đăng ký. Chỉ quản trị viên ghi được.
    const REGISTERED: &str = r"SOFTWARE\Microsoft\Security Center\Provider\Av";
    let mut found = vec![
        format!(r"{}\Microsoft\Windows Defender", p.var("programdata")),
        format!(r"{}\Windows Defender", p.var("programfiles")),
        format!(r"{}\Windows Defender Advanced Threat Protection", p.var("programfiles")),
    ];
    if let Some(k) = Key::open(HKLM, REGISTERED) {
        for av in k.keys().iter().filter_map(|id| Key::open(k.0, id)) {
            for name in ["PRODUCTEXE", "REPORTINGEXE"] {
                let exe = av.text(name);
                if exe.contains(r":\") {
                    found.push(dir_of(&p.program(&format!("\"{}\"", exe.trim_matches('"')))).into());
                }
            }
        }
    }
    // Thư mục quá rộng như "C:\Program Files" sẽ biến mọi chương trình thành phần mềm diệt virus.
    found.retain(|d| d.matches('\\').count() >= 2 && !d.eq_ignore_ascii_case(&SYS_DIR));
    found.iter().map(|d| p.drives.nt(d)).filter(|nt| !nt.is_empty()).map(|nt| nt.to_lowercase() + r"\").collect()
}

fn in_guard(dirs: &[String], nt: &str) -> bool {
    let low = nt.to_lowercase();
    dirs.iter().any(|d| low.starts_with(d.as_str()))
}
