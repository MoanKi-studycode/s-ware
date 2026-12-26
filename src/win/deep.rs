//! Soi bên trong tiến trình: DLL đặt cạnh ứng dụng, và phần đang chạy có khớp với file trên đĩa không.

use super::ffi::*;
use super::procs::{QUERY, open_process};
use super::sys::*;
use crate::model::Id;

const MEM_IMAGE: u32 = 0x100_0000; // vùng nhớ do Windows nạp từ một file chương trình
const MEM_PRIVATE: u32 = 0x20000; // vùng nhớ do chính chương trình, hoặc chương trình khác, tự ghi vào
const INSPECT: u32 = 0x0400 | 0x0010; // PROCESS_QUERY_INFORMATION | PROCESS_VM_READ
const SIDE_MOST: usize = 32; // đủ để giải thích, không để một chương trình làm đầy RAM của S-ware

/// Windows có bảo vệ tiến trình này không (lsass.exe, phần mềm diệt virus, trò chơi có bản quyền). S-ware không đọc bộ nhớ của
/// chúng. Không hỏi được thì coi như có.
fn protected(h: &Handle) -> bool {
    const CLASS_PROTECTION: u32 = 61;
    let mut level = 0u8;
    unsafe { NtQueryInformationProcess(h.0, CLASS_PROTECTION, (&raw mut level).cast(), 1, std::ptr::null_mut()) != 0 || level != 0 }
}

/// Liệt kê các DLL đáng xét (đường dẫn thiết bị) và so phần đang chạy với file trên đĩa.
pub fn inspect_process(id: Id, nt: &str) -> (Vec<String>, bool) {
    let nothing = (vec![], false);
    if nt.to_lowercase().ends_with(r"\lsass.exe") {
        return nothing;
    }
    // Hỏi mức bảo vệ trước, bằng quyền thấp nhất, rồi mới mở để đọc.
    if open_process(id, QUERY).map_or(true, |h| protected(&h)) {
        return nothing;
    }
    let Ok(h) = open_process(id, INSPECT) else { return nothing };
    let side = if in_user_folder(nt) { side_modules(&h, nt) } else { vec![] };
    (side, replaced_image(&h, id, nt))
}

fn query(h: &Handle, at: usize) -> Option<Region> {
    let mut r = Region::default();
    let st = unsafe { NtQueryVirtualMemory(h.0, at, 0, (&raw mut r).cast(), size_of::<Region>(), std::ptr::null_mut()) };
    (st == 0).then_some(r)
}

/// Các DLL nằm cùng thư mục với chương trình. Đó là chỗ kẻ xấu đặt DLL giả cạnh một ứng dụng có chữ ký, để ứng dụng nạp nhầm.
/// Hỏi thẳng bản đồ bộ nhớ thay vì danh sách DLL, vì danh sách đó sửa được.
fn side_modules(h: &Handle, nt: &str) -> Vec<String> {
    let dir = dir_of(nt).to_lowercase();
    let mut out: Vec<String> = vec![];
    let mut name = Blob::new(16 + 2 * 1024);
    let (mut last, mut at) = (0, 0usize);
    while let Some(r) = query(h, at) {
        let next = r.base.saturating_add(r.size);
        if next <= at {
            break;
        }
        at = next;
        if r.kind != MEM_IMAGE || r.allocation == last {
            continue;
        }
        last = r.allocation;
        let file = mapped_file(h, r.allocation, &mut name);
        if file.is_empty() || file.to_lowercase() == nt.to_lowercase() || dir_of(&file).to_lowercase() != dir || out.contains(&file) {
            continue;
        }
        out.push(file);
        if out.len() == SIDE_MOST {
            break;
        }
    }
    out
}

/// File có nằm ở nơi người dùng thường ghi được không.
fn in_user_folder(nt: &str) -> bool {
    let low = nt.to_lowercase();
    let parts: Vec<&str> = low.split('\\').collect(); // "", "device", "harddiskvolume3", "users", ...
    parts.len() > 4 && parts[1] == "device" && (parts[3] == "users" || parts[3] == "programdata")
}

/// File mà vùng nhớ ở at được nạp từ đó, dạng đường dẫn thiết bị.
fn mapped_file(h: &Handle, at: usize, buf: &mut Blob) -> String {
    const CLASS_MAPPED_NAME: u32 = 2;
    let st = unsafe { NtQueryVirtualMemory(h.0, at, CLASS_MAPPED_NAME, buf.ptr().cast(), buf.len(), std::ptr::null_mut()) };
    let b = buf.bytes();
    let n = u16at(b, 0) as usize;
    if st != 0 { String::new() } else { b.get(16..16 + n).map_or(String::new(), decode) } // tên nằm ngay sau UNICODE_STRING
}

pub(super) fn read_memory(h: &Handle, at: usize, buf: &mut [u8]) -> bool {
    let mut n = 0;
    unsafe { NtReadVirtualMemory(h.0, at, buf.as_mut_ptr().cast(), buf.len(), &mut n) == 0 && n == buf.len() }
}

/// Nhận ra kiểu "rút ruột" tiến trình: mở một chương trình tử tế rồi thay mã của nó trong bộ nhớ. Chỉ kết luận khi chắc chắn;
/// mọi trường hợp không đọc được hoặc file vừa đổi đều trả về false.
fn replaced_image(h: &Handle, id: Id, nt: &str) -> bool {
    let Some(image) = image_base(h) else { return false };
    let Some(r) = query(h, image) else { return false };
    let mut head = [0; 4096];
    if !read_memory(h, image, &mut head) {
        return false;
    }
    // Vài phần mềm chống sao chép xóa phần đầu này sau khi chạy.
    let Some(running) = build_stamp(&head) else { return false };
    if r.kind == MEM_PRIVATE {
        return true; // Windows luôn nạp chương trình từ file, không bao giờ vào vùng nhớ riêng
    }
    // File đổi sau khi chương trình đã chạy thì chỉ là vừa cập nhật.
    disk_stamp(nt).is_some_and(|(disk, changed)| changed < id.start && disk != running)
}

/// Hỏi Windows xem chương trình chính nằm ở đâu trong bộ nhớ của nó.
pub(super) fn image_base(h: &Handle) -> Option<usize> {
    const CLASS_BASIC: u32 = 0;
    const OFF_PEB: usize = 8;
    const OFF_IMAGE_BASE: usize = 16;
    let mut basic = Blob::new(48);
    if unsafe { NtQueryInformationProcess(h.0, CLASS_BASIC, basic.ptr().cast(), 48, std::ptr::null_mut()) } != 0 {
        return None;
    }
    let peb = u64at(basic.bytes(), OFF_PEB) as usize;
    let mut b = [0; 8];
    (peb != 0 && read_memory(h, peb + OFF_IMAGE_BASE, &mut b)).then(|| u64at(&b, 0) as usize).filter(|a| *a != 0)
}

/// Các giá trị do trình biên dịch ghi vào phần đầu file chạy và Windows không sửa khi nạp: thời điểm biên dịch, số phân đoạn.
fn build_stamp(b: &[u8]) -> Option<(u32, u16)> {
    if b.len() < 64 || !b.starts_with(b"MZ") {
        return None;
    }
    let pe = b.get(u32at(b, 60) as usize..)?;
    (pe.len() >= 24 && pe.starts_with(b"PE\0\0")).then(|| (u32at(pe, 8), u16at(pe, 6)))
}

/// Phần đầu của file, kèm lần cuối file bị đổi theo bất kỳ cách nào, kể cả đổi tên.
fn disk_stamp(nt: &str) -> Option<((u32, u16), u64)> {
    if on_network(nt) {
        return None;
    }
    let f = open_nt(nt)?;
    let mut basic = FileBasic::default();
    if unsafe { GetFileInformationByHandleEx(f.0, 0, (&raw mut basic).cast(), size_of::<FileBasic>() as u32) } == 0 {
        return None;
    }
    let mut head = [0; 4096];
    let n = f.fill(&mut head)?;
    Some((build_stamp(&head[..n])?, basic.created.max(basic.written).max(basic.changed) as u64))
}

/// Nội dung là chương trình thật. Chỉ hai chữ "MZ" thì chưa đủ, vì một file chữ cũng có thể bắt đầu như vậy.
pub fn is_program(h: &Handle) -> bool {
    let mut b = [0; 64];
    if h.fill(&mut b) != Some(64) || !b.starts_with(b"MZ") {
        return false;
    }
    let mut sign = [0; 4];
    unsafe { SetFilePointerEx(h.0, u32at(&b, 60) as i64, std::ptr::null_mut(), 0) != 0 && h.fill(&mut sign) == Some(4) && &sign == b"PE\0\0" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_folders() {
        for (path, want) in [
            (r"\Device\HarddiskVolume3\Users\an\AppData\Local\a\a.exe", true),
            (r"\Device\HarddiskVolume3\ProgramData\a\a.exe", true),
            (r"\Device\HarddiskVolume3\Program Files\Users\a.exe", false),
            (r"\Device\HarddiskVolume3\Windows\a.exe", false),
            (r"\Device\Mup\may\users\a.exe", false),
            ("", false),
        ] {
            assert_eq!(in_user_folder(path), want, "{path}");
        }
    }

    #[test]
    fn program_header() {
        let mut b = vec![0u8; 256];
        b[..2].copy_from_slice(b"MZ");
        b[60] = 128;
        assert_eq!(build_stamp(&b), None);
        b[128..132].copy_from_slice(b"PE\0\0");
        (b[134], b[136]) = (3, 7);
        assert_eq!(build_stamp(&b), Some((7, 3)));
        b[60..64].fill(0xff);
        assert_eq!(build_stamp(&b), None, "vị trí nằm ngoài file");
        for n in 0..64 {
            assert_eq!(build_stamp(&b[..n]), None);
        }
    }
}
