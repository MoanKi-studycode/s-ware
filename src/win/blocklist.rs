//! Danh sách driver có lỗ hổng mà Microsoft chặn. Windows để sẵn một bản trên máy và cập nhật qua Windows Update, nên S-ware
//! không phải tải gì.

use super::der;
use super::identity::{Admin, Version};
use super::sys::{Handle, SYS_DIR, cut_prefix, decode};
use crate::sha::hex;
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Default)]
pub struct Blocklist {
    hashes: HashSet<String>, // mã băm Authenticode, dạng hex
    files: Vec<FileRule>,    // chặn theo tên gốc ghi trong file
    signers: Vec<SignerRule>,
}

/// So với thông tin ghi trong file. Trường trống thì không xét.
#[derive(Default, Clone)]
struct FileRule {
    original: String,
    internal: String,
    about: String,
    product: String,
    min: u64,
    max: u64,
}

/// Chặn mọi file, hoặc chỉ những file khớp files, do một chứng chỉ ký.
#[derive(Default, Clone)]
struct SignerRule {
    root: String, // mã băm phần được ký của một chứng chỉ trong chuỗi, dạng hex
    publisher: String,
    files: Vec<FileRule>,
}

/// Những gì cần biết về một file driver để đối chiếu.
#[derive(Default)]
pub struct Facts {
    pub hashes: Vec<String>,
    pub certs: Vec<String>,
    pub signer: String,
    pub original: String,
    pub internal: String,
    pub about: String,
    pub product: String,
    pub version: u64,
}

fn same(want: &str, got: &str) -> bool {
    want.is_empty() || want.to_lowercase() == got.to_lowercase()
}

impl FileRule {
    fn matches(&self, d: &Facts) -> bool {
        let named = [&self.original, &self.internal, &self.about, &self.product].iter().any(|s| !s.is_empty());
        named
            && d.version >= self.min
            && (self.max == 0 || d.version <= self.max)
            && same(&self.original, &d.original)
            && same(&self.internal, &d.internal)
            && same(&self.about, &d.about)
            && same(&self.product, &d.product)
    }
}

impl Blocklist {
    pub fn blocks(&self, d: &Facts) -> bool {
        d.hashes.iter().any(|h| self.hashes.contains(h))
            || self.files.iter().any(|f| f.matches(d))
            || self.signers.iter().any(|s| {
                same(&s.publisher, &d.signer) && d.certs.contains(&s.root) && (s.files.is_empty() || s.files.iter().any(|f| f.matches(d)))
            })
    }
}

/// Chỉ đọc một lần. None nếu máy không có hoặc Microsoft đã đổi cấu trúc file.
pub static MICROSOFT: LazyLock<Option<Blocklist>> = LazyLock::new(|| {
    let raw = std::fs::read(format!(r"{}\CodeIntegrity\driversipolicy.p7b", *SYS_DIR)).ok()?;
    parse(signed_policy(&raw)?)
});

fn signed_policy(raw: &[u8]) -> Option<&[u8]> {
    let content = der::items(der::signed_content(raw)?)?;
    content.first().filter(|i| i.tag == der::OCTETS).map(|i| i.body)
}

/// Đọc lần lượt các trường. Gặp dữ liệu sai thì đặt bad và trả về giá trị rỗng từ đó trở đi.
struct Reader<'a> {
    b: &'a [u8],
    bad: bool,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        if self.bad || n > self.b.len() {
            self.bad = true;
            return &[];
        }
        let (out, rest) = self.b.split_at(n);
        self.b = rest;
        out
    }
    fn number(&mut self) -> usize {
        self.take(4).try_into().map_or(0, u32::from_le_bytes) as usize
    }
    /// Số phần tử của một danh sách. Mỗi phần tử chiếm ít nhất 4 byte nên số lớn hơn là dữ liệu hỏng.
    fn count(&mut self) -> usize {
        let n = self.number();
        if n > self.b.len() / 4 {
            self.bad = true;
            return 0;
        }
        n
    }
    fn version(&mut self) -> u64 {
        self.take(8).try_into().map_or(0, u64::from_le_bytes)
    }
    fn data(&mut self) -> &'a [u8] {
        let n = self.number();
        let b = self.take(n);
        self.take((4 - n % 4) % 4);
        b
    }
    fn text(&mut self) -> String {
        let b = self.data();
        // Chuỗi luôn có một số 0 theo sau; khác đi nghĩa là đọc lệch chỗ.
        if self.number() != 0 {
            self.bad = true;
        }
        decode(b)
    }
    fn list(&mut self) -> Vec<usize> {
        (0..self.count()).map(|_| self.number()).collect()
    }
}

/// Đọc chính sách chặn mã dạng nhị phân (SIPolicy). Điều kiện nào S-ware không kiểm tra được thì bỏ luật đó, thà thiếu còn hơn
/// báo nhầm driver đang tốt.
fn parse(raw: &[u8]) -> Option<Blocklist> {
    const DENY: usize = 0;
    const ATTRIBUTES: usize = 2;
    const DRIVERS: usize = 131;
    #[derive(Default)]
    struct Rule {
        kind: usize,
        hash: String,
        file: FileRule,
    }
    #[derive(Default)]
    struct Signer {
        rule: SignerRule,
        attribs: Vec<usize>,
        skip: bool,
    }
    let mut r = Reader { b: raw, bad: false };
    let format = r.number();
    r.take(16 + 16 + 4); // loại, nền tảng, tùy chọn
    let [ekus, rules, signers, scenarios] = [(); 4].map(|_| r.number());
    r.version();
    r.number(); // vị trí phần thân
    if !(3..=64).contains(&format) || rules > raw.len() / 24 || signers > raw.len() / 24 || scenarios > 16 || ekus > 1024 {
        return None;
    }
    for _ in 0..ekus {
        r.data();
    }
    let mut rules: Vec<Rule> = (0..rules)
        .map(|_| Rule {
            kind: r.number(),
            file: FileRule { original: r.text(), min: r.version(), ..Default::default() },
            hash: hex(r.data()),
        })
        .collect();
    let signers: Vec<Signer> = (0..signers)
        .map(|_| {
            let mut v = Signer::default();
            if r.number() == 0 {
                v.rule.root = hex(r.data());
            } else {
                r.number(); // một gốc có sẵn của Windows, ghi bằng số
                v.skip = true;
            }
            let ekus = r.list();
            let issuer = r.text();
            v.rule.publisher = r.text();
            let oem = r.text();
            v.skip |= !ekus.is_empty() || !issuer.is_empty() || !oem.is_empty() || v.rule.root.is_empty();
            v.attribs = r.list();
            v
        })
        .collect();
    r.list(); // người được cập nhật chính sách
    r.list(); // người ký mã ở chế độ người dùng
    let (mut denied, mut blocked) = (vec![], vec![]);
    for _ in 0..scenarios {
        let id = r.number();
        r.list();
        r.number();
        for part in 0..3 {
            for allow in 0..2 {
                for _ in 0..r.count() {
                    let (signer, except) = (r.number(), r.list());
                    if id == DRIVERS && part == 0 && allow == 1 && except.is_empty() {
                        denied.push(signer);
                    }
                }
            }
            let files = r.list();
            if id == DRIVERS && part == 0 {
                blocked = files;
            }
        }
    }
    r.number();
    for _ in 0..r.count() {
        for _ in 0..3 {
            r.text();
        }
        if r.number() == 3 {
            r.text();
        } else {
            r.number();
        }
    }
    // Các phần thêm sau này, mỗi phần mở đầu bằng số thứ tự của nó.
    if r.number() != 3 {
        return None;
    }
    for v in &mut rules {
        v.file.max = r.version();
        r.list();
    }
    for _ in &signers {
        r.version();
    }
    if format >= 4 {
        if r.number() != 4 {
            return None;
        }
        for v in &mut rules {
            (v.file.internal, v.file.about, v.file.product) = (r.text(), r.text(), r.text());
        }
    }
    if r.bad {
        return None;
    }

    let mut out = Blocklist::default();
    for i in blocked {
        let v = rules.get(i)?;
        if v.kind != DENY {
            continue;
        }
        if v.hash.is_empty() {
            out.files.push(v.file.clone());
        } else {
            out.hashes.insert(v.hash.clone());
        }
    }
    for i in denied {
        let v = signers.get(i)?;
        if v.skip {
            continue;
        }
        let mut rule = v.rule.clone();
        for a in &v.attribs {
            let a = rules.get(*a)?;
            if a.kind == ATTRIBUTES {
                rule.files.push(a.file.clone());
            }
        }
        // Có điều kiện mà không hiểu được điều kiện nào thì bỏ luật.
        if v.attribs.is_empty() || !rule.files.is_empty() {
            out.signers.push(rule);
        }
    }
    (!out.hashes.is_empty()).then_some(out)
}

/// Đối chiếu một file .sys đang mở với danh sách chặn.
pub fn blocked_driver(h: &Handle, path: &str, mut d: Facts) -> bool {
    let Some(list) = &*MICROSOFT else { return false };
    for alg in ["SHA256", "SHA1"] {
        d.hashes.extend(Admin::open(alg).and_then(|a| a.hash(h)).map(|s| hex(&s)));
    }
    if let Some(v) = Version::open(path) {
        d.version = v.fixed();
        (d.original, d.internal) = (v.text("OriginalFilename"), v.text("InternalName"));
        (d.about, d.product) = (v.text("FileDescription"), v.text("ProductName"));
    }
    list.blocks(&d)
}

pub fn is_driver(path: &str) -> bool {
    path.len() > 4 && path.get(path.len() - 4..).is_some_and(|e| cut_prefix(e, ".sys").is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::der::build::*;

    /// Dựng chính sách nhị phân theo đúng thứ tự mà Windows dùng.
    #[derive(Default)]
    struct Writer(Vec<u8>);

    impl Writer {
        fn n(&mut self, list: &[u32]) -> &mut Self {
            list.iter().for_each(|v| self.0.extend(v.to_le_bytes()));
            self
        }
        fn v(&mut self, v: u64) -> &mut Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        fn data(&mut self, b: &[u8]) -> &mut Self {
            self.n(&[b.len() as u32]);
            self.0.extend_from_slice(b);
            self.0.resize(self.0.len() + (4 - b.len() % 4) % 4, 0);
            self
        }
        fn text(&mut self, list: &[&str]) -> &mut Self {
            for s in list {
                let b: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
                self.data(&b).n(&[0]);
            }
            self
        }
        fn signer(&mut self, root: u8, publisher: &str, oem: &str, attribs: &[u32]) {
            self.n(&[0]).data(&[root]).n(&[0]).text(&["", publisher, oem]).n(&[attribs.len() as u32]).n(attribs);
        }
    }

    fn ver(a: u64, b: u64, c: u64, d: u64) -> u64 {
        a << 48 | b << 32 | c << 16 | d
    }

    fn sample() -> Vec<u8> {
        let mut w = Writer::default();
        w.n(&[11]);
        w.0.resize(w.0.len() + 36, 0);
        w.n(&[0, 5, 4, 2]).v(0).n(&[64]);
        w.n(&[0]).text(&[""]).v(0).data(&[1, 2, 3]); // 0: chặn theo mã băm
        w.n(&[0]).text(&["cu.sys"]).v(0).data(&[]); // 1: chặn theo tên, tới bản 2.0
        w.n(&[2]).text(&["Quat.sys"]).v(0).data(&[]); // 2: thuộc tính, tới bản 4.6
        w.n(&[1]).text(&["*"]).v(0).data(&[]); // 3: cho phép
        w.n(&[0]).text(&[""]).v(0).data(&[9, 9]); // 4: chặn ở chế độ người dùng, không phải driver
        w.signer(0xa1, "", "", &[2]); // chỉ chặn vài file
        w.signer(0xa2, "Hang Xau", "", &[]); // chặn cả hãng
        w.signer(0xa3, "", "Cheat Tool", &[]); // điều kiện S-ware không kiểm tra được
        w.signer(0xa4, "", "", &[3]); // thuộc tính lạ
        w.n(&[0, 0]);
        w.n(&[131, 0, 0x800c]).n(&[0]).n(&[4, 0, 0, 1, 0, 2, 0, 3, 0]).n(&[3, 0, 1, 3]).n(&[0, 0, 0]).n(&[0, 0, 0]);
        w.n(&[12, 0, 0x800c]).n(&[0, 0]).n(&[1, 4]).n(&[0, 0, 0]).n(&[0, 0, 0]);
        w.n(&[0, 1]).text(&["PolicyInfo", "Information", "Id"]).n(&[3]).text(&["10.0"]);
        w.n(&[3]).v(0).n(&[0]).v(ver(2, 0, 0, 0)).n(&[0]).v(ver(4, 6, 0, 0)).n(&[0]).v(0).n(&[0]).v(0).n(&[0]);
        w.v(0).v(0).v(0).v(0);
        w.n(&[4]);
        for _ in 0..5 {
            w.text(&["", "", ""]);
        }
        w.n(&[5]);
        w.0
    }

    #[test]
    fn policy() {
        let file = signed(&tlv(der::OCTETS, &sample()));
        let policy = signed_policy(&file).unwrap();
        let list = parse(policy).unwrap();
        let facts = |hashes: &[&str], certs: &[&str], signer: &str, original: &str, version| Facts {
            hashes: hashes.iter().map(|s| s.to_string()).collect(),
            certs: certs.iter().map(|s| s.to_string()).collect(),
            signer: signer.into(),
            original: original.into(),
            version,
            ..Default::default()
        };
        for (name, d, want) in [
            ("mã băm", facts(&["ff", "010203"], &[], "", "", 0), true),
            ("tên cũ", facts(&[], &[], "", "CU.SYS", ver(1, 9, 0, 0)), true),
            ("tên cũ, bản đã sửa", facts(&[], &[], "", "cu.sys", ver(2, 0, 0, 1)), false),
            ("hãng và file", facts(&[], &["00", "a1"], "", "quat.sys", ver(4, 6, 0, 0)), true),
            ("đúng hãng, bản đã sửa", facts(&[], &["a1"], "", "quat.sys", ver(4, 7, 0, 0)), false),
            ("đúng hãng, file khác", facts(&[], &["a1"], "", "chuot.sys", 0), false),
            ("trùng tên, khác hãng", facts(&[], &["b1"], "", "quat.sys", 0), false),
            ("cả hãng", facts(&[], &["a2"], "Hang Xau", "", 0), true),
            ("cùng nơi cấp chứng chỉ", facts(&[], &["a2"], "Hang Tot", "", 0), false),
            ("điều kiện lạ", facts(&[], &["a3"], "", "", 0), false),
            ("thuộc tính lạ", facts(&[], &["a4"], "", "gi-cung-duoc.sys", 0), false),
            ("luật không cho driver", facts(&["0909"], &[], "", "", 0), false),
            ("không có thông tin", Facts::default(), false),
        ] {
            assert_eq!(list.blocks(&d), want, "{name}");
        }
        // Bị cắt cụt ở bất kỳ đâu cũng phải từ chối, không được sập.
        for n in (0..policy.len() - 4).step_by(4) {
            assert!(parse(&policy[..n]).is_none(), "chấp nhận dữ liệu cụt ở byte {n}");
        }
    }

    // Danh sách thật trên máy: chỉ đọc một file của Windows.
    #[test]
    fn installed() {
        if std::fs::metadata(format!(r"{}\CodeIntegrity\driversipolicy.p7b", *SYS_DIR)).is_err() {
            return; // máy này không có danh sách chặn
        }
        let l = MICROSOFT.as_ref().expect("không đọc được danh sách chặn của Microsoft");
        assert!(l.hashes.len() >= 100 && l.signers.len() >= 10);
    }

    #[test]
    fn driver_names() {
        assert!(is_driver(r"C:\a.SYS") && !is_driver("a.exe") && !is_driver("đ") && !is_driver(""));
    }
}
