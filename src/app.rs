//! The window: sidebar, pages, refresh loop.

use crate::actions::Ctx;
use crate::bg::{self, Bg};
use crate::compat::{self, Tone};
use crate::collect::{fmt_dur, fmt_kb, Collector, Snapshot};
use crate::sys;
use crate::history::{self, History};
use crate::pages::{self, Data};
use crate::table::{Col, Layout, Show, Table};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const APP_ID: &str = "org.vantage.Vantage";
const REFRESH_SECS: u32 = 3;

const LOGO: &[u8] = include_bytes!("../assets/vantage.svg");

const CSS: &str = "
@define-color vt_blue #4C9BF5;
@define-color vt_teal #2DD4BF;
.vt-content { background-image: linear-gradient(to bottom, alpha(@vt_blue, 0.07), alpha(@vt_blue, 0) 260px); }
.vt-brand { font-size: 18px; font-weight: 800; letter-spacing: -0.3px; }
.vt-section { font-size: 10.5px; font-weight: 700; letter-spacing: 0.7px; text-transform: uppercase; opacity: 0.45; margin: 14px 20px 4px 20px; }
.vt-nav { background: none; }
.vt-nav row { border-radius: 10px; margin: 1px 10px; padding: 3px 6px; transition: background 120ms ease; }
.vt-nav row:selected { background: alpha(@vt_blue, 0.20); color: @window_fg_color; }
.vt-nav row:selected label { font-weight: 700; }
.vt-nav row:selected image { color: @vt_blue; }
.vt-wide .vt-nav row { padding: 6px 8px; margin: 2px 12px; }
.vt-wide .vt-nav row label { font-size: 15px; }
.vt-wide .vt-brand { font-size: 21px; }
.vt-wide .vt-section { margin: 18px 24px 6px 24px; }
.vt-badge { font-size: 11px; font-weight: 700; padding: 0 7px; min-width: 8px; border-radius: 999px; background: alpha(currentColor, 0.12); font-feature-settings: 'tnum'; }
.vt-badge.warn { background: alpha(@warning_color, 0.22); color: @warning_color; }
.vt-live { color: @success_color; font-size: 9px; }
.vt-syscard { background: alpha(currentColor, 0.05); border: 1px solid alpha(currentColor, 0.07); border-radius: 14px; padding: 12px 14px; margin: 10px 12px 12px 12px; }
.vt-syscard progressbar trough, .vt-top progressbar trough { min-height: 5px; border-radius: 3px; background: alpha(currentColor, 0.10); }
.vt-syscard progressbar progress, .vt-top progressbar progress { min-height: 5px; border-radius: 3px; background-image: linear-gradient(to right, @vt_blue, @vt_teal); }
.vt-card { background: alpha(currentColor, 0.045); border: 1px solid alpha(currentColor, 0.07); border-radius: 16px; box-shadow: 0 1px 3px alpha(black, 0.18); }
.vt-group { background: alpha(currentColor, 0.035); border: 1px solid alpha(currentColor, 0.08); border-radius: 16px; margin-top: 12px; box-shadow: 0 1px 3px alpha(black, 0.16); }
.vt-gh { background: alpha(currentColor, 0.04); border-top: 1px solid alpha(currentColor, 0.06); padding: 7px 14px; min-height: 24px; }
.vt-gtitle { font-weight: 700; font-size: 14px; }
.vt-thead { padding: 2px 15px 8px 15px; }
.vt-head { font-size: 10.5px; font-weight: 700; letter-spacing: 0.5px; text-transform: uppercase; opacity: 0.5; padding: 8px 0 0 0; }
.vt-row { padding: 10px 14px; border-top: 1px solid alpha(currentColor, 0.06); min-height: 36px; transition: background 120ms ease; }
.vt-row:hover { background: alpha(currentColor, 0.05); }
.vt-name { font-weight: 600; }
.vt-num { font-feature-settings: 'tnum'; }
.vt-chip { border-radius: 9px; }
.chip-blue { background: alpha(#4C9BF5, 0.18); color: #6FB1FA; }
.chip-teal { background: alpha(#2DD4BF, 0.16); color: #45DBC8; }
.chip-violet { background: alpha(#A78BFA, 0.18); color: #B9A3FB; }
.chip-amber { background: alpha(#F5B041, 0.17); color: #F7BE62; }
.chip-green { background: alpha(#4ADE80, 0.16); color: #66E394; }
.chip-grey { background: alpha(currentColor, 0.09); opacity: 0.85; }
.vt-btn { padding: 4px 15px; min-height: 0; font-size: 12px; font-weight: 700; border-radius: 999px; }
.vt-danger { color: @destructive_color; background: alpha(@destructive_color, 0.13); }
.vt-danger:hover { background: alpha(@destructive_color, 0.26); }
.vt-go { color: #0B1220; background-image: linear-gradient(to right, @vt_blue, @vt_teal); }
.vt-go:hover { filter: brightness(1.1); }
.vt-pill { font-size: 10.5px; font-weight: 700; padding: 1px 8px; border-radius: 999px; }
.pill-ok { background: alpha(@success_color, 0.18); color: @success_color; }
.pill-idle { background: alpha(@warning_color, 0.18); color: @warning_color; }
.pill-off { background: alpha(currentColor, 0.10); opacity: 0.7; }
.vt-suspect { background: alpha(@warning_color, 0.13); color: @warning_color; border-radius: 14px; padding: 8px 8px 8px 14px; }
.vt-mlabel { font-size: 10.5px; font-weight: 700; letter-spacing: 0.5px; text-transform: uppercase; opacity: 0.55; }
.vt-mvalue { font-size: 30px; font-weight: 800; font-feature-settings: 'tnum'; }
.vt-title { font-size: 30px; font-weight: 800; letter-spacing: -0.5px; }
.vt-empty-icon { opacity: 0.35; }
.vt-hbtn { padding: 0; min-height: 0; background: none; border: none; box-shadow: none; border-radius: 4px; }
.vt-hbtn:hover label { opacity: 0.9; }
.vt-sorted { opacity: 1; color: @vt_blue; }
.vt-fold { min-width: 22px; min-height: 22px; padding: 0; opacity: 0.6; }
.vt-fold:hover { opacity: 1; }
.heat-warm { color: @warning_color; font-weight: 700; }
.heat-hot { color: @destructive_color; font-weight: 800; }
.vt-filter { padding: 4px 14px; min-height: 0; font-size: 12px; font-weight: 700; border-radius: 999px; background: alpha(currentColor, 0.08); }
.vt-filter:checked { background: alpha(@vt_blue, 0.22); color: @vt_blue; }
window, .background { background-color: @window_bg_color; color: @window_fg_color; }
headerbar { background: @window_bg_color; color: @window_fg_color; box-shadow: none; border: none; min-height: 46px; }
.vt-sidebar, .vt-sidebar headerbar { background: @vt_side; }
.vt-dialog-body { opacity: 0.8; }
.vt-dialog-btn { padding: 8px 14px; border-radius: 10px; font-weight: 600; }
.vt-cardhead { padding: 14px 16px 10px 16px; }
.chip-grey image, image.chip-grey { opacity: 1; }
.vt-cellbar trough { min-width: 0; min-height: 4px; border-radius: 2px; background: alpha(currentColor, 0.10); }
.vt-cellbar progress { min-height: 4px; border-radius: 2px; background: @vt_blue; }
.vt-cellbar.heat-warm progress { background: @warning_color; }
.vt-cellbar.heat-hot progress { background: @destructive_color; }
.vt-res progressbar trough { min-height: 6px; border-radius: 3px; background: alpha(currentColor, 0.10); }
.vt-res progressbar progress { min-height: 6px; border-radius: 3px; background-image: linear-gradient(to right, @vt_blue, @vt_teal); }
.vt-mini { font-weight: 700; }
.vt-mini.warn { color: @warning_color; }
.vt-seg { padding: 2px 10px; min-height: 0; font-size: 11px; font-weight: 700; }
.vt-search { background: alpha(currentColor, 0.07); color: @window_fg_color; border: none; box-shadow: none; outline: none; border-radius: 10px; min-height: 32px; }
.vt-search:focus-within { background: alpha(currentColor, 0.10); box-shadow: 0 0 0 2px alpha(@vt_blue, 0.55); }
.vt-search > image { color: alpha(@window_fg_color, 0.6); }
.vt-search > text > placeholder { color: alpha(@window_fg_color, 0.5); }
switch { background: alpha(currentColor, 0.18); border: none; box-shadow: none; }
switch:checked { background: @accent_bg_color; }
switch > slider { background: #FFFFFF; border: none; box-shadow: 0 1px 2px alpha(black, 0.3); }
.vt-more { min-width: 28px; min-height: 28px; padding: 0; opacity: 0.65; }
.vt-more:hover { opacity: 1; }
.vt-mi { padding: 6px 12px; font-weight: 400; border-radius: 8px; }
.vt-light .vt-card, .vt-light .vt-group { background: #FFFFFF; border-color: alpha(black, 0.07); box-shadow: 0 1px 2px alpha(black, 0.05), 0 6px 18px alpha(black, 0.04); }
.vt-light .vt-gh { background: alpha(black, 0.022); }
.vt-light .vt-syscard { background: #FFFFFF; border-color: alpha(black, 0.07); }
.vt-light .chip-blue { color: #2563EB; }
.vt-light .chip-teal { color: #0F8F80; }
.vt-light .chip-violet { color: #6D4FE0; }
.vt-light .chip-amber { color: #B45309; }
.vt-light .chip-green { color: #15803D; }
.vt-light .vt-go { color: #FFFFFF; }
.vt-light .vt-nav row:selected { background: alpha(@vt_blue, 0.14); }
";

/// Vantage's own colours, so it looks the same on any desktop theme.
const DARK: &str = "
@define-color vt_blue #4C9BF5; @define-color vt_teal #2DD4BF; @define-color vt_side #0A0E18;
@define-color window_bg_color #0F1421; @define-color window_fg_color #E7ECF5;
@define-color view_bg_color #0F1421; @define-color view_fg_color #E7ECF5;
@define-color headerbar_bg_color #0F1421; @define-color headerbar_fg_color #E7ECF5; @define-color headerbar_backdrop_color #0F1421;
@define-color headerbar_shade_color rgba(0,0,0,0.3); @define-color headerbar_border_color #E7ECF5;
@define-color sidebar_bg_color #0A0E18; @define-color sidebar_fg_color #E7ECF5; @define-color sidebar_backdrop_color #0A0E18; @define-color sidebar_shade_color rgba(0,0,0,0.3);
@define-color card_bg_color rgba(255,255,255,0.05); @define-color card_fg_color #E7ECF5;
@define-color popover_bg_color #1B2233; @define-color popover_fg_color #E7ECF5;
@define-color dialog_bg_color #171D2C; @define-color dialog_fg_color #E7ECF5;
@define-color accent_bg_color #3B82F6; @define-color accent_fg_color #FFFFFF; @define-color accent_color #7FB2FF;
@define-color destructive_color #FF8080; @define-color destructive_bg_color #E5484D; @define-color destructive_fg_color #FFFFFF;
@define-color success_color #4ADE80; @define-color warning_color #F5B041; @define-color error_color #FF8080;
";
const LIGHT: &str = "
@define-color vt_blue #2563EB; @define-color vt_teal #0D9488; @define-color vt_side #E8ECF3;
@define-color window_bg_color #F3F5F9; @define-color window_fg_color #131926;
@define-color view_bg_color #F3F5F9; @define-color view_fg_color #131926;
@define-color headerbar_bg_color #F3F5F9; @define-color headerbar_fg_color #131926; @define-color headerbar_backdrop_color #F3F5F9;
@define-color headerbar_shade_color rgba(0,0,0,0.08); @define-color headerbar_border_color #131926;
@define-color sidebar_bg_color #E8ECF3; @define-color sidebar_fg_color #131926; @define-color sidebar_backdrop_color #E8ECF3; @define-color sidebar_shade_color rgba(0,0,0,0.07);
@define-color card_bg_color #FFFFFF; @define-color card_fg_color #131926;
@define-color popover_bg_color #FFFFFF; @define-color popover_fg_color #131926;
@define-color dialog_bg_color #FAFBFD; @define-color dialog_fg_color #131926;
@define-color accent_bg_color #2563EB; @define-color accent_fg_color #FFFFFF; @define-color accent_color #1D4ED8;
@define-color destructive_color #D12F3C; @define-color destructive_bg_color #D12F3C; @define-color destructive_fg_color #FFFFFF;
@define-color success_color #15803D; @define-color warning_color #B45309; @define-color error_color #D12F3C;
";

fn theme_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/vantage/theme")
}

fn scheme(pref: &str) -> adw::ColorScheme {
    match pref {
        "light" => adw::ColorScheme::ForceLight,
        "dark" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    }
}

/// The Vantage mark, from the SVG built into the binary.
fn logo(size: i32) -> gtk::Image {
    let img = match gdk::Texture::from_bytes(&glib::Bytes::from_static(LOGO)) {
        Ok(t) => gtk::Image::from_paintable(Some(&t)),
        Err(_) => gtk::Image::from_icon_name("utilities-system-monitor"),
    };
    img.set_pixel_size(size);
    img
}

/// Options for headless checks: `--page NAME`, `--screenshot FILE`, `--size WxH`, `--system`.
#[derive(Default)]
pub struct Opts {
    pub page: Option<String>,
    pub shot: Option<String>,
    pub size: Option<(i32, i32)>,
    pub system: bool,
    /// `--theme light|dark|system`, for this run only.
    pub theme: Option<String>,
}
pub static OPTS: OnceLock<Opts> = OnceLock::new();

const PAGES: [(&str, &str, &str); 7] = [
    ("Overview", "view-grid-symbolic", "overview"),
    ("Projects", "folder-symbolic", "projects"),
    ("Containers", "package-x-generic-symbolic", "containers"),
    ("Ports", "network-wired-symbolic", "ports"),
    ("Services", "emblem-system-symbolic", "services"),
    ("History", "document-open-recent-symbolic", "history"),
    ("Suspects", "dialog-warning-symbolic", "suspects"),
];

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Under 940 px: sidebar slides over the page, fewer columns, cards in a 2×2 grid.
    Narrow,
    Normal,
    /// From 1280 px: wider columns plus an extra Uptime column.
    Wide,
    /// From 1700 px: also a live panel beside the overview table.
    XWide,
}

/// The summary cards at the top of one page.
struct PageKpi {
    page: &'static str,
    grid: gtk::Grid,
    cards: Vec<gtk::Box>,
    labels: Vec<(gtk::Label, gtk::Label)>,
}

struct W {
    cpu: gtk::Label,
    mem: gtk::Label,
    things: gtk::Label,
    ports: gtk::Label,
    mini: Vec<gtk::Label>,
    cpu_detail: gtk::Label,
    mem_legend: gtk::Label,
    res: Vec<(gtk::ProgressBar, gtk::Label)>,
    dash: gtk::Grid,
    dash_items: Vec<gtk::Box>,
    page_kpis: Vec<PageKpi>,
    sparks: Vec<gtk::DrawingArea>,
    top_mode: Rc<Cell<u8>>,
    top_title: gtk::Label,
    cards_grid: gtk::Grid,
    cards: Vec<gtk::Box>,
    top: Vec<(gtk::Label, gtk::Label, gtk::ProgressBar)>,
    contents: Vec<gtk::Box>,
    banner: gtk::Box,
    banner_label: gtk::Label,
    status: gtk::Label,
    sidebar: gtk::ListBox,
    os: String,
    badges: Vec<gtk::Label>,
    meters: [(gtk::ProgressBar, gtk::Label); 2],
    stack: gtk::Stack,
    split: adw::Flap,
    toggle: gtk::ToggleButton,
    side_view: gtk::Box,
    header: adw::HeaderBar,
    redraw_history: Rc<dyn Fn()>,
}

struct App {
    col: Collector,
    sys_sampler: sys::Sampler,
    sys: Rc<RefCell<sys::Sys>>,
    snap: Option<Snapshot>,
    bg: Arc<Mutex<Bg>>,
    history: Rc<RefCell<History>>,
    ctx: Rc<Ctx>,
    filter: String,
    show_sys: bool,
    only_running: bool,
    page: &'static str,
    mode: Mode,
    t_over: Table,
    t_proj: Table,
    t_cont: Table,
    t_ports: Table,
    t_svc: Table,
    t_susp: Table,
    w: W,
}

type Shared = Rc<RefCell<App>>;

pub fn run() -> glib::ExitCode {
    glib::set_application_name("Vantage");
    glib::set_prgname(Some(APP_ID));
    // Vantage is a single-instance app. Screenshot mode runs as its own copy so it never
    // hands over to (or disturbs) a window you already have open.
    let flags = if OPTS.get().map_or(false, |o| o.shot.is_some()) {
        gtk::gio::ApplicationFlags::NON_UNIQUE
    } else {
        gtk::gio::ApplicationFlags::empty()
    };
    let app = adw::Application::builder().application_id(APP_ID).flags(flags).build();
    app.connect_activate(build_ui);
    // Our own flags (--page, --screenshot) must not reach GTK's option parser.
    app.run_with_args(&["vantage"])
}

fn col(title: &'static str, width: i32) -> Col {
    Col { title, width, numeric: false, show: Show::Always, meter: false }
}
fn num(title: &'static str, width: i32) -> Col {
    Col { title, width, numeric: true, show: Show::Always, meter: false }
}
/// A numeric column that also gets a small usage bar on wide windows.
fn bar(title: &'static str, width: i32) -> Col {
    Col { title, width, numeric: true, show: Show::Always, meter: true }
}
fn when(mut c: Col, show: Show) -> Col {
    c.show = show;
    c
}

fn main_cols() -> Vec<Col> {
    vec![
        when(col("Type", 88), Show::NotNarrow),
        col("Port", 96),
        bar("CPU", 48),
        bar("Memory", 76),
        when(num("Uptime", 76), Show::WideOnly),
    ]
}

/// Leading icon for rows of the main tables, from the Type column.
fn icon_main(cols: &[String]) -> (&'static str, &'static str) {
    match cols.first().map(String::as_str) {
        Some("Dev server") => ("utilities-terminal-symbolic", "chip-blue"),
        Some("Container") | Some("Compose") => ("package-x-generic-symbolic", "chip-teal"),
        Some("App") => ("application-x-executable-symbolic", "chip-violet"),
        None => ("folder-symbolic", "chip-grey"),
        _ => ("emblem-system-symbolic", "chip-grey"),
    }
}

/// A metric card: small label, big value, and a slot underneath for a sparkline or caption.
fn metric(title: &str, icon: &str, chip: &str, extra: &impl IsA<gtk::Widget>) -> (gtk::Box, gtk::Label) {
    let v = gtk::Label::builder().xalign(0.0).label("-").ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["vt-mvalue"]).build();
    let t = gtk::Label::builder().xalign(0.0).label(title).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["vt-mlabel"]).build();
    let top = gtk::Box::builder().spacing(10).build();
    top.append(&gtk::Image::builder().icon_name(icon).pixel_size(15).width_request(32).height_request(32).css_classes(["vt-chip", chip]).build());
    top.append(&t);
    let inner = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .hexpand(true)
        .margin_top(16)
        .margin_bottom(16)
        .margin_start(18)
        .margin_end(18)
        .build();
    inner.append(&top);
    v.set_margin_top(6);
    inner.append(&v);
    inner.append(extra);
    let card = gtk::Box::builder().hexpand(true).css_classes(["vt-card"]).build();
    card.append(&inner);
    (card, v)
}

/// The four KPI cards are always the same size: one row, or 2×2 on a narrow window.
fn place_cards(grid: &gtk::Grid, cards: &[gtk::Box], narrow: bool) {
    for c in cards {
        if c.parent().is_some() {
            grid.remove(c);
        }
    }
    let per_row = if narrow { 2 } else { 4 };
    for (i, c) in cards.iter().enumerate() {
        grid.attach(c, i as i32 % per_row, i as i32 / per_row, 1, 1);
    }
}

/// Lays out [chart, resources, top apps, table]. Wide: chart and table on the left, the two
/// panels in a fixed column on the right. Medium: panels side by side under the chart.
/// Narrow: everything stacked.
fn place_dash(grid: &gtk::Grid, items: &[gtk::Box], level: u8) {
    for c in items {
        if c.parent().is_some() {
            grid.remove(c);
        }
    }
    let spots: [(i32, i32, i32); 4] = match level {
        2 => [(0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)],
        1 => [(0, 0, 2), (0, 1, 1), (1, 1, 1), (0, 2, 2)],
        _ => [(0, 0, 1), (0, 1, 1), (0, 2, 1), (0, 3, 1)],
    };
    grid.set_column_homogeneous(level == 1);
    for (i, (c, (x, y, w))) in items.iter().zip(spots).enumerate() {
        if i == 1 || i == 2 {
            c.set_width_request(if level == 2 { 350 } else { -1 });
            c.set_hexpand(level != 2);
        }
        grid.attach(c, x, y, w, 1);
    }
}

/// Wraps a table (and an optional header) in one card.
fn card_of(header: Option<&gtk::Box>, table: &gtk::Box) -> gtk::Box {
    let c = gtk::Box::builder().orientation(gtk::Orientation::Vertical).overflow(gtk::Overflow::Hidden).css_classes(["vt-group"]).build();
    if let Some(h) = header {
        c.append(h);
    }
    c.append(table);
    c
}

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    let pi = std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -pi / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, pi / 2.0);
    cr.arc(x + r, y + h - r, r, pi / 2.0, pi);
    cr.arc(x + r, y + r, r, pi, pi * 1.5);
    cr.close_path();
}

/// One small bar per CPU core. Blue normally, amber when busy, red when maxed.
fn draw_cores(a: &gtk::DrawingArea, cr: &gtk::cairo::Context, w: f64, h: f64, s: &sys::Sys) {
    let n = s.cores.len().max(1) as f64;
    let gap = 4.0;
    let bw = ((w - gap * (n - 1.0)) / n).max(2.0);
    let fg = compat::fg(a);
    for (i, v) in s.cores.iter().enumerate() {
        let x = i as f64 * (bw + gap);
        cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.09);
        rounded(cr, x, 0.0, bw, h, 3.0);
        let _ = cr.fill();
        let fh = (h * (*v as f64 / 100.0)).max(2.0);
        let (r, g, b) = if *v >= 90.0 { (0.94, 0.33, 0.33) } else if *v >= 70.0 { (0.96, 0.69, 0.25) } else { (0.30, 0.61, 0.96) };
        cr.set_source_rgba(r, g, b, 1.0);
        rounded(cr, x, h - fh, bw, fh, 3.0);
        let _ = cr.fill();
    }
}

fn page_head(title: &str, sub: &str) -> gtk::Box {
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).margin_bottom(16).build();
    b.append(&gtk::Label::builder().label(title).xalign(0.0).css_classes(["vt-title"]).build());
    b.append(&gtk::Label::builder().label(sub).xalign(0.0).wrap(true).css_classes(["dim-label"]).build());
    b
}

/// Every page uses the same frame. The content fills the window up to 1600 px.
fn frame(children: &[&gtk::Widget]) -> (gtk::ScrolledWindow, gtk::Box) {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_top(24)
        .margin_bottom(28)
        .margin_start(28)
        .margin_end(28)
        .build();
    for c in children {
        content.append(*c);
    }
    let clamp = adw::Clamp::builder().maximum_size(1600).tightening_threshold(1400).child(&content).build();
    let sw = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .child(&clamp)
        .build();
    (sw, content)
}

fn build_ui(app: &adw::Application) {
    let opts = OPTS.get();
    let provider = gtk::CssProvider::new();
    compat::load_css(&provider, CSS);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }

    // Theme: your saved choice (or the system's), with Vantage's palette for light and dark.
    let pref = opts
        .and_then(|o| o.theme.clone())
        .or_else(|| std::fs::read_to_string(theme_file()).ok().map(|s| s.trim().to_string()))
        .unwrap_or_else(|| "system".into());
    let style = adw::StyleManager::default();
    style.set_color_scheme(scheme(&pref));
    let palette = gtk::CssProvider::new();
    compat::load_css(&palette, if style.is_dark() { DARK } else { LIGHT });
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &palette, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    }

    let t_over = Table::new("Name", main_cols(), icon_main);
    let t_proj = Table::new("Name", main_cols(), icon_main);
    let t_cont = Table::new("Name", main_cols(), icon_main);
    let t_ports = Table::new(
        "Process",
        vec![num("Port", 56), when(col("Bind", 108), Show::NotNarrow), col("Project", 124), when(num("PID", 64), Show::NotNarrow)],
        |_| ("network-wired-symbolic", "chip-amber"),
    );
    let t_svc = Table::new(
        "Service",
        vec![when(col("Starts", 96), Show::NotNarrow), bar("CPU", 48), bar("Memory", 76), when(num("Tasks", 52), Show::NotNarrow)],
        |_| ("emblem-system-symbolic", "chip-grey"),
    );
    let t_susp = Table::new("Name", vec![num("Running for", 96), bar("Avg CPU", 72), bar("Memory", 76)], |_| ("dialog-warning-symbolic", "chip-amber"));

    let history = Rc::new(RefCell::new(History::load()));
    let (hist_page, redraw_history) = history::build(history.clone());

    // Overview, laid out like the dashboards studied for reference: four equal KPI cards,
    // one large chart with a resource panel beside it, then a single table card.
    let sys = Rc::new(RefCell::new(sys::Sys::default()));
    let mut mini = Vec::new();
    let mut kpi = |title: &str, icon: &str, chip: &str| {
        let sub = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["caption", "dim-label", "vt-num"])
            .build();
        let (card, value) = metric(title, icon, chip, &sub);
        mini.push(sub);
        (card, value)
    };
    let (c_cpu, cpu) = kpi("CPU", "power-profile-performance-symbolic", "chip-blue");
    let (c_mem, mem) = kpi("Memory", "drive-harddisk-solidstate-symbolic", "chip-teal");
    let (c_things, things) = kpi("Running", "media-playback-start-symbolic", "chip-green");
    let (c_ports, ports) = kpi("Open ports", "network-wired-symbolic", "chip-violet");
    let cards_grid = gtk::Grid::builder().column_spacing(14).row_spacing(14).column_homogeneous(true).build();
    let cards = vec![c_cpu, c_mem, c_things, c_ports];
    place_cards(&cards_grid, &cards, false);

    let banner_label = gtk::Label::builder().xalign(0.0).hexpand(true).wrap(true).build();
    let banner_btn = gtk::Button::builder().label("Review").css_classes(["vt-btn"]).valign(gtk::Align::Center).build();
    let banner = gtk::Box::builder().spacing(10).margin_top(14).css_classes(["vt-suspect"]).visible(false).build();
    banner.append(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
    banner.append(&banner_label);
    banner.append(&banner_btn);

    let pad = |b: &gtk::Box| {
        b.set_margin_top(16);
        b.set_margin_bottom(16);
        b.set_margin_start(18);
        b.set_margin_end(18);
    };

    // Main chart: CPU and memory together.
    let range = Rc::new(Cell::new(300u64));
    let chart = gtk::DrawingArea::builder().content_height(230).hexpand(true).vexpand(true).build();
    {
        let (h, r) = (history.clone(), range.clone());
        chart.set_draw_func(move |a, cr, w, hh| history::draw_dual(a, cr, w as f64, hh as f64, &h.borrow(), r.get()));
    }
    let legend = gtk::Label::builder().xalign(0.0).hexpand(true).use_markup(true).css_classes(["caption"]).build();
    legend.set_markup("<span foreground='#4C9BF5'>●</span> CPU      <span foreground='#2DD4BF'>●</span> Memory");
    let chart_seg = gtk::Box::builder().css_classes(["linked"]).valign(gtk::Align::Center).build();
    let mut first_seg: Option<gtk::ToggleButton> = None;
    for (label, secs) in [("5 min", 300u64), ("1 hour", 3600), ("6 hours", 21_600)] {
        let b = gtk::ToggleButton::builder().label(label).active(secs == 300).css_classes(["vt-seg"]).build();
        if let Some(f) = &first_seg {
            b.set_group(Some(f));
        } else {
            first_seg = Some(b.clone());
        }
        let (r, c) = (range.clone(), chart.clone());
        b.connect_toggled(move |b| {
            if b.is_active() {
                r.set(secs);
                c.queue_draw();
            }
        });
        chart_seg.append(&b);
    }
    let chart_head = gtk::Box::builder().spacing(14).build();
    chart_head.append(&gtk::Label::builder().label("System load").xalign(0.0).css_classes(["title-4"]).build());
    chart_head.append(&legend);
    chart_head.append(&chart_seg);
    let chart_inner = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).hexpand(true).build();
    pad(&chart_inner);
    chart_inner.append(&chart_head);
    chart_inner.append(&chart);
    let chart_card = gtk::Box::builder().hexpand(true).css_classes(["vt-card"]).build();
    chart_card.append(&chart_inner);

    // Resources panel: one labelled bar per resource, then the cores.
    let res_inner = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(7).hexpand(true).css_classes(["vt-res"]).build();
    pad(&res_inner);
    res_inner.append(&gtk::Label::builder().label("Resources").xalign(0.0).margin_bottom(6).css_classes(["title-4"]).build());
    let mut res = Vec::new();
    for name in ["CPU", "Memory", "Swap", "Disk"] {
        let value = gtk::Label::builder().xalign(1.0).css_classes(["caption", "vt-num", "vt-mini"]).build();
        let line = gtk::Box::builder().spacing(6).margin_top(4).build();
        line.append(&gtk::Label::builder().label(name).xalign(0.0).hexpand(true).css_classes(["caption", "dim-label"]).build());
        line.append(&value);
        let bar = gtk::ProgressBar::new();
        res_inner.append(&line);
        res_inner.append(&bar);
        res.push((bar, value));
    }
    let cores_area = gtk::DrawingArea::builder().content_height(26).hexpand(true).build();
    cores_area.set_tooltip_text(Some("Load on each CPU core"));
    {
        let s = sys.clone();
        cores_area.set_draw_func(move |a, cr, w, h| draw_cores(a, cr, w as f64, h as f64, &s.borrow()));
    }
    let detail = || gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["caption", "dim-label", "vt-num"]).build();
    let (cpu_detail, mem_legend) = (detail(), detail());
    res_inner.append(&gtk::Label::builder().label("CPU cores").xalign(0.0).margin_top(8).css_classes(["caption", "dim-label"]).build());
    res_inner.append(&cores_area);
    res_inner.append(&cpu_detail);
    res_inner.append(&mem_legend);
    let res_card = gtk::Box::builder().css_classes(["vt-card"]).build();
    res_card.append(&res_inner);

    // Top apps panel.
    let top_inner = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).hexpand(true).css_classes(["vt-top"]).build();
    pad(&top_inner);
    let top_mode = Rc::new(Cell::new(0u8));
    let top_title = gtk::Label::builder().label("Top apps").xalign(0.0).hexpand(true).css_classes(["title-4"]).build();
    let top_mem_btn = gtk::ToggleButton::builder().label("Memory").active(true).css_classes(["vt-seg"]).build();
    let top_cpu_btn = gtk::ToggleButton::builder().label("CPU").group(&top_mem_btn).css_classes(["vt-seg"]).build();
    let seg = gtk::Box::builder().css_classes(["linked"]).valign(gtk::Align::Center).build();
    seg.append(&top_mem_btn);
    seg.append(&top_cpu_btn);
    let top_head = gtk::Box::builder().spacing(8).margin_bottom(4).build();
    top_head.append(&top_title);
    top_head.append(&seg);
    top_inner.append(&top_head);
    let mut top = Vec::new();
    for i in 0..6 {
        let rank = gtk::Label::builder().label((i + 1).to_string()).width_chars(1).css_classes(["dim-label", "caption", "vt-num"]).build();
        let name = gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["vt-name"]).build();
        let val = gtk::Label::builder().xalign(1.0).css_classes(["vt-num", "dim-label"]).build();
        let line = gtk::Box::builder().spacing(8).build();
        line.append(&rank);
        line.append(&name);
        line.append(&val);
        let bar = gtk::ProgressBar::builder().margin_start(17).build();
        let row = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(5).build();
        row.append(&line);
        row.append(&bar);
        top_inner.append(&row);
        top.push((name, val, bar));
    }
    let top_card = gtk::Box::builder().valign(gtk::Align::Start).css_classes(["vt-card"]).build();
    top_card.append(&top_inner);

    // The running table, in one card with its own header.
    let sys_switch = gtk::Switch::builder().valign(gtk::Align::Center).active(opts.map_or(false, |o| o.system)).build();
    let run_head = gtk::Box::builder().spacing(10).css_classes(["vt-cardhead"]).build();
    run_head.append(&gtk::Label::builder().label("Running now").xalign(0.0).hexpand(true).css_classes(["title-4"]).build());
    run_head.append(&gtk::Label::builder().label("System services").css_classes(["dim-label", "caption"]).build());
    run_head.append(&sys_switch);
    let table_card = card_of(Some(&run_head), t_over.widget());
    table_card.set_hexpand(true);
    table_card.set_valign(gtk::Align::Start);

    let sparks = vec![chart, cores_area];
    let dash = gtk::Grid::builder().column_spacing(14).row_spacing(14).margin_top(14).build();
    let dash_items = vec![chart_card, res_card, top_card, table_card];
    place_dash(&dash, &dash_items, 1);

    let stack = gtk::Stack::builder().hexpand(true).vexpand(true).hhomogeneous(false).css_classes(["vt-content"]).build();
    let mut contents = Vec::new();
    let (sw, content) = frame(&[
        page_head("Overview", "Everything running on this computer, at a glance.").upcast_ref(),
        cards_grid.upcast_ref(),
        banner.upcast_ref(),
        dash.upcast_ref(),
    ]);
    stack.add_named(&sw, Some("overview"));
    contents.push(content);
    let heads = [
        ("projects", "Projects", "Your project folders. Run starts a project, Stop closes it."),
        ("containers", "Containers", "Docker containers, running or stopped, grouped by Compose project."),
        ("ports", "Ports", "Everything listening on a TCP port, and which process owns it."),
        ("services", "Services", "System services started by systemd. Most are needed; stopping one asks for your password."),
        ("suspects", "Suspects", "Things that may have been left running by mistake."),
    ];
    let tables: [&Table; 5] = [&t_proj, &t_cont, &t_ports, &t_svc, &t_susp];
    let mut run_toggles: Vec<gtk::ToggleButton> = Vec::new();
    // Every page follows the Overview: four equal summary cards, then one table card with a header.
    let mut page_kpis: Vec<PageKpi> = Vec::new();
    for ((name, title, sub), t) in heads.iter().zip(tables) {
        let head = page_head(title, sub);
        let spec: Option<(&str, [(&str, &str, &str); 4])> = match *name {
            "projects" => Some((
                "All projects",
                [
                    ("Projects", "folder-symbolic", "chip-blue"),
                    ("Running", "media-playback-start-symbolic", "chip-green"),
                    ("Stopped", "media-playback-stop-symbolic", "chip-grey"),
                    ("Runnable parts", "utilities-terminal-symbolic", "chip-violet"),
                ],
            )),
            "containers" => Some((
                "All containers",
                [
                    ("Containers", "package-x-generic-symbolic", "chip-teal"),
                    ("Running", "media-playback-start-symbolic", "chip-green"),
                    ("Stopped", "media-playback-stop-symbolic", "chip-grey"),
                    ("Memory", "drive-harddisk-solidstate-symbolic", "chip-blue"),
                ],
            )),
            "ports" => Some((
                "Listening ports",
                [
                    ("Open ports", "network-wired-symbolic", "chip-violet"),
                    ("Yours", "utilities-terminal-symbolic", "chip-blue"),
                    ("System", "emblem-system-symbolic", "chip-grey"),
                    ("Exposed", "dialog-warning-symbolic", "chip-amber"),
                ],
            )),
            "services" => Some((
                "System services",
                [
                    ("Services", "emblem-system-symbolic", "chip-grey"),
                    ("Memory", "drive-harddisk-solidstate-symbolic", "chip-teal"),
                    ("Start at boot", "media-playback-start-symbolic", "chip-green"),
                    ("CPU", "power-profile-performance-symbolic", "chip-blue"),
                ],
            )),
            _ => None,
        };
        let mut parts: Vec<gtk::Widget> = vec![head.upcast()];
        let mut header: Option<gtk::Box> = None;
        if let Some((card_title, defs)) = spec {
            let grid = gtk::Grid::builder().column_spacing(14).row_spacing(14).column_homogeneous(true).margin_bottom(14).build();
            let mut cards = Vec::new();
            let mut labels = Vec::new();
            for (t, icon, chip) in defs {
                let subl = gtk::Label::builder()
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .css_classes(["caption", "dim-label", "vt-num"])
                    .build();
                let (card, value) = metric(t, icon, chip, &subl);
                cards.push(card);
                labels.push((value, subl));
            }
            place_cards(&grid, &cards, false);
            parts.push(grid.clone().upcast());
            page_kpis.push(PageKpi { page: name, grid, cards, labels });

            let h = gtk::Box::builder().spacing(10).css_classes(["vt-cardhead"]).build();
            h.append(&gtk::Label::builder().label(card_title).xalign(0.0).hexpand(true).css_classes(["title-4"]).build());
            if matches!(*name, "projects" | "containers") {
                let toggle = gtk::ToggleButton::builder().label("Running only").valign(gtk::Align::Center).css_classes(["vt-filter"]).build();
                if let Some(first) = run_toggles.first() {
                    toggle.bind_property("active", first, "active").bidirectional().build();
                }
                h.append(&toggle);
                run_toggles.push(toggle);
            }
            header = Some(h);
        }
        parts.push(card_of(header.as_ref(), t.widget()).upcast());
        let refs: Vec<&gtk::Widget> = parts.iter().collect();
        let (sw, content) = frame(&refs);
        stack.add_named(&sw, Some(name));
        contents.push(content);
    }
    let (sw, content) = frame(&[page_head("History", "CPU and memory over time.").upcast_ref(), hist_page.upcast_ref()]);
    stack.add_named(&sw, Some("history"));
    contents.push(content);

    // Sidebar: brand on top, pages in sections with live counts, a system card at the bottom.
    let sidebar = gtk::ListBox::builder()
        .css_classes(["navigation-sidebar", "vt-nav"])
        .selection_mode(gtk::SelectionMode::Single)
        .margin_top(4)
        .build();
    sidebar.set_header_func(|row, _| {
        let title = match row.index() {
            1 => Some("Workloads"),
            5 => Some("Insights"),
            _ => None,
        };
        let header = title.map(|t| gtk::Label::builder().label(t).xalign(0.0).css_classes(["vt-section"]).build());
        row.set_header(header.as_ref());
    });
    let mut badges = Vec::new();
    for (title, icon, name) in PAGES {
        let row = gtk::Box::builder().spacing(12).margin_top(5).margin_bottom(5).margin_start(2).margin_end(2).build();
        row.append(&gtk::Image::from_icon_name(icon));
        row.append(&gtk::Label::builder().label(title).xalign(0.0).hexpand(true).build());
        if matches!(name, "projects" | "containers" | "ports" | "suspects") {
            let b = gtk::Label::builder().valign(gtk::Align::Center).visible(false).css_classes(["vt-badge"]).build();
            if name == "suspects" {
                b.add_css_class("warn");
            }
            row.append(&b);
            badges.push(b);
        }
        sidebar.append(&row);
    }
    let sidebar_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&sidebar).build();

    let brand = gtk::Box::builder().spacing(10).margin_start(8).build();
    brand.append(&logo(28));
    brand.append(&gtk::Label::builder().label("Vantage").css_classes(["vt-brand"]).build());
    let side_header = adw::HeaderBar::builder().show_end_title_buttons(false).css_classes(["flat"]).build();
    side_header.set_title_widget(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
    side_header.pack_start(&brand);

    // System card: this computer's name with live CPU and memory meters.
    // VANTAGE_HOSTNAME overrides the shown name (handy for screenshots).
    let host = std::env::var("VANTAGE_HOSTNAME").unwrap_or_else(|_| std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default());
    let footer = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(7).css_classes(["vt-syscard"]).build();
    let host_line = gtk::Box::builder().spacing(8).build();
    host_line.append(&gtk::Image::from_icon_name("computer-symbolic"));
    host_line.append(
        &gtk::Label::builder()
            .label(host.trim())
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build(),
    );
    host_line.append(&gtk::Label::builder().label("●").tooltip_text("Live").css_classes(["vt-live"]).build());
    footer.append(&host_line);
    let status = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .margin_bottom(4)
        .css_classes(["dim-label", "caption"])
        .build();
    footer.append(&status);
    let os = sys::os_name();
    let meter = |title: &str| {
        let value = gtk::Label::builder().xalign(1.0).css_classes(["caption", "vt-num"]).build();
        let line = gtk::Box::builder().spacing(6).margin_top(2).build();
        line.append(&gtk::Label::builder().label(title).xalign(0.0).hexpand(true).css_classes(["caption", "dim-label"]).build());
        line.append(&value);
        let bar = gtk::ProgressBar::new();
        footer.append(&line);
        footer.append(&bar);
        (bar, value)
    };
    let meters = [meter("CPU"), meter("Memory")];

    let side_view = compat::column(&side_header, &sidebar_scroll, Some(footer.upcast_ref()));
    side_view.add_css_class("vt-sidebar");
    side_view.set_width_request(220);
    // Without this the sidebar would take a share of any spare width.
    side_view.set_hexpand(false);

    // Content: search in the middle of the header, menu at the end.
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&stack));
    let header = adw::HeaderBar::new();
    let toggle = gtk::ToggleButton::builder().icon_name("sidebar-show-symbolic").tooltip_text("Show sidebar").visible(false).build();
    header.set_show_start_title_buttons(false);
    header.pack_start(&toggle);
    // A plain entry with a search icon: SearchEntry gained a placeholder only in GTK 4.10.
    let search = gtk::Entry::builder()
        .placeholder_text("Search this page")
        .primary_icon_name("system-search-symbolic")
        .css_classes(["vt-search"])
        .hexpand(true)
        .build();
    header.set_title_widget(Some(&adw::Clamp::builder().maximum_size(420).tightening_threshold(260).hexpand(true).child(&search).build()));
    let menu = gtk::gio::Menu::new();
    let appearance = gtk::gio::Menu::new();
    appearance.append(Some("Match system"), Some("win.theme::system"));
    appearance.append(Some("Light"), Some("win.theme::light"));
    appearance.append(Some("Dark"), Some("win.theme::dark"));
    menu.append_section(Some("Appearance"), &appearance);
    menu.append(Some("Refresh now"), Some("win.refresh"));
    menu.append(Some("Keyboard shortcuts"), Some("win.shortcuts"));
    menu.append(Some("About Vantage"), Some("win.about"));
    menu.append(Some("Quit"), Some("app.quit"));
    header.pack_end(&gtk::MenuButton::builder().icon_name("open-menu-symbolic").tooltip_text("Menu").menu_model(&menu).primary(true).build());
    let content_view = compat::column(&header, &toasts, None);

    // Sidebar beside the content. On a narrow window it folds away and slides over the page.
    let split = adw::Flap::builder()
        .flap(&side_view)
        .content(&content_view)
        .separator(&gtk::Separator::new(gtk::Orientation::Vertical))
        .fold_policy(adw::FlapFoldPolicy::Never)
        .locked(true)
        .swipe_to_open(false)
        .build();
    split.set_vexpand(true);
    // The sidebar is the source of truth; the button only mirrors it.
    split.bind_property("reveal-flap", &toggle, "active").bidirectional().sync_create().build();

    // The layout follows the window width. This zero-height strip spans the window and reports
    // its width whenever it changes. (libadwaita gained breakpoints only in 1.4.)
    let probe = gtk::DrawingArea::builder().content_height(0).hexpand(true).build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&probe);
    root.append(&split);

    let (w, h) = opts.and_then(|o| o.size).unwrap_or((1180, 760));
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Vantage")
        .icon_name(APP_ID)
        .default_width(w)
        .default_height(h)
        .width_request(620)
        .height_request(480)
        .content(&root)
        .build();

    let active = Arc::new(AtomicBool::new(true));
    let bgs = bg::start(active.clone());
    let ctx = Rc::new(Ctx {
        window: window.clone(),
        toasts,
        poke: RefCell::new(None),
        errors: Arc::new(Mutex::new(Vec::new())),
    });

    let shared: Shared = Rc::new(RefCell::new(App {
        col: Collector::new(),
        sys_sampler: sys::Sampler::default(),
        sys,
        snap: None,
        bg: bgs,
        history,
        ctx: ctx.clone(),
        filter: String::new(),
        show_sys: sys_switch.is_active(),
        only_running: false,
        page: "overview",
        mode: Mode::Normal,
        t_over,
        t_proj,
        t_cont,
        t_ports,
        t_svc,
        t_susp,
        w: W {
            cpu,
            mem,
            things,
            ports,
            mini,
            cpu_detail,
            mem_legend,
            res,
            dash,
            dash_items,
            page_kpis,
            sparks,
            top_mode: top_mode.clone(),
            top_title,
            cards_grid,
            cards,
            top,
            contents,
            banner: banner.clone(),
            banner_label,
            status,
            sidebar: sidebar.clone(),
            os,
            badges,
            meters,
            stack: stack.clone(),
            split: split.clone(),
            toggle: toggle.clone(),
            side_view: side_view.clone(),
            header: header.clone(),
            redraw_history,
        },
    }));
    {
        let s = shared.clone();
        *ctx.poke.borrow_mut() = Some(Rc::new(move || refresh(&s)));
    }

    // Keep the palette and the light/dark class in step with the chosen theme.
    {
        let sync = {
            let (palette, win) = (palette.clone(), window.clone());
            move |sm: &adw::StyleManager| {
                compat::load_css(&palette, if sm.is_dark() { DARK } else { LIGHT });
                if sm.is_dark() {
                    win.remove_css_class("vt-light");
                } else {
                    win.add_css_class("vt-light");
                }
                win.queue_draw();
            }
        };
        sync(&style);
        style.connect_dark_notify(sync);
        let theme = gtk::gio::SimpleAction::new_stateful("theme", Some(glib::VariantTy::STRING), &pref.to_variant());
        theme.connect_activate(|a, v| {
            if let Some(t) = v.and_then(|v| v.str().map(String::from)) {
                a.set_state(&t.to_variant());
                let f = theme_file();
                if let Some(dir) = f.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(f, &t);
                adw::StyleManager::default().set_color_scheme(scheme(&t));
            }
        });
        window.add_action(&theme);
    }

    // Actions and keyboard shortcuts.
    let add = |name: &str, f: Box<dyn Fn()>| {
        let a = gtk::gio::SimpleAction::new(name, None);
        a.connect_activate(move |_, _| f());
        window.add_action(&a);
    };
    {
        let s = shared.clone();
        add("refresh", Box::new(move || refresh(&s)));
        let e = search.clone();
        add("search", Box::new(move || {
            e.grab_focus();
        }));
        let (s, win) = (shared.clone(), window.clone());
        add("about", Box::new(move || about(&s, &win)));
        let win = window.clone();
        add("shortcuts", Box::new(move || shortcuts(&win)));
        for (i, page) in PAGES.iter().enumerate() {
            let s = shared.clone();
            let name = page.2;
            add(&format!("page{}", i + 1), Box::new(move || select_page(&s, name)));
            app.set_accels_for_action(&format!("win.page{}", i + 1), &[&format!("<Ctrl>{}", i + 1)]);
        }
        let quit = gtk::gio::SimpleAction::new("quit", None);
        let a2 = app.clone();
        quit.connect_activate(move |_, _| a2.quit());
        app.add_action(&quit);
        app.set_accels_for_action("app.quit", &["<Ctrl>q"]);
        app.set_accels_for_action("win.refresh", &["<Ctrl>r", "F5"]);
        app.set_accels_for_action("win.search", &["<Ctrl>f"]);
        app.set_accels_for_action("win.shortcuts", &["<Ctrl>question"]);
    }

    // Width thresholds for the four layouts.
    {
        let s = shared.clone();
        let mode_for = |width: i32| {
            if width <= 1060 {
                Mode::Narrow
            } else if width >= 1700 {
                Mode::XWide
            } else if width >= 1280 {
                Mode::Wide
            } else {
                Mode::Normal
            }
        };
        // Start in the layout for the size the window will open at, so a small window can
        // actually open small instead of being held open by the wider layout's minimum.
        let last = Cell::new(mode_for(w));
        set_mode(&shared, last.get());
        probe.connect_resize(move |_, width, _| {
            let mode = mode_for(width);
            if mode != last.get() {
                last.set(mode);
                set_mode_later(&s, mode);
            }
        });
    }

    {
        let s = shared.clone();
        // A page changes only when a row is clicked (or Enter is pressed on it).
        sidebar.connect_row_activated(move |list, r| {
            if let Some((_, _, name)) = PAGES.get(r.index() as usize) {
                go(&s, name);
                // Move the highlight together with the page.
                list.select_row(Some(r));
            }
        });
    }
    {
        // The highlight always follows the open page. GTK moves the selection by itself when
        // keyboard focus shifts (for example when the window is resized and the sidebar is
        // re-laid out); that must never switch pages, so any such drift is put back.
        let s = shared.clone();
        sidebar.connect_row_selected(move |list, row| {
            let Ok(a) = s.try_borrow() else { return };
            let Some(want) = PAGES.iter().position(|p| p.2 == a.page) else { return };
            drop(a);
            if row.map(|r| r.index()) != Some(want as i32) {
                list.select_row(list.row_at_index(want as i32).as_ref());
            }
        });
    }
    {
        let s = shared.clone();
        sys_switch.connect_active_notify(move |sw| {
            s.borrow_mut().show_sys = sw.is_active();
            render(&s);
        });
    }
    {
        let s = shared.clone();
        search.connect_changed(move |e| {
            s.borrow_mut().filter = e.text().to_string();
            render(&s);
        });
    }
    {
        let s = shared.clone();
        banner_btn.connect_clicked(move |_| select_page(&s, "suspects"));
    }
    if let Some(t) = run_toggles.first() {
        let s = shared.clone();
        t.connect_toggled(move |b| {
            s.borrow_mut().only_running = b.is_active();
            render(&s);
        });
    }
    {
        // Sorting a column or folding a group redraws the page.
        let s = shared.clone();
        let redraw: Rc<dyn Fn()> = Rc::new(move || render(&s));
        let a = shared.borrow();
        for t in [&a.t_over, &a.t_proj, &a.t_cont, &a.t_ports, &a.t_svc, &a.t_susp] {
            t.on_change(redraw.clone());
        }
    }
    {
        let (s, m) = (shared.clone(), top_mode.clone());
        top_cpu_btn.connect_toggled(move |b| {
            m.set(if b.is_active() { 1 } else { 0 });
            render(&s);
        });
    }

    sidebar.select_row(sidebar.row_at_index(0).as_ref());
    refresh(&shared);

    // Refresh only while the window is visible. Nothing runs when it is hidden.
    let weak = window.downgrade();
    let s = shared.clone();
    glib::timeout_add_seconds_local(REFRESH_SECS, move || {
        let Some(win) = weak.upgrade() else { return glib::ControlFlow::Break };
        let visible = win.is_visible();
        active.store(visible, Ordering::Relaxed);
        if visible {
            refresh(&s);
        }
        glib::ControlFlow::Continue
    });

    window.present();
    // Keep keyboard focus off the search box until the user asks for it (Ctrl+F).
    gtk::prelude::GtkWindowExt::set_focus(&window, gtk::Widget::NONE);

    if let Some(p) = opts.and_then(|o| o.page.clone()) {
        select_page(&shared, &p);
    }
    if std::env::var_os("VANTAGE_NAVTEST").is_some() {
        // Self-test: move the sidebar selection without a click, as a focus change would,
        // and report whether the page stayed put.
        let (s, list) = (shared.clone(), sidebar.clone());
        glib::timeout_add_seconds_local_once(2, move || {
            let before = s.borrow().page;
            list.select_row(list.row_at_index(3).as_ref());
            list.child_focus(gtk::DirectionType::TabForward);
            list.child_focus(gtk::DirectionType::Down);
            let report = |tag: &str, s: &Shared, l: &gtk::ListBox| {
                let a = s.borrow();
                eprintln!(
                    "navtest {tag}: page={} visible={:?} highlighted_row={:?}",
                    a.page,
                    a.w.stack.visible_child_name().map(|n| n.to_string()),
                    l.selected_row().map(|r| r.index())
                );
            };
            eprintln!("navtest start: page={before}");
            report("after focus drift", &s, &list);
            // Then two real clicks in a row, in the order GTK sends them: select, then activate.
            for i in [3, 4] {
                if let Some(row) = list.row_at_index(i) {
                    list.select_row(Some(&row));
                    list.emit_by_name::<()>("row-activated", &[&row]);
                    report(&format!("after click on row {i}"), &s, &list);
                }
            }
        });
    }
    if let Some(path) = opts.and_then(|o| o.shot.clone()) {
        // The window may not have drawn its first frame yet, so retry a few times.
        let win = window.clone();
        let tries = std::cell::Cell::new(0u32);
        glib::timeout_add_seconds_local(4, move || {
            tries.set(tries.get() + 1);
            if capture(&win, &path) || tries.get() >= 8 {
                if let Some(a) = win.application() {
                    a.quit();
                }
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }
}

/// Breakpoints fire while the window is being laid out, so the change is applied just after.
fn set_mode_later(shared: &Shared, mode: Mode) {
    let s = shared.clone();
    glib::idle_add_local_once(move || set_mode(&s, mode));
}

fn set_mode(shared: &Shared, mode: Mode) {
    {
        let mut a = shared.borrow_mut();
        if a.mode == mode {
            return;
        }
        a.mode = mode;
        let layout = match mode {
            Mode::Narrow => Layout { scale: 1.0, level: 0 },
            Mode::Normal => Layout { scale: 1.0, level: 1 },
            Mode::Wide | Mode::XWide => Layout { scale: 1.1, level: 2 },
        };
        let app = &mut *a;
        for t in [&mut app.t_over, &mut app.t_proj, &mut app.t_cont, &mut app.t_ports, &mut app.t_svc, &mut app.t_susp] {
            t.set_layout(layout);
        }
        place_cards(&app.w.cards_grid, &app.w.cards, mode == Mode::Narrow);
        // The side column of panels needs a very wide window; otherwise they sit under the chart.
        let dash_level = match mode {
            Mode::Narrow => 0,
            Mode::XWide => 2,
            _ => 1,
        };
        place_dash(&app.w.dash, &app.w.dash_items, dash_level);
        for k in &app.w.page_kpis {
            place_cards(&k.grid, &k.cards, mode == Mode::Narrow);
        }
        if matches!(mode, Mode::Wide | Mode::XWide) {
            app.ctx.window.add_css_class("vt-wide");
        } else {
            app.ctx.window.remove_css_class("vt-wide");
        }
        // Sidebar: fixed beside the page, or folded away behind the toggle on a narrow window.
        let narrow = mode == Mode::Narrow;
        app.w.split.set_fold_policy(if narrow { adw::FlapFoldPolicy::Always } else { adw::FlapFoldPolicy::Never });
        app.w.split.set_reveal_flap(!narrow);
        app.w.toggle.set_visible(narrow);
        app.w.header.set_show_start_title_buttons(narrow);
        app.w.side_view.set_width_request(match mode {
            Mode::Narrow => 250,
            Mode::Normal => 220,
            Mode::Wide => 250,
            Mode::XWide => 300,
        });
        let m = if mode == Mode::Narrow { 16 } else { 28 };
        for c in &app.w.contents {
            c.set_margin_start(m);
            c.set_margin_end(m);
        }
    }
    render(shared);
}

fn about(shared: &Shared, win: &adw::ApplicationWindow) {
    let debug = shared.borrow().snap.as_ref().map_or(String::new(), |s| {
        format!("scan {} ms\nprocesses {}\nresident {}\nproportional {}", s.scan_ms, s.procs.len(), fmt_kb(s.self_rss_kb), fmt_kb(s.self_pss_kb))
    });
    let d = gtk::AboutDialog::builder()
        .program_name("Vantage")
        .logo_icon_name(APP_ID)
        .version(env!("CARGO_PKG_VERSION"))
        .comments("See and control everything running on this computer: projects, dev servers, containers, ports and services.")
        .website("https://github.com/mayank-sarathe/vantage-monitor")
        .license_type(gtk::License::Gpl30)
        .system_information(debug)
        .modal(true)
        .transient_for(win)
        .build();
    d.present();
}

fn shortcuts(win: &adw::ApplicationWindow) {
    let body = "Ctrl+1 … Ctrl+7    Switch page\nCtrl+F    Search this page\nCtrl+R or F5    Refresh now\nCtrl+Q    Quit";
    compat::ask(win, "Keyboard shortcuts", body, &[("ok", "Close", Tone::Plain)], |_| {});
}

fn select_page(shared: &Shared, name: &str) {
    let sidebar = shared.borrow().w.sidebar.clone();
    if let Some(i) = PAGES.iter().position(|p| p.2 == name) {
        go(shared, PAGES[i].2);
        sidebar.select_row(sidebar.row_at_index(i as i32).as_ref());
    }
}

fn go(shared: &Shared, name: &'static str) {
    let stack = {
        let mut a = shared.borrow_mut();
        a.page = name;
        if a.w.split.is_folded() {
            a.w.split.set_reveal_flap(false);
        }
        a.w.stack.clone()
    };
    stack.set_visible_child_name(name);
    render(shared);
}

fn refresh(shared: &Shared) {
    let snap = shared.borrow_mut().col.snapshot();
    {
        let mut a = shared.borrow_mut();
        let used = snap.mem_total_kb.saturating_sub(snap.mem_avail_kb);
        {
            let mut h = a.history.borrow_mut();
            h.mem_total_kb = snap.mem_total_kb;
            h.push(snap.cpu_total, used);
        }
        let now = a.sys_sampler.sample();
        *a.sys.borrow_mut() = now;
        a.snap = Some(snap);
        a.ctx.flush_errors();
    }
    render(shared);
}

fn render(shared: &Shared) {
    let only_running = shared.borrow().only_running;
    let (snap, bg, ctx, filter, show_sys, page) = {
        let mut a = shared.borrow_mut();
        let bg = a.bg.lock().unwrap().clone();
        (a.snap.take(), bg, a.ctx.clone(), a.filter.to_lowercase(), a.show_sys, a.page)
    };
    let Some(snap) = snap else { return };
    let d = Data { snap: &snap, bg: &bg, ctx: &ctx, filter: &filter, show_sys, only_running };

    let (things, ports, sus) = pages::counts(&d);
    let nav = pages::nav_counts(&d);
    let brk = pages::breakdown(&d);
    let stats = pages::page_stats(&d, page);
    let rows = match page {
        "overview" => Some(pages::overview_rows(&d)),
        "projects" => Some(pages::projects_rows(&d)),
        "containers" => Some(pages::containers_rows(&d)),
        "ports" => Some(pages::ports_rows(&d)),
        "services" => Some(pages::services_rows(&d)),
        "suspects" => Some(pages::suspects_rows(&d)),
        _ => None,
    };

    let mut a = shared.borrow_mut();
    let used = snap.mem_total_kb.saturating_sub(snap.mem_avail_kb) as f64 / 1_048_576.0;
    let total = snap.mem_total_kb as f64 / 1_048_576.0;
    for (b, n) in a.w.badges.iter().zip([nav.0, nav.1, nav.2, nav.3]) {
        b.set_visible(n > 0);
        b.set_text(&n.to_string());
    }
    a.w.cpu.set_text(&format!("{:.0}%", snap.cpu_total));
    a.w.meters[0].0.set_fraction((snap.cpu_total as f64 / 100.0).clamp(0.0, 1.0));
    a.w.meters[0].1.set_text(&format!("{:.0}%", snap.cpu_total));
    a.w.meters[1].0.set_fraction(if total > 0.0 { (used / total).clamp(0.0, 1.0) } else { 0.0 });
    a.w.meters[1].1.set_text(&format!("{used:.1} / {total:.1} GB"));
    a.w.mem.set_markup(&format!("{used:.1} <span size='60%' alpha='60%'>GB</span>"));
    a.w.things.set_text(&things.to_string());
    a.w.ports.set_text(&ports.to_string());
    let sy = a.sys.borrow().clone();
    a.w.mini[0].set_text(&format!("Load {:.2}  ·  {} cores", sy.load1, sy.cores.len()));
    a.w.mini[1].set_text(&format!("of {total:.1} GB  ·  {:.0}% used", if total > 0.0 { used / total * 100.0 } else { 0.0 }));
    a.w.mini[2].set_text(&format!("{} dev servers  ·  {} containers  ·  {} apps", brk[0], brk[1], brk[2]));
    a.w.mini[3].set_text(&if brk[5] > 0 {
        format!("{} yours  ·  {} system  ·  {} open to network", brk[3], brk[4], brk[5])
    } else {
        format!("{} yours  ·  {} system  ·  none open to network", brk[3], brk[4])
    });
    let frac = |used: u64, total: u64| if total > 0 { (used as f64 / total as f64).clamp(0.0, 1.0) } else { 0.0 };
    let pair = |used: u64, total: u64| if total > 0 { format!("{} / {}", fmt_kb(used), fmt_kb(total)) } else { "none".to_string() };
    a.w.res[0].0.set_fraction((snap.cpu_total as f64 / 100.0).clamp(0.0, 1.0));
    a.w.res[0].1.set_text(&format!("{:.0}%", snap.cpu_total));
    a.w.res[1].0.set_fraction(frac(sy.used_kb, sy.total_kb));
    a.w.res[1].1.set_text(&pair(sy.used_kb, sy.total_kb));
    a.w.res[2].0.set_fraction(frac(sy.swap_used_kb, sy.swap_total_kb));
    a.w.res[2].1.set_text(&pair(sy.swap_used_kb, sy.swap_total_kb));
    a.w.res[3].0.set_fraction(frac(sy.disk_used_kb, sy.disk_total_kb));
    a.w.res[3].1.set_text(&pair(sy.disk_used_kb, sy.disk_total_kb));
    a.w.cpu_detail.set_text(&format!("CPU time: {:.0}% apps, {:.0}% system", sy.user, sy.system));
    a.w.mem_legend.set_text(&format!("Memory: {} apps, {} cache, {} free", fmt_kb(sy.used_kb), fmt_kb(sy.cache_kb), fmt_kb(sy.free_kb)));
    a.w.status.set_text(&format!("{} · up {}", a.w.os, fmt_dur(sy.uptime_secs)));
    if page == "overview" {
        for s in &a.w.sparks {
            s.queue_draw();
        }
        let by_cpu = a.w.top_mode.get() == 1;
        a.w.top_title.set_text(if by_cpu { "Top apps by CPU" } else { "Top apps by memory" });
        let mut by: std::collections::HashMap<&str, (u32, u64, f32)> = std::collections::HashMap::new();
        for p in &snap.procs {
            let e = by.entry(p.name.as_str()).or_default();
            e.0 += 1;
            e.1 += p.rss_kb;
            e.2 += p.cpu;
        }
        let mut list: Vec<(&str, u32, f64, String)> = by
            .into_iter()
            .map(|(n, (c, m, cpu))| if by_cpu { (n, c, cpu as f64, format!("{cpu:.1}%")) } else { (n, c, m as f64, fmt_kb(m)) })
            .collect();
        list.sort_by(|x, y| y.2.partial_cmp(&x.2).unwrap_or(std::cmp::Ordering::Equal).then(x.0.cmp(y.0)));
        let max = list.first().map_or(1.0, |x| x.2.max(1.0));
        for (i, (name, val, bar)) in a.w.top.iter().enumerate() {
            match list.get(i) {
                Some((n, c, v, text)) => {
                    name.set_text(&if *c > 1 { format!("{n} ×{c}") } else { n.to_string() });
                    val.set_text(text);
                    bar.set_fraction((*v / max).clamp(0.0, 1.0));
                }
                None => name.set_text(""),
            }
        }
    }
    a.w.banner.set_visible(sus > 0);
    a.w.banner_label.set_text(&format!(
        "{sus} running thing{} may have been left on by mistake. They have been idle for a long time.",
        if sus == 1 { "" } else { "s" }
    ));
    a.w.status.set_tooltip_text(Some(&format!(
        "Scan took {} ms across {} processes.\nVantage itself uses {} ({} counting shared memory fairly).",
        snap.scan_ms,
        snap.procs.len(),
        fmt_kb(snap.self_rss_kb),
        fmt_kb(snap.self_pss_kb)
    )));
    if let Some(k) = a.w.page_kpis.iter().find(|k| k.page == page) {
        for ((value, sub), (v, t)) in k.labels.iter().zip(&stats) {
            value.set_text(v);
            sub.set_text(t);
        }
    }
    if let Some(rows) = rows {
        match page {
            "overview" => a.t_over.set(&rows),
            "projects" => a.t_proj.set(&rows),
            "containers" => a.t_cont.set(&rows),
            "ports" => a.t_ports.set(&rows),
            "services" => a.t_svc.set(&rows),
            _ => a.t_susp.set(&rows),
        }
    } else {
        let f = a.w.redraw_history.clone();
        drop(a);
        f();
        shared.borrow_mut().snap = Some(snap);
        return;
    }
    a.snap = Some(snap);
}

/// Renders the window to a PNG, for checking the layout without a screenshot tool.
fn capture(window: &adw::ApplicationWindow, path: &str) -> bool {
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let (w, h) = (window.width() as f64, window.height() as f64);
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(snapshot.upcast_ref::<gdk::Snapshot>(), w, h);
    let node = snapshot.to_node();
    let renderer = window.native().and_then(|n| n.renderer());
    if let (Some(node), Some(renderer)) = (node, renderer) {
        let texture = renderer.render_texture(&node, None);
        return match texture.save_to_png(path) {
            Ok(()) => {
                eprintln!("screenshot saved: {path}");
                true
            }
            Err(e) => {
                eprintln!("screenshot failed: {e}");
                false
            }
        };
    }
    window.queue_draw();
    false
}
