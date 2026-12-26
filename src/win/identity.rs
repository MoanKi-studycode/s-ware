//! Chữ ký số, chứng chỉ gốc và thông tin phiên bản của file.

use super::blocklist::{Facts, blocked_driver, is_driver};
use super::ffi::*;
use super::package::{check_package, package_dir};
use super::sys::*;
use crate::model::{FileInfo, SigState, Signature};
use crate::sha::hex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};

/// Đổi mã của Windows thành trạng thái. Mã lạ thì ghi "không rõ", không kết luận là xấu.
fn sig_state(code: u32) -> SigState {
    match code {
        0 => SigState::Valid,
        // Không có chữ ký, dạng file lạ, không có bộ kiểm tra.
        0x800B0100 | 0x800B0003 | 0x800B0001 => SigState::None,
        // Nội dung không khớp, chứng chỉ bị thu hồi, bị cấm, chữ ký hỏng.
        0x80096010 | 0x800B010C | 0x800B0111 | 0x80096004 => SigState::Broken,
        // Gốc lạ, chuỗi chứng chỉ đứt, hết hạn.
        0x800B0109 | 0x800B010A | 0x800B0101 => SigState::Untrusted,
        _ => SigState::Unknown,
    }
}

/// Loại các chứng chỉ do Microsoft cấp cho file của hãng khác. Chỉ gọi khi chuỗi chứng chỉ đã dẫn về đúng gốc Microsoft; lúc
/// đó tên do Microsoft đặt nên mới tin được.
fn own_microsoft(signer: &str) -> bool {
    signer.starts_with("Microsoft ") && !signer.contains("Hardware Compatibility") && !signer.contains("3rd Party")
}

/// Mọi thứ đọc được từ một chữ ký.
#[derive(Default)]
pub struct Verified {
    pub sig: Signature,
    pub root: bool,         // chuỗi chứng chỉ dẫn về gốc của Microsoft, dù người ký là hãng khác
    pub certs: Vec<String>, // mã băm của từng chứng chỉ trong chuỗi
}

/// Kiểm tra chữ ký trong file, rồi tới danh mục của Windows. Hầu hết file hệ thống không mang chữ ký bên trong mà được ký qua
/// danh mục.
fn check_signature(h: &Handle, path: &str) -> Verified {
    let mut out = verify_file(h, path);
    if out.sig.state != SigState::None {
        return out;
    }
    let name = wide(path);
    for alg in ["SHA256", "SHA1"] {
        let Some(admin) = Admin::open(alg) else { continue };
        let Some(hash) = admin.hash(h) else { continue };
        unsafe {
            let cat = CryptCATAdminEnumCatalogFromHash(admin.0, hash.as_ptr(), hash.len() as u32, 0, 0);
            if cat == 0 {
                continue;
            }
            let mut info = CatalogInfo { size: size_of::<CatalogInfo>() as u32, file: [0; 260] };
            let found = CryptCATCatalogInfoFromContext(cat, &mut info, 0) != 0;
            if found {
                let tag = wide(&hex(&hash).to_uppercase());
                let c = TrustCatalog {
                    size: size_of::<TrustCatalog>() as u32,
                    version: 0,
                    catalog: info.file.as_ptr(),
                    tag: tag.as_ptr(),
                    member: name.as_ptr(),
                    file: h.0,
                    hash: hash.as_ptr(),
                    hash_size: hash.len() as u32,
                    context: 0,
                    admin: admin.0,
                };
                const IN_CATALOG: u32 = 2;
                out = verify(IN_CATALOG, (&raw const c).cast());
                out.sig.catalog = true;
            }
            CryptCATAdminReleaseCatalogContext(admin.0, cat, 0);
            if found {
                break;
            }
        }
    }
    out
}

/// Chữ ký nằm ngay trong file.
pub fn verify_file(h: &Handle, path: &str) -> Verified {
    const IN_FILE: u32 = 1;
    let name = wide(path);
    let f = TrustFile { size: size_of::<TrustFile>() as u32, path: name.as_ptr(), file: h.0, subject: 0 };
    verify(IN_FILE, (&raw const f).cast())
}

fn verify(choice: u32, info: *const std::ffi::c_void) -> Verified {
    const NO_UI: u32 = 2;
    const NO_REVOCATION: u32 = 0;
    const OPEN: u32 = 1;
    const CLOSE: u32 = 2;
    const CACHE_ONLY: u32 = 0x1000; // không tải gì từ Internet khi người dùng chưa bấm
    // WINTRUST_ACTION_GENERIC_VERIFY_V2
    const ACTION: Guid = Guid(0xaac56b, 0xcd44, 0x11d0, [0x8c, 0xc2, 0, 0xc0, 0x4f, 0xc2, 0x95, 0xee]);
    let mut d = TrustData {
        size: size_of::<TrustData>() as u32,
        policy: 0,
        sip: 0,
        ui: NO_UI,
        revocation: NO_REVOCATION,
        choice,
        info,
        action: OPEN,
        state: 0,
        url: 0,
        flags: CACHE_ONLY,
        context: 0,
        settings: 0,
    };
    let mut out = Verified::default();
    unsafe {
        let code = WinVerifyTrust(INVALID, &ACTION, &mut d);
        out.sig.code = code;
        out.sig.state = sig_state(code);
        if let Some((chain, signer)) = signer_of(d.state) {
            out.root = out.sig.state == SigState::Valid && microsoft_root(chain);
            out.sig.microsoft = out.root && own_microsoft(&signer);
            out.sig.hardware = out.root && signer.contains("Hardware Compatibility");
            out.sig.signer = signer.into();
        }
        out.certs = chain_of(d.state);
        d.action = CLOSE;
        WinVerifyTrust(INVALID, &ACTION, &mut d);
    }
    out
}

unsafe fn prov_signer(state: H) -> *const ProvSigner {
    if state == 0 {
        return std::ptr::null();
    }
    unsafe {
        let prov = WTHelperProvDataFromStateData(state);
        if prov.is_null() { std::ptr::null() } else { WTHelperGetProvSignerFromChain(prov, 0, 0, 0) }
    }
}

unsafe fn signer_of(state: H) -> Option<(P, String)> {
    const SIMPLE_NAME: u32 = 4;
    unsafe {
        let s = prov_signer(state).as_ref()?;
        let c = WTHelperGetProvCertFromChain(s, 0).as_ref()?;
        let mut buf = [0u16; 256];
        let n = CertGetNameStringW(c.cert, SIMPLE_NAME, 0, 0, buf.as_mut_ptr(), buf.len() as u32);
        (n > 1).then(|| (s.chain, from_wide(&buf)))
    }
}

/// Mã băm phần được ký của từng chứng chỉ trong chuỗi.
unsafe fn chain_of(state: H) -> Vec<String> {
    const SIGNATURE_HASH: u32 = 15;
    let mut out = vec![];
    unsafe {
        let Some(s) = prov_signer(state).as_ref() else { return out };
        for i in 0..s.cert_count.min(16) {
            let Some(c) = WTHelperGetProvCertFromChain(s, i).as_ref() else { break };
            let mut sum = [0u8; 64];
            let mut n = sum.len() as u32;
            if CertGetCertificateContextProperty(c.cert, SIGNATURE_HASH, sum.as_mut_ptr(), &mut n) != 0 {
                out.push(hex(&sum[..(n as usize).min(sum.len())]));
            }
        }
    }
    out
}

/// Hỏi Windows xem chuỗi chứng chỉ có kết thúc ở khóa gốc của Microsoft không. Windows so bằng khóa công khai, nên thêm chứng
/// chỉ gốc giả vào máy cũng không qua được.
unsafe fn microsoft_root(chain: P) -> bool {
    const POLICY_MICROSOFT_ROOT: usize = 7;
    const APPLICATION_ROOTS: u32 = 0x0002_0000;
    !chain.is_null()
        && [0, APPLICATION_ROOTS].into_iter().any(|flags| {
            let para = PolicyPara { size: size_of::<PolicyPara>() as u32, flags, extra: 0 };
            let mut st = PolicyStatus { size: size_of::<PolicyStatus>() as u32, ..Default::default() };
            unsafe { CertVerifyCertificateChainPolicy(POLICY_MICROSOFT_ROOT, chain, &para, &mut st) != 0 && st.err == 0 }
        })
}

/// Bộ tính mã băm Authenticode: bỏ qua phần chữ ký, nên ký lại một file không làm mã băm khác đi.
pub struct Admin(H);

impl Admin {
    pub fn open(alg: &str) -> Option<Admin> {
        let mut h = 0;
        (unsafe { CryptCATAdminAcquireContext2(&mut h, 0, wide(alg).as_ptr(), 0, 0) } != 0).then_some(Admin(h))
    }
    pub fn hash(&self, h: &Handle) -> Option<Vec<u8>> {
        let mut out = vec![0; 64];
        let mut n = out.len() as u32;
        h.rewind();
        if unsafe { CryptCATAdminCalcHashFromFileHandle2(self.0, h.0, &mut n, out.as_mut_ptr(), 0) } == 0 || n == 0 || n as usize > out.len() {
            return None;
        }
        out.truncate(n as usize);
        Some(out)
    }
}

impl Drop for Admin {
    fn drop(&mut self) {
        unsafe { CryptCATAdminReleaseContext(self.0, 0) };
    }
}

/// Phần thông tin phiên bản mà file tự khai.
pub struct Version {
    buf: Vec<u8>,
    langs: Vec<String>,
}

impl Version {
    pub fn open(path: &str) -> Option<Version> {
        let path = wide(path);
        let n = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut()) };
        if n == 0 || n > 1 << 20 {
            return None;
        }
        let mut v = Version { buf: vec![0; n as usize], langs: vec![] };
        if unsafe { GetFileVersionInfoW(path.as_ptr(), 0, n, v.buf.as_mut_ptr()) } == 0 {
            return None;
        }
        let t = v.get(r"\VarFileInfo\Translation");
        if t.len() >= 4 {
            v.langs = vec![format!("{:04x}{:04x}", u16at(t, 0), u16at(t, 2))];
        }
        v.langs.extend(["040904b0", "040904e4", "000004b0"].map(String::from));
        Some(v)
    }

    fn get(&self, key: &str) -> &[u8] {
        let (mut p, mut n) = (std::ptr::null(), 0);
        let ok = unsafe { VerQueryValueW(self.buf.as_ptr(), wide(key).as_ptr(), &mut p, &mut n) } != 0;
        let at = (p as usize).wrapping_sub(self.buf.as_ptr() as usize);
        if ok && at < self.buf.len() { &self.buf[at..] } else { &[] }
    }

    pub fn text(&self, key: &str) -> String {
        let read = |lang| text_z(self.get(&format!(r"\StringFileInfo\{lang}\{key}"))).trim().to_string();
        self.langs.iter().map(read).find(|s| !s.is_empty()).unwrap_or_default()
    }

    /// Số phiên bản dạng nhị phân, thứ mà danh sách chặn của Microsoft dùng để so sánh.
    pub fn fixed(&self) -> u64 {
        let b = self.get(r"\"); // VS_FIXEDFILEINFO
        (u32at(b, 8) as u64) << 32 | u32at(b, 12) as u64
    }
}

fn unknown(code: u32) -> Arc<FileInfo> {
    Arc::new(FileInfo { sig: Signature { code, ..Default::default() }, ..Default::default() })
}

/// Đọc một file. Trả lại old nếu kích thước và thời điểm sửa không đổi.
pub fn inspect(nt: &str, old: Option<Arc<FileInfo>>) -> Arc<FileInfo> {
    if nt.is_empty() || on_network(nt) {
        return unknown(0);
    }
    let Some(h) = open_nt(nt) else { return unknown(last_error()) };
    let Some(st) = h.stat() else { return unknown(last_error()) };
    let mut f = FileInfo {
        size: (st.size_high as i64) << 32 | st.size_low as i64,
        modified: unix_ms(st.written.get()),
        ..Default::default()
    };
    if let Some(old) = old
        && old.size == f.size
        && old.modified == f.modified
        && old.sig.state != SigState::Unknown
    {
        return old;
    }
    let path = format!(r"\\?\GLOBALROOT{nt}");
    if let Some(v) = Version::open(&path) {
        (f.title, f.company, f.version) = (v.text("FileDescription").into(), v.text("CompanyName").into(), v.text("FileVersion").into());
    }
    let seen = check_signature(&h, &path);
    f.sig = seen.sig;
    if is_driver(nt) {
        f.blocked = blocked_driver(&h, &path, Facts { certs: seen.certs, signer: f.sig.signer.to_string(), ..Default::default() });
    }
    if let Some((dir, inside, name)) = package_dir(nt) {
        f.package = name.into();
        // Chữ ký riêng của file có thể không kiểm tra được khi máy thiếu chứng chỉ trung gian; chữ ký của gói vẫn bảo đảm được
        // nội dung.
        if f.sig.state != SigState::Valid {
            let sig = check_package(dir, inside, &h);
            if sig.state == SigState::Valid || f.sig.state == SigState::None {
                f.sig = sig;
            }
        }
    }
    Arc::new(f)
}

#[derive(Default)]
struct Entry {
    info: Option<Arc<FileInfo>>,
    fresh: bool, // false: phải xem lại file có đổi không trước khi dùng kết quả cũ
    asked: bool,
}

/// Kiểm tra chữ ký ở luồng nền và nhớ kết quả, để vòng lấy mẫu không phải chờ đĩa.
pub struct Files {
    known: Mutex<HashMap<String, Entry>>, // khóa là đường dẫn thiết bị viết thường
    jobs: SyncSender<String>,
}

impl Files {
    pub fn new(quiet: Arc<AtomicBool>) -> Arc<Files> {
        let (jobs, todo) = sync_channel(4096);
        let files = Arc::new(Files { known: Mutex::default(), jobs });
        let f = files.clone();
        std::thread::spawn(move || f.work(todo, quiet));
        files
    }

    /// None khi chưa có kết quả; khi đó file được xếp vào hàng chờ kiểm tra.
    pub fn get(&self, nt: &str) -> Option<Arc<FileInfo>> {
        if nt.is_empty() {
            return None;
        }
        let mut known = self.known.lock().unwrap();
        let e = known.entry(nt.to_lowercase()).or_default();
        if e.fresh {
            return e.info.clone();
        }
        // Hàng chờ đầy thì lần sau hỏi lại.
        e.asked = e.asked || self.jobs.try_send(nt.into()).is_ok();
        None
    }

    /// Như get, nhưng cho đường dẫn đọc từ cấu hình, nơi có thể chẳng có đường dẫn nào hợp lệ.
    pub fn of(&self, nt: &str) -> Option<Arc<FileInfo>> {
        if nt.is_empty() { Some(unknown(0)) } else { self.get(nt) }
    }

    /// Kết quả gần nhất, dù cũ.
    pub fn last(&self, nt: &str) -> Option<Arc<FileInfo>> {
        self.known.lock().unwrap().get(&nt.to_lowercase())?.info.clone()
    }

    /// Bắt xem lại file khi có tiến trình mới chạy từ nó: file có thể vừa bị thay.
    pub fn recheck(&self, nt: &str) {
        if let Some(e) = self.known.lock().unwrap().get_mut(&nt.to_lowercase()) {
            e.fresh = false;
        }
    }

    /// Việc nặng nhất của S-ware: vài giây CPU mỗi lần mở máy. Không ai đang nhìn thì chạy ở chế độ nền của Windows, để CPU, ổ
    /// đĩa và RAM luôn dành cho chương trình khác trước.
    fn work(&self, todo: Receiver<String>, quiet: Arc<AtomicBool>) {
        const BELOW_NORMAL: i32 = -1;
        const BACKGROUND_ON: i32 = 0x10000;
        const BACKGROUND_OFF: i32 = 0x20000;
        let me = unsafe { GetCurrentThread() };
        unsafe { SetThreadPriority(me, BELOW_NORMAL) }; // nhường máy cho chương trình người dùng đang mở
        let mut behind = false;
        for nt in todo {
            let q = quiet.load(Ordering::Relaxed);
            if q != behind {
                unsafe { SetThreadPriority(me, if q { BACKGROUND_ON } else { BACKGROUND_OFF }) };
                behind = q;
            }
            let info = Some(inspect(&nt, self.last(&nt)));
            self.known.lock().unwrap().insert(nt.to_lowercase(), Entry { info, fresh: true, asked: false });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_names() {
        for (code, want) in [
            (0, SigState::Valid),
            (0x800B0100, SigState::None),
            (0x80096010, SigState::Broken),
            (0x800B010C, SigState::Broken),
            (0x800B0109, SigState::Untrusted),
            (0x80070005, SigState::Unknown),
            (0x800B0004, SigState::Unknown),
        ] {
            assert_eq!(sig_state(code), want, "{code:#x}");
        }
        for (name, want) in [
            ("Microsoft Windows", true),
            ("Microsoft Corporation", true),
            ("Microsoft Windows Hardware Compatibility Publisher", false),
            ("Microsoft 3rd Party Application Component", false),
            ("NVIDIA Corporation", false),
        ] {
            assert_eq!(own_microsoft(name), want, "{name}");
        }
    }

    // Chỉ đọc vài file có sẵn của Windows.
    #[test]
    fn windows_files_are_microsoft() {
        for name in ["kernel32.dll", "notepad.exe", r"drivers\ntfs.sys"] {
            let f = inspect(&format!(r"{}\System32\{name}", *WINDOWS_NT), None);
            assert!(f.official() && !f.blocked, "{name}: {f:?}");
        }
        let f = inspect(&format!(r"{}\System32\drivers\etc\hosts", *WINDOWS_NT), None);
        assert_eq!(f.sig.state, SigState::None, "{f:?}");
        assert_eq!(inspect(r"\Device\Mup\may-khac\a.exe", None).sig.state, SigState::Unknown);
    }
}
