//! Danh sách tiến trình phẳng không cho biết cái nào kéo theo cái nào: mở một trình duyệt là có thêm hai chục dòng, mở một
//! công cụ lập trình là có thêm node, git, powershell rải khắp nơi. File này gom chúng thành từng nhóm, mỗi nhóm bắt đầu từ
//! chương trình mà người dùng hoặc Windows đã mở.

use super::Engine;
use super::text::among;
use crate::model::*;
use std::collections::{HashMap, HashSet};

/// Thời gian Windows dàn trải các mục khởi động sau khi màn hình nền hiện ra.
const LOGON_WINDOW: u64 = 3 * 60 * SECOND as u64;

/// Những thứ mở hộ chương trình khác nên không phải là chủ của chúng. Chỉ tính khi file đúng là của Windows, nếu không thì
/// file giả tên explorer.exe sẽ tách được các chương trình nó mở ra khỏi nó.
pub const STARTERS: &str = "explorer.exe services.exe svchost.exe winlogon.exe wininit.exe smss.exe csrss.exe userinit.exe sihost.exe \
    taskmgr.exe runtimebroker.exe searchhost.exe startmenuexperiencehost.exe shellexperiencehost.exe shellhost.exe consent.exe \
    taskhostw.exe wlanext.exe system";

/// Những thứ chạy việc của người khác. Hai cửa sổ dòng lệnh hay hai chương trình Python thường chẳng liên quan gì tới nhau,
/// nên không gom chỉ vì cùng một file.
const HOSTS: &str = "svchost.exe cmd.exe powershell.exe pwsh.exe node.exe python.exe pythonw.exe java.exe javaw.exe wscript.exe cscript.exe \
    mshta.exe rundll32.exe bash.exe wsl.exe deno.exe bun.exe ruby.exe perl.exe php.exe dotnet.exe conhost.exe";

#[derive(Clone, Copy, PartialEq)]
pub struct Family {
    id: Id, // tiến trình đứng đầu, có thể đã đóng
    by: By,
}

impl Engine {
    /// Xếp mọi tiến trình vào nhóm và ghi vào rows. rows phải cùng thứ tự với s.procs.
    ///
    /// Nhóm được nhớ từ lần đầu nhìn thấy: nhiều chương trình được một trình khởi chạy mở rồi trình đó thoát ngay, nếu tính
    /// lại thì chúng mất gốc.
    pub(super) fn families(&mut self, s: &Sample, rows: &mut [Row]) {
        for i in 0..s.procs.len() {
            self.settle(s, i, 0);
        }
        let home = self.homes(s);
        for r in rows {
            let f = self.family(r.id);
            let f = home.get(&f.id).copied().unwrap_or(f);
            (r.root, r.by) = (f.id, f.by);
        }
    }

    fn family(&self, id: Id) -> Family {
        self.procs.get(&id).and_then(|t| t.family).unwrap_or(Family { id, by: By::Gone })
    }

    fn settle(&mut self, s: &Sample, i: usize, depth: usize) -> Family {
        let p = &s.procs[i];
        if let Some(f) = self.procs[&p.id].family
            && (f.by != By::Windows || f.id != p.id)
        {
            return f; // By::Windows thì xét lại: tên dịch vụ trong svchost.exe tới muộn hơn vài giây
        }
        let mut f = Family { id: p.id, by: By::Gone };
        if p.system && p.name.eq_ignore_ascii_case("explorer.exe") {
            f.by = By::Logon; // màn hình nền do userinit.exe mở lúc đăng nhập, và trình này luôn thoát ngay
        }
        match self.index.get(&p.parent) {
            Some(&j) if j != i && s.procs[j].id.start <= p.id.start => {
                if let Some(by) = started_by(&s.procs[j], p) {
                    f.by = by;
                } else if depth < 64 {
                    f = self.settle(s, j, depth + 1);
                }
            }
            _ if p.locked => f.by = By::Windows, // trình khởi tạo phiên luôn thoát sau khi mở phần lõi
            _ => {}
        }
        if let Some(t) = self.procs.get_mut(&p.id) {
            t.family = Some(f);
        }
        f
    }

    /// Gộp các nhóm thật ra là một: cùng một file, cùng một gói Store, hoặc phần phụ nằm trong thư mục của chương trình
    /// chính mà chương trình mở nó đã thoát.
    fn homes(&self, s: &Sample) -> HashMap<Id, Family> {
        let mut heads: Vec<(&Proc, Family)> = s.procs.iter().map(|p| (p, self.family(p.id))).filter(|(p, f)| f.id == p.id).collect();
        heads.sort_by_key(|(p, _)| p.id.start);
        let mut out = HashMap::new();
        let mut seen: HashMap<String, Family> = HashMap::new();
        for (p, f) in &heads {
            let Some(key) = same_key(p) else { continue };
            match seen.get(&key) {
                Some(first) => {
                    out.insert(p.id, *first);
                }
                None => {
                    seen.insert(key, *f);
                }
            }
        }
        for (p, f) in &heads {
            if out.contains_key(&p.id) || f.by != By::Gone {
                continue;
            }
            let Some(signer) = signer(p) else { continue };
            let main = heads.iter().find(|(m, mf)| m.id != p.id && mf.by != By::Gone && self::signer(m) == Some(signer) && within(&p.path, &m.path));
            if let Some((_, mf)) = main {
                let to = out.get(&mf.id).copied().unwrap_or(*mf);
                out.insert(p.id, to);
            }
        }
        out
    }
}

/// None khi up là một chương trình thường, tức p thuộc nhóm của up.
fn started_by(up: &Proc, p: &Proc) -> Option<By> {
    if !among(STARTERS, &up.name) || !up.system && !up.locked {
        return None;
    }
    Some(match up.name.to_ascii_lowercase().as_str() {
        "explorer.exe" if p.id.start - up.id.start < LOGON_WINDOW => By::Logon,
        "explorer.exe" | "taskmgr.exe" => By::You,
        "services.exe" => By::Service,
        "svchost.exe" if up.services.split(", ").any(|s| s == "Schedule") => By::Task,
        _ => By::Windows,
    })
}

/// None nghĩa là không gom với ai.
fn same_key(p: &Proc) -> Option<String> {
    if p.path.is_empty() || among(HOSTS, &p.name) {
        return None;
    }
    match &p.file {
        Some(f) if signer(p).is_some() && !f.package.is_empty() => Some(format!("pkg|{}", f.package)),
        _ => Some(format!("file|{}", p.path.to_lowercase())),
    }
}

/// Người ký, chỉ khi chữ ký hợp lệ.
fn signer(p: &Proc) -> Option<&str> {
    p.file.as_ref().filter(|f| f.valid() && !f.sig.signer.is_empty()).map(|f| &*f.sig.signer)
}

/// path có nằm trong thư mục chứa main không. Bỏ qua thư mục quá gần gốc ổ, vì ở đó mọi thứ đều chung.
pub fn within(path: &str, main: &str) -> bool {
    let dir = main[..main.rfind('\\').map_or(0, |i| i + 1)].to_lowercase();
    dir.matches('\\').count() >= 3 && path.to_lowercase().starts_with(&dir)
}

/// Ghi vào máy ảo WSL xem chương trình nào đang dùng nó. Máy ảo do dịch vụ của Windows mở nên nhìn tiến trình cha không biết
/// được, nhưng ai dùng WSL thì phải giữ một wsl.exe đang chạy. Không thấy wsl.exe nào thì để trống, không đoán.
///
/// Phần bộ nhớ của máy ảo (vmmem...) không có file nên không có chữ ký để xét, và tên thì ai cũng đặt được. Chỉ nhận nó khi
/// chính vmwp.exe của Windows đã mở ra nó.
pub fn vm_users(rows: &mut [Row]) {
    let mut hosts = HashSet::new();
    let mut roots = Vec::new();
    for r in rows.iter().filter(|r| r.microsoft) {
        if r.system && r.name.eq_ignore_ascii_case("vmwp.exe") {
            hosts.insert(r.id);
        } else if r.name.eq_ignore_ascii_case("wsl.exe") && !roots.contains(&r.root) {
            roots.push(r.root);
        }
    }
    roots.sort();
    for r in rows {
        if !r.path.is_empty() || !r.parent.is_some_and(|p| hosts.contains(&p)) || !r.name.to_ascii_lowercase().starts_with("vmmem") {
            continue;
        }
        r.cat = Cat::Windows;
        if r.name.eq_ignore_ascii_case("vmmemWSL") {
            r.vm_for = roots.clone();
        }
    }
}
