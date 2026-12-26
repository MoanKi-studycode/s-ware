//! Hai nhật ký nhỏ: lúc nào máy nặng trong 7 ngày qua, và lượng ghi của từng ổ đĩa theo ngày.

use super::store::{read_json, save};
use crate::engine::wear::{Reading, WEAR_DAYS, lifespan};
use crate::json::{Json, obj};
use crate::model::{Culprit, Episode, Part};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

const DAY: i64 = 86_400_000;

pub struct SlowLog {
    file: Option<PathBuf>,
    all: Mutex<Vec<Episode>>,
}

const SLOW_FOR: i64 = 7 * DAY;
const SLOW_MOST: usize = 300;

impl SlowLog {
    /// S-ware vừa mở lại thì mọi đợt cũ đều đã kết thúc.
    pub fn open(file: Option<PathBuf>) -> SlowLog {
        let all = read_json(&file)
            .list()
            .iter()
            .map(|e| Episode {
                kind: e.get("kind").str().into(),
                start: e.get("start").int(),
                end: e.get("end").int(),
                peak: e.get("peak").num(),
                live: false,
                top: e
                    .get("top")
                    .list()
                    .iter()
                    .map(|c| Culprit { name: c.get("name").str().into(), path: c.get("path").str().into(), value: c.get("value").num() })
                    .collect(),
            })
            .collect();
        SlowLog { file, all: Mutex::new(all) }
    }

    /// Một đợt đang diễn ra được ghi lại nhiều lần nhưng chỉ chiếm một dòng.
    pub fn add(&self, e: Episode, now: i64) {
        let mut all = self.all.lock().unwrap();
        all.retain(|x| now - x.end <= SLOW_FOR && !(x.kind == e.kind && x.start == e.start));
        all.push(e);
        let extra = all.len().saturating_sub(SLOW_MOST);
        all.drain(..extra);
        let list = all.iter().map(|e| {
            let top = e.top.iter().map(|c| obj([("name", (&*c.name).into()), ("path", (&*c.path).into()), ("value", c.value.into())])).collect();
            obj([
                ("kind", (&*e.kind).into()),
                ("start", e.start.into()),
                ("end", e.end.into()),
                ("peak", e.peak.into()),
                ("live", e.live.into()),
                ("top", Json::List(top)),
            ])
        });
        _ = save(&self.file, Json::List(list.collect()));
    }

    /// Mới nhất trước.
    pub fn list(&self, now: i64) -> Vec<Episode> {
        let mut l: Vec<Episode> = self.all.lock().unwrap().iter().filter(|e| now - e.end <= SLOW_FOR).cloned().collect();
        l.sort_by_key(|e| -e.start);
        l
    }
}

pub struct WearLog {
    file: Option<PathBuf>,
    all: Mutex<BTreeMap<String, Vec<Reading>>>,
}

const APART: i64 = 20 * 3_600_000; // mỗi ngày một số đo là đủ

fn name(p: &Part) -> Option<String> {
    (p.kind == "disk" && p.wear.is_some() && p.written > 0).then(|| format!("{}|{}", p.model, p.size))
}

impl WearLog {
    pub fn open(file: Option<PathBuf>) -> WearLog {
        let reading = |r: &Json| Reading { at: r.get("t").int(), written: r.get("w").num() as u64, wear: r.get("u").int() };
        let all = read_json(&file).map().iter().map(|(k, l)| (k.clone(), l.list().iter().map(reading).collect())).collect();
        WearLog { file, all: Mutex::new(all) }
    }

    pub fn add(&self, parts: &[Part], now: i64) {
        let mut all = self.all.lock().unwrap();
        let mut changed = false;
        for p in parts {
            let Some(key) = name(p) else { continue };
            let l = all.entry(key).or_default();
            if l.last().is_some_and(|r| now - r.at < APART) {
                continue;
            }
            l.push(Reading { at: now, written: p.written, wear: p.wear.unwrap_or(0) });
            l.retain(|r| now - r.at <= 2 * WEAR_DAYS as i64 * DAY);
            changed = true;
        }
        if changed {
            let disks = all.iter().map(|(k, l)| {
                let l = l.iter().map(|r| obj([("t", r.at.into()), ("w", (r.written as i64).into()), ("u", r.wear.into())])).collect();
                (k.clone(), Json::List(l))
            });
            _ = save(&self.file, Json::Map(disks.collect()));
        }
    }

    /// Điền phần ước tính tuổi thọ vào từng ổ.
    pub fn fill(&self, parts: &mut [Part], now: i64) {
        let all = self.all.lock().unwrap();
        for p in parts {
            if let Some(key) = name(p) {
                lifespan(p, all.get(&key).map_or(&[], |l| l), now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::store::scratch;
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    #[test]
    fn slow_log_keeps_a_week() {
        let file = Some(scratch("slow").join("may-nang.json"));
        let ep = |start: i64, end: i64, live| Episode {
            kind: "cpu".into(),
            start: NOW - start * 60_000,
            end: NOW - end * 60_000,
            live,
            top: vec![Culprit { name: "a".into(), value: 1.5, ..Default::default() }],
            ..Default::default()
        };
        let l = SlowLog::open(file.clone());
        l.add(ep(200 * 60, 199 * 60, false), NOW);
        l.add(ep(60, 50, true), NOW);
        l.add(ep(60, 40, true), NOW);
        let l = SlowLog::open(file);
        let got = l.list(NOW);
        assert_eq!(
            (got.len(), got[0].end, got[0].live, got[0].top[0].value),
            (1, NOW - 40 * 60_000, false, 1.5),
            "một đợt chỉ có một dòng, và S-ware mở lại thì nó đã kết thúc"
        );
        assert!(l.list(NOW + 8 * DAY).is_empty());
    }

    #[test]
    fn wear_is_read_once_a_day() {
        let file = Some(scratch("wear").join("o-dia.json"));
        let disk = |written| {
            vec![
                Part { kind: "disk", model: "A".into(), size: 1, wear: Some(50), written, hours: 100, ..Default::default() },
                Part { kind: "gpu", ..Default::default() },
            ]
        };
        let l = WearLog::open(file.clone());
        for i in 0..11 {
            l.add(&disk(1000 + i as u64 * 10), NOW + i * DAY);
            l.add(&disk(9999), NOW + i * DAY + 3_600_000);
        }
        let mut parts = disk(1100);
        WearLog::open(file).fill(&mut parts, NOW + 10 * DAY);
        assert_eq!((parts[0].daily, parts[0].days, parts[0].left), (10, 10, 110));
    }
}
