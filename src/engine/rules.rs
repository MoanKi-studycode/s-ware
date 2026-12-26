//! Bảy nhóm phân loại.

use super::text::{among, base_name};
use crate::model::*;

/// Công cụ điều khiển từ xa hợp pháp mà kẻ lừa đảo hay nhờ nạn nhân cài. Chữ ký của chúng luôn hợp lệ nên phải nhận ra
/// bằng tên file; người dùng tự trả lời "mình có cài nó không".
const REMOTE: &str = "anydesk teamviewer tv_w32 tv_x64 ultraviewer rustdesk screenconnect connectwisecontrol splashtop srserver srservice logmein \
    lmiguardian parsecd supremo aeroadmin ammyy dwagent dwservice remoting_host vncserver winvnc tvnserver radmin rserver3 atera nxservice getscreen \
    meshagent quickassist todesk sunlogin netsupport client32 remoteutilities rutserv";

/// Chỉ để gợi ý nên nhìn tên file là đủ: xếp nhầm một ứng dụng có ký vào nhóm này không gây hại gì.
const BACKGROUND: &str = "update launcher crashpad crashreport crashhandler telemetry softwarereporter adobearm jusched quicklaunch preloader";

/// Các dịch vụ mà dừng hoặc tắt sẽ làm máy không đăng nhập, không khởi động hoặc không dùng được mạng. Dịch vụ theo người
/// dùng có thêm đuôi "_xxxxx".
const CORE_SERVICES: &str = "RpcSs RpcEptMapper DcomLaunch LSM SamSs EventLog EventSystem PlugPlay Power ProfSvc Schedule BFE mpssvc CryptSvc \
    gpsvc BrokerInfrastructure SystemEventsBroker TimeBrokerSvc CoreMessagingRegistrar StateRepository UserManager Winmgmt nsi Dhcp Dnscache \
    NlaSvc netprofm LanmanWorkstation KeyIso VaultSvc TrustedInstaller AppXSvc ClipSVC sppsvc StorSvc Wcmsvc WinHttpAutoProxySvc DeviceInstall \
    camsvc TokenBroker TextInputManagementService Appinfo msiserver";

/// Nằm trong thư mục Windows nhưng thuộc phần bảo vệ máy.
const SAFETY_SERVICES: &str = "WinDefend WdNisSvc MDCoreSvc Sense SecurityHealthService wscsvc webthreatdefsvc webthreatdefusersvc";

/// Các thư mục tác vụ giữ cho Windows cập nhật và khởi động được.
const CORE_TASKS: [&str; 11] = [
    r"updateorchestrator\",
    r"windowsupdate\",
    r"waasmedic\",
    r"servicing\",
    r"tpm\",
    r"bitlocker\",
    r"certificateservicesclient\",
    r"pi\",
    r"registry\",
    r"staterepository\",
    r"windows filtering platform\",
];

/// Những gì cần biết để xếp nhóm một mục bất kỳ.
#[derive(Default, Clone, Copy)]
pub struct Thing<'a> {
    pub path: &'a str,
    pub system: bool, // file nằm trong thư mục được Windows bảo vệ
    pub guard: bool,  // file nằm trong thư mục của phần mềm diệt virus
    pub inline: bool, // chạy lệnh viết thẳng, không có file nào để kiểm tra
    pub core: bool,   // tên nằm trong danh sách thiết yếu; chỉ có giá trị khi file đúng là của Windows
    pub safety: bool, // tên thuộc phần bảo vệ máy của Windows; điều kiện như trên
    pub file: Option<&'a FileInfo>,
}

impl Thing<'_> {
    /// Xét từ trên xuống và dừng ở nhóm đầu tiên khớp.
    pub fn category(&self) -> Cat {
        if self.inline {
            return Cat::Unknown;
        }
        let Some(f) = self.file else { return Cat::Pending };
        if !f.valid() {
            return Cat::Unknown;
        }
        let (name, windows) = (base_name(self.path), f.sig.microsoft && self.system);
        if windows && self.core {
            return Cat::Core;
        }
        let driver = self.system && self.path.to_lowercase().contains(r"\driverstore\filerepository\");
        if self.guard || f.sig.hardware || windows && self.safety || driver {
            return Cat::Security;
        }
        if REMOTE.split_ascii_whitespace().any(|t| name.starts_with(t)) {
            return Cat::Remote;
        }
        if windows {
            return Cat::Windows;
        }
        if BACKGROUND.split(' ').any(|n| name.contains(n)) {
            return Cat::Background;
        }
        Cat::App
    }
}

pub fn of_proc(p: &Proc) -> Cat {
    if p.path.is_empty() {
        // System, Registry là phần của nhân, không có file để kiểm tra. Còn lại thì Windows không cho biết file nào, nên chờ
        // mãi cũng không có chữ ký để xét.
        return if p.locked { Cat::Core } else { Cat::Unknown };
    }
    Thing { path: &p.path, system: p.system, guard: p.guard, core: p.locked, file: p.file.as_deref(), ..Default::default() }.category()
}

/// Bỏ đuôi "_xxxxx" của dịch vụ theo người dùng.
pub fn service_base(name: &str) -> &str {
    match name.rfind('_') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

/// Xếp nhóm một dịch vụ và khóa phần lõi.
pub fn service(s: &mut Service) {
    let listed = |list| among(list, &s.name) || among(list, service_base(&s.name));
    let (core, safety) = (listed(CORE_SERVICES), listed(SAFETY_SERVICES));
    s.cat = Thing { path: &s.path, system: s.system, guard: s.guard, file: s.file.as_deref(), core, safety, inline: false }.category();
    s.locked = locked(s.cat, core);
}

/// Khóa cả mục chưa kiểm tra xong mà tên nằm trong danh sách thiết yếu, để vài giây đầu sau khi mở S-ware không ai tắt
/// nhầm phần lõi.
fn locked(cat: Cat, core: bool) -> bool {
    cat == Cat::Core || cat == Cat::Pending && core
}

/// Xếp nhóm một mục khởi động.
pub fn startup(s: &mut Startup) {
    s.cat = if s.from == "store" && s.path.is_empty() {
        Cat::App // không đọc được gói, nhưng Windows chỉ cài gói đã ký
    } else {
        Thing { path: &s.path, system: s.system, guard: s.guard, inline: s.inline, file: s.file.as_deref(), ..Default::default() }.category()
    };
}

/// Các nhóm theo mức đáng chú ý, cao trước.
const NOTABLE: [Cat; 8] = [Cat::Unknown, Cat::Pending, Cat::Remote, Cat::Background, Cat::App, Cat::Security, Cat::Windows, Cat::Core];

/// Xếp nhóm một tác vụ và khóa phần lõi. Tác vụ có nhiều lệnh thì lấy theo lệnh đáng chú ý nhất, nếu không thì chỉ cần
/// chèn thêm lệnh thứ hai vào tác vụ của Windows là qua mặt được.
pub fn task(t: &mut Task) {
    let path = t.path.to_lowercase();
    let core = path.strip_prefix(r"\microsoft\windows\").is_some_and(|rest| CORE_TASKS.iter().any(|d| rest.starts_with(d)));
    for s in &mut t.steps {
        s.cat = Thing { path: &s.program, system: s.system, guard: s.guard, inline: s.inline, core, file: s.file.as_deref(), safety: false }.category();
    }
    let rank = |s: &Step| NOTABLE.iter().position(|c| *c == s.cat);
    let Some(pick) = (0..t.steps.len()).min_by_key(|i| rank(&t.steps[*i])) else {
        t.main = Step { cat: Cat::Unknown, ..Default::default() };
        t.locked = false;
        return;
    };
    t.main = t.steps[pick].clone();
    t.also = t.steps.iter().enumerate().filter(|(i, _)| *i != pick).map(|(_, s)| s.command.clone()).collect();
    t.locked = locked(t.main.cat, core);
}
