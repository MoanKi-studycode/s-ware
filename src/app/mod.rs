//! Phần giữa của S-ware: nhận số liệu, nhớ những gì cần nhớ, và làm việc người dùng yêu cầu sau khi đã hỏi lại.

pub mod act;
pub mod autorun;
pub mod clean;
pub mod game;
pub mod history;
pub mod linux;
pub mod lists;
pub mod logs;
pub mod source;
pub mod store;
#[cfg(test)]
pub mod tests;
pub mod trust;

use crate::engine::text::clean as tidy;
use crate::engine::{Engine, autorun as rules, rules as sort};
use crate::lang::tr;
use crate::model::*;
use crate::win::sys::now_ms;
use source::Source;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Hỏi người dùng Có hay Không, với tiêu đề và nội dung.
pub type Ask = Box<dyn Fn(&str, &str) -> bool + Send + Sync>;
/// Hiện thông báo cạnh đồng hồ: tiêu đề, nội dung, tab sẽ mở khi bấm.
pub type Tell = Box<dyn Fn(&str, &str, &'static str) + Send + Sync>;

pub struct App {
    pub src: Box<dyn Source>,
    pub prefs: store::Prefs,
    pub history: history::History,
    pub trust: Arc<trust::Trust>,
    pub autoruns: autorun::Autoruns,
    pub slow: logs::SlowLog,
    pub wear: logs::WearLog,
    pub game: game::Game,
    linux: linux::Cache,
    clean: clean::Found,
    labels: Mutex<[HashMap<String, String>; 2]>, // mục được phép tin cậy: từ tab An toàn và từ lần quét gần nhất
    ask: Ask,
    tell: Tell,
    asking: Mutex<()>,
    state: Mutex<Arc<State>>,
    watchers: AtomicUsize,
    wake: (Mutex<bool>, Condvar),
}

impl App {
    /// dir trống thì chỉ giữ trong RAM. Lỗi là khóa của câu báo cho người dùng.
    pub fn new(src: Box<dyn Source>, dir: Option<PathBuf>, ask: Ask, tell: Tell) -> Result<App, &'static str> {
        let file = |name: &str| dir.as_ref().map(|d| d.join(name));
        Ok(App {
            src,
            prefs: store::Prefs::open(file(store::PREFS)),
            history: history::History::open(file("thay-doi.json")).map_err(|_| "say.noHistory")?,
            trust: Arc::new(trust::Trust::open(file("tin-cay.json")).map_err(|_| "say.noTrust")?),
            autoruns: autorun::Autoruns::open(file("tu-chay.json")),
            slow: logs::SlowLog::open(file("may-nang.json")),
            wear: logs::WearLog::open(file("o-dia.json")),
            game: game::Game::open(file("choi-game.json")),
            linux: Default::default(),
            clean: Default::default(),
            labels: Default::default(),
            ask,
            tell,
            asking: Mutex::new(()),
            state: Default::default(),
            watchers: AtomicUsize::new(0),
            wake: Default::default(),
        })
    }

    /// Hỏi người dùng. Mỗi lúc chỉ một hộp thoại, để không ai dồn hàng loạt hộp thoại cho người dùng bấm nhầm.
    fn confirm(&self, title: &str, text: &str) -> Result<(), Fail> {
        let Ok(_one) = self.asking.try_lock() else { return Err(Fail::Busy) };
        if (self.ask)(title, text) { Ok(()) } else { Err(Fail::Cancelled) }
    }

    /// Trạng thái mới nhất.
    pub fn state(&self) -> Arc<State> {
        self.state.lock().unwrap().clone()
    }

    pub fn trusted(&self, key: &str) -> bool {
        self.trust.has(key)
    }

    fn publish(&self, st: State) {
        *self.state.lock().unwrap() = Arc::new(st);
    }

    /// Báo có người đang nhìn số liệu, hoặc vừa thôi nhìn. Có người thì lấy mẫu nhanh hơn, và lấy ngay lần đầu.
    pub fn watch(&self, on: bool) {
        if on {
            if self.watchers.fetch_add(1, Relaxed) == 0 {
                *self.wake.0.lock().unwrap() = true;
                self.wake.1.notify_one();
            }
        } else {
            self.watchers.fetch_sub(1, Relaxed);
        }
    }

    /// Lấy mẫu mãi: 2 giây một lần khi có người xem, 5 giây khi chạy nền. Chỉ trở về khi không đọc được Windows nữa.
    pub fn run(self: &Arc<Self>, changed: impl Fn()) -> Fail {
        self.release(); // lần trước S-ware có thể đã bị tắt khi đang ở chế độ chơi game
        for f in [Self::watch_autoruns as fn(&Arc<Self>), Self::watch_wear] {
            let me = self.clone();
            std::thread::spawn(move || f(&me));
        }
        // Ghi đĩa ở luồng riêng, vì vòng lấy mẫu không được chờ đĩa.
        let (slow, log) = channel::<Episode>();
        let me = self.clone();
        std::thread::spawn(move || log.iter().for_each(|e| me.slow.add(e, now_ms())));

        let trust = self.trust.clone();
        let mut engine = Engine::new(move |key| trust.has(key));
        let mut sampler = self.src.sampler();
        let mut wait = Duration::from_millis(500); // CPU cần hai lần chụp mới tính được
        loop {
            let st = match sampler.sample() {
                Ok(s) => engine.feed(s),
                Err(e) => return e,
            };
            for e in &st.slow {
                _ = slow.send(e.clone());
            }
            self.publish(st);
            changed();
            let woken = self.wake.0.lock().unwrap();
            let (mut woken, _) = self.wake.1.wait_timeout_while(woken, wait, |w| !*w).unwrap();
            *woken = false;
            wait = Duration::from_secs(if self.watchers.load(Relaxed) > 0 { 2 } else { 5 });
        }
    }

    fn watch_wear(self: &Arc<Self>) {
        std::thread::sleep(Duration::from_secs(120));
        loop {
            if let Ok(h) = self.src.health() {
                self.wear.add(&h.parts, now_ms());
            }
            std::thread::sleep(Duration::from_secs(21 * 3600));
        }
    }

    /// Đọc các mục tự chạy của một loại. Giá trị thứ hai là còn file chưa kiểm tra xong chữ ký.
    fn autoruns_of(&self, kind: &str) -> Result<(Vec<rules::Autorun>, bool), Fail> {
        let out: Vec<_> = match kind {
            "startup" => self
                .src
                .startup()?
                .iter_mut()
                .filter_map(|s| {
                    sort::startup(s);
                    rules::of_startup(s)
                })
                .collect(),
            "service" => self
                .src
                .services()?
                .iter_mut()
                .filter_map(|s| {
                    sort::service(s);
                    rules::of_service(s)
                })
                .collect(),
            _ => self
                .src
                .tasks()?
                .iter_mut()
                .filter_map(|t| {
                    sort::task(t);
                    rules::of_task(t)
                })
                .collect(),
        };
        let pending = out.iter().any(|a| a.cat == Cat::Pending);
        Ok((out, pending))
    }

    /// Đọc lại đúng loại vừa bị đổi. Windows tự báo khi có thay đổi nên bình thường không tốn gì.
    fn watch_autoruns(self: &Arc<Self>) {
        const SETTLE: i64 = 4_000; // bộ cài thường ghi vài mục liền nhau
        const GAP: i64 = 30_000;
        const SWEEP: i64 = 30 * 60_000; // Windows không báo khi một dịch vụ có sẵn chuyển sang tự động
        let (send, events): (Sender<&'static str>, _) = channel();
        let me = self.clone();
        std::thread::spawn(move || me.src.autoruns(&|kind| _ = send.send(kind)));
        // Để máy yên sau khi đăng nhập rồi mới đọc.
        let mut due = [20_000, 25_000, 30_000].map(|ms| now_ms() + ms);
        let (mut last, mut tries) = ([0i64; 3], [0; 3]);
        loop {
            let next = (due.iter().min().unwrap() - now_ms()).max(0) as u64;
            match events.recv_timeout(Duration::from_millis(next)) {
                Ok(kind) => {
                    if let Some(i) = autorun::KINDS.iter().position(|k| *k == kind) {
                        due[i] = due[i].min((now_ms() + SETTLE).max(last[i] + GAP));
                    }
                    continue;
                }
                // Không theo dõi được nữa thì vẫn đọc lại theo giờ.
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(next)),
                Err(_) => {}
            }
            for (i, kind) in autorun::KINDS.into_iter().enumerate() {
                let now = now_ms();
                if now < due[i] {
                    continue;
                }
                (last[i], due[i]) = (now, now + SWEEP);
                let Ok((list, pending)) = self.autoruns_of(kind) else { continue };
                tries[i] += 1;
                if pending && tries[i] < 30 {
                    due[i] = now + 3_000;
                    continue;
                }
                tries[i] = 0;
                self.tell_new(&self.autoruns.learn(kind, &list, now));
            }
        }
    }

    /// Hiện thông báo cạnh đồng hồ. Tên do chương trình tự đặt nên phải làm sạch và cắt ngắn.
    fn tell_new(&self, list: &[rules::Autorun]) {
        let Some(x) = list.first().filter(|_| self.prefs.get("tell.new") != "off") else { return };
        let name = cut(&tidy(&x.name), 60);
        let mut text = match list.len() {
            1 => tf!(&format!("say.newKinds.{}", x.kind), name),
            n => tf!("say.newMany", name, n - 1),
        };
        if list.iter().any(|a| a.cat == Cat::Unknown) {
            text += "\n";
            text += tr("say.newUnknown");
        }
        (self.tell)(tr("say.newTitle"), &text, "check");
    }
}

/// Cắt tên quá dài, để kẻ xấu không đẩy được phần cảnh báo ra khỏi hộp thoại.
fn cut(s: &str, most: usize) -> String {
    match s.char_indices().nth(most) {
        Some((at, _)) => s[..at].to_string() + "...",
        None => s.into(),
    }
}

/// Chữ do chương trình khác đặt, đã sẵn sàng để đưa vào hộp thoại.
fn clip(s: &str) -> String {
    cut(&tidy(s), 200)
}

fn bullets<S: AsRef<str>>(names: &[S], most: usize) -> String {
    let mut b: String = names.iter().take(most).map(|n| format!("- {}\n", clip(n.as_ref()))).collect();
    if names.len() > most {
        b += &tf!("say.moreItems", names.len() - most);
        b.push('\n');
    }
    b
}
