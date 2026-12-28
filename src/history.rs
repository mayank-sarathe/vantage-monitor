//! CPU and memory history. Samples are kept in memory and saved every 30 s to
//! ~/.local/state/vantage/history.csv, so the charts survive a restart of Vantage.
//! History is only recorded while Vantage is open.

use adw::prelude::*;
use gtk::cairo;
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

const KEEP_SECS: u64 = 86_400;
const SAVE_EVERY: u64 = 30;
/// The line colour for the chart's main series, from the palette on screen.
fn accent() -> (f64, f64, f64) {
    crate::theme::current().accent.f()
}

/// The colour for axis labels and notes.
fn mute() -> (f64, f64, f64) {
    crate::theme::current().mute.f()
}

pub struct Sample {
    pub t: u64,
    pub cpu: f32,
    pub mem_kb: u64,
}

pub struct History {
    pub samples: Vec<Sample>,
    pub mem_total_kb: u64,
    last_saved: u64,
    path: PathBuf,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Reads `time,cpu,mem_kb` lines. Returns the samples at or after `cutoff` and the number of lines seen.
/// More memory than any machine this runs on: a larger figure in the file is damage, not data.
const MAX_MEM_KB: u64 = 1 << 36;

fn parse_csv(text: &str, cutoff: u64) -> (Vec<Sample>, usize) {
    let mut samples = Vec::new();
    let mut total_lines = 0;
    for l in text.lines() {
        total_lines += 1;
        let f: Vec<&str> = l.split(',').collect();
        if f.len() == 3 {
            if let (Ok(t), Ok(cpu), Ok(m)) = (f[0].parse::<u64>(), f[1].parse::<f32>(), f[2].parse::<u64>()) {
                // A percentage outside 0..=100 or an absurd memory figure was never measured.
                let real = cpu.is_finite() && (0.0..=100.0).contains(&cpu) && m <= MAX_MEM_KB;
                if t >= cutoff && real {
                    samples.push(Sample { t, cpu, mem_kb: m });
                }
            }
        }
    }
    (samples, total_lines)
}

impl History {
    pub fn load() -> Self {
        Self::load_from(PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state/vantage/history.csv"))
    }

    /// `load` with the file passed in.
    fn load_from(path: PathBuf) -> Self {
        let cutoff = now().saturating_sub(KEEP_SECS);
        let (mut samples, total_lines) = parse_csv(&fs::read_to_string(&path).unwrap_or_default(), cutoff);
        // A line dated after now (the clock was ahead, then corrected) would be drawn as
        // current and would stop saving until the clock caught up. Drop it.
        let before = samples.len();
        let t_now = now();
        samples.retain(|s| s.t <= t_now);
        if total_lines > samples.len() + 500 || samples.len() != before {
            let body: String = samples.iter().map(|s| format!("{},{:.1},{}\n", s.t, s.cpu, s.mem_kb)).collect();
            let _ = fs::write(&path, body);
        }
        let last_saved = samples.last().map_or(0, |s| s.t);
        History { samples, mem_total_kb: 0, last_saved, path }
    }

    pub fn push(&mut self, cpu: f32, mem_kb: u64) {
        let t = now();
        self.samples.push(Sample { t, cpu, mem_kb });
        if t < self.last_saved || t - self.last_saved >= SAVE_EVERY {
            if let Some(dir) = self.path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&self.path) {
                // One write call, so a kill mid-save cannot leave half a line.
                let _ = f.write_all(format!("{t},{cpu:.1},{mem_kb}\n").as_bytes());
            }
            self.last_saved = t;
        }
        let cutoff = t.saturating_sub(KEEP_SECS);
        if self.samples.iter().any(|s| s.t < cutoff || s.t > t) {
            self.samples.retain(|s| s.t >= cutoff && s.t <= t);
        }
    }
}

/// Averages samples into at most `n` buckets over the last `secs` seconds.
fn bucket(h: &History, secs: u64, n: usize, kind: u8) -> Vec<(f64, f64)> {
    bucket_at(&h.samples, now(), secs, n, kind)
}

/// `bucket` with the end time passed in. `kind` 0 is CPU percent, anything else memory in GB.
fn bucket_at(samples: &[Sample], end: u64, secs: u64, n: usize, kind: u8) -> Vec<(f64, f64)> {
    let start = end.saturating_sub(secs);
    let width = (secs as f64 / n as f64).max(1.0);
    let mut sum = vec![0.0f64; n];
    let mut cnt = vec![0u32; n];
    for s in samples.iter().filter(|s| s.t >= start && s.t <= end) {
        let i = (((s.t - start) as f64 / width) as usize).min(n - 1);
        sum[i] += if kind == 0 { s.cpu as f64 } else { s.mem_kb as f64 / 1_048_576.0 };
        cnt[i] += 1;
    }
    (0..n).filter(|&i| cnt[i] > 0).map(|i| (start as f64 + (i as f64 + 0.5) * width, sum[i] / cnt[i] as f64)).collect()
}

/// Splits chart points into runs with no long silence inside. Vantage records only while
/// its window is open, so a line drawn straight across a silence would invent data.
fn runs(pts: &[(f64, f64)], secs: u64, buckets: usize) -> Vec<&[(f64, f64)]> {
    // Saved samples are 30 s apart, so anything up to three of those is still one run.
    let gap = (3.0 * secs as f64 / buckets.max(1) as f64).max(3.0 * SAVE_EVERY as f64 + 5.0);
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..pts.len() {
        if pts[i].0 - pts[i - 1].0 > gap {
            out.push(&pts[from..i]);
            from = i;
        }
    }
    if from < pts.len() {
        out.push(&pts[from..]);
    }
    out
}

/// Draws one run: an optional flat tint down to the baseline, then the line.
/// A run of a single point is drawn as a short tick so it is still visible.
fn trace(cr: &cairo::Context, run: &[(f64, f64)], xy: &dyn Fn(f64, f64) -> (f64, f64), base: f64, col: (f64, f64, f64), fill: f64, width: f64) {
    let Some(&(t0, v0)) = run.first() else { return };
    let (x0, y0) = xy(t0, v0);
    let (xn, _) = xy(run[run.len() - 1].0, 0.0);
    if fill > 0.0 && run.len() > 1 {
        cr.move_to(x0, base);
        for (t, v) in run {
            let (x, y) = xy(*t, *v);
            cr.line_to(x, y);
        }
        cr.line_to(xn, base);
        cr.close_path();
        cr.set_source_rgba(col.0, col.1, col.2, fill);
        let _ = cr.fill();
    }
    cr.move_to(x0, y0);
    if run.len() == 1 {
        cr.line_to(x0 + 1.5, y0);
    }
    for (t, v) in &run[1..] {
        let (x, y) = xy(*t, *v);
        cr.line_to(x, y);
    }
    cr.set_source_rgba(col.0, col.1, col.2, 1.0);
    cr.set_line_width(width);
    cr.set_line_join(cairo::LineJoin::Round);
    let _ = cr.stroke();
}

pub fn draw(a: &gtk::DrawingArea, cr: &cairo::Context, w: f64, h: f64, hist: &History, secs: u64, kind: u8) {
    let fg = crate::compat::fg(a);
    let (r, g, b) = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
    let (left, right, top, bottom) = (46.0, 8.0, 8.0, 22.0);
    let (pw, ph) = (w - left - right, h - top - bottom);
    let ymax = if kind == 0 { 100.0 } else { (hist.mem_total_kb as f64 / 1_048_576.0).max(1.0) };
    cr.set_font_size(11.0);
    for i in 0..=4 {
        let y = (top + ph * (1.0 - i as f64 / 4.0)).round() + 0.5;
        cr.set_source_rgba(r, g, b, 0.12);
        cr.set_line_width(1.0);
        cr.move_to(left, y);
        cr.line_to(w - right, y);
        let _ = cr.stroke();
        cr.set_source_rgba(mute().0, mute().1, mute().2, 1.0);
        let v = ymax * i as f64 / 4.0;
        cr.move_to(4.0, y + 4.0);
        let _ = cr.show_text(&if kind == 0 { format!("{v:.0}%") } else { format!("{v:.0} GB") });
    }
    let label = if secs >= 3600 { format!("-{} h", secs / 3600) } else { format!("-{} min", secs / 60) };
    cr.set_source_rgba(mute().0, mute().1, mute().2, 1.0);
    cr.move_to(left, h - 6.0);
    let _ = cr.show_text(&label);
    cr.move_to(w - right - 24.0, h - 6.0);
    let _ = cr.show_text("now");

    let pts = bucket(hist, secs, 240, kind);
    if pts.len() < 2 {
        cr.set_source_rgba(mute().0, mute().1, mute().2, 1.0);
        cr.move_to(left + 12.0, top + ph / 2.0);
        let _ = cr.show_text("Collecting data…");
        return;
    }
    let end = now() as f64;
    let start = end - secs as f64;
    let xy = |t: f64, v: f64| (left + pw * ((t - start) / (end - start)).clamp(0.0, 1.0), top + ph * (1.0 - (v / ymax).clamp(0.0, 1.0)));
    for run in runs(&pts, secs, 240) {
        trace(cr, run, &xy, top + ph, accent(), 0.10, 1.6);
    }
}

/// CPU and memory together, both as a percentage, for the overview's main chart.
pub fn draw_dual(a: &gtk::DrawingArea, cr: &cairo::Context, w: f64, h: f64, hist: &History, secs: u64) {
    let fg = crate::compat::fg(a);
    let (r, g, b) = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
    let (left, right, top, bottom) = (40.0, 6.0, 8.0, 24.0);
    let (pw, ph) = (w - left - right, h - top - bottom);
    cr.set_font_size(11.0);
    for i in 0..=4 {
        let y = (top + ph * (1.0 - i as f64 / 4.0)).round() + 0.5;
        cr.set_source_rgba(r, g, b, 0.09);
        cr.set_line_width(1.0);
        cr.move_to(left, y);
        cr.line_to(w - right, y);
        let _ = cr.stroke();
        cr.set_source_rgba(mute().0, mute().1, mute().2, 1.0);
        cr.move_to(2.0, y + 4.0);
        let _ = cr.show_text(&format!("{}%", i * 25));
    }
    cr.set_source_rgba(mute().0, mute().1, mute().2, 1.0);
    cr.move_to(left, h - 6.0);
    let _ = cr.show_text(&if secs >= 3600 { format!("{} h ago", secs / 3600) } else { format!("{} min ago", secs / 60) });
    cr.move_to(w - right - 22.0, h - 6.0);
    let _ = cr.show_text("now");

    let end = now() as f64;
    let start = end - secs as f64;
    let total_gb = (hist.mem_total_kb as f64 / 1_048_576.0).max(0.001);
    let mut any = false;
    for (kind, col) in [(1u8, mute()), (0u8, accent())] {
        let pts: Vec<(f64, f64)> = bucket(hist, secs, 180, kind).into_iter().map(|(t, v)| (t, if kind == 1 { v / total_gb * 100.0 } else { v })).collect();
        if pts.len() < 2 {
            continue;
        }
        any = true;
        let xy = |t: f64, v: f64| (left + pw * ((t - start) / (end - start)).clamp(0.0, 1.0), top + ph * (1.0 - (v / 100.0).clamp(0.0, 1.0)));
        // CPU: solid line over a flat tint. Memory: dashed and unfilled, so the two differ
        // by shape as well as colour.
        if kind == 1 {
            cr.set_dash(&[5.0, 3.0], 0.0);
        }
        for run in runs(&pts, secs, 180) {
            trace(cr, run, &xy, top + ph, col, if kind == 0 { 0.10 } else { 0.0 }, 2.0);
        }
        cr.set_dash(&[], 0.0);
    }
    if !any {
        cr.set_source_rgba(mute().0, mute().1, mute().2, 1.0);
        cr.move_to(left + 12.0, top + ph / 2.0);
        let _ = cr.show_text("Collecting data…");
    }
}

fn stats(h: &History, secs: u64, kind: u8) -> String {
    stats_of(&bucket(h, secs, 240, kind), kind)
}

/// The "Average ... Peak ..." line for a set of chart points.
fn stats_of(pts: &[(f64, f64)], kind: u8) -> String {
    if pts.is_empty() {
        return "No data yet".into();
    }
    let avg = pts.iter().map(|p| p.1).sum::<f64>() / pts.len() as f64;
    let peak = pts.iter().map(|p| p.1).fold(0.0, f64::max);
    if kind == 0 { format!("Average {avg:.0}%  ·  Peak {peak:.0}%") } else { format!("Average {avg:.1} GB  ·  Peak {peak:.1} GB") }
}

pub fn card(title: &str, stats_l: &gtk::Label, area: &gtk::DrawingArea) -> gtk::Box {
    let head = gtk::Box::builder().spacing(8).build();
    head.append(&gtk::Label::builder().label(title).xalign(0.0).hexpand(true).css_classes(["heading"]).build());
    stats_l.add_css_class("dim-label");
    // On a phone the figures take a second line instead of holding the window open.
    stats_l.set_wrap(true);
    stats_l.set_xalign(1.0);
    head.append(stats_l);
    let inner = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(14)
        .margin_end(14)
        .build();
    inner.append(&head);
    inner.append(area);
    let c = gtk::Box::builder().css_classes(["vt-card"]).build();
    c.append(&inner);
    c
}

/// Builds the History page. Returns the page and a function that redraws it.
pub fn build(history: Rc<RefCell<History>>) -> (gtk::Box, Rc<dyn Fn()>) {
    let range = Rc::new(Cell::new(3600u64));
    let mk_area = |kind: u8| {
        let a = gtk::DrawingArea::builder().content_height(190).hexpand(true).build();
        let (hh, rr) = (history.clone(), range.clone());
        a.set_draw_func(move |a, cr, w, h| draw(a, cr, w as f64, h as f64, &hh.borrow(), rr.get(), kind));
        a
    };
    let (cpu_area, mem_area) = (mk_area(0), mk_area(1));
    let (cpu_stats, mem_stats) = (gtk::Label::new(None), gtk::Label::new(None));

    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).build();
    let seg = gtk::Box::builder().css_classes(["linked"]).halign(gtk::Align::Start).build();
    let note = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dim-label", "caption"]).build();

    let redraw: Rc<dyn Fn()> = {
        let (h, r, a1, a2, s1, s2, n) =
            (history.clone(), range.clone(), cpu_area.clone(), mem_area.clone(), cpu_stats.clone(), mem_stats.clone(), note.clone());
        Rc::new(move || {
            let hb = h.borrow();
            s1.set_text(&stats(&hb, r.get(), 0));
            s2.set_text(&stats(&hb, r.get(), 1));
            n.set_text(&format!(
                "Vantage Monitor records CPU and memory while it is open and keeps the last 24 hours. {} samples loaded.",
                hb.samples.len()
            ));
            a1.queue_draw();
            a2.queue_draw();
        })
    };

    let mut first: Option<gtk::ToggleButton> = None;
    for (label, secs) in [("15 min", 900u64), ("1 hour", 3600), ("6 hours", 21_600), ("24 hours", 86_400)] {
        let b = gtk::ToggleButton::builder().label(label).active(secs == 3600).css_classes(["vt-seg"]).build();
        if let Some(f) = &first {
            b.set_group(Some(f));
        } else {
            first = Some(b.clone());
        }
        let (r, rd) = (range.clone(), redraw.clone());
        b.connect_toggled(move |b| {
            if b.is_active() {
                r.set(secs);
                rd();
            }
        });
        seg.append(&b);
    }

    page.append(&seg);
    page.append(&card("CPU", &cpu_stats, &cpu_area));
    page.append(&card("Memory", &mem_stats, &mem_area));
    page.append(&note);
    (page, redraw)
}

// Append to src/history.rs (needs patches/history.rs.diff applied first).
#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vantage-history-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn s(t: u64, cpu: f32, mem_kb: u64) -> Sample {
        Sample { t, cpu, mem_kb }
    }

    fn triples(v: &[Sample]) -> Vec<(u64, f32, u64)> {
        v.iter().map(|s| (s.t, s.cpu, s.mem_kb)).collect()
    }

    // ------------------------------------------------------------ parse_csv

    #[test]
    fn csv_good_lines() {
        let (v, lines) = parse_csv("100,12.5,2048\n130,0.0,4096\n", 0);
        assert_eq!(lines, 2);
        assert_eq!(triples(&v), [(100, 12.5, 2048), (130, 0.0, 4096)]);
        // Windows line endings and a missing final line break.
        let (v, lines) = parse_csv("100,1.0,1\r\n130,2.0,2", 0);
        assert_eq!((v.len(), lines), (2, 2));
    }

    #[test]
    fn csv_cutoff_drops_old_samples_but_counts_their_lines() {
        let (v, lines) = parse_csv("99,1.0,1\n100,2.0,2\n101,3.0,3\n", 100);
        assert_eq!(lines, 3);
        assert_eq!(triples(&v), [(100, 2.0, 2), (101, 3.0, 3)]);
    }

    #[test]
    fn csv_malformed_lines_are_skipped() {
        let text = "\n,,\n100\n100,1.0\n100,1.0,5,extra\ntime,cpu,mem\n-5,1.0,5\n100,abc,5\n100,1.0,-5\n100,1.0,5.5\n 100,1.0,5\n100;1.0;5\n99999999999999999999999,1.0,5\n200,3.0,7\n";
        let (v, lines) = parse_csv(text, 0);
        assert_eq!(lines, 14);
        assert_eq!(triples(&v), [(200, 3.0, 7)]);
    }

    #[test]
    fn csv_empty_and_large() {
        let (v, lines) = parse_csv("", 0);
        assert_eq!((v.len(), lines), (0, 0));
        let big: String = (0..200_000u64).map(|i| format!("{i},1.0,{i}\n")).collect();
        let (v, lines) = parse_csv(&big, 100_000);
        assert_eq!((v.len(), lines), (100_000, 200_000));
    }

    #[test]
    fn csv_rejects_values_that_are_not_finite_or_not_possible() {
        let (v, _) = parse_csv("100,NaN,5\n101,inf,5\n102,-inf,5\n103,1e30,5\n104,-50.0,5\n", 0);
        assert!(v.iter().all(|s| s.cpu.is_finite() && (0.0..=100.0).contains(&s.cpu)), "{:?}", triples(&v));
    }

    // ------------------------------------------------------------ bucket_at

    #[test]
    fn buckets_empty() {
        assert!(bucket_at(&[], 1000, 600, 60, 0).is_empty());
        // Everything is older than the window.
        assert!(bucket_at(&[s(10, 5.0, 1), s(399, 5.0, 1)], 1000, 600, 60, 0).is_empty());
    }

    #[test]
    fn buckets_average_within_a_bucket() {
        // Window 400..1000, 60 buckets of 10 s.
        let v = [s(400, 10.0, 0), s(405, 30.0, 0), s(409, 50.0, 0), s(410, 80.0, 0), s(995, 4.0, 0)];
        let pts = bucket_at(&v, 1000, 600, 60, 0);
        assert_eq!(pts, [(405.0, 30.0), (415.0, 80.0), (995.0, 4.0)]);
    }

    #[test]
    fn buckets_sample_exactly_at_the_end_goes_in_the_last_bucket() {
        let pts = bucket_at(&[s(1000, 7.0, 0)], 1000, 600, 60, 0);
        assert_eq!(pts, [(995.0, 7.0)]);
    }

    #[test]
    fn buckets_memory_is_in_gb() {
        let pts = bucket_at(&[s(999, 0.0, 1_048_576), s(999, 0.0, 3 * 1_048_576)], 1000, 600, 60, 1);
        assert_eq!(pts, [(995.0, 2.0)]);
    }

    #[test]
    fn buckets_window_shorter_than_the_bucket_count() {
        // 10 s into 240 buckets: buckets are never narrower than one second.
        let pts = bucket_at(&[s(990, 1.0, 0), s(995, 2.0, 0), s(1000, 3.0, 0)], 1000, 10, 240, 0);
        assert_eq!(pts, [(990.5, 1.0), (995.5, 2.0), (1000.5, 3.0)]);
    }

    #[test]
    fn buckets_window_longer_than_the_clock() {
        // secs larger than `end` (clock near zero): start saturates at 0, no underflow.
        let pts = bucket_at(&[s(0, 1.0, 0), s(50, 3.0, 0)], 100, 86_400, 240, 0);
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].1, 2.0);
    }

    #[test]
    fn buckets_huge_values_stay_finite() {
        let pts = bucket_at(&[s(999, f32::MAX, u64::MAX), s(999, f32::MAX, u64::MAX)], 1000, 600, 60, 0);
        assert!(pts[0].1.is_finite());
        let pts = bucket_at(&[s(999, 0.0, u64::MAX)], 1000, 600, 60, 1);
        assert!(pts[0].1.is_finite());
    }

    #[test]
    fn buckets_ignore_samples_from_the_future() {
        let pts = bucket_at(&[s(500, 10.0, 0), s(5000, 90.0, 0)], 1000, 600, 60, 0);
        assert_eq!(pts, [(505.0, 10.0)]);
    }

    // ------------------------------------------------------------ stats_of

    #[test]
    fn stats_lines() {
        assert_eq!(stats_of(&[], 0), "No data yet");
        assert_eq!(stats_of(&[], 1), "No data yet");
        assert_eq!(stats_of(&[(0.0, 10.0), (1.0, 30.0)], 0), "Average 20%  \u{b7}  Peak 30%");
        assert_eq!(stats_of(&[(0.0, 1.0), (1.0, 2.0)], 1), "Average 1.5 GB  \u{b7}  Peak 2.0 GB");
        assert_eq!(stats_of(&[(0.0, 0.0)], 0), "Average 0%  \u{b7}  Peak 0%");
    }

    // ------------------------------------------------------------ load_from and push

    #[test]
    fn load_missing_or_unreadable_file() {
        let d = tmp("load-missing");
        let h = History::load_from(d.join("nope/history.csv"));
        assert!(h.samples.is_empty());
        assert!(!d.join("nope").exists(), "loading must not create anything");
        // Not text at all: nothing loaded, and the file is left exactly as it was.
        let bin = d.join("history.csv");
        fs::write(&bin, [0xffu8, 0xfe, 0x00, 0x0a]).unwrap();
        assert!(History::load_from(bin.clone()).samples.is_empty());
        assert_eq!(fs::read(&bin).unwrap(), [0xff, 0xfe, 0x00, 0x0a]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn load_keeps_recent_and_compacts_a_long_file() {
        let d = tmp("load-compact");
        let p = d.join("history.csv");
        let t = now();
        let mut text: String = (0..600).map(|i| format!("{},1.0,{i}\n", 1000 + i)).collect(); // long ago
        text.push_str(&format!("{},12.5,111\n{},50.0,222\n", t - 60, t - 30));
        fs::write(&p, &text).unwrap();
        let h = History::load_from(p.clone());
        assert_eq!(triples(&h.samples), [(t - 60, 12.5, 111), (t - 30, 50.0, 222)]);
        // More than 500 dead lines: the file is rewritten with only what is still wanted.
        assert_eq!(fs::read_to_string(&p).unwrap(), format!("{},12.5,111\n{},50.0,222\n", t - 60, t - 30));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn load_leaves_a_short_file_alone() {
        let d = tmp("load-short");
        let p = d.join("history.csv");
        let text = format!("garbage line\n1000,1.0,1\n{},2.0,2\n", now() - 5);
        fs::write(&p, &text).unwrap();
        let h = History::load_from(p.clone());
        assert_eq!(h.samples.len(), 1);
        assert_eq!(fs::read_to_string(&p).unwrap(), text);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn push_saves_at_most_every_30_seconds_and_drops_old_samples() {
        let d = tmp("push");
        let p = d.join("state/vantage/history.csv");
        let mut h = History { samples: vec![s(5, 1.0, 1), s(now() - 10, 2.0, 2)], mem_total_kb: 0, last_saved: 0, path: p.clone() };
        h.push(33.333, 4096);
        // The first push writes (and makes the folder); the sample from 1970 is gone.
        let saved = fs::read_to_string(&p).unwrap();
        assert_eq!(saved.lines().count(), 1);
        assert!(saved.ends_with(",33.3,4096\n"), "{saved:?}");
        assert_eq!(h.samples.len(), 2);
        // A second push straight after stays in memory only.
        h.push(1.0, 1);
        assert_eq!(fs::read_to_string(&p).unwrap(), saved);
        assert_eq!(h.samples.len(), 3);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn push_into_a_folder_that_cannot_be_made_does_not_panic() {
        let d = tmp("push-blocked");
        fs::write(d.join("blocker"), "a file where a folder is needed").unwrap();
        let mut h = History { samples: vec![], mem_total_kb: 0, last_saved: 0, path: d.join("blocker/history.csv") };
        h.push(1.0, 1);
        assert_eq!(h.samples.len(), 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn push_still_saves_after_the_clock_went_back() {
        let d = tmp("push-future");
        let p = d.join("history.csv");
        fs::write(&p, format!("{},1.0,1\n", now() + 7 * 86_400)).unwrap();
        let mut h = History::load_from(p.clone());
        h.push(2.0, 2);
        // The future line is dropped on load, and the new reading is saved straight away.
        let text = fs::read_to_string(&p).unwrap();
        assert_eq!(text.lines().count(), 1, "{text:?}");
        assert!(text.ends_with(",2.0,2\n"), "{text:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn load_drops_samples_from_the_future() {
        let d = tmp("load-future");
        let p = d.join("history.csv");
        fs::write(&p, format!("{},1.0,1\n", now() + 365 * 86_400)).unwrap();
        assert!(History::load_from(p).samples.is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    // ------------------------------------------------------------ runs

    #[test]
    fn runs_split_where_nothing_was_recorded() {
        // 5-minute window, 240 buckets: the limit is three saved samples (95 s).
        let pts = [(0.0, 1.0), (30.0, 1.0), (60.0, 1.0), (400.0, 2.0), (430.0, 2.0)];
        let r = runs(&pts, 300, 240);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].len(), 3);
        assert_eq!(r[1].len(), 2);
    }

    #[test]
    fn runs_keep_normal_spacing_together() {
        let pts: Vec<(f64, f64)> = (0..50).map(|i| (i as f64 * 30.0, 1.0)).collect();
        assert_eq!(runs(&pts, 3600, 240).len(), 1);
        assert!(runs(&[], 300, 240).is_empty());
        assert_eq!(runs(&[(5.0, 1.0)], 300, 240).len(), 1);
    }

    #[test]
    fn a_long_window_allows_wider_buckets() {
        // 24 hours in 240 buckets is 360 s a bucket; two points 600 s apart are neighbours.
        assert_eq!(runs(&[(0.0, 1.0), (600.0, 1.0)], 86_400, 240).len(), 1);
    }
}
