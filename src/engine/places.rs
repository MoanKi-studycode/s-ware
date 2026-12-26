//! Nhận ra những thư mục quen, để nói nó là gì và có thu gọn được không.
//!
//! Chỉ dựa vào tên và chỗ nằm, nên đây là lời giải thích cho người đọc chứ không phải căn cứ để xóa gì.

use crate::model::{Place, Space};

/// Mẫu đường dẫn viết thường, tính từ gốc ổ. `*` là một tên bất kỳ, `**` ở đầu là nằm đâu cũng được. Mẫu đứng trước thắng.
/// Tên có dấu `!` chỉ đúng trên ổ chứa Windows.
const KNOWN: [(&str, &str); 73] = [
    ("winsxs", "!windows/winsxs"),
    ("installer", "!windows/installer"),
    ("updates", "!windows/softwaredistribution"),
    ("temp", "!windows/temp"),
    ("assembly", "!windows/assembly"),
    ("system32", "!windows/system32"),
    ("windows", "!windows"),
    ("winold", "windows.old"),
    ("programs", "!program files"),
    ("programs", "!program files (x86)"),
    ("store", "!program files/windowsapps"),
    ("setups", "!programdata/package cache"),
    ("programdata", "!programdata"),
    ("pagefile", "pagefile.sys"),
    ("pagefile", "swapfile.sys"),
    ("hiberfil", "hiberfil.sys"),
    ("bin", "$recycle.bin"),
    ("restore", "system volume information"),
    ("shared", "!users/public"),
    ("profile", "!users/*"),
    ("users", "!users"),
    ("downloads", "!users/*/downloads"),
    ("onedrive", "!users/*/onedrive"),
    ("temp", "!users/*/appdata/local/temp"),
    ("appstore", "!users/*/appdata/local/packages"),
    ("programs", "!users/*/appdata/local/programs"),
    ("appdata", "!users/*/appdata"),
    ("appdata", "!users/*/appdata/local"),
    ("appdata", "!users/*/appdata/roaming"),
    ("appdata", "!users/*/appdata/locallow"),
    ("browser", "**/google/chrome/user data"),
    ("browser", "**/microsoft/edge/user data"),
    ("browser", "**/bravesoftware/brave-browser/user data"),
    ("browser", "**/coccoc/browser/user data"),
    ("browser", "**/mozilla/firefox/profiles"),
    ("zalo", "**/zalo received files"),
    ("zalo", "**/zalo data"),
    ("zalo", "**/zalopc"),
    ("games", "**/steamapps"),
    ("games", "**/riot games"),
    ("games", "**/epic games"),
    ("games", "**/xboxgames"),
    ("jsdeps", "**/node_modules"),
    ("pyenv", "**/.venv"),
    ("pyenv", "**/venv"),
    ("build", "**/target"),
    ("git", "**/.git"),
    ("cache", "**/npm-cache"),
    ("cache", "**/npm_cache"),
    ("cache", "**/.pnpm-store"),
    ("cache", "**/pnpm/store"),
    ("cache", "**/yarn/cache"),
    ("cache", "**/yarn/berry/cache"),
    ("cache", "**/pip/cache"),
    ("cache", "**/uv/cache"),
    ("cache", "**/.gradle/caches"),
    ("cache", "**/.cargo/registry"),
    ("cache", "**/.nuget/packages"),
    ("cache", "**/go/pkg/mod"),
    ("cache", "**/go-build"),
    ("cache", "**/ms-playwright"),
    ("cache", "**/.cache/puppeteer"),
    ("ai", "**/.ollama/models"),
    ("ai", "**/.lmstudio/models"),
    ("ai", "**/.cache/huggingface"),
    ("emulator", "**/.android/avd"),
    ("emulator", "**/android/sdk/system-images"),
    ("disk", "**/*.vhdx"),
    ("disk", "**/*.vhd"),
    ("disk", "**/*.vmdk"),
    ("disk", "**/*.vdi"),
    ("disc", "**/*.iso"),
    ("disc", "**/*.img"),
];

/// Những loại thường thu gọn được, theo thứ tự nên xem.
const LEAN: [&str; 15] =
    ["bin", "temp", "winold", "updates", "downloads", "disc", "games", "jsdeps", "build", "cache", "pyenv", "ai", "disk", "emulator", "hiberfil"];
/// Tổng nhỏ hơn chừng này thì không đáng nhắc.
const WORTH: u64 = 100 << 20;

fn matches(pattern: &str, path: &[String]) -> bool {
    let loose = pattern.strip_prefix("**/");
    let want: Vec<&str> = loose.unwrap_or(pattern).split('/').collect();
    if path.len() < want.len() || loose.is_none() && path.len() != want.len() {
        return false;
    }
    path[path.len() - want.len()..].iter().zip(want).all(|(have, want)| match want.strip_prefix('*') {
        Some(end) => have.len() > end.len() && have.ends_with(end),
        None => have == want,
    })
}

/// Thứ ở đường dẫn này là gì. path là các tên từ gốc ổ, viết thường.
pub fn kind(path: &[String], x: &Place, system: bool) -> Option<&'static str> {
    let (key, _) = KNOWN.iter().find(|(_, p)| {
        let here = p.strip_prefix('!');
        (here.is_none() || system) && matches(here.unwrap_or(p), path)
    })?;
    let file = ["pagefile", "hiberfil", "disk", "disc"].contains(key);
    // "target" là một từ thường gặp; thư mục build của Rust luôn có một trong hai thư mục này.
    let sure = *key != "build" || x.inside.iter().any(|i| ["debug", "release"].contains(&&*i.name));
    (file != x.dir && sure).then_some(key)
}

/// Một loại thứ thu gọn được, và những chỗ có nó.
#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    pub key: &'static str,
    pub bytes: u64,
    pub places: Vec<(Vec<crate::model::Str>, u64)>, // các tên từ gốc ổ, xếp từ lớn tới nhỏ
}

pub fn tips(s: &Space) -> Vec<Tip> {
    fn walk(x: &Place, names: &mut Vec<crate::model::Str>, low: &mut Vec<String>, system: bool, out: &mut Vec<Tip>) {
        for i in &x.inside {
            names.push(i.name.clone());
            low.push(i.name.to_lowercase());
            match kind(low, i, system).and_then(|k| out.iter_mut().find(|t| t.key == k)) {
                // Thứ nằm trong một thứ đã nhận ra thì không đếm lần nữa.
                Some(t) => {
                    t.bytes += i.bytes;
                    t.places.push((names.clone(), i.bytes));
                }
                None => walk(i, names, low, system, out),
            }
            names.pop();
            low.pop();
        }
    }
    let mut out: Vec<Tip> = LEAN.iter().map(|key| Tip { key, bytes: 0, places: vec![] }).collect();
    walk(&s.root, &mut vec![], &mut vec![], s.volume.system, &mut out);
    out.retain(|t| t.bytes >= WORTH);
    out.iter_mut().for_each(|t| t.places.sort_by_key(|p| std::cmp::Reverse(p.1)));
    out.sort_by_key(|t| std::cmp::Reverse(t.bytes));
    out
}

/// Những file lớn nhất, kèm đường dẫn.
pub fn largest(s: &Space, most: usize) -> Vec<(Vec<crate::model::Str>, u64, i64)> {
    fn walk<'a>(x: &'a Place, path: &mut Vec<&'a crate::model::Str>, out: &mut Vec<(Vec<crate::model::Str>, u64, i64)>) {
        for i in &x.inside {
            path.push(&i.name);
            if i.dir {
                walk(i, path, out);
            } else {
                out.push((path.iter().map(|n| (*n).clone()).collect(), i.bytes, i.at));
            }
            path.pop();
        }
    }
    let mut out = vec![];
    walk(&s.root, &mut vec![], &mut out);
    out.sort_by_key(|x| std::cmp::Reverse(x.1));
    out.truncate(most);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang;
    use crate::model::Volume;

    const GB: u64 = 1 << 30;

    fn dir(name: &str, inside: Vec<Place>) -> Place {
        Place { name: name.into(), dir: true, bytes: inside.iter().map(|x| x.bytes).sum(), inside, ..Default::default() }
    }
    fn file(name: &str, bytes: u64) -> Place {
        Place { name: name.into(), bytes, ..Default::default() }
    }
    fn what(path: &str, x: &Place, system: bool) -> Option<&'static str> {
        kind(&path.to_lowercase().split('\\').map(String::from).collect::<Vec<_>>(), x, system)
    }

    #[test]
    fn known_places() {
        let d = dir("x", vec![]);
        for (path, want) in [
            (r"Windows", Some("windows")),
            (r"Windows\WinSxS", Some("winsxs")),
            (r"Users\An", Some("profile")),
            (r"Users\Public", Some("shared")),
            (r"Users\An\Downloads", Some("downloads")),
            (r"Users\An\AppData\Local\Temp", Some("temp")),
            (r"Users\An\code\web\node_modules", Some("jsdeps")),
            (r"Users\An\Windows", None),
            (r"code\Users\An\Downloads", None),
            (r"node_modules_cu", None),
        ] {
            assert_eq!(what(path, &d, true), want, "{path}");
        }
        assert_eq!(what("Windows", &d, false), None, "thư mục tên Windows ở ổ khác không phải Windows đang chạy");
        assert_eq!(what(r"VMs\ext4.vhdx", &file("ext4.vhdx", 1), false), Some("disk"));
        assert_eq!(what(r"VMs\a.vhdx", &d, false), None, "thư mục đặt tên giống file");
        assert_eq!(what(r"node_modules", &file("node_modules", 1), false), None);
        assert_eq!(what(r"code\target", &d, false), None, "không chắc là thư mục build");
        assert_eq!(what(r"code\target", &dir("target", vec![dir("debug", vec![])]), false), Some("build"));
    }

    #[test]
    fn tips_and_largest() {
        let web = |n| dir(n, vec![dir("node_modules", vec![dir("a", vec![dir("node_modules", vec![file("b.node", GB)])])])]);
        let s = Space {
            volume: Volume { system: true, ..Default::default() },
            root: dir(r"C:\", vec![web("mot"), web("hai"), file("hiberfil.sys", 4 * GB), dir("Downloads", vec![file("nho.iso", 20 << 20)])]),
            ..Default::default()
        };
        let t = tips(&s);
        assert_eq!(t.iter().map(|t| (t.key, t.bytes, t.places.len())).collect::<Vec<_>>(), [("hiberfil", 4 * GB, 1), ("jsdeps", 2 * GB, 2)]);
        let l = largest(&s, 2);
        assert_eq!((l.len(), &*l[0].0[0], l[1].0.len()), (2, "hiberfil.sys", 5));
    }

    #[test]
    fn places_have_words() {
        for (key, _) in KNOWN {
            assert!(lang::maybe(&format!("place.{key}")).is_some(), "place.{key}");
        }
        for key in LEAN {
            assert!(KNOWN.iter().any(|k| k.0 == key) && lang::maybe(&format!("place.{key}.do")).is_some(), "place.{key}.do");
        }
    }
}
