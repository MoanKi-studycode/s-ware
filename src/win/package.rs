//! Chữ ký của gói ứng dụng Store.
//!
//! Nhiều ứng dụng Store không ký từng file .exe. Thay vào đó, cả gói được ký: AppxSignature.p7x ký mã băm của
//! AppxBlockMap.xml, còn file này ghi mã băm từng khúc 64 KB của mọi file trong gói. S-ware đi theo đúng chuỗi đó, nên một file
//! .exe bị thay sẽ không khớp dù vẫn nằm trong thư mục của gói.

use super::der;
use super::identity::verify_file;
use super::sys::{Handle, fast_sha256, open_nt};
use super::xml::{Event, Node, Reader};
use crate::codec::base64;
use crate::model::{SigState, Signature};

const BLOCK: usize = 64 << 10;

/// Tách "...\WindowsApps\<gói>\<file>" thành thư mục gói, tên file bên trong và tên gói.
pub fn package_dir(nt: &str) -> Option<(&str, &str, &str)> {
    const MARK: &str = r"\windowsapps\";
    let start = nt.to_ascii_lowercase().find(MARK)? + MARK.len();
    let (name, inside) = nt[start..].split_once('\\')?;
    (name.matches('_').count() == 4).then(|| (&nt[..start + name.len()], inside, name))
}

fn read_nt(nt: &str, most: usize) -> Option<Vec<u8>> {
    open_nt(nt)?.read_all(most)
}

/// Chữ ký của gói, nếu nội dung của file h khớp với bản kê đã ký. Đọc không được thì là "không rõ".
pub fn check_package(dir: &str, inside: &str, h: &Handle) -> Signature {
    try_package(dir, inside, h).unwrap_or_default()
}

fn try_package(dir: &str, inside: &str, h: &Handle) -> Option<Signature> {
    let seal_path = format!(r"{dir}\AppxSignature.p7x");
    let seal = open_nt(&seal_path)?;
    let raw = seal.read_all(4 << 20)?;
    let seen = verify_file(&seal, &format!(r"\\?\GLOBALROOT{seal_path}"));
    let mut sig = seen.sig;
    if sig.state != SigState::Valid {
        return Some(sig);
    }
    let broken = Signature { state: SigState::Broken, signer: sig.signer.clone(), ..Default::default() };
    let want = map_digest(&raw)?;
    let list = read_nt(&format!(r"{dir}\AppxBlockMap.xml"), 64 << 20)?;
    if fast_sha256(&list)? != want {
        return Some(broken);
    }
    let list = String::from_utf8(list).ok()?;
    h.rewind();
    if !matches(&list, inside, |buf| h.fill(buf))? {
        return Some(broken);
    }
    sig.package = true;
    // Chứng chỉ do Store cấp chỉ ghi một mã số. Tên hãng nằm trong bản kê của gói, và chỉ đáng tin khi Microsoft đã duyệt gói;
    // gói cài ngoài Store thì tự khai tên gì cũng được.
    if seen.root
        && !sig.microsoft
        && let Some(name) = publisher(dir, &list)
    {
        sig.signer = name.into();
    }
    Some(sig)
}

fn publisher(dir: &str, list: &str) -> Option<String> {
    let b = read_nt(&format!(r"{dir}\AppxManifest.xml"), 4 << 20)?;
    let mut rest = &b[..];
    let same = matches(list, "AppxManifest.xml", |buf| {
        let n = buf.len().min(rest.len());
        buf[..n].copy_from_slice(&rest[..n]);
        rest = &rest[n..];
        Some(n)
    })?;
    let name = Node::parse(std::str::from_utf8(&b).ok()?)?.text_at("Properties/PublisherDisplayName").trim().to_string();
    (same && !name.is_empty() && !name.starts_with("ms-resource:")).then_some(name)
}

/// Lấy mã băm của AppxBlockMap.xml ra khỏi phần đã được ký. Phải đọc đúng cấu trúc PKCS #7: tìm chữ "AXBM" ở bất kỳ đâu trong
/// file thì kẻ xấu chỉ cần chèn thêm một đoạn giả ở phần không ký.
fn map_digest(p7x: &[u8]) -> Option<[u8; 32]> {
    let spc = der::sequence(der::signed_content(p7x.strip_prefix(b"PKCX")?)?)?; // SpcIndirectDataContent: dữ liệu, rồi tới mã băm
    let digest = spc.get(1).filter(|i| i.tag == der::SEQUENCE && spc.len() == 2)?;
    let digest = der::items(digest.body)?;
    let sums = digest.get(1).filter(|i| i.tag == der::OCTETS && digest.len() == 2)?.body;
    let sums = sums.strip_prefix(b"APPX")?;
    sums.chunks_exact(36).find(|c| c.starts_with(b"AXBM"))?[4..].try_into().ok()
}

/// So nội dung của một file với các mã băm trong AppxBlockMap.xml. read đổ đầy vùng đệm, trả về ít hơn khi hết file. None là
/// không kết luận được.
fn matches(list: &str, inside: &str, mut read: impl FnMut(&mut [u8]) -> Option<usize>) -> Option<bool> {
    let mut buf = vec![0; BLOCK];
    let mut found = false;
    let mut depth = 0; // tính từ phần tử File cần tìm
    for e in Reader::new(list) {
        let attr = |attrs: &[(&str, String)], name| attrs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.clone()).unwrap_or_default();
        match e.ok()? {
            Event::Open { name: "BlockMap", attrs, .. } if attr(&attrs, "HashMethod") != "http://www.w3.org/2001/04/xmlenc#sha256" => return None,
            Event::Open { name: "File", attrs, closed } if !found && attr(&attrs, "Name").to_lowercase() == inside.to_lowercase() => {
                found = true;
                if closed {
                    break;
                }
            }
            Event::Open { name, attrs, closed } if found => {
                if name == "Block" && depth == 0 {
                    let n = read(&mut buf)?;
                    if n == 0 || base64(&fast_sha256(&buf[..n])?) != attr(&attrs, "Hash") {
                        return Some(false);
                    }
                }
                depth += !closed as i32;
            }
            Event::Close if found => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    if !found {
        return None; // bản kê không nhắc tới file này
    }
    Some(read(&mut buf[..1])? == 0) // dư dữ liệu nghĩa là file đã bị nối thêm
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::der::build::*;

    fn check(list: &str, file: &str, body: &[u8]) -> Option<bool> {
        let mut rest = body;
        matches(list, file, |buf| {
            let n = buf.len().min(rest.len());
            buf[..n].copy_from_slice(&rest[..n]);
            rest = &rest[n..];
            Some(n)
        })
    }

    #[test]
    fn block_map() {
        let content = vec![b's'; BLOCK + 10];
        let hash = |b: &[u8]| base64(&crate::sha::sha256(b));
        let list = format!(
            r#"<BlockMap xmlns="x" HashMethod="http://www.w3.org/2001/04/xmlenc#sha256"><File Name="a.txt" Size="0"/><File Name="app\X.exe" Size="1"><Block Hash="{}"><Extra/></Block><Block Hash="{}" Size="9"/></File><File Name="b"><Block Hash="x"/></File></BlockMap>"#,
            hash(&content[..BLOCK]),
            hash(&content[BLOCK..])
        );
        let mut changed = content.clone();
        changed[BLOCK + 1] += 1;
        let mut longer = content.clone();
        longer.push(1);
        for (name, file, body, want) in [
            ("đúng", r"app\x.exe", &content[..], true),
            ("sửa một byte", r"app\x.exe", &changed, false),
            ("cắt bớt", r"app\x.exe", &content[..BLOCK], false),
            ("bỏ trống", r"app\x.exe", &[], false),
            ("nối thêm", r"app\x.exe", &longer, false),
            ("rỗng sẵn", "a.txt", &[], true),
        ] {
            assert_eq!(check(&list, file, body), Some(want), "{name}");
        }
        assert_eq!(check(&list, "la.exe", &content), None, "file không có trong bản kê thì không được kết luận");
        assert_eq!(check(&list.replace("sha256", "md5"), r"app\x.exe", &content), None, "cách băm lạ phải bị từ chối");
        assert_eq!(check(&list[..list.len() / 2], r"app\x.exe", &content), None, "bản kê hỏng");
    }

    #[test]
    fn signed_digest() {
        let want = [7u8; 32];
        let blob = [&b"APPXAXPC"[..], &[1; 32], b"AXBM", &want].concat();
        let make = |digest: &[u8]| {
            let spc = seq(&[&seq(&[&OID]), &seq(&[&seq(&[&OID]), &tlv(der::OCTETS, digest)])]);
            [&b"PKCX"[..], &signed(&spc)].concat()
        };
        assert_eq!(map_digest(&make(&blob)), Some(want));
        // Đoạn "AXBM" giả nằm ngoài phần được ký không được dùng tới.
        assert_eq!(map_digest(&[make(b"APPX"), blob.clone()].concat()), None);
        for b in [&b""[..], b"PKCX", b"PKCX\x30\x80", &make(b"")] {
            assert_eq!(map_digest(b), None);
        }
        let good = make(&blob);
        for n in 0..good.len() {
            map_digest(&good[..n]);
        }
    }

    #[test]
    fn package_folders() {
        assert_eq!(
            package_dir(r"\Device\X\Program Files\WindowsApps\A.B_1.0_x64__h\app\x.exe"),
            Some((r"\Device\X\Program Files\WindowsApps\A.B_1.0_x64__h", r"app\x.exe", "A.B_1.0_x64__h"))
        );
        assert_eq!(package_dir(r"\Device\X\Temp\WindowsApps\x.exe"), None);
    }
}
