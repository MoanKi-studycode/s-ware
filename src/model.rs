//! Kiểu dữ liệu chung giữa phần lấy mẫu, phần chấm điểm và giao diện.

use crate::json::{Json, obj};
use std::fmt;
use std::sync::Arc;

/// Chuỗi dùng chung. Một tên tiến trình có mặt ở nhiều nơi nên chép con trỏ thay vì chép chữ.
pub type Str = Arc<str>;

/// Nhận ra đúng một tiến trình. Windows cấp lại PID sau khi tiến trình đóng, nên PID đứng riêng có thể trỏ nhầm sang
/// chương trình khác.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub struct Id {
    pub pid: u32,
    pub start: u64, // thời điểm tạo, đơn vị 100 ns như Windows trả về
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}-{}", self.pid, self.start)
    }
}

impl Id {
    pub fn parse(s: &str) -> Option<Id> {
        let (pid, start) = s.split_once('-')?;
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(pid) || !digits(start) {
            return None;
        }
        Some(Id { pid: pid.parse().ok()?, start: start.parse().ok()? })
    }
}

/// Thời gian CPU, đơn vị 100 ns như Windows trả về.
pub type Ticks = i64;
pub const SECOND: Ticks = 10_000_000;

/// Số liệu thô của một tiến trình tại một thời điểm.
#[derive(Clone, Default, Debug)]
pub struct Proc {
    pub id: Id,
    pub parent: u32,
    pub name: Str,
    pub path: Str,
    pub system: bool, // nằm trong thư mục Windows mà người dùng thường không ghi được
    pub guard: bool,  // nằm trong thư mục của phần mềm diệt virus đã đăng ký với Windows
    pub locked: bool, // chỉ xem: dừng nó sẽ làm hỏng phiên Windows
    pub gpu: f64,     // phần trăm card đồ họa trong vài giây gần nhất
    pub cpu_time: Ticks,
    pub mem: u64,     // RAM riêng, tính bằng byte
    pub working: u64, // RAM gồm cả phần dùng chung
    pub commit: u64,  // bộ nhớ đã xin, gồm cả phần nằm trong file trang
    pub read: u64,    // tổng byte đã đọc: đĩa, mạng và đường ống
    pub written: u64,
    pub disk: Option<u64>,        // công ổ đĩa đã làm cho nó, theo đơn vị riêng của Windows; None khi không được xem
    pub net: u64,                 // tổng byte gửi và nhận qua mạng; 0 khi Windows không cho biết
    pub flow: Option<(u64, u64)>, // tổng byte gửi, tổng byte nhận; None khi người dùng chưa bật việc tách hai chiều
    pub threads: u32,
    pub handles: u32,
    pub suspended: bool,
    pub user: Str, // trống khi không có quyền hỏi
    pub arch: &'static str,
    pub elevated: bool,              // chạy bằng quyền quản trị
    pub window: Str,                 // tiêu đề cửa sổ chính, trống khi chạy nền
    pub hung: bool,                  // cửa sổ không phản hồi
    pub services: Str,               // tên các dịch vụ chạy bên trong, cách nhau bằng dấu phẩy
    pub file: Option<Arc<FileInfo>>, // None khi còn đang kiểm tra
    pub side: Arc<Vec<Module>>,      // DLL đã nạp từ chính thư mục của chương trình, khi thư mục đó người dùng ghi được
    pub swapped: bool,               // phần đang chạy không khớp với file trên đĩa
}

/// Một DLL mà tiến trình đã nạp.
#[derive(Clone, Debug)]
pub struct Module {
    pub path: Str,
    pub file: Option<Arc<FileInfo>>,
}

/// Trạng thái chữ ký số.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SigState {
    Valid,
    None,
    Broken,    // file bị sửa sau khi ký, hoặc chứng chỉ đã bị thu hồi
    Untrusted, // có ký nhưng Windows không tin chứng chỉ
    #[default]
    Unknown, // không kiểm tra được
}

impl SigState {
    /// Đã xét xong và không tin được. Không kiểm tra được thì không tính, vì đó không phải bằng chứng xấu.
    pub fn loose(self) -> bool {
        matches!(self, SigState::None | SigState::Untrusted | SigState::Broken)
    }
}

/// Kết quả kiểm tra chữ ký số của một file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Signature {
    pub state: SigState,
    pub signer: Str,     // tên trong chứng chỉ, chỉ để hiển thị
    pub microsoft: bool, // chuỗi chứng chỉ dẫn về đúng gốc của Microsoft
    pub catalog: bool,   // chữ ký nằm trong danh mục của Windows
    pub hardware: bool,  // Microsoft ký cho phần mềm đi kèm driver của hãng khác
    pub package: bool,   // chữ ký của cả gói ứng dụng, nội dung file đã khớp với bản kê
    pub code: u32,       // mã Windows trả về
}

/// Thông tin đọc từ file. title, company và version do file tự khai, ai cũng ghi được, nên chỉ dùng làm tên hiển thị khi
/// chữ ký hợp lệ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileInfo {
    pub title: Str,
    pub company: Str,
    pub version: Str,
    pub size: i64,
    pub modified: i64, // mili giây Unix
    pub package: Str,  // tên gói ứng dụng chứa file này
    pub sig: Signature,
    pub blocked: bool, // driver nằm trong danh sách chặn của Microsoft
}

impl FileInfo {
    pub fn valid(&self) -> bool {
        self.sig.state == SigState::Valid
    }
    pub fn official(&self) -> bool {
        self.valid() && self.sig.microsoft
    }
    /// Tên do file tự khai, chỉ hiện khi có chữ ký bảo đảm.
    pub fn called(&self) -> &str {
        if self.valid() { &self.title } else { "" }
    }
}

/// Disk và Net giữ bộ đếm cộng dồn, engine tính ra tốc độ.
#[derive(Clone, Default, Debug)]
pub struct Disk {
    pub name: Str,
    pub model: Str,
    pub size: u64,
    pub read: u64,
    pub write: u64,
    pub idle: i64, // thời gian rảnh và đồng hồ của ổ, cùng đơn vị
    pub clock: i64,
}

#[derive(Clone, Default, Debug)]
pub struct Net {
    pub name: Str,
    pub model: Str,
    pub wifi: bool,
    pub speed: u64, // bit mỗi giây
    pub recv: u64,
    pub sent: u64,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct CoreTime {
    pub idle: Ticks,
    pub total: Ticks,
}

/// Phần không đổi khi máy đang chạy.
#[derive(Clone, Default, Debug)]
pub struct Hardware {
    pub cpu: Str,
    pub mhz: u32,
    pub cores: usize,
    pub threads: usize,
}

/// Một lần chụp toàn máy.
#[derive(Clone, Default, Debug)]
pub struct Sample {
    pub at: i64, // mili giây Unix
    pub procs: Vec<Proc>,
    pub cpu_idle: Ticks,  // cộng mọi nhân
    pub cpu_total: Ticks, // cộng mọi nhân, gồm cả lúc rảnh
    pub mem_used: u64,
    pub mem_total: u64,
    pub hw: Hardware,
    pub cores: Vec<CoreTime>,
    pub disks: Vec<Disk>,
    pub nets: Vec<Net>,
    pub uptime: i64, // giây
    pub threads: u32,
    pub handles: u32,
    pub commit: u64,
    pub commit_limit: u64,
    pub cached: u64,
    pub paged: u64,
    pub non_paged: u64,
}

/// Một kết nối TCP, hoặc một cổng UDP đang mở.
#[derive(Clone, Debug, PartialEq)]
pub struct Conn {
    pub local: String,
    pub remote: String, // trống khi đang chờ người khác gọi tới, và luôn trống với UDP
    pub state: &'static str,
}

/// Thông tin chỉ hỏi khi người dùng mở một tiến trình.
#[derive(Clone, Debug, Default)]
pub struct Detail {
    pub command: String,
    pub priority: &'static str,
    pub file: Option<Arc<FileInfo>>,
    pub conns: Vec<Conn>,
    pub linux: Option<Vec<String>>, // chỉ có ở máy ảo WSL: các bản Linux đang chạy; None là không hỏi được
}

/// Nhóm của chương trình, dịch vụ, tác vụ và mục khởi động. Mỗi mục thuộc đúng một nhóm.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Cat {
    #[default]
    Pending, // chưa kiểm tra xong chữ ký
    Unknown,    // không ký, chữ ký hỏng hoặc không kiểm tra được
    Core,       // Windows không chạy được nếu thiếu, chỉ xem
    Security,   // phần mềm diệt virus đã đăng ký với Windows và driver
    Remote,     // phần mềm điều khiển từ xa
    Windows,    // của Windows nhưng tắt được
    Background, // trình cập nhật, trình khởi chạy
    App,
}

/// Một dịch vụ Windows.
#[derive(Clone, Debug, Default)]
pub struct Service {
    pub name: Str,
    pub display: Str,
    pub about: Str,
    pub state: &'static str, // running, stopped, paused, pending
    pub pid: u32,
    pub start: &'static str, // auto, delayed, trigger, manual, disabled
    pub user: Str,
    pub path: Str, // DLL bên trong nếu chạy trong svchost.exe
    pub command: Str,
    pub system: bool,
    pub guard: bool,
    pub locked: bool,    // phần lõi của Windows, chỉ xem
    pub protected: bool, // Windows từ chối mọi thay đổi, kể cả từ quản trị viên
    pub cat: Cat,
    pub file: Option<Arc<FileInfo>>,
    pub risk: Option<Arc<Risk>>,
}

/// Một mục tự chạy khi đăng nhập.
#[derive(Clone, Debug, Default)]
pub struct Startup {
    pub id: Str, // nơi khai báo và tên gốc, dạng "user|Tên"
    pub name: Str,
    pub command: Str,
    pub path: Str,
    pub icon: Str,          // file có biểu tượng của ứng dụng, khi path chỉ là trình khởi chạy không có hình
    pub from: &'static str, // user, machine, machine32, folder, folderAll, store, wmi
    pub enabled: bool,
    pub system: bool,
    pub guard: bool,
    pub via: Str,     // trình chạy hộ như rundll32.exe; path là file được chạy hộ
    pub inline: bool, // lệnh viết thẳng cho trình chạy hộ, không có file để kiểm tra
    pub dead: bool,   // chắc chắn chương trình không còn trên máy, nên xóa được mục này
    pub cat: Cat,
    pub file: Option<Arc<FileInfo>>,
    pub risk: Option<Arc<Risk>>,
}

/// Một lệnh mà tác vụ sẽ chạy.
#[derive(Clone, Debug, Default)]
pub struct Step {
    pub command: Str,
    pub program: Str,
    pub via: Str,
    pub inline: bool,
    pub system: bool,
    pub guard: bool,
    pub cat: Cat,
    pub file: Option<Arc<FileInfo>>,
}

/// Một tác vụ theo lịch.
#[derive(Clone, Debug, Default)]
pub struct Task {
    pub main: Step, // lệnh đáng chú ý nhất trong steps, do engine chọn
    pub steps: Vec<Step>,
    pub also: Vec<Str>, // các lệnh còn lại
    pub path: Str,      // "\Thư mục\Tên", định danh duy nhất
    pub state: &'static str,
    pub enabled: bool,
    pub hidden: bool,
    pub author: Str,
    pub about: Str,
    pub triggers: Vec<&'static str>,
    pub user: Str,
    pub elevated: bool,
    pub last_run: i64, // mili giây Unix, 0 nếu chưa chạy
    pub next_run: i64,
    pub last_result: u32,
    pub locked: bool,
    pub risk: Option<Arc<Risk>>,
}

/// Một dấu hiệu đáng chú ý, kèm bằng chứng cụ thể để người dùng tự kiểm chứng.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub key: &'static str,
    pub points: i32,
    pub hard: bool, // bấm "tin cậy" không xóa được
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord)]
pub enum Level {
    #[default]
    Calm, // dưới ngưỡng
    Warn,
    Danger,
}

/// Kết quả chấm điểm. Không sửa sau khi đã gắn vào, vì nhiều luồng cùng đọc.
#[derive(Clone, Debug, Default)]
pub struct Risk {
    pub key: String, // để người dùng bấm tin cậy đúng mục này
    pub score: i32,
    pub level: Level,
    pub trusted: bool,
    pub signs: Vec<Sign>,
}

pub fn level(r: &Option<Arc<Risk>>) -> Level {
    r.as_ref().map_or(Level::Calm, |r| r.level)
}

/// Một chỗ mà mã độc hay bám vào, đọc được trên máy này. Bản thân nó chưa có nghĩa là xấu.
#[derive(Clone, Debug, Default)]
pub struct Finding {
    pub kind: &'static str, // ifeo, winlogon, appinit, com, path, extension, process, policy, hosts, run, service, task, driver
    pub name: Str,
    pub place: Str,
    pub value: String,
    pub path: Str,
    pub via: Str,
    pub system: bool,
    pub shadows: bool, // đăng ký COM của người dùng đè lên đăng ký của máy
    pub file: Option<Arc<FileInfo>>,
    pub risk: Option<Arc<Risk>>,
}

/// Kết quả một lượt soát. blind là những chỗ không đọc được, phải nói rõ cho người dùng.
#[derive(Clone, Debug, Default)]
pub struct Audit {
    pub findings: Vec<Finding>,
    pub blind: Vec<&'static str>,
    pub deep: i64, // lúc soi thêm bằng quyền quản trị, 0 là chưa
}

/// Một phần cứng, hoặc một loại lỗi phần cứng mà Windows đã ghi lại. Trường bằng 0 hoặc None là không biết, không phải là
/// tốt.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub kind: &'static str, // disk, battery, ram, gpu, faults
    pub id: String,
    pub name: String,
    pub state: &'static str, // good, watch, warn, bad, unknown; do engine xét
    pub why: Vec<&'static str>,
    pub model: String,
    pub maker: String,
    pub size: u64,
    pub temp: f64,           // độ C
    pub media: &'static str, // ssd, hdd; với RAM là DDR4, DDR5...
    pub driver: String,

    pub bus: &'static str,
    pub reported: &'static str, // Windows tự đánh giá: good, warn, bad
    pub critical: u8,           // cờ cảnh báo do ổ NVMe tự bật
    pub wear: Option<i64>,      // phần trăm tuổi thọ đã dùng, có thể vượt 100
    pub spare: Option<i64>,
    pub spare_min: i64,
    pub read: u64,
    pub written: u64,
    pub hours: u64,
    pub unsafe_offs: u64, // số lần mất điện đột ngột
    pub errors: u64,
    pub daily: u64, // byte ghi mỗi ngày, đo trong `days` ngày gần nhất
    pub days: i64,
    pub left: i64,    // số ngày ước tính tới khi hết tuổi thọ, theo mức ghi trên
    pub left_on: u64, // số giờ bật máy còn lại, theo mức dùng từ trước tới nay

    pub design: u32, // mWh
    pub full: u32,
    pub cycles: u32,
    pub charge: Option<i64>,
    pub power: &'static str, // charging, plugged, using

    pub slot: String,
    pub speed: u32, // triệu lần truyền mỗi giây
    pub rated: u32,

    pub driver_date: String,
    pub fan: u32,

    pub count: i64, // lỗi đã ghi trong 30 ngày
    pub last: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Health {
    pub parts: Vec<Part>,
    pub blind: Vec<&'static str>,
}

/// Một bước chuyển trạng thái. Hoàn tác là đổi chỗ from và to.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Change {
    pub kind: String, // startup, task, run (dịch vụ chạy hay dừng), mode (kiểu khởi động dịch vụ)
    pub id: String,
    pub from: String,
    pub to: String,
}

impl Change {
    pub fn to_json(&self) -> Json {
        obj([("kind", (&self.kind).into()), ("id", (&self.id).into()), ("from", (&self.from).into()), ("to", (&self.to).into())])
    }
    pub fn from_json(v: &Json) -> Change {
        let t = |k| v.get(k).str().to_string();
        Change { kind: t("kind"), id: t("id"), from: t("from"), to: t("to") }
    }
}

/// Một loại file thừa.
#[derive(Clone, Debug, Default)]
pub struct Junk {
    pub kind: &'static str, // temp, crash, shader, browser, bin
    pub bytes: u64,
    pub files: usize,
    pub kept: u64,         // phần giữ lại vì còn mới hoặc đang được dùng
    pub open: Vec<String>, // trình duyệt đang mở nên bộ nhớ đệm của nó được giữ nguyên
}

/// Một file chạy được nằm ở chỗ mã độc hay nấp.
#[derive(Clone, Debug, Default)]
pub struct Stray {
    pub path: Str,
    pub hidden: bool,
    pub lair: bool,   // nằm ngay trong thư mục dữ liệu, nơi phần mềm bình thường không đặt file chạy
    pub posing: bool, // nội dung là chương trình nhưng mang đuôi tài liệu hoặc ảnh
    pub file: Option<Arc<FileInfo>>,
    pub risk: Option<Arc<Risk>>,
}

/// Một ổ có tên chữ cái.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Volume {
    pub name: Str, // "C:"
    pub label: Str,
    pub total: u64,
    pub free: u64,
    pub system: bool, // ổ chứa Windows
}

/// Một thư mục hoặc file, với chỗ nó đang chiếm trên ổ.
#[derive(Clone, Debug, Default)]
pub struct Place {
    pub name: Str,
    pub dir: bool,
    pub bytes: u64,
    pub files: u64,
    pub at: i64,            // lần sửa gần nhất của file nằm trong đó
    pub inside: Vec<Place>, // chỉ những thứ đủ lớn, xếp từ lớn tới nhỏ
}

/// Kết quả đo một ổ.
#[derive(Clone, Debug, Default)]
pub struct Space {
    pub volume: Volume, // số liệu của ổ lúc đo
    pub root: Place,
    pub blind: usize, // số thư mục không xem được
    pub at: i64,
}

/// Một đợt máy nặng.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Episode {
    pub kind: String, // cpu, mem, disk
    pub start: i64,   // mili giây Unix
    pub end: i64,     // khi live thì là lần đo gần nhất
    pub peak: f64,    // phần trăm
    pub live: bool,
    pub top: Vec<Culprit>,
}

/// Một chương trình góp phần vào đợt đó, tính trung bình cả đợt.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Culprit {
    pub name: String,
    pub path: String,
    pub value: f64, // cpu: phần trăm; mem: byte; disk: byte mỗi giây
}

/// Lý do một việc không làm được. Câu giải thích nằm trong phần ngôn ngữ.
#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    Gone,
    Denied,
    Locked,
    Core,
    Needed,
    Protected,
    ViewOnly,
    Same,
    Changed,
    Refused,
    Slow,
    Off,
    NoDelay,
    Held,
    InUse,
    Declined,
    Cancelled,
    Busy,
    Partial,         // chỉ làm được một phần, phần đó đã nằm trong nhật ký
    History,         // không ghi được đường về nên không làm
    Unsaved,         // không ghi được lựa chọn của người dùng
    NoPick,          // chưa chọn chương trình nào
    Sweeping,        // đang quét hoặc dọn dở
    Stale,           // Thùng rác đã khác lúc quét
    Os(u32, String), // mã lỗi của Windows và chỗ xảy ra
}

impl Fail {
    /// Khóa của câu giải thích, nằm sau "errors.".
    pub fn code(&self) -> &'static str {
        match self {
            Fail::Gone => "gone",
            Fail::Denied => "denied",
            Fail::Locked => "locked",
            Fail::Core => "core",
            Fail::Needed => "needed",
            Fail::Protected => "protected",
            Fail::ViewOnly => "viewonly",
            Fail::Same => "same",
            Fail::Changed => "changed",
            Fail::Refused => "refused",
            Fail::Slow => "slow",
            Fail::Off => "off",
            Fail::NoDelay => "nodelay",
            Fail::Held => "held",
            Fail::InUse => "inuse",
            Fail::Declined => "declined",
            Fail::Cancelled => "cancelled",
            Fail::Busy => "busy",
            Fail::Partial => "partial",
            Fail::History => "history",
            Fail::Unsaved => "unsaved",
            Fail::NoPick => "nopick",
            Fail::Sweeping => "sweeping",
            Fail::Stale => "stale",
            Fail::Os(..) => "failed",
        }
    }
}

/// Ai đã mở chương trình đứng đầu nhóm.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum By {
    You,     // từ màn hình nền, menu Start hoặc thanh tác vụ
    Logon,   // tự chạy ngay sau khi đăng nhập
    Service, // dịch vụ, chạy cả khi chưa đăng nhập
    Task,    // tác vụ theo lịch
    Windows, // Windows tự gọi khi cần
    #[default]
    Gone, // chương trình đã mở nó không còn nữa
}

/// Một tiến trình đã tính xong, sẵn sàng để hiển thị.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub id: Id,
    pub parent: Option<Id>, // None khi tiến trình cha đã đóng
    pub name: Str,
    pub path: Str,
    pub system: bool,
    pub locked: bool,
    pub cpu: f64, // phần trăm trên toàn máy, trung bình vài giây gần nhất
    pub gpu: f64,
    pub mem: u64,
    pub working: u64,
    pub commit: u64,
    pub read: u64, // byte mỗi giây, gồm cả đường ống và thiết bị khác
    pub write: u64,
    pub disk: Option<f64>,        // ước tính phần trăm thời gian ổ đĩa làm việc cho nó; None khi Windows không cho xem
    pub net: u64,                 // byte mỗi giây, cả gửi lẫn nhận
    pub flow: Option<(u64, u64)>, // byte gửi và byte nhận mỗi giây
    pub cpu_time: i64,            // giây
    pub threads: u32,
    pub handles: u32,
    pub suspended: bool,
    pub hung: bool,
    pub user: Str,
    pub arch: &'static str,
    pub elevated: bool,
    pub window: Str,
    pub services: Str,
    pub title: Str, // chỉ có khi chữ ký hợp lệ
    pub signer: Str,
    pub microsoft: bool,
    pub sig: Option<SigState>, // None khi còn đang kiểm tra
    pub cat: Cat,
    pub started: i64, // mili giây Unix
    pub risk: Option<Arc<Risk>>,
    pub root: Id,        // tiến trình đứng đầu nhóm, có thể đã đóng
    pub vm_for: Vec<Id>, // chỉ có ở máy ảo WSL: root của các nhóm đang dùng nó
    pub by: By,          // ai mở nhóm này
}

/// Mức dùng trung bình trong vài phút gần nhất, để không kết luận từ một khoảnh khắc.
#[derive(Clone, Copy, Debug, Default)]
pub struct Usage {
    pub cpu: f64,
    pub gpu: f64,
    pub disk: f64, // 0 khi Windows không cho xem
    pub net: f64,
    pub span: i64, // đã theo dõi được bao nhiêu mili giây
}

/// Một điểm trên biểu đồ hiệu năng.
#[derive(Clone, Debug, Default)]
pub struct Point {
    pub at: i64,
    pub cpu: f64,
    pub mem: f64, // phần trăm
    pub cores: Vec<f32>,
    pub disks: Vec<[f64; 3]>, // phần trăm bận, byte đọc và ghi mỗi giây
    pub nets: Vec<[f64; 2]>,  // byte nhận và gửi mỗi giây
}

impl Point {
    /// Phần trăm bận của ổ đang bận nhất.
    pub fn busiest_disk(&self) -> f64 {
        self.disks.iter().map(|d| d[0]).fold(0.0, f64::max)
    }
}

#[derive(Clone, Debug, Default)]
pub struct DiskInfo {
    pub name: Str,
    pub model: Str,
    pub size: u64,
}

#[derive(Clone, Debug, Default)]
pub struct NetInfo {
    pub name: Str,
    pub model: Str,
    pub wifi: bool,
    pub speed: u64,
}

/// Thông tin chung của máy.
#[derive(Clone, Debug, Default)]
pub struct Machine {
    pub hw: Hardware,
    pub uptime: i64, // giây
    pub procs: usize,
    pub threads: u32,
    pub handles: u32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub commit: u64,
    pub commit_limit: u64,
    pub cached: u64,
    pub paged: u64,
    pub non_paged: u64,
    pub disks: Vec<DiskInfo>,
    pub nets: Vec<NetInfo>,
}

/// Toàn cảnh máy sau khi tính.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub ready: bool, // false khi mới có một lần chụp, chưa tính được CPU
    pub cpu: f64,
    pub machine: Machine,
    pub now: Arc<Point>,
    pub history: Vec<Arc<Point>>, // cũ trước, gồm cả now
    pub rows: Vec<Row>,
    pub usage: Vec<Usage>,  // cùng thứ tự với rows
    pub slow: Vec<Episode>, // các đợt máy nặng vừa bắt đầu, vừa kết thúc, hoặc tới lúc ghi lại
}

/// Một nhóm chương trình đang chiếm nhiều tài nguyên.
#[derive(Clone, Debug, Default)]
pub struct Heavy {
    pub root: Id,
    pub why: Vec<&'static str>, // cpu, gpu, mem, disk, net; thứ tự này cũng là thứ tự hiển thị
    pub users: Vec<Id>,         // root của các nhóm đang dùng máy ảo này
    pub say: &'static str,      // nên làm gì
    pub cpu: f64,               // các số dưới là trung bình vài phút gần nhất, trừ mem là lúc này
    pub gpu: f64,
    pub mem: u64,
    pub disk: f64,
    pub net: f64,
}

/// Một thứ đang chạy nền mà người dùng tắt được.
#[derive(Clone, Debug, Default)]
pub struct Spare {
    pub kind: &'static str, // svc, startup
    pub id: Str,            // mã dùng để đổi trạng thái
    pub name: Str,
    pub path: Str,
    pub why: &'static str,   // optional, updater, app
    pub start: &'static str, // kiểu khởi động, chỉ có ở dịch vụ
    pub root: Option<Id>,    // nhóm đang chạy của nó, để dừng ngay được
    pub cpu: f64,
    pub mem: u64,
    pub shared: usize, // số dịch vụ khác nằm chung tiến trình; khi đó không tính riêng được CPU và RAM
    pub open: bool,    // ứng dụng của nó đang có cửa sổ
}

/// Kết quả lọc những thứ đang tốn máy.
#[derive(Clone, Debug, Default)]
pub struct Checkup {
    pub span: i64, // đã đo được bao nhiêu giây
    pub heavy: Vec<Heavy>,
    pub spare: Vec<Spare>,
    pub linux: Option<Vec<String>>, // các bản Linux đang chạy, chỉ hỏi khi máy ảo WSL đang làm máy nặng
}

/// Nơi sẽ cài S-ware. problem rỗng nghĩa là cài được.
#[derive(Clone, Debug, Default)]
pub struct InstallTarget {
    pub dir: String,
    pub free: u64,
    pub weak: bool, // nằm ngoài Program Files
    pub problem: &'static str,
}
