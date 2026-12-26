//! Khai báo các hàm Windows mà S-ware dùng.
//!
//! Các DLL này nằm trong bảng nhập của file .exe. build.rs đặt cờ /DEPENDENTLOADFLAG để Windows chỉ nạp chúng từ System32,
//! nên DLL giả đặt cạnh S-ware.exe (thường là thư mục tải về) không được nạp thay.
#![allow(clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type H = isize;
pub type P = *mut c_void;
pub type W = *const u16;

macro_rules! dll {
    ($name:literal { $($body:tt)* }) => {
        #[link(name = $name, kind = "raw-dylib")]
        unsafe extern "system" { $($body)* }
    };
}

pub(crate) use dll;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FileTime {
    pub low: u32,
    pub high: u32,
}

impl FileTime {
    pub fn get(self) -> u64 {
        (self.high as u64) << 32 | self.low as u64
    }
}

/// MEMORYSTATUSEX.
#[repr(C)]
#[derive(Default)]
pub struct MemoryStatus {
    pub length: u32,
    pub load: u32,
    pub total_phys: u64,
    pub avail_phys: u64,
    pub total_page: u64,
    pub avail_page: u64,
    pub total_virt: u64,
    pub avail_virt: u64,
    pub extended: u64,
}

/// SYSTEM_PROCESS_ID_INFORMATION.
#[repr(C)]
pub struct ImageName {
    pub pid: usize,
    pub length: u16,
    pub capacity: u16,
    pub buffer: *mut u16,
}

/// PERFORMANCE_INFORMATION; các trường bộ nhớ tính bằng trang.
#[repr(C)]
#[derive(Default)]
pub struct PerfInfo {
    pub size: u32,
    pub commit: usize,
    pub commit_limit: usize,
    pub commit_peak: usize,
    pub phys_total: usize,
    pub phys_avail: usize,
    pub cache: usize,
    pub kernel_total: usize,
    pub paged: usize,
    pub non_paged: usize,
    pub page: usize,
    pub handles: u32,
    pub procs: u32,
    pub threads: u32,
}

/// DISK_PERFORMANCE.
#[repr(C)]
#[derive(Default)]
pub struct DiskPerf {
    pub read: i64,
    pub written: i64,
    pub read_time: i64,
    pub write_time: i64,
    pub idle: i64,
    pub reads: u32,
    pub writes: u32,
    pub queue: u32,
    pub split: u32,
    pub clock: i64,
    pub number: u32,
    pub manager: [u16; 8],
}

/// BY_HANDLE_FILE_INFORMATION.
#[repr(C)]
#[derive(Default)]
pub struct FileStat {
    pub attributes: u32,
    pub created: FileTime,
    pub accessed: FileTime,
    pub written: FileTime,
    pub volume: u32,
    pub size_high: u32,
    pub size_low: u32,
    pub links: u32,
    pub index_high: u32,
    pub index_low: u32,
}

/// MEMORY_BASIC_INFORMATION bản 64 bit.
#[repr(C)]
#[derive(Default)]
pub struct Region {
    pub base: usize,
    pub allocation: usize,
    pub protect0: u32,
    pub partition: u16,
    pub size: usize,
    pub state: u32,
    pub protect: u32,
    pub kind: u32,
}

/// WINTRUST_FILE_INFO.
#[repr(C)]
pub struct TrustFile {
    pub size: u32,
    pub path: W,
    pub file: H,
    pub subject: usize,
}

/// WINTRUST_CATALOG_INFO.
#[repr(C)]
pub struct TrustCatalog {
    pub size: u32,
    pub version: u32,
    pub catalog: W,
    pub tag: W,
    pub member: W,
    pub file: H,
    pub hash: *const u8,
    pub hash_size: u32,
    pub context: usize,
    pub admin: H,
}

/// WINTRUST_DATA.
#[repr(C)]
pub struct TrustData {
    pub size: u32,
    pub policy: usize,
    pub sip: usize,
    pub ui: u32,
    pub revocation: u32,
    pub choice: u32,
    pub info: *const c_void,
    pub action: u32,
    pub state: H,
    pub url: usize,
    pub flags: u32,
    pub context: u32,
    pub settings: usize,
}

/// Phần đầu của CRYPT_PROVIDER_SGNR.
#[repr(C)]
pub struct ProvSigner {
    pub size: u32,
    pub as_of: [u32; 2],
    pub cert_count: u32,
    pub certs: usize,
    pub kind: u32,
    pub signer: usize,
    pub err: u32,
    pub counters: u32,
    pub counter_list: usize,
    pub chain: P,
}

/// Phần đầu của CRYPT_PROVIDER_CERT.
#[repr(C)]
pub struct ProvCert {
    pub size: u32,
    pub cert: P,
}

#[repr(C)]
#[derive(Default)]
pub struct PolicyPara {
    pub size: u32,
    pub flags: u32,
    pub extra: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct PolicyStatus {
    pub size: u32,
    pub err: u32,
    pub chain: i32,
    pub element: i32,
    pub extra: usize,
}

/// CATALOG_INFO.
#[repr(C)]
pub struct CatalogInfo {
    pub size: u32,
    pub file: [u16; 260],
}

/// PDH_FMT_COUNTERVALUE_ITEM_W.
#[repr(C)]
pub struct CounterItem {
    pub name: W,
    pub status: u32,
    pub value: f64,
}

/// FILE_BASIC_INFO.
#[repr(C)]
#[derive(Default)]
pub struct FileBasic {
    pub created: i64,
    pub accessed: i64,
    pub written: i64,
    pub changed: i64,
    pub attributes: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub weekday: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub ms: u16,
}

pub const INVALID: H = -1;
pub const HKCU: H = 0x80000001u32 as i32 as isize;
pub const HKLM: H = 0x80000002u32 as i32 as isize;

pub const ERROR_ACCESS_DENIED: u32 = 5;
pub const ERROR_INVALID_PARAMETER: u32 = 87;
pub const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
pub const ERROR_MORE_DATA: u32 = 234;

dll!("kernel32" {
    pub fn GetLastError() -> u32;
    pub fn GetSystemDirectoryW(buf: *mut u16, n: u32) -> u32;
    pub fn SetDefaultDllDirectories(flags: u32) -> i32;
    pub fn GetFinalPathNameByHandleW(h: H, buf: *mut u16, n: u32, flags: u32) -> u32;
    pub fn GetLogicalDrives() -> u32;
    pub fn QueryDosDeviceW(name: W, buf: *mut u16, n: u32) -> u32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    pub fn GetProcessTimes(h: H, created: *mut FileTime, exited: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    pub fn IsProcessCritical(h: H, critical: *mut i32) -> i32;
    pub fn TerminateProcess(h: H, code: u32) -> i32;
    pub fn WaitForSingleObject(h: H, ms: u32) -> u32;
    pub fn GetPriorityClass(h: H) -> u32;
    pub fn IsWow64Process2(h: H, process: *mut u16, native: *mut u16) -> i32;
    pub fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    pub fn GlobalMemoryStatusEx(m: *mut MemoryStatus) -> i32;
    pub fn K32GetPerformanceInfo(p: *mut PerfInfo, size: u32) -> i32;
    pub fn GetTickCount64() -> u64;
    pub fn GetLogicalProcessorInformation(buf: *mut u8, n: *mut u32) -> i32;
    pub fn CloseHandle(h: H) -> i32;
    pub fn CreateFileW(name: W, access: u32, share: u32, security: usize, how: u32, flags: u32, template: H) -> H;
    pub fn ReadFile(h: H, buf: *mut u8, n: u32, got: *mut u32, overlapped: usize) -> i32;
    pub fn SetFilePointerEx(h: H, at: i64, new: *mut i64, from: u32) -> i32;
    pub fn GetFileInformationByHandle(h: H, st: *mut FileStat) -> i32;
    pub fn GetFileInformationByHandleEx(h: H, class: u32, out: P, n: u32) -> i32;
    pub fn DeviceIoControl(h: H, code: u32, input: *const u8, n_in: u32, out: *mut u8, n_out: u32, got: *mut u32, overlapped: usize) -> i32;
    pub fn GetCurrentThread() -> H;
    pub fn GetCurrentProcess() -> H;
    pub fn SetThreadPriority(h: H, priority: i32) -> i32;
    pub fn MultiByteToWideChar(page: u32, flags: u32, s: *const u8, n: i32, out: *mut u16, m: i32) -> i32;
    pub fn LocalFree(p: P) -> P;
    pub fn FileTimeToSystemTime(f: *const FileTime, s: *mut SystemTime) -> i32;
    pub fn SystemTimeToFileTime(s: *const SystemTime, f: *mut FileTime) -> i32;
    pub fn SystemTimeToTzSpecificLocalTime(zone: usize, utc: *const SystemTime, local: *mut SystemTime) -> i32;
    pub fn TzSpecificLocalTimeToSystemTime(zone: usize, local: *const SystemTime, utc: *mut SystemTime) -> i32;
    pub fn GetModuleHandleW(name: W) -> H;
    pub fn CreateMutexW(security: usize, owner: i32, name: W) -> H;
    pub fn CreateFileMappingW(file: H, security: usize, protect: u32, high: u32, low: u32, name: W) -> H;
    pub fn MapViewOfFile(h: H, access: u32, high: u32, low: u32, n: usize) -> P;
    pub fn UnmapViewOfFile(at: P) -> i32;
    pub fn DuplicateHandle(from: H, h: H, to: H, out: *mut H, access: u32, inherit: i32, options: u32) -> i32;
});

dll!("bcrypt" {
    pub fn BCryptHash(alg: H, key: P, key_len: u32, data: *const u8, n: u32, out: *mut u8, out_len: u32) -> u32;
});

dll!("ntdll" {
    pub fn NtQuerySystemInformation(class: u32, buf: P, n: u32, got: *mut u32) -> u32;
    pub fn NtQueryInformationProcess(h: H, class: u32, buf: P, n: u32, got: *mut u32) -> u32;
    pub fn NtSuspendProcess(h: H) -> u32;
    pub fn NtResumeProcess(h: H) -> u32;
    pub fn NtQueryVirtualMemory(h: H, at: usize, class: u32, buf: P, n: usize, got: *mut usize) -> u32;
    pub fn NtReadVirtualMemory(h: H, at: usize, buf: P, n: usize, got: *mut usize) -> u32;
});

dll!("advapi32" {
    pub fn OpenProcessToken(h: H, access: u32, token: *mut H) -> i32;
    pub fn GetTokenInformation(token: H, class: u32, out: P, n: u32, got: *mut u32) -> i32;
    pub fn ConvertSidToStringSidW(sid: P, out: *mut *mut u16) -> i32;
    pub fn ConvertStringSidToSidW(s: W, sid: *mut P) -> i32;
    pub fn LookupAccountSidW(system: W, sid: P, name: *mut u16, n: *mut u32, domain: *mut u16, m: *mut u32, kind: *mut u32) -> i32;
    pub fn RegOpenKeyExW(root: H, path: W, options: u32, access: u32, out: *mut H) -> u32;
    pub fn RegCloseKey(k: H) -> u32;
    pub fn RegQueryValueExW(k: H, name: W, reserved: usize, kind: *mut u32, data: *mut u8, n: *mut u32) -> u32;
    pub fn RegEnumValueW(k: H, i: u32, name: *mut u16, n: *mut u32, reserved: usize, kind: *mut u32, data: *mut u8, m: *mut u32) -> u32;
    pub fn RegEnumKeyExW(k: H, i: u32, name: *mut u16, n: *mut u32, reserved: usize, class: usize, m: usize, time: usize) -> u32;
    pub fn OpenSCManagerW(machine: W, database: W, access: u32) -> H;
    pub fn OpenServiceW(manager: H, name: W, access: u32) -> H;
    pub fn CloseServiceHandle(h: H) -> i32;
    pub fn EnumServicesStatusExW(manager: H, level: u32, kind: u32, state: u32, buf: *mut u8, n: u32, need: *mut u32, count: *mut u32, resume: *mut u32, group: W) -> i32;
    pub fn QueryServiceConfigW(h: H, buf: *mut u8, n: u32, need: *mut u32) -> i32;
    pub fn QueryServiceConfig2W(h: H, level: u32, buf: *mut u8, n: u32, need: *mut u32) -> i32;
});

dll!("user32" {
    pub fn EnumWindows(f: unsafe extern "system" fn(H, isize) -> i32, arg: isize) -> i32;
    pub fn IsWindowVisible(h: H) -> i32;
    pub fn GetWindow(h: H, which: u32) -> H;
    pub fn GetWindowLongPtrW(h: H, which: i32) -> isize;
    pub fn GetWindowTextW(h: H, buf: *mut u16, n: i32) -> i32;
    pub fn GetClassNameW(h: H, buf: *mut u16, n: i32) -> i32;
    pub fn FindWindowExW(parent: H, after: H, class: W, title: W) -> H;
    pub fn GetWindowThreadProcessId(h: H, pid: *mut u32) -> u32;
    pub fn IsHungAppWindow(h: H) -> i32;
    pub fn PrivateExtractIconsW(file: W, at: i32, w: i32, h: i32, icons: *mut H, ids: *mut u32, n: u32, flags: u32) -> u32;
    pub fn DestroyIcon(h: H) -> i32;
});

dll!("dwmapi" {
    pub fn DwmGetWindowAttribute(h: H, which: u32, out: P, n: u32) -> i32;
    pub fn DwmSetWindowAttribute(h: H, which: u32, value: *const c_void, n: u32) -> i32;
});

dll!("iphlpapi" {
    pub fn GetIfTable2(out: *mut P) -> u32;
    pub fn FreeMibTable(p: P);
    pub fn GetExtendedTcpTable(buf: *mut u8, n: *mut u32, sorted: i32, family: u32, class: u32, reserved: u32) -> u32;
    pub fn GetExtendedUdpTable(buf: *mut u8, n: *mut u32, sorted: i32, family: u32, class: u32, reserved: u32) -> u32;
});

dll!("pdh" {
    pub fn PdhOpenQueryW(source: W, user: usize, query: *mut H) -> u32;
    pub fn PdhAddEnglishCounterW(query: H, path: W, user: usize, counter: *mut H) -> u32;
    pub fn PdhCollectQueryData(query: H) -> u32;
    pub fn PdhGetFormattedCounterArrayW(counter: H, format: u32, size: *mut u32, count: *mut u32, items: *mut u8) -> u32;
});

dll!("wintrust" {
    pub fn WinVerifyTrust(window: H, action: *const Guid, data: *mut TrustData) -> u32;
    pub fn WTHelperProvDataFromStateData(state: H) -> P;
    pub fn WTHelperGetProvSignerFromChain(prov: P, i: u32, counter: i32, j: u32) -> *const ProvSigner;
    pub fn WTHelperGetProvCertFromChain(signer: *const ProvSigner, i: u32) -> *const ProvCert;
    pub fn CryptCATAdminAcquireContext2(admin: *mut H, system: usize, alg: W, policy: usize, flags: u32) -> i32;
    pub fn CryptCATAdminReleaseContext(admin: H, flags: u32) -> i32;
    pub fn CryptCATAdminCalcHashFromFileHandle2(admin: H, file: H, n: *mut u32, hash: *mut u8, flags: u32) -> i32;
    pub fn CryptCATAdminEnumCatalogFromHash(admin: H, hash: *const u8, n: u32, flags: u32, prev: usize) -> H;
    pub fn CryptCATCatalogInfoFromContext(catalog: H, info: *mut CatalogInfo, flags: u32) -> i32;
    pub fn CryptCATAdminReleaseCatalogContext(admin: H, catalog: H, flags: u32) -> i32;
});

dll!("crypt32" {
    pub fn CertGetNameStringW(cert: P, kind: u32, flags: u32, para: usize, buf: *mut u16, n: u32) -> u32;
    pub fn CertVerifyCertificateChainPolicy(policy: usize, chain: P, para: *const PolicyPara, status: *mut PolicyStatus) -> i32;
    pub fn CertGetCertificateContextProperty(cert: P, which: u32, out: *mut u8, n: *mut u32) -> i32;
});

dll!("version" {
    pub fn GetFileVersionInfoSizeW(path: W, zero: *mut u32) -> u32;
    pub fn GetFileVersionInfoW(path: W, zero: u32, n: u32, buf: *mut u8) -> i32;
    pub fn VerQueryValueW(block: *const u8, key: W, out: *mut *const u8, n: *mut u32) -> i32;
});

dll!("ole32" {
    pub fn CoInitializeEx(reserved: usize, mode: u32) -> i32;
    pub fn CoUninitialize();
    pub fn CoTaskMemFree(p: P);
    pub fn CoCreateInstance(class: *const Guid, outer: usize, context: u32, iid: *const Guid, out: *mut P) -> i32;
    pub fn CoSetProxyBlanket(proxy: P, authn: u32, authz: u32, name: usize, level: u32, imp: u32, identity: usize, caps: u32) -> i32;
});

dll!("oleaut32" {
    pub fn SysAllocString(s: W) -> *mut u16;
    pub fn SysFreeString(s: *mut u16);
    pub fn VariantClear(v: P) -> i32;
});

dll!("shell32" {
    pub fn SHParseDisplayName(name: W, bind: usize, out: *mut P, attrs_in: u32, attrs: *mut u32) -> i32;
    pub fn SHOpenFolderAndSelectItems(folder: P, n: u32, items: usize, flags: u32) -> i32;
    pub fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: H, out: *mut *mut u16) -> i32;
});

dll!("shlwapi" {
    pub fn SHLoadIndirectString(source: W, out: *mut u16, n: u32, reserved: usize) -> i32;
});

/// SHELLEXECUTEINFOW.
#[repr(C)]
pub struct ShellExec {
    pub size: u32,
    pub mask: u32,
    pub hwnd: H,
    pub verb: W,
    pub file: W,
    pub params: W,
    pub directory: W,
    pub show: i32,
    pub instance: H,
    pub id_list: usize,
    pub class: W,
    pub class_key: usize,
    pub hot_key: u32,
    pub icon: usize,
    pub process: H,
}

/// SERVICE_STATUS.
#[repr(C)]
#[derive(Default)]
pub struct ServiceStatus {
    pub kind: u32,
    pub state: u32,
    pub accepted: u32,
    pub exit: u32,
    pub service_exit: u32,
    pub checkpoint: u32,
    pub wait: u32,
}

/// SHQUERYRBINFO.
#[repr(C)]
#[derive(Default)]
pub struct BinInfo {
    pub size: u32,
    pub bytes: i64,
    pub count: i64,
}

/// SHFILEOPSTRUCTW.
#[repr(C)]
pub struct FileOp {
    pub hwnd: H,
    pub action: u32,
    pub from: W,
    pub to: W,
    pub flags: u16,
    pub aborted: i32,
    pub names: usize,
    pub title: W,
}

/// D3DKMT_ADAPTERINFO.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct AdapterInfo {
    pub handle: u32,
    pub luid: [u32; 2],
    pub sources: u32,
    pub present: i32,
}

/// D3DKMT_ENUMADAPTERS2.
#[repr(C)]
pub struct AdapterList {
    pub count: u32,
    pub list: *mut AdapterInfo,
}

/// D3DKMT_ADAPTER_PERFDATA.
#[repr(C)]
#[derive(Default)]
pub struct AdapterPerf {
    pub index: u32,
    pub clock: u64,
    pub max_clock: u64,
    pub max_clock_oc: u64,
    pub bandwidth: u64,
    pub pcie: u64,
    pub fan: u32,
    pub power: u32,
    pub temperature: u32,
    pub over: u8,
}

/// D3DKMT_QUERYADAPTERINFO.
#[repr(C)]
pub struct AdapterQuery {
    pub handle: u32,
    pub kind: u32,
    pub data: P,
    pub size: u32,
}

dll!("kernel32" {
    pub fn CreateEventW(security: usize, manual: i32, initial: i32, name: W) -> H;
    pub fn WaitForMultipleObjects(n: u32, list: *const H, all: i32, ms: u32) -> u32;
    pub fn FindFirstChangeNotificationW(path: W, subtree: i32, filter: u32) -> H;
    pub fn FindNextChangeNotification(h: H) -> i32;
    pub fn GetExitCodeProcess(h: H, code: *mut u32) -> i32;
    pub fn SetFileInformationByHandle(h: H, class: u32, info: *const c_void, n: u32) -> i32;
    pub fn GetSystemFirmwareTable(provider: u32, id: u32, buf: *mut u8, n: u32) -> u32;
});

dll!("advapi32" {
    pub fn RegNotifyChangeKeyValue(k: H, subtree: i32, filter: u32, event: H, later: i32) -> u32;
    pub fn RegSetValueExW(k: H, name: W, reserved: u32, kind: u32, data: *const u8, n: u32) -> u32;
    pub fn RegDeleteValueW(k: H, name: W) -> u32;
    pub fn RegCreateKeyExW(root: H, path: W, reserved: u32, class: W, options: u32, access: u32, security: usize, out: *mut H, how: *mut u32) -> u32;
    pub fn ChangeServiceConfigW(h: H, kind: u32, start: u32, error: u32, path: W, group: W, tag: *mut u32, needs: W, user: W, password: W, display: W) -> i32;
    pub fn ChangeServiceConfig2W(h: H, level: u32, info: *const c_void) -> i32;
    pub fn StartServiceW(h: H, n: u32, args: usize) -> i32;
    pub fn ControlService(h: H, control: u32, st: *mut ServiceStatus) -> i32;
    pub fn QueryServiceStatus(h: H, st: *mut ServiceStatus) -> i32;
    pub fn EnumDependentServicesW(h: H, state: u32, buf: *mut u8, n: u32, need: *mut u32, count: *mut u32) -> i32;
});

dll!("shell32" {
    pub fn ShellExecuteExW(info: *mut ShellExec) -> i32;
    pub fn ShellExecuteW(hwnd: H, verb: W, file: W, params: W, dir: W, show: i32) -> H;
    pub fn SHQueryRecycleBinW(root: W, info: *mut BinInfo) -> i32;
    pub fn SHEmptyRecycleBinW(hwnd: H, root: W, flags: u32) -> i32;
    pub fn SHFileOperationW(op: *mut FileOp) -> i32;
});

dll!("gdi32" {
    pub fn D3DKMTEnumAdapters2(list: *mut AdapterList) -> u32;
    pub fn D3DKMTQueryAdapterInfo(q: *mut AdapterQuery) -> u32;
    pub fn D3DKMTCloseAdapter(handle: *const u32) -> u32;
});

dll!("cfgmgr32" {
    pub fn CM_Get_Device_Interface_List_SizeW(n: *mut u32, class: *const Guid, device: W, flags: u32) -> u32;
    pub fn CM_Get_Device_Interface_ListW(class: *const Guid, device: W, buf: *mut u16, n: u32, flags: u32) -> u32;
});

dll!("wevtapi" {
    pub fn EvtQuery(session: H, path: W, query: W, flags: u32) -> H;
    pub fn EvtNext(q: H, n: u32, list: *mut H, ms: u32, flags: u32, got: *mut u32) -> i32;
    pub fn EvtRender(context: H, event: H, flags: u32, n: u32, buf: *mut u8, used: *mut u32, props: *mut u32) -> i32;
    pub fn EvtClose(h: H) -> i32;
});

/// EVENT_TRACE_PROPERTIES.
#[repr(C)]
#[derive(Default)]
pub struct TraceProps {
    pub size: u32,
    pub provider: u32,
    pub context: u64,
    pub time: i64,
    pub id: [u32; 4],
    pub clock: u32,
    pub flags: u32,
    pub buffer_kb: u32,
    pub least: u32,
    pub most: u32,
    pub file_mb: u32,
    pub mode: u32,
    pub flush: u32, // giây
    pub enable: u32,
    pub age: i32,
    pub counts: [u32; 6],
    pub thread: H,
    pub file_at: u32,
    pub name_at: u32,
}

/// EVENT_TRACE_LOGFILEW. Phần Windows điền mà S-ware không đọc thì gộp thành một mảng.
#[repr(C)]
pub struct TraceLog {
    pub file: W,
    pub logger: W,
    pub time: i64,
    pub read: u32,
    pub mode: u32,
    pub filled: [u64; 46],
    pub on_buffer: usize,
    pub sizes: [u32; 4],
    pub on_event: Option<extern "system" fn(*const EventRecord)>,
    pub kernel: u32,
    pub context: *const c_void,
}

/// EVENT_RECORD.
#[repr(C)]
pub struct EventRecord {
    head: [u8; 24],
    pub provider: Guid,
    pub id: u16,
    kind: [u8; 14],
    times: u64,
    activity: [u32; 4],
    buffer: u32,
    more: u16,
    pub data_len: u16,
    extended: usize,
    pub data: *const u8,
    pub context: *const c_void,
}

dll!("advapi32" {
    pub fn StartTraceW(h: *mut u64, name: W, props: *mut TraceProps) -> u32;
    pub fn ControlTraceW(h: u64, name: W, props: *mut TraceProps, what: u32) -> u32;
    pub fn EnableTraceEx2(h: u64, provider: *const Guid, what: u32, level: u8, any: u64, all: u64, ms: u32, more: usize) -> u32;
    pub fn OpenTraceW(log: *mut TraceLog) -> u64;
    pub fn ProcessTrace(list: *const u64, n: u32, from: usize, to: usize) -> u32;
    pub fn CloseTrace(h: u64) -> u32;
});

#[test]
fn struct_sizes() {
    assert_eq!((size_of::<TraceProps>(), std::mem::offset_of!(TraceProps, name_at)), (120, 116));
    assert_eq!((size_of::<TraceLog>(), std::mem::offset_of!(TraceLog, on_event)), (448, 424));
    assert_eq!((size_of::<EventRecord>(), std::mem::offset_of!(EventRecord, id), std::mem::offset_of!(EventRecord, data)), (112, 40, 96));
    assert_eq!(size_of::<ShellExec>(), 112);
    assert_eq!(size_of::<ServiceStatus>(), 28);
    assert_eq!(size_of::<BinInfo>(), 24);
    assert_eq!(size_of::<FileOp>(), 56);
    assert_eq!(size_of::<AdapterInfo>(), 20);
    assert_eq!(size_of::<AdapterPerf>(), 64);
    assert_eq!(size_of::<AdapterQuery>(), 24);
    assert_eq!(size_of::<MemoryStatus>(), 64);
    assert_eq!(size_of::<ImageName>(), 24);
    assert_eq!(size_of::<PerfInfo>(), 104);
    assert_eq!(size_of::<DiskPerf>(), 88);
    assert_eq!(size_of::<FileStat>(), 52);
    assert_eq!(size_of::<Region>(), 48);
    assert_eq!(size_of::<TrustFile>(), 32);
    assert_eq!(size_of::<TrustCatalog>(), 72);
    assert_eq!(size_of::<TrustData>(), 88);
    assert_eq!(std::mem::offset_of!(ProvSigner, chain), 56);
    assert_eq!(size_of::<ProvCert>(), 16);
    assert_eq!(size_of::<PolicyPara>(), 16);
    assert_eq!(size_of::<PolicyStatus>(), 24);
    assert_eq!(size_of::<CatalogInfo>(), 524);
    assert_eq!(size_of::<CounterItem>(), 24);
    assert_eq!(size_of::<FileBasic>(), 40);
    assert_eq!(size_of::<SystemTime>(), 16);
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct PointI {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Hàm xử lý thông điệp của một cửa sổ.
pub type WndProc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;

/// WNDCLASSEXW.
#[repr(C)]
pub struct WndClass {
    pub size: u32,
    pub style: u32,
    pub proc: WndProc,
    pub extra: [i32; 2],
    pub instance: H,
    pub icon: H,
    pub cursor: H,
    pub brush: H,
    pub menu: usize,
    pub name: W,
    pub icon_small: H,
}

/// MSG.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Msg {
    pub hwnd: H,
    pub id: u32,
    pub w: usize,
    pub l: isize,
    pub time: u32,
    pub at: PointI,
    pub private: u32,
}

/// PAINTSTRUCT.
#[repr(C)]
#[derive(Default)]
pub struct Paint {
    pub dc: H,
    pub erase: i32,
    pub area: RectI,
    pub reserved: [u32; 10],
}

/// MONITORINFO.
#[repr(C)]
#[derive(Default)]
pub struct MonitorInfo {
    pub size: u32,
    pub all: RectI,
    pub work: RectI,
    pub flags: u32,
}

/// TRACKMOUSEEVENT.
#[repr(C)]
pub struct TrackMouse {
    pub size: u32,
    pub flags: u32,
    pub hwnd: H,
    pub time: u32,
}

/// ICONINFO.
#[repr(C)]
pub struct IconInfo {
    pub icon: i32,
    pub at: [u32; 2],
    pub mask: H,
    pub color: H,
}

/// BITMAP.
#[repr(C)]
pub struct BitmapSize {
    pub kind: i32,
    pub w: i32,
    pub h: i32,
    pub stride: i32,
    pub planes: u16,
    pub bits: u16,
    pub data: P,
}

/// BITMAPINFOHEADER.
#[repr(C)]
#[derive(Default)]
pub struct BitmapHeader {
    pub size: u32,
    pub w: i32,
    pub h: i32,
    pub planes: u16,
    pub bits: u16,
    pub rest: [u32; 6],
}

/// NOTIFYICONDATAW.
#[repr(C)]
pub struct NotifyIcon {
    pub size: u32,
    pub hwnd: H,
    pub id: u32,
    pub flags: u32,
    pub message: u32,
    pub icon: H,
    pub tip: [u16; 128],
    pub state: [u32; 2],
    pub info: [u16; 256],
    pub version: u32,
    pub title: [u16; 64],
    pub info_flags: u32,
    pub guid: Guid,
    pub balloon: H,
}

/// NOTIFYICONIDENTIFIER.
#[repr(C)]
pub struct NotifyPlace {
    pub size: u32,
    pub hwnd: H,
    pub id: u32,
    pub guid: Guid,
}

dll!("user32" {
    pub fn RegisterClassExW(c: *const WndClass) -> u16;
    pub fn CreateWindowExW(ex: u32, class: W, title: W, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, instance: H, arg: usize) -> H;
    pub fn DestroyWindow(h: H) -> i32;
    pub fn DefWindowProcW(h: H, id: u32, w: usize, l: isize) -> isize;
    pub fn GetMessageW(m: *mut Msg, h: H, from: u32, to: u32) -> i32;
    pub fn TranslateMessage(m: *const Msg) -> i32;
    pub fn DispatchMessageW(m: *const Msg) -> isize;
    pub fn PostMessageW(h: H, id: u32, w: usize, l: isize) -> i32;
    pub fn SendMessageW(h: H, id: u32, w: usize, l: isize) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn RegisterWindowMessageW(name: W) -> u32;
    pub fn FindWindowW(class: W, title: W) -> H;
    pub fn ShowWindow(h: H, how: i32) -> i32;
    pub fn SetForegroundWindow(h: H) -> i32;
    pub fn SetFocus(h: H) -> H;
    pub fn GetFocus() -> H;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, h2: i32, flags: u32) -> i32;
    pub fn GetClientRect(h: H, r: *mut RectI) -> i32;
    pub fn GetWindowRect(h: H, r: *mut RectI) -> i32;
    pub fn ScreenToClient(h: H, p: *mut PointI) -> i32;
    pub fn InvalidateRect(h: H, r: *const RectI, erase: i32) -> i32;
    pub fn BeginPaint(h: H, p: *mut Paint) -> H;
    pub fn EndPaint(h: H, p: *const Paint) -> i32;
    pub fn GetDpiForWindow(h: H) -> u32;
    pub fn GetDpiForSystem() -> u32;
    pub fn GetSystemMetrics(which: i32) -> i32;
    pub fn GetSystemMetricsForDpi(which: i32, dpi: u32) -> i32;
    pub fn IsIconic(h: H) -> i32;
    pub fn IsZoomed(h: H) -> i32;
    pub fn SetTimer(h: H, id: usize, ms: u32, f: usize) -> usize;
    pub fn KillTimer(h: H, id: usize) -> i32;
    pub fn SetCapture(h: H) -> H;
    pub fn ReleaseCapture() -> i32;
    pub fn GetKeyState(vk: i32) -> i16;
    pub fn TrackMouseEvent(t: *mut TrackMouse) -> i32;
    pub fn LoadCursorW(instance: H, id: usize) -> H;
    pub fn SetCursor(h: H) -> H;
    pub fn LoadImageW(instance: H, id: usize, kind: u32, w: i32, h: i32, flags: u32) -> H;
    pub fn GetDC(h: H) -> H;
    pub fn ReleaseDC(h: H, dc: H) -> i32;
    pub fn GetIconInfo(icon: H, out: *mut IconInfo) -> i32;
    pub fn CreateIconIndirect(info: *const IconInfo) -> H;
    pub fn MonitorFromRect(r: *const RectI, how: u32) -> H;
    pub fn GetMonitorInfoW(m: H, out: *mut MonitorInfo) -> i32;
    pub fn SetWindowTextW(h: H, s: W) -> i32;
    pub fn MessageBoxW(h: H, text: W, title: W, flags: u32) -> i32;
    pub fn OpenClipboard(h: H) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(kind: u32, data: H) -> H;
    pub fn CloseClipboard() -> i32;
    pub fn CreatePopupMenu() -> H;
    pub fn DestroyMenu(m: H) -> i32;
    pub fn AppendMenuW(m: H, flags: u32, id: usize, text: W) -> i32;
    pub fn CheckMenuRadioItem(m: H, first: u32, last: u32, on: u32, flags: u32) -> i32;
    pub fn SetMenuDefaultItem(m: H, id: u32, by_place: u32) -> i32;
    pub fn TrackPopupMenu(m: H, flags: u32, x: i32, y: i32, reserved: i32, h: H, r: usize) -> i32;
    pub fn SetWindowLongPtrW(h: H, which: i32, v: isize) -> isize;
    pub fn CallWindowProcW(f: isize, h: H, id: u32, w: usize, l: isize) -> isize;
    pub fn GetCursorPos(p: *mut PointI) -> i32;
    pub fn DrawTextW(dc: H, s: W, n: i32, r: *mut RectI, flags: u32) -> i32;
});

dll!("gdi32" {
    pub fn GetObjectW(h: H, n: i32, out: *mut BitmapSize) -> i32;
    pub fn GetDIBits(dc: H, bitmap: H, start: u32, lines: u32, out: *mut u8, info: *mut BitmapHeader, usage: u32) -> i32;
    pub fn DeleteObject(h: H) -> i32;
    pub fn CreateSolidBrush(color: u32) -> H;
    pub fn SetTextColor(dc: H, color: u32) -> u32;
    pub fn SetBkColor(dc: H, color: u32) -> u32;
    pub fn SetBkMode(dc: H, mode: i32) -> i32;
    pub fn CreateFontW(h: i32, w: i32, slant: i32, turn: i32, weight: i32, italic: u32, under: u32, strike: u32, set: u32, out: u32, clip: u32, quality: u32, pitch: u32, face: W) -> H;
    pub fn CreateCompatibleDC(dc: H) -> H;
    pub fn DeleteDC(dc: H) -> i32;
    pub fn SelectObject(dc: H, h: H) -> H;
    pub fn CreateDIBSection(dc: H, info: *const BitmapHeader, usage: u32, bits: *mut *mut u32, section: H, at: u32) -> H;
    pub fn CreateBitmap(w: i32, h: i32, planes: u32, bits: u32, data: usize) -> H;
    pub fn GdiFlush() -> i32;
});

dll!("shell32" {
    pub fn Shell_NotifyIconW(op: u32, d: *const NotifyIcon) -> i32;
    pub fn Shell_NotifyIconGetRect(id: *const NotifyPlace, out: *mut RectI) -> i32;
});

dll!("kernel32" {
    pub fn GlobalAlloc(flags: u32, n: usize) -> H;
    pub fn GlobalLock(h: H) -> *mut u8;
    pub fn GlobalUnlock(h: H) -> i32;
    pub fn GlobalFree(h: H) -> H;
    pub fn CompareStringEx(locale: W, flags: u32, a: *const u16, n: i32, b: *const u16, m: i32, version: usize, reserved: usize, arg: isize) -> i32;
});

#[test]
fn gui_struct_sizes() {
    assert_eq!(size_of::<WndClass>(), 80);
    assert_eq!(size_of::<Msg>(), 48);
    assert_eq!(size_of::<Paint>(), 72);
    assert_eq!(size_of::<MonitorInfo>(), 40);
    assert_eq!(size_of::<TrackMouse>(), 24);
    assert_eq!(size_of::<IconInfo>(), 32);
    assert_eq!(size_of::<BitmapSize>(), 32);
    assert_eq!(size_of::<BitmapHeader>(), 40);
    assert_eq!(size_of::<NotifyIcon>(), 976);
    assert_eq!(size_of::<NotifyPlace>(), 40);
    assert_eq!(size_of::<SecurityAttributes>(), 24);
}

/// SECURITY_ATTRIBUTES.
#[repr(C)]
pub struct SecurityAttributes {
    pub size: u32,
    pub descriptor: usize,
    pub inherit: i32,
}

dll!("kernel32" {
    pub fn HeapSetInformation(heap: H, what: u32, v: *const u32, n: usize) -> i32;
    pub fn GetDriveTypeW(root: W) -> u32;
    pub fn GetVolumeInformationW(root: W, name: usize, n: u32, serial: usize, longest: usize, flags: *mut u32, system: usize, m: u32) -> i32;
    pub fn GetDiskFreeSpaceExW(dir: W, free: *mut u64, total: usize, all: usize) -> i32;
    pub fn CreateDirectoryW(dir: W, security: *const SecurityAttributes) -> i32;
    pub fn MoveFileExW(from: W, to: W, flags: u32) -> i32;
});

dll!("advapi32" {
    pub fn ConvertStringSecurityDescriptorToSecurityDescriptorW(text: W, version: u32, out: *mut usize, n: usize) -> i32;
    pub fn RegDeleteTreeW(root: H, path: W) -> u32;
});

dll!("shell32" {
    pub fn SHCreateItemFromParsingName(path: W, context: usize, iid: *const Guid, out: *mut P) -> i32;
});

dll!("user32" {
    pub fn GetForegroundWindow() -> H;
    pub fn EnableWindow(h: H, on: i32) -> i32;
    pub fn FillRect(dc: H, r: *const RectI, brush: H) -> i32;
});

dll!("gdi32" {
    pub fn CreateCompatibleBitmap(dc: H, w: i32, h: i32) -> H;
    pub fn BitBlt(to: H, x: i32, y: i32, w: i32, h: i32, from: H, fx: i32, fy: i32, how: u32) -> i32;
});
