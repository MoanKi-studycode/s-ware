//! Tab Hiệu năng: biểu đồ 60 giây của CPU, RAM, từng ổ đĩa và từng đường mạng.

use super::fmt::{days, whole};
use super::*;
use crate::lang::{bits, bytes, number, percent, speed};

const SPAN: i64 = 60_000;

#[derive(Default)]
pub struct Perf {
    pub device: String,
    cores: bool, // xem từng luồng CPU
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Cpu,
    Mem,
    Disk(usize),
    Net(usize),
}

struct Device {
    kind: Kind,
    id: String,
    name: String,
    line: String,
    tone: Color,
}

/// Một đường trên biểu đồ. None là lúc đó không đo được.
type Series<'a> = &'a dyn Fn(&Point) -> Option<f64>;

struct Legend<'a> {
    names: &'a [&'static str],
    show: &'a dyn Fn(f64) -> String,
}

/// Làm tròn đỉnh biểu đồ lên một chữ số có nghĩa.
fn round_up(top: f64) -> f64 {
    let unit = 10f64.powf(top.log10().floor());
    (top / unit).ceil() * unit
}

impl Ui {
    fn devices(&self) -> Vec<Device> {
        let (m, now, p) = (&self.st.machine, &self.st.now, self.p);
        let mut out = vec![
            Device { kind: Kind::Cpu, id: "cpu".into(), name: tr("perf.cpu").into(), line: percent(now.cpu), tone: p.cpu },
            Device {
                kind: Kind::Mem,
                id: "mem".into(),
                name: tr("perf.mem").into(),
                line: tf!("ofTotal", bytes(m.mem_used as f64), bytes(m.mem_total as f64)),
                tone: p.mem,
            },
        ];
        for (i, d) in m.disks.iter().enumerate() {
            let busy = now.disks.get(i).map_or(0.0, |d| d[0]);
            out.push(Device {
                kind: Kind::Disk(i),
                id: format!("disk{i}"),
                name: tf!("hw.disk", d.name),
                line: format!("{}, {}", percent(busy), d.model),
                tone: p.disk,
            });
        }
        for (i, d) in m.nets.iter().enumerate() {
            let [recv, sent] = now.nets.get(i).copied().unwrap_or_default();
            out.push(Device {
                kind: Kind::Net(i),
                id: format!("net{i}"),
                name: d.name.to_string(),
                line: format!("↓ {}  ↑ {}", bits(recv), bits(sent)),
                tone: p.net,
            });
        }
        out
    }

    fn recent(&self) -> impl Iterator<Item = &Arc<Point>> {
        let end = self.st.now.at;
        self.st.history.iter().filter(move |p| end - p.at <= SPAN + 6000)
    }

    /// Đỉnh của biểu đồ không có mức tối đa cố định, không thấp hơn floor.
    pub fn peak(&self, floor: f64, each: impl Fn(&Point, &mut dyn FnMut(f64))) -> f64 {
        let mut top = floor;
        self.recent().for_each(|p| each(p, &mut |v| top = top.max(v)));
        round_up(top)
    }

    /// Các đoạn liền của một đường. Máy ngủ thì có khoảng trống, không nối thẳng qua như thể vẫn đo được.
    fn runs(&self, r: Rect, max: f64, of: Series) -> Vec<Vec<Pt>> {
        let end = self.st.now.at;
        let (mut out, mut last): (Vec<Vec<Pt>>, i64) = (vec![], i64::MIN / 2);
        for p in self.recent() {
            let Some(v) = of(p) else { continue };
            let at = pt(r.right() - (end - p.at) as f32 / SPAN as f32 * r.w, r.bottom() - (v / max).clamp(0.0, 1.0) as f32 * r.h);
            if p.at - last < 15_000 {
                out.last_mut().unwrap().push(at)
            } else {
                out.push(vec![at])
            }
            last = p.at;
        }
        out
    }

    /// Biểu đồ nhỏ, chỉ có một đường.
    pub fn spark(&mut self, r: Rect, tone: Color, max: f64, of: impl Fn(&Point) -> f64) {
        let runs = self.runs(r, max, &|p| Some(of(p)));
        self.c.clip(r);
        self.c.area(&runs, r.bottom(), alpha(tone, 0.13));
        self.c.poly(&runs, 1.25, false, tone);
        self.c.unclip();
    }

    fn plot(&mut self, r: Rect, tone: Color, max: f64, series: &[Series], grid: bool, legend: Legend) {
        let p = self.p;
        if grid {
            (1..4).for_each(|i| self.c.hline(r.x, r.y + r.h * i as f32 / 4.0, r.w, p.line));
            (1..6).for_each(|i| self.c.vline(r.x + r.w * i as f32 / 6.0, r.y, r.h, p.line));
        }
        self.c.clip(r);
        for (i, of) in series.iter().enumerate() {
            let runs = self.runs(r, max, *of);
            if i == 0 {
                self.c.area(&runs, r.bottom(), alpha(tone, 0.13));
            }
            self.c.poly(&runs, if grid { 2.0 } else { 1.5 }, i > 0, tone);
        }
        self.c.unclip();
        self.c.frame(r, 0.0, 1.0, tone);
        self.follow(r);
        let Some(m) = self.pointed(r) else { return };
        let end = self.st.now.at;
        let at = |p: &Point| r.right() - (end - p.at) as f32 / SPAN as f32 * r.w;
        let Some(near) = self.recent().min_by(|a, b| (at(a) - m.x).abs().total_cmp(&(at(b) - m.x).abs())).cloned() else { return };
        let x = at(&near).max(r.x);
        self.c.vline(x, r.y, r.h, p.ink);
        let ago = (end - near.at + 500) / 1000;
        let mut lines: Vec<String> = vec![];
        for (i, of) in series.iter().enumerate() {
            let Some(v) = of(&near) else { continue };
            self.c.dot(pt(x, r.bottom() - (v / max).clamp(0.0, 1.0) as f32 * r.h), 4.0, tone);
            let text = (legend.show)(v);
            lines.push(match legend.names.get(i) {
                Some(n) => format!("{n} {text}"),
                None => text,
            });
        }
        let when = if ago > 0 { tf!("perf.ago", ago) } else { tr("perf.now").into() };
        let g = &self.c.gear;
        let w = lines.iter().map(|l| g.width(l, Font::Bold)).fold(g.width(&when, Font::Small), f32::max) + 20.0;
        let h = lines.len() as f32 * 19.0 + 28.0;
        let tx = if x > r.x + r.w / 2.0 { x - w - 10.0 } else { x + 10.0 };
        let b = rect(tx, r.y + 10.0, w, h);
        self.c.round(b, 5.0, p.raised);
        self.c.frame(b, 5.0, 1.0, p.line);
        for (i, l) in lines.iter().enumerate() {
            self.c.text(l, rect(tx + 10.0, b.y + 5.0 + i as f32 * 19.0, w - 12.0, 19.0), Font::Bold, p.ink, Align::Left);
        }
        self.c.text(&when, rect(tx + 10.0, b.bottom() - 22.0, w - 12.0, 17.0), Font::Small, p.muted, Align::Left);
    }

    pub fn draw_perf(&mut self, r: Rect) {
        let all = self.devices();
        if self.st.now.at == 0 {
            self.c.para(tr("empty.loading"), r.x + 18.0, r.y + 36.0, r.w - 36.0, Font::Body, self.p.muted);
            return;
        }
        if !all.iter().any(|d| d.id == self.perf.device) {
            self.perf.device = "cpu".into();
        }
        let sheet = if r.w < 700.0 {
            // Hẹp thì danh sách nằm ngang phía trên.
            let across = (r.w / 210.0).floor().max(1.0);
            let w = (r.w - 16.0) / across;
            for (i, d) in all.iter().enumerate() {
                let (col, row) = (i as f32 % across, (i as f32 / across).floor());
                self.device(d, rect(r.x + 8.0 + col * w, r.y + 8.0 + row * 64.0, w - 4.0, 62.0));
            }
            let h = (all.len() as f32 / across).ceil() * 64.0 + 14.0;
            self.c.hline(r.x, r.y + h, r.w, self.p.line);
            rect(r.x, r.y + h + 1.0, r.w, r.h - h - 1.0)
        } else {
            let list = rect(r.x, r.y, 262.0, r.h);
            let top = self.area(SIDE, list);
            for (i, d) in all.iter().enumerate() {
                self.device(d, rect(r.x + 8.0, r.y + 8.0 + i as f32 * 64.0 - top, 246.0, 62.0));
            }
            self.area_end(SIDE, all.len() as f32 * 64.0 + 16.0);
            self.c.vline(list.right(), r.y, r.h, self.p.line);
            rect(list.right() + 1.0, r.y, r.w - 263.0, r.h)
        };
        let d = all.iter().find(|d| d.id == self.perf.device).unwrap();
        self.sheet(d, sheet);
    }

    fn device(&mut self, d: &Device, r: Rect) {
        let p = self.p;
        let on = d.id == self.perf.device;
        let key = format!("device:{}", d.id);
        if on || self.look(&key).hot {
            self.c.round(r, 5.0, if on { p.select } else { p.hover });
        }
        let mini = rect(r.x + 8.0, r.y + 8.0, 74.0, 46.0);
        self.c.fill(mini, p.surface);
        match d.kind {
            Kind::Cpu => self.spark(mini, d.tone, 100.0, |x| x.cpu),
            Kind::Mem => self.spark(mini, d.tone, 100.0, |x| x.mem),
            Kind::Disk(i) => self.spark(mini, d.tone, 100.0, move |x| x.disks.get(i).map_or(0.0, |v| v[0])),
            Kind::Net(i) => {
                let max = self.net_peak(i);
                self.spark(mini, d.tone, max, move |x| x.nets.get(i).map_or(0.0, |v| v[0]));
            }
        }
        self.c.frame(mini, 0.0, 1.0, d.tone);
        let (x, w) = (mini.right() + 12.0, r.right() - mini.right() - 18.0);
        self.c.text(&d.name, rect(x, r.y + 11.0, w, 20.0), Font::Label, p.ink, Align::Left);
        self.c.text(&d.line, rect(x, r.y + 31.0, w, 19.0), Font::Body, if on { p.ink } else { p.muted }, Align::Left);
        let id = d.id.clone();
        let h = self.push(r, &key, move |ui| ui.perf.device = id.clone());
        (h.tip, h.name) = (d.line.clone(), format!("{} {}", d.name, d.line));
    }

    fn net_peak(&self, i: usize) -> f64 {
        self.peak(12_500.0, |p, f| p.nets.get(i).into_iter().flatten().for_each(|v| f(*v)))
    }

    fn sheet(&mut self, d: &Device, r: Rect) {
        let p = self.p;
        let st = self.st.clone();
        let (m, now) = (&st.machine, &st.now);
        let top = self.area(VIEW, r);
        let (x, w) = (r.x + 24.0, r.w - 48.0);
        let mut y = r.y + 14.0 - top;
        let model: String = match d.kind {
            Kind::Cpu => m.hw.cpu.to_string(),
            Kind::Mem => bytes(m.mem_total as f64),
            Kind::Disk(i) => m.disks[i].model.to_string(),
            Kind::Net(i) => m.nets[i].model.to_string(),
        };
        let nw = self.c.gear.width(&d.name, Font::Sheet).min(w);
        self.c.text(&d.name, rect(x, y, nw + 2.0, 36.0), Font::Sheet, p.ink, Align::Left);
        self.c.text(&model, rect(x + nw + 20.0, y + 8.0, w - nw - 20.0, 26.0), Font::Label, p.muted, Align::Right);
        y += 48.0;
        let tall = (r.h - 330.0).clamp(180.0, 300.0);
        match d.kind {
            Kind::Cpu if self.perf.cores => {
                self.c.text(&format!("{}, {}", tr("perf.cpuUse"), tr("perf.minute")), rect(x, y, w, 20.0), Font::Body, p.muted, Align::Left);
                y += 24.0;
                let n = now.cores.len();
                let across = ((w + 8.0) / 158.0).floor().max(1.0);
                let each = (w + 8.0) / across;
                for (i, core) in now.cores.iter().enumerate() {
                    let (cx, cy) = (x + (i as f32 % across) * each, y + (i as f32 / across).floor() * 112.0);
                    let box_ = rect(cx, cy, each - 8.0, 84.0);
                    self.plot(box_, d.tone, 100.0, &[&|p| p.cores.get(i).map(|v| *v as f64)], false, Legend { names: &[], show: &percent });
                    self.c.text(&tf!("perf.core", i), rect(cx, cy + 85.0, box_.w, 19.0), Font::Small, p.muted, Align::Left);
                    self.c.text(&percent(*core as f64), rect(cx, cy + 85.0, box_.w, 19.0), Font::Small, p.muted, Align::Right);
                }
                y += (n as f32 / across).ceil() * 112.0;
            }
            Kind::Cpu => y = self.chart(x, y, w, tall, d.tone, tr("perf.cpuUse"), "100%", 100.0, &[&|p| Some(p.cpu)], Legend { names: &[], show: &percent }),
            Kind::Mem => {
                let total = m.mem_total as f64;
                let show = move |v: f64| format!("{} ({})", bytes(v / 100.0 * total), percent(v));
                y = self.chart(x, y, w, tall, d.tone, tr("perf.memUse"), &bytes(total), 100.0, &[&|p| Some(p.mem)], Legend { names: &[], show: &show });
            }
            Kind::Disk(i) => {
                y = self.chart(
                    x,
                    y,
                    w,
                    tall * 0.62,
                    d.tone,
                    tr("perf.busy"),
                    "100%",
                    100.0,
                    &[&|p| p.disks.get(i).map(|v| v[0])],
                    Legend { names: &[], show: &percent },
                );
                let max = self.peak(102_400.0, |p, f| p.disks.get(i).into_iter().flat_map(|v| &v[1..]).for_each(|v| f(*v)));
                y = self.chart(
                    x,
                    y + 6.0,
                    w,
                    120.0,
                    d.tone,
                    tr("perf.speed"),
                    &speed(max),
                    max,
                    &[&|p| p.disks.get(i).map(|v| v[1]), &|p| p.disks.get(i).map(|v| v[2])],
                    Legend { names: &[tr("perf.read"), tr("perf.write")], show: &speed },
                );
            }
            Kind::Net(i) => {
                let max = self.net_peak(i);
                y = self.chart(
                    x,
                    y,
                    w,
                    tall,
                    d.tone,
                    tr("perf.netSpeed"),
                    &bits(max),
                    max,
                    &[&|p| p.nets.get(i).map(|v| v[0]), &|p| p.nets.get(i).map(|v| v[1])],
                    Legend { names: &[tr("perf.recv"), tr("perf.sent")], show: &bits },
                );
            }
        }
        if d.kind == Kind::Cpu {
            let text = tr(if self.perf.cores { "perf.whole" } else { "perf.each" });
            self.link(text, x, y + 4.0, w, p.accent, "cores", |ui| ui.perf.cores = !ui.perf.cores);
            y += 30.0;
        }
        let b = |v: u64| bytes(v as f64);
        let stats: Vec<(&str, String)> = match d.kind {
            Kind::Cpu => vec![
                ("use", percent(now.cpu)),
                ("procs", whole(m.procs as f64)),
                ("threads", whole(m.threads)),
                ("handles", whole(m.handles)),
                ("uptime", days(m.uptime)),
                ("base", format!("{} GHz", number(m.hw.mhz as f64 / 1000.0, 2))),
                ("cores", m.hw.cores.to_string()),
                ("logical", m.hw.threads.to_string()),
            ],
            Kind::Mem => vec![
                ("used", b(m.mem_used)),
                ("free", b(m.mem_total - m.mem_used)),
                ("commit", format!("{} / {}", b(m.commit), b(m.commit_limit))),
                ("cached", b(m.cached)),
                ("paged", b(m.paged)),
                ("nonPaged", b(m.non_paged)),
            ],
            Kind::Disk(i) => {
                let v = now.disks.get(i).copied().unwrap_or_default();
                vec![("busy", percent(v[0])), ("read", speed(v[1])), ("write", speed(v[2])), ("size", b(m.disks[i].size))]
            }
            Kind::Net(i) => {
                let (v, n) = (now.nets.get(i).copied().unwrap_or_default(), &m.nets[i]);
                vec![
                    ("recv", bits(v[0])),
                    ("sent", bits(v[1])),
                    ("link", bits(n.speed as f64 / 8.0)),
                    ("kind", tr(if n.wifi { "perf.wifi" } else { "perf.wire" }).into()),
                ]
            }
        };
        y += 16.0;
        let across = ((w + 20.0) / 152.0).floor().max(1.0);
        let each = (w + 20.0) / across;
        // Giá trị dài như "38,2 GB / 45,1 GB" chiếm hai ô thay vì bị cắt.
        let (mut col, mut row) = (0.0, 0.0);
        for (k, v) in &stats {
            let need = if self.c.gear.width(v, Font::Stat) > each - 20.0 && across > 1.0 { 2.0 } else { 1.0 };
            if col + need > across {
                (col, row) = (0.0, row + 1.0);
            }
            let at = rect(x + col * each, y + row * 58.0, each * need - 20.0, 20.0);
            self.c.text(tr(&format!("perf.{k}")), at, Font::Body, p.muted, Align::Left);
            self.c.text(v, rect(at.x, at.y + 19.0, at.w, 28.0), Font::Stat, p.ink, Align::Left);
            col += need;
        }
        y += (row + 1.0) * 58.0;
        self.area_end(VIEW, y + top - r.y + 16.0);
    }

    /// Biểu đồ lớn có tên, chú thích, mức cao nhất và trục thời gian. Trả về cạnh dưới.
    #[allow(clippy::too_many_arguments)]
    fn chart(&mut self, x: f32, y: f32, w: f32, h: f32, tone: Color, name: &str, top: &str, max: f64, series: &[Series], legend: Legend) -> f32 {
        let p = self.p;
        self.c.text(name, rect(x, y, w, 20.0), Font::Body, p.muted, Align::Left);
        self.c.text(top, rect(x, y, w, 20.0), Font::Body, p.muted, Align::Right);
        let mut at = x + self.c.gear.width(name, Font::Body) + 28.0;
        for (i, n) in legend.names.iter().enumerate() {
            self.c.poly(&[vec![pt(at, y + 10.0), pt(at + 18.0, y + 10.0)]], 2.0, i > 0, tone);
            let nw = self.c.gear.width(n, Font::Body);
            self.c.text(n, rect(at + 25.0, y, nw + 2.0, 20.0), Font::Body, p.muted, Align::Left);
            at += nw + 45.0;
        }
        self.plot(rect(x, y + 23.0, w, h), tone, max, series, true, legend);
        let y = y + 23.0 + h + 3.0;
        self.c.text(tr("perf.minute"), rect(x, y, w, 19.0), Font::Body, p.muted, Align::Left);
        self.c.text(tr("perf.now"), rect(x, y, w, 19.0), Font::Body, p.muted, Align::Right);
        y + 22.0
    }
}
