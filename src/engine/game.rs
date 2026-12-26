//! Chương trình nào tạm dừng được khi chơi game.

use super::round1;
use super::slow::{called, faces};
use super::text::among;
use crate::model::*;
use std::collections::{HashMap, HashSet};

/// Một chương trình chạy ngầm mà chế độ chơi game có thể tạm dừng.
#[derive(Clone, Debug, Default)]
pub struct Sleeper {
    pub path: Str,
    pub name: Str,
    pub cpu: f64,
    pub mem: u64,
    pub ids: Vec<Id>,
}

/// Phần mềm mà game cần trong lúc chơi. Bộ gõ và phần mềm chuột, bàn phím móc vào từng lần bấm phím: chúng đứng im thì cả máy
/// bị trễ phím. Trình mở game và chống gian lận đứng im thì game bị văng. WebView2 vẽ giao diện cho nhiều ứng dụng, nên tạm
/// dừng nó là làm đơ cửa sổ của ứng dụng khác.
const NEEDED: &str = "unikey evkey openkey gotiengviet vietkey autohotkey powertoys sharpkeys karabiner \
    xmousebutton lghub logi razer rzsynapse steelseries icue corsair armoury asus msi wooting hyperx ngenuity \
    ds4windows rewasd joytokey betterjoy rtss nvidia nvcontainer nvsphelper radeonsoftware amdrs \
    steam epicgames epicwebhelper riotclient vgtray vgc vanguard battle.net agent easyanticheat beservice upc ubisoft uplay \
    msedgewebview2 eadesktop eabackground origin galaxyclient xbox gameinput gamebar garena faceit bluestacks hd-player";

/// Các chương trình không có cửa sổ mà tạm dừng được không cần quyền quản trị. Phần của Windows, phần bảo vệ máy và điều
/// khiển từ xa không bao giờ có mặt.
pub fn sleepers(rows: &[Row]) -> Vec<Sleeper> {
    let mut bad = HashSet::new();
    for r in rows {
        let base = r.name.to_lowercase();
        let ours = matches!(r.cat, Cat::App | Cat::Background | Cat::Unknown) && !among("SYSTEM", &r.user) && !r.user.ends_with(" SERVICE");
        if !ours
            || r.locked
            || r.elevated
            || !r.window.is_empty()
            || !r.services.is_empty()
            || r.path.is_empty()
            || r.user.is_empty()
            || NEEDED.split_ascii_whitespace().any(|n| base.starts_with(n))
        {
            bad.insert(r.root);
        }
    }
    let faces = faces(rows);
    let mut by_path: HashMap<String, Sleeper> = HashMap::new();
    for r in rows {
        // Thứ người dùng tự tạm dừng thì để yên, kẻo lúc chơi xong lại chạy nó lên.
        if bad.contains(&r.root) || r.suspended {
            continue;
        }
        let f = faces[&r.root];
        let s = by_path.entry(f.path.to_lowercase()).or_insert_with(|| Sleeper { path: f.path.clone(), name: called(f).clone(), ..Default::default() });
        s.cpu += r.cpu;
        s.mem += r.mem;
        s.ids.push(r.id);
    }
    let mut out: Vec<Sleeper> = by_path.into_values().map(|s| Sleeper { cpu: round1(s.cpu), ..s }).collect();
    out.sort_by(|a, b| b.mem.cmp(&a.mem).then_with(|| a.path.cmp(&b.path)));
    out
}
