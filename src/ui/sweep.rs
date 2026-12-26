//! Tab Quét và dọn: tìm file lạ, đo và dọn file thừa.

use super::check::{Entry1, does};
use super::fmt::{when, whole};
use super::*;
use crate::engine::text::file_name;
use crate::lang::bytes;
use crate::win::clean::Stop;
use crate::win::sys::now_ms;
use std::cell::Cell;
use std::sync::atomic::Ordering::Relaxed;

pub struct Sweep {
    step: Option<&'static str>, // hunt, junk
    seen: usize,
    looked: usize,
    strays: Option<Vec<Stray>>,
    junk: Option<Vec<Junk>>,
    freed: u64,
    stop: Arc<Stop>,
    picks: HashSet<&'static str>,
}

impl Default for Sweep {
    fn default() -> Sweep {
        // Trình duyệt và Thùng rác có cái giá riêng nên để người dùng tự chọn.
        Sweep { step: None, seen: 0, looked: 0, strays: None, junk: None, freed: 0, stop: Default::default(), picks: ["temp", "crash", "shader"].into() }
    }
}

impl Drop for Sweep {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed); // đóng cửa sổ thì thôi quét
    }
}

/// Kết quả lần quét trước, để mở lại S-ware vẫn thấy. Chỉ là con số để xem; muốn dọn thì phải quét lại, vì file có thể đã đổi.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Past {
    at: i64,
    looked: u64,
    found: u64,
    junk: u64,
}

const PAST: &str = "sweep.last";

impl Past {
    fn text(&self) -> String {
        format!("{} {} {} {}", self.at, self.looked, self.found, self.junk)
    }
    fn read(s: &str) -> Option<Past> {
        let mut n = s.split(' ').map(|x| x.parse::<u64>().ok());
        let mut next = || n.next().flatten();
        let p = Past { at: i64::try_from(next()?).ok()?, looked: next()?, found: next()?, junk: next()? };
        // File cài đặt ai cũng sửa được; ngày vô lý thì coi như chưa quét.
        (p.at > 0 && p.at <= now_ms()).then_some(p)
    }
}

/// Những chỗ sẽ tìm file lạ, gom từ danh sách trong win/clean.rs.
const PLACES: [&str; 5] = ["temp", "down", "app", "public", "boot"];
const JUNK: [&str; 5] = ["temp", "crash", "shader", "browser", "bin"];

impl Ui {
    /// Nhớ kết quả vừa có.
    fn keep_past(&mut self) {
        let s = &self.sweep;
        if let (Some(l), Some(j)) = (&s.strays, &s.junk) {
            let last = Past { at: now_ms(), looked: s.looked as u64, found: l.len() as u64, junk: j.iter().map(|x| x.bytes).sum() };
            self.save(PAST, &last.text());
        }
    }

    fn scan(&mut self, all: bool) {
        if self.sweep.step.is_some() {
            return;
        }
        self.sweep.stop = Default::default();
        self.scan_step(if all { "hunt" } else { "junk" });
    }

    fn scan_step(&mut self, step: &'static str) {
        (self.sweep.step, self.sweep.seen) = (Some(step), 0);
        let stop = self.sweep.stop.clone();
        let send = self.line();
        // Báo tiến độ thưa thôi, kẻo giao diện vẽ lại hàng nghìn lần.
        let last = Cell::new(Instant::now());
        let seen = move |n: usize| {
            if last.get().elapsed().as_millis() > 120 {
                last.set(Instant::now());
                send(Box::new(move |ui| {
                    ui.sweep.seen = n;
                    ui.redraw();
                }));
            }
        };
        if step == "hunt" {
            self.work(
                move |a| {
                    let total = Cell::new(0);
                    a.hunt(&stop, &|n| {
                        total.set(n);
                        seen(n);
                    })
                    .map(|l| (l, total.get()))
                },
                |ui, r| {
                    match r {
                        Ok((l, n)) => {
                            (ui.sweep.strays, ui.sweep.looked) = (Some(l), n);
                            ui.scan_step("junk");
                        }
                        Err(e) => ui.scan_failed(e),
                    }
                    ui.redraw();
                },
            );
        } else {
            self.work(
                move |a| a.junk(&stop, &seen),
                |ui, r| {
                    match r {
                        Ok(l) => {
                            (ui.sweep.junk, ui.sweep.step) = (Some(l), None);
                            ui.keep_past();
                        }
                        Err(e) => ui.scan_failed(e),
                    }
                    ui.redraw();
                },
            );
        }
        self.redraw();
    }

    fn scan_failed(&mut self, e: Fail) {
        self.sweep.step = None;
        if !self.sweep.stop.load(Relaxed) {
            self.say(tr(&format!("errors.{}", e.code())));
        }
    }

    pub fn draw_sweep(&mut self, r: Rect) {
        let top = self.area(VIEW, r);
        let (x, w) = (r.x + 18.0, (r.w - 42.0).min(1000.0));
        let mut y = r.y + 6.0 - top;
        let step = self.sweep.step;
        let some: Vec<Junk> = self.sweep.junk.iter().flatten().filter(|x| x.bytes > 0).cloned().collect();
        let total: u64 = some.iter().map(|x| x.bytes).sum();
        let found = self.sweep.strays.as_ref().map_or(0, Vec::len);
        let past = Past::read(&self.app.prefs.get(PAST)).filter(|_| self.sweep.junk.is_none());
        let (title, note) = match (step, past) {
            (Some(s), _) => (tr(&format!("sweep.doing.{s}")).to_string(), tf!("sweep.seen", whole(self.sweep.seen as f64))),
            (_, Some(p)) => {
                let found = if p.found > 0 { tf!("sweep.past.found", p.found) } else { tr("sweep.past.none").into() };
                (tf!("sweep.past", when(p.at)), tf!("sweep.past.note", whole(p.looked as f64), found, bytes(p.junk as f64)))
            }
            _ => {
                let t = if found > 0 {
                    tf!("sweep.found", found)
                } else if self.sweep.junk.is_some() {
                    tf!("sweep.can", bytes(total as f64))
                } else {
                    tr("sweep.idle").into()
                };
                (t, tr("sweep.basis").into())
            }
        };
        let button = tr(if step.is_some() {
            "sweep.stop"
        } else if self.sweep.junk.is_some() {
            "sweep.again"
        } else {
            "sweep.start"
        });
        y = self.verdict(x, y, w, &title, &note, found > 0 && step.is_none(), button, "scan", |ui| {
            if ui.sweep.step.is_some() { ui.sweep.stop.store(true, Relaxed) } else { ui.scan(true) }
        });

        y = self.heading(x, y, w, tr("sweep.strays"), tr("sweep.straysNote"));
        if let Some(l) = &self.sweep.strays {
            if l.is_empty() {
                y = self.fine(x, y, w, &tf!("sweep.none", whole(self.sweep.looked as f64)));
            } else {
                let rows = l.iter().map(stray).collect();
                y = self.entries(x, y, w, rows);
            }
        }
        if self.sweep.strays.is_none() {
            for k in PLACES {
                y = self.plan_row(x, y, w, tr(&format!("sweep.place.{k}")), tr(&format!("sweep.place.{k}.why")));
            }
            y += 10.0;
        }
        let bw = self.button(tr("sweep.defender"), x, y + 4.0, Style::Line, true, "defender", |ui| ui.settings("defender"));
        y = self.beside(x + bw + 14.0, y + 4.0, x + w, tr("sweep.notAv"));

        y = self.heading(x, y, w, tr("sweep.junk"), tr("sweep.junkNote"));
        if self.sweep.freed > 0 {
            y = self.fine(x, y, w, &tf!("sweep.freed", bytes(self.sweep.freed as f64)));
        }
        if self.sweep.junk.is_none() {
            for k in JUNK {
                y = self.plan_row(x, y, w, tr(&format!("sweep.kind.{k}")), tr(&format!("sweep.kind.{k}.why")));
            }
        }
        for x1 in self.sweep.junk.clone().into_iter().flatten() {
            y = self.junk_row(x, y, w, &x1);
        }
        let kinds: Vec<&'static str> = some.iter().map(|x| x.kind).filter(|k| self.sweep.picks.contains(k)).collect();
        let gain: u64 = some.iter().filter(|x| kinds.contains(&x.kind)).map(|x| x.bytes).sum();
        y += 8.0;
        let mut bx = x;
        if self.sweep.junk.is_some() {
            let text = if gain > 0 { tf!("sweep.clean", bytes(gain as f64)) } else { tr("sweep.pickFirst").into() };
            bx += self.button(&text, x, y, Style::Solid, gain > 0 && step.is_none(), "clean", move |ui| {
                let kinds = kinds.clone();
                ui.act(
                    move |a| a.sweep(&kinds, &Stop::new(false)),
                    |ui, freed| {
                        ui.sweep.freed += freed;
                        ui.scan(false);
                        tf!("sweep.freed", bytes(freed as f64))
                    },
                );
            }) + 8.0;
        }
        bx += self.button(tr("sweep.storage"), bx, y, Style::Line, true, "storage", |ui| ui.settings("storage")) + 14.0;
        y = if x + w - bx > 260.0 { self.beside(bx, y, x + w, tr("sweep.noMyth")) } else { self.beside(x, y + 38.0, x + w, tr("sweep.noMyth")) };
        self.area_end(VIEW, y + top - r.y + 24.0);
    }

    /// Một việc sẽ làm khi quét, hiện lúc chưa có kết quả.
    fn plan_row(&mut self, x: f32, y: f32, w: f32, name: &str, why: &str) -> f32 {
        let p = self.p;
        let left = 290.0f32.min(w * 0.4);
        self.c.dot(pt(x + 5.0, y + 18.0), 3.0, p.accent);
        self.c.text(name, rect(x + 18.0, y + 8.0, left - 28.0, 20.0), Font::Bold, p.ink, Align::Left);
        let h = self.c.para(why, x + left, y + 8.0, (w - left).min(620.0), Font::Body, p.muted).max(20.0) + 16.0;
        self.c.hline(x, y + h, w, p.veil);
        y + h + 1.0
    }

    pub fn settings(&mut self, page: &'static str) {
        self.work(
            move |a| a.src.settings(page),
            |ui, r| {
                if let Err(e) = r {
                    ui.say(tr(&format!("errors.{}", e.code())));
                }
            },
        );
    }

    fn junk_row(&mut self, x: f32, y: f32, w: f32, j: &Junk) -> f32 {
        let p = self.p;
        let kind = j.kind;
        let name = tr(&format!("sweep.kind.{kind}"));
        let mut notes = vec![tr(&format!("sweep.kind.{kind}.why")).to_string()];
        if !j.open.is_empty() {
            notes.push(tf!("sweep.open", j.open.join(", ")));
        }
        if j.kept > 0 {
            notes.push(tf!("sweep.kept", bytes(j.kept as f64)));
        }
        let text = notes.join(" ");
        let room = (w - 33.0 - 200.0).min(560.0);
        let h = 20.0 + self.c.gear.height(&text, Font::Body, room) + 22.0;
        let able = j.bytes > 0 && self.sweep.step.is_none();
        let on = j.bytes > 0 && self.sweep.picks.contains(kind);
        let key = format!("junk:{kind}");
        let r = rect(x, y, w, h);
        if able && self.look(&key).hot {
            self.c.round(r, 5.0, p.hover);
        }
        let go = move |ui: &mut Ui| {
            if !ui.sweep.picks.remove(kind) {
                ui.sweep.picks.insert(kind);
            }
        };
        let mid = y + h / 2.0;
        self.checkbox(x + 4.0, mid, on, able, &key, name, go);
        self.c.text(name, rect(x + 37.0, y + 11.0, room, 20.0), Font::Bold, p.ink, Align::Left);
        self.c.para(&text, x + 37.0, y + 31.0, room, Font::Body, p.muted);
        self.c.text(&bytes(j.bytes as f64), rect(x + w - 200.0, mid - 14.0, 104.0, 28.0), Font::Head, p.ink, Align::Right);
        if j.files > 0 {
            self.c.text(&tf!("sweep.files", whole(j.files as f64)), rect(x + w - 90.0, mid - 14.0, 86.0, 28.0), Font::Small, p.muted, Align::Right);
        }
        if able {
            self.push(r, &key, go).stop = false;
        }
        self.c.hline(x, y + h, w, p.line);
        y + h + 1.0
    }

    fn drop_stray(&mut self, path: &Str) {
        if let Some(l) = &mut self.sweep.strays {
            l.retain(|x| x.path != *path);
        }
        self.keep_past();
    }
}

fn stray(x: &Stray) -> Entry1 {
    let r = x.risk.as_ref().unwrap();
    let name = file_name(&x.path).to_string();
    let why = r.signs.iter().map(|s| tr(&format!("sign.{}", s.key))).collect::<Vec<_>>().join(". ");
    let (a, b, c) = (x.path.clone(), x.path.clone(), x.path.clone());
    let (n1, n2, key) = (name.clone(), name.clone(), r.key.clone());
    let mut buttons = vec![
        does(tr("sweep.bin"), true, move |ui| {
            let (path, gone, name) = (a.clone(), a.clone(), n1.clone());
            ui.act(
                move |a| a.trash(&path),
                move |ui, _| {
                    ui.drop_stray(&gone);
                    tf!("sweep.binned", name)
                },
            );
        }),
        does(tr("reveal"), false, move |ui| ui.reveal(b.clone())),
    ];
    if !r.trusted {
        buttons.push(does(tr("trust"), false, move |ui| {
            let (key, gone, name) = (key.clone(), c.clone(), n2.clone());
            ui.act(
                move |a| a.set_trust(&key, true),
                move |ui, _| {
                    ui.drop_stray(&gone);
                    tf!("did.trust", name)
                },
            );
        }));
    }
    Entry1 {
        key: format!("stray:{}", x.path),
        path: x.path.clone(),
        name,
        tag: Some((super::fmt::grade(r).into(), r.level.into())),
        text: format!("{why}. {}", x.path),
        facts: vec![(tr("col.score").into(), r.score.to_string()), (tr("d.size").into(), bytes(x.file.as_ref().map_or(0.0, |f| f.size as f64)))],
        buttons,
        pick: None,
    }
}

#[test]
fn past_scans() {
    let p = Past { at: now_ms(), looked: 1_234_567, found: 12, junk: 9_999_999_999 };
    assert!(Past::read(&p.text()) == Some(p) && p.text().len() <= 40, "lựa chọn chỉ lưu được 40 ký tự");
    for bad in ["", "1 2", "a b c d", "0 1 1 1", "99999999999999 1 1 1", "18446744073709551615 1 1 1"] {
        assert_eq!(Past::read(bad), None, "{bad:?}");
    }
}
