//! Phần "Kiểm tra máy" trả lời hai câu: cái gì đang làm máy nặng, và cái gì tắt được mà không hỏng gì. Mọi kết luận đều tính
//! từ số đo trên máy này, không gửi gì ra ngoài.

use super::family::within;
use super::round1;
use super::rules::service_base;
use super::text::among;
use crate::model::*;
use std::collections::{HashMap, HashSet};

pub const USAGE_OVER: i64 = 5 * 60_000; // khoảng lấy trung bình
const USAGE_MIN: i64 = 20_000;

const HEAVY_CPU: f64 = 5.0; // phần trăm cả máy
const HEAVY_GPU: f64 = 30.0; // phần trăm card đồ họa
const HEAVY_MEM: f64 = 8.0; // phần trăm RAM của máy
const HEAVY_DISK: f64 = 10.0; // phần trăm thời gian của ổ
const HEAVY_NET: f64 = (640 << 10) as f64; // khoảng 5 Mbps

// Dưới mức này thì tắt đi cũng không thấy khác, chỉ làm danh sách dài ra.
const WORTH_MEM: u64 = 5 << 20;
const WORTH_CPU: f64 = 0.1;

/// Cộng thêm một nhịp. Lúc mới mở thì chia đều cho cả khoảng đã đo, về sau phần cũ mờ dần.
pub fn add(u: &mut Usage, dt: i64, cpu: f64, gpu: f64, disk: f64, net: f64) {
    let dt = dt.min(10_000); // máy vừa ngủ dậy
    if dt <= 0 {
        return;
    }
    u.span += dt;
    let w = (dt as f64 / u.span as f64).max(1.0 - (-(dt as f64) / (USAGE_OVER / 2) as f64).exp());
    u.cpu += w * (cpu - u.cpu);
    u.gpu += w * (gpu - u.gpu);
    u.disk += w * (disk - u.disk);
    u.net += w * (net - u.net);
}

/// Các dịch vụ của Windows mà máy gia đình thường không cần. Dịch vụ khác của Windows không được đưa vào gợi ý, dù về kỹ
/// thuật là tắt được: lời khuyên sai ở đây đáng ghét hơn là thiếu lời khuyên. SharedAccess và iphlpsvc từng có ở đây, nhưng
/// máy ảo, WSL và điểm phát sóng di động cần chúng để có mạng.
const OPTIONAL: &str = "DiagTrack dmwappushservice MapsBroker RetailDemo Fax RemoteRegistry WerSvc PhoneSvc WMPNetworkSvc lfsvc \
    XblAuthManager XblGameSave XboxNetApiSvc XboxGipSvc SEMgrSvc WpcMonSvc TermService wisvc TrkWks CscService SNMP";

struct Group<'a> {
    head: &'a Row,
    use_: Usage,
    mem: u64,
    window: bool,
    locked: bool,
    vm: bool,  // có máy ảo
    wsl: bool, // máy ảo đó là của WSL
    users: Vec<Id>,
    hosts: usize, // số tiến trình là dịch vụ
    cats: HashSet<Cat>,
    signers: HashSet<Str>,
    strange: bool, // có file chưa rõ nguồn gốc
}

type Groups<'a> = HashMap<Id, Group<'a>>;

/// Phần bộ nhớ của máy ảo WSL. Chỉ xét tên và việc nó không có file, nên chỉ dùng để giải thích và để hiện nút tắt WSL. Nút
/// đó gọi công cụ của Windows chứ không đụng vào tiến trình này, nên mượn tên cũng không lợi dụng được gì.
pub fn is_wsl(r: &Row) -> bool {
    r.path.is_empty() && r.name.eq_ignore_ascii_case("vmmemWSL")
}

/// Xét trạng thái gần nhất cùng danh sách dịch vụ và mục khởi động đã xếp nhóm.
pub fn check(st: &State, services: &[Service], startup: &[Startup]) -> Checkup {
    let mut out = Checkup::default();
    if st.usage.len() != st.rows.len() {
        return out;
    }
    let groups = gather(st);
    let by_pid: HashMap<u32, (&Row, Usage)> = st.rows.iter().zip(&st.usage).map(|(r, u)| (r.id.pid, (r, *u))).collect();
    out.span = groups.values().map(|g| g.use_.span.min(USAGE_OVER) / 1000).max().unwrap_or(0);
    out.heavy = groups.iter().filter_map(|(root, g)| heavy(*root, g, st.machine.mem_total)).collect();
    // Quy về cùng thang phần trăm để thứ ảnh hưởng tới máy nhiều nhất đứng đầu.
    let total = st.machine.mem_total.max(1) as f64;
    let weight = |h: &Heavy| h.cpu + h.gpu / 4.0 + 100.0 * h.mem as f64 / total + h.disk / 2.0;
    out.heavy.sort_by(|a, b| weight(b).total_cmp(&weight(a)).then(a.root.cmp(&b.root)));

    out.spare.extend(services.iter().filter_map(|s| spare_service(s, &by_pid, &groups)));
    out.spare.extend(startup.iter().filter_map(|s| spare_startup(s, &groups)));
    let cost = |x: &Spare| x.cpu * (100 << 20) as f64 + x.mem as f64;
    out.spare.sort_by(|a, b| cost(b).total_cmp(&cost(a)).then_with(|| a.name.cmp(&b.name)));
    out
}

fn gather(st: &State) -> Groups<'_> {
    let mut groups: Groups = HashMap::new();
    for (r, u) in st.rows.iter().zip(&st.usage) {
        let g = groups.entry(r.root).or_insert_with(|| Group {
            head: r,
            use_: Usage::default(),
            mem: 0,
            window: false,
            locked: false,
            vm: false,
            wsl: false,
            users: Vec::new(),
            hosts: 0,
            cats: HashSet::new(),
            signers: HashSet::new(),
            strange: false,
        });
        if r.id == r.root || g.head.id != r.root && r.id.start < g.head.id.start {
            g.head = r;
        }
        g.use_.cpu += u.cpu;
        g.use_.gpu = (g.use_.gpu + u.gpu).min(100.0);
        g.use_.disk = (g.use_.disk + u.disk).min(100.0);
        g.use_.net += u.net;
        g.use_.span = g.use_.span.max(u.span);
        g.mem += r.mem;
        g.window |= !r.window.is_empty();
        g.locked |= r.locked;
        g.wsl |= is_wsl(r);
        // Tên thì ai cũng đặt được, nhưng chỉ tiến trình của nhân Windows mới bị khóa mà không có file.
        g.vm |= r.system && (r.name.to_ascii_lowercase().starts_with("vmmem") || r.microsoft && r.name.eq_ignore_ascii_case("vmwp.exe"));
        g.users.extend(&r.vm_for);
        g.hosts += usize::from(!r.services.is_empty());
        g.strange |= r.cat == Cat::Unknown && !r.path.is_empty();
        g.cats.insert(r.cat);
        g.signers.insert(r.signer.clone());
    }
    groups
}

fn heavy(root: Id, g: &Group, mem_total: u64) -> Option<Heavy> {
    if g.use_.span < USAGE_MIN {
        return None;
    }
    let why: Vec<&str> = [
        ("cpu", g.use_.cpu >= HEAVY_CPU),
        ("gpu", g.use_.gpu >= HEAVY_GPU),
        ("mem", mem_total > 0 && 100.0 * g.mem as f64 / mem_total as f64 >= HEAVY_MEM),
        ("disk", g.use_.disk >= HEAVY_DISK),
        ("net", g.use_.net >= HEAVY_NET),
    ]
    .iter()
    .filter(|x| x.1)
    .map(|x| x.0)
    .collect();
    if why.is_empty() {
        return None;
    }
    // Xét từ điều phải cẩn thận nhất. Một nhóm có lẫn thứ chưa rõ nguồn gốc thì nói về thứ đó trước.
    let say = if g.strange {
        "unknown"
    } else if g.wsl {
        "wsl"
    } else if g.vm {
        "vm"
    } else if g.cats.contains(&Cat::Unknown) {
        "blank" // không có file nào để nói là tốt hay xấu
    } else if g.locked || g.cats.contains(&Cat::Core) {
        "core"
    } else if g.cats.contains(&Cat::Security) {
        "security"
    } else if g.window {
        "yours"
    } else if g.head.cat == Cat::Windows {
        "windows"
    } else {
        "idle"
    };
    Some(Heavy {
        root,
        why,
        users: if say == "wsl" { g.users.clone() } else { Vec::new() },
        say,
        cpu: round1(g.use_.cpu),
        gpu: round1(g.use_.gpu),
        mem: g.mem,
        disk: round1(g.use_.disk),
        net: g.use_.net.round(),
    })
}

fn spare_service(s: &Service, by_pid: &HashMap<u32, (&Row, Usage)>, groups: &Groups) -> Option<Spare> {
    if s.state != "running" || s.locked || s.protected || level(&s.risk) != Level::Calm {
        return None; // mục đáng ngờ có chỗ riêng, không để lẫn vào lời khuyên dọn máy
    }
    let why = match s.cat {
        Cat::Windows if among(OPTIONAL, service_base(&s.name)) => "optional",
        Cat::Background => "updater",
        Cat::App => "app",
        _ => return None,
    };
    let mut x = Spare { kind: "svc", id: s.name.clone(), name: s.display.clone(), path: s.path.clone(), start: s.start, why, ..Default::default() };
    if let Some((r, own)) = by_pid.get(&s.pid) {
        let g = &groups[&r.root];
        x.shared = r.services.matches(", ").count();
        if x.shared > 0 {
            // không biết phần nào là của dịch vụ này
        } else if g.hosts > 1 {
            // Nhóm có nhiều dịch vụ thì mỗi dịch vụ chỉ nhận phần của chính nó, nếu không sẽ đếm trùng.
            (x.cpu, x.mem) = (round1(own.cpu), r.mem);
        } else {
            (x.cpu, x.mem) = (round1(g.use_.cpu), g.mem);
        }
        if g.window || x.shared == 0 && x.mem < WORTH_MEM && x.cpu < WORTH_CPU {
            return None;
        }
    }
    // Ứng dụng đang mở thì đang cần dịch vụ của nó.
    (s.cat == Cat::Windows || !open_near(&s.path, s.file.as_deref(), groups)).then_some(x)
}

fn spare_startup(s: &Startup, groups: &Groups) -> Option<Spare> {
    if !s.enabled || s.from == "wmi" || level(&s.risk) != Level::Calm || s.path.is_empty() {
        return None;
    }
    let why = match s.cat {
        Cat::Background => "updater",
        Cat::App => "app",
        _ => return None,
    };
    let mut x = Spare { kind: "startup", id: s.id.clone(), name: s.name.clone(), path: s.path.clone(), why, ..Default::default() };
    let f = s.file.as_deref();
    if let Some(f) = f.filter(|f| f.valid() && !f.title.is_empty()) {
        x.name = f.title.clone();
    }
    let signer = f.map_or("", |f| &f.sig.signer);
    for (root, g) in groups {
        // Nhiều ứng dụng khai báo một trình khởi chạy nằm cạnh ứng dụng thật, nên so theo thư mục và người ký.
        if g.head.path.is_empty() || g.head.cat == Cat::Unknown {
            continue;
        }
        let same = g.head.path.to_lowercase() == s.path.to_lowercase() || !signer.is_empty() && *g.head.signer == *signer && within(&g.head.path, &s.path);
        if !same {
            continue;
        }
        if g.locked {
            return None; // chính S-ware
        }
        x.cpu += g.use_.cpu;
        x.mem += g.mem;
        x.open |= g.window;
        // Lấy nhóm có trước để kết quả không đổi giữa các lần gọi.
        if x.root.is_none_or(|old| root.start < old.start) {
            x.root = Some(*root);
        }
    }
    x.cpu = round1(x.cpu);
    // Mục không để lại gì đang chạy thì chỉ tốn vài giây lúc đăng nhập, không đáng làm phiền người dùng.
    x.root.is_some().then_some(x)
}

/// Ứng dụng của dịch vụ này có đang mở cửa sổ không.
fn open_near(path: &str, f: Option<&FileInfo>, groups: &Groups) -> bool {
    let Some(f) = f.filter(|f| !path.is_empty() && !f.sig.signer.is_empty()) else { return false };
    groups
        .values()
        .any(|g| g.window && g.signers.contains(&f.sig.signer) && !g.head.path.is_empty() && (within(path, &g.head.path) || within(&g.head.path, path)))
}
