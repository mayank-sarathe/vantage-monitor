//! One table widget used by every page, so all pages share the same columns, spacing and
//! buttons. Each group is a rounded card. Column widths are fixed (only the first column
//! stretches), so columns line up across cards and nothing shifts when rows change.

use adw::prelude::*;
use gtk::pango;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub const ACTIONS_W: i32 = 150;
/// Picks a row's leading icon and its colour class from the row's column values.
pub type IconFn = fn(&[String]) -> &'static str;
const CHIP: i32 = 32;
const GAP: i32 = 16;

#[derive(Clone, Copy, PartialEq)]
pub enum BtnKind {
    Normal,
    Danger,
    Suggested,
}

/// A row action. With `icon` set it goes into the row's "more" menu instead of being a button.
pub struct Btn {
    pub label: String,
    pub kind: BtnKind,
    pub icon: Option<&'static str>,
    /// What the button would act on (for Stop: the process ids). It is part of the row's
    /// signature, so the button is rebuilt when its targets change and never acts on old ones.
    pub tag: String,
    pub cb: Rc<dyn Fn()>,
}

pub enum Row {
    Group { key: String, title: String, icon: &'static str, summary: String, buttons: Vec<Btn> },
    Item {
        key: String,
        name: String,
        sub: Option<String>,
        cols: Vec<String>,
        badge: Option<(String, &'static str)>,
        tip: String,
        buttons: Vec<Btn>,
    },
    Note(String),
    /// A centred message for a page with nothing to show.
    Empty { icon: &'static str, title: String, body: String },
}

/// When a column is shown. Wider windows show more data instead of more empty space.
#[derive(Clone, Copy, PartialEq)]
pub enum Show {
    Always,
    /// Hidden when the window is narrow.
    NotNarrow,
    /// Only shown when the window is wide.
    WideOnly,
}

pub struct Col {
    pub title: &'static str,
    pub width: i32,
    pub numeric: bool,
    pub show: Show,
    /// Show a small usage bar beside the value when the window is wide.
    pub meter: bool,
}

/// How the table adapts to the window: `level` 0 narrow, 1 normal, 2 wide.
#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    pub scale: f32,
    pub level: u8,
    /// Phone width: no column headings; each row's values sit on a line under its name.
    pub compact: bool,
}

struct Live {
    /// Phone layout only: the one line of values, and the columns it is made from.
    line: Option<(gtk::Label, Vec<(usize, &'static str)>)>,
    cols: Vec<(usize, bool, gtk::Label, Option<gtk::ProgressBar>)>,
    badge: Option<gtk::Label>,
    summary: Option<gtk::Label>,
}

pub struct Table {
    root: gtk::Box,
    first: &'static str,
    cols: Vec<Col>,
    sig: Vec<String>,
    live: HashMap<String, Live>,
    layout: Layout,
    icon: IconFn,
    /// Sorted column (usize::MAX is the name column) and whether it is descending.
    sort: Rc<Cell<Option<(usize, bool)>>>,
    /// Keys of groups the user has folded.
    collapsed: Rc<RefCell<HashSet<String>>>,
    on_change: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    /// Largest value in each metered column, so bars are relative to the busiest row.
    maxes: HashMap<usize, f64>,
}

const NAME_COL: usize = usize::MAX;

/// Turns a cell's text into a number for sorting and colouring: percent, size in KB,
/// minutes, or a plain number. None for text.
fn value_of(text: &str) -> Option<(f64, char)> {
    let t = text.trim();
    if let Some(p) = t.strip_suffix('%') {
        return p.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v, '%'));
    }
    for (unit, mul) in [(" KB", 1.0), (" MB", 1024.0), (" GB", 1_048_576.0)] {
        if let Some(n) = t.strip_suffix(unit) {
            return n.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v * mul, 'k'));
        }
    }
    if t.contains(" min") || t.contains(" h") || t.contains(" d") {
        let mut mins = 0.0;
        let parts: Vec<&str> = t.split_whitespace().collect();
        for pair in parts.chunks(2) {
            // Every part must be a number and one of our own units; "5 dogs" is a name.
            let [n, u] = pair else { return None };
            let n: f64 = n.parse().ok().filter(|v: &f64| v.is_finite())?;
            mins += n * match *u {
                "d" => 1440.0,
                "h" => 60.0,
                "min" => 1.0,
                _ => return None,
            };
        }
        return Some((mins, 't'));
    }
    t.split(',').next()?.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v, 'n'))
}

/// A row's values as one line of words for the phone layout. Values that are not known are
/// left out, and each figure says what it is because there is no column heading above it.
fn compact_line(cols: &[String], shown: &[(usize, &str)]) -> String {
    let mut parts = Vec::new();
    for (i, title) in shown {
        let v = cols.get(*i).map(String::as_str).unwrap_or("");
        if v.is_empty() || v == "-" {
            continue;
        }
        parts.push(match *title {
            "Port" => format!("port {v}"),
            "CPU" => format!("CPU {v}"),
            "Avg CPU" => format!("average CPU {v}"),
            "Uptime" => format!("up {v}"),
            "Running for" => format!("running {v}"),
            _ => v.to_string(),
        });
    }
    parts.join("  \u{b7}  ")
}

/// A colour class for heavy CPU or memory use, so busy rows stand out.
fn heat(text: &str) -> Option<&'static str> {
    match value_of(text)? {
        (v, '%') if v >= 50.0 => Some("heat-hot"),
        (v, '%') if v >= 15.0 => Some("heat-warm"),
        (v, 'k') if v >= 2.0 * 1_048_576.0 => Some("heat-hot"),
        (v, 'k') if v >= 600.0 * 1024.0 => Some("heat-warm"),
        _ => None,
    }
}

fn cell_classes(numeric: bool, text: &str) -> Vec<&'static str> {
    let mut c = Vec::new();
    if numeric {
        c.push("vt-num");
        if let Some(h) = heat(text) {
            c.push(h);
        }
    }
    c
}

fn cell_text(r: &Row, col: usize) -> &str {
    match r {
        Row::Item { name, cols, .. } => if col == NAME_COL { name } else { cols.get(col).map(String::as_str).unwrap_or("") },
        _ => "",
    }
}

fn btn_sig(b: &[Btn]) -> String {
    b.iter().map(|x| format!("{}/{}{}/{}", x.label, x.kind as u8, if x.icon.is_some() { "m" } else { "" }, x.tag)).collect::<Vec<_>>().join(",")
}

fn row_sig(r: &Row) -> String {
    match r {
        Row::Group { key, title, buttons, .. } => format!("G|{key}|{title}|{}", btn_sig(buttons)),
        Row::Item { key, name, sub, buttons, .. } => {
            format!("I|{key}|{name}|{}|{}", sub.as_deref().unwrap_or(""), btn_sig(buttons))
        }
        Row::Note(t) => format!("N|{t}"),
        Row::Empty { title, body, .. } => format!("E|{title}|{body}"),
    }
}

fn head_label(text: &str, width: i32, numeric: bool) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(if numeric { 1.0 } else { 0.0 }).css_classes(["vt-head"]).build();
    if width > 0 {
        l.set_width_request(width);
    }
    l
}

fn make_btn(b: &Btn) -> gtk::Button {
    let btn = gtk::Button::builder().label(&b.label).valign(gtk::Align::Center).build();
    btn.add_css_class("vt-btn");
    match b.kind {
        BtnKind::Danger => btn.add_css_class("vt-danger"),
        BtnKind::Suggested => btn.add_css_class("vt-go"),
        BtnKind::Normal => {}
    }
    let cb = b.cb.clone();
    btn.connect_clicked(move |_| cb());
    btn
}

/// The "more" button of a row, with its actions in a popover.
fn make_menu(items: &[&Btn]) -> gtk::MenuButton {
    let pop = gtk::Popover::new();
    let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(1).build();
    for b in items {
        let inner = gtk::Box::builder().spacing(10).build();
        inner.append(&gtk::Image::from_icon_name(b.icon.unwrap_or("emblem-system-symbolic")));
        inner.append(&gtk::Label::builder().label(&b.label).xalign(0.0).hexpand(true).build());
        let btn = gtk::Button::builder().child(&inner).css_classes(["flat", "vt-mi"]).build();
        let (cb, weak) = (b.cb.clone(), pop.downgrade());
        btn.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.popdown();
            }
            cb();
        });
        list.append(&btn);
    }
    pop.set_child(Some(&list));
    gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text("More actions")
        .popover(&pop)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular", "vt-more"])
        .build()
}

/// Runs the page's redraw just after the click, once the clicked widget is done with it.
fn notify(cb: &Rc<RefCell<Option<Rc<dyn Fn()>>>>) {
    if let Some(f) = cb.borrow().clone() {
        gtk::glib::idle_add_local_once(move || f());
    }
}

fn new_card() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .overflow(gtk::Overflow::Hidden)
        .build()
}

impl Table {
    pub fn new(first: &'static str, cols: Vec<Col>, icon: IconFn) -> Self {
        let root = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).build();
        Table { root, first, cols, sig: Vec::new(), live: HashMap::new(), layout: Layout { scale: 1.0, level: 1, compact: false }, icon, sort: Rc::default(), collapsed: Rc::default(), on_change: Rc::default(), maxes: HashMap::new() }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Changes column scale and which columns show. Takes effect on the next `set`.
    pub fn set_layout(&mut self, layout: Layout) {
        if layout != self.layout {
            self.layout = layout;
            self.sig.clear();
        }
    }

    /// Visible columns as (index into the row's values, width in px, numeric, title).
    fn visible(&self) -> Vec<(usize, i32, bool, &'static str)> {
        let lv = self.layout.level;
        self.cols
            .iter()
            .enumerate()
            .filter(|(_, c)| match c.show {
                Show::Always => true,
                Show::NotNarrow => lv >= 1,
                Show::WideOnly => lv >= 2,
            })
            .map(|(i, c)| (i, (c.width as f32 * self.layout.scale) as i32 + if c.meter && lv >= 2 { 52 } else { 0 }, c.numeric, c.title))
            .collect()
    }

    /// Called after the user sorts a column or folds a group, so the page can redraw.
    pub fn on_change(&self, f: Rc<dyn Fn()>) {
        *self.on_change.borrow_mut() = Some(f);
    }

    /// Applies the user's sort (within each group) and hides rows of folded groups.
    fn arrange<'a>(&self, rows: &'a [Row]) -> Vec<&'a Row> {
        let sort = self.sort.get();
        let collapsed = self.collapsed.borrow();
        let mut out = Vec::new();
        let mut hidden = false;
        let mut i = 0;
        while i < rows.len() {
            match &rows[i] {
                Row::Item { .. } => {
                    let start = i;
                    while i < rows.len() && matches!(rows[i], Row::Item { .. }) {
                        i += 1;
                    }
                    let mut seg: Vec<&Row> = rows[start..i].iter().collect();
                    if let Some((col, desc)) = sort {
                        seg.sort_by(|a, b| {
                            let (x, y) = (cell_text(a, col), cell_text(b, col));
                            let o = match (value_of(x), value_of(y)) {
                                (Some(p), Some(q)) => p.0.total_cmp(&q.0),
                                (Some(_), None) => std::cmp::Ordering::Greater,
                                (None, Some(_)) => std::cmp::Ordering::Less,
                                (None, None) => x.to_lowercase().cmp(&y.to_lowercase()),
                            };
                            if desc { o.reverse() } else { o }
                        });
                    }
                    if !hidden {
                        out.extend(seg);
                    }
                }
                Row::Group { key, .. } => {
                    hidden = collapsed.contains(key);
                    out.push(&rows[i]);
                    i += 1;
                }
                _ => {
                    hidden = false;
                    out.push(&rows[i]);
                    i += 1;
                }
            }
        }
        out
    }

    /// A column title that sorts when clicked: descending, ascending, then off.
    fn head_button(&self, title: &str, col: usize, width: i32, numeric: bool) -> gtk::Button {
        let arrow = match self.sort.get() {
            Some((c, true)) if c == col => " ↓",
            Some((c, false)) if c == col => " ↑",
            _ => "",
        };
        let l = head_label(&format!("{title}{arrow}"), 0, numeric);
        if !arrow.is_empty() {
            l.add_css_class("vt-sorted");
        }
        let b = gtk::Button::builder().child(&l).tooltip_text("Sort by this column").css_classes(["flat", "vt-hbtn"]).build();
        if width > 0 {
            b.set_width_request(width);
        }
        let (sort, cb) = (self.sort.clone(), self.on_change.clone());
        b.connect_clicked(move |_| {
            sort.set(match sort.get() {
                Some((c, true)) if c == col => Some((col, false)),
                Some((c, false)) if c == col => None,
                _ => Some((col, true)),
            });
            notify(&cb);
        });
        b
    }

    pub fn set(&mut self, rows: &[Row]) {
        self.maxes.clear();
        for r in rows {
            if let Row::Item { cols, .. } = r {
                for (i, _) in self.cols.iter().enumerate().filter(|(_, c)| c.meter) {
                    if let Some((v, _)) = cols.get(i).and_then(|t| value_of(t)) {
                        let e = self.maxes.entry(i).or_insert(0.0);
                        *e = e.max(v);
                    }
                }
            }
        }
        let view = self.arrange(rows);
        let mut sig: Vec<String> = view.iter().map(|r| row_sig(r)).collect();
        sig.push(format!("{:?}|{:?}", self.sort.get(), self.collapsed.borrow().len()));
        if sig != self.sig {
            self.rebuild(&view);
            self.sig = sig;
        }
        self.update(rows);
    }

    fn update(&self, rows: &[Row]) {
        for r in rows {
            match r {
                Row::Group { key, summary, .. } => {
                    if let Some(l) = self.live.get(&format!("G|{key}")).and_then(|l| l.summary.as_ref()) {
                        l.set_text(summary);
                    }
                }
                Row::Item { key, cols, badge, .. } => {
                    if let Some(live) = self.live.get(&format!("I|{key}")) {
                        if let Some((l, shown)) = &live.line {
                            l.set_text(&compact_line(cols, shown));
                        }
                        for (i, numeric, lbl, bar) in &live.cols {
                            let text = cols.get(*i).map(String::as_str).unwrap_or("");
                            lbl.set_text(text);
                            if *numeric {
                                lbl.set_css_classes(&cell_classes(true, text));
                            }
                            if let Some(bar) = bar {
                                let frac = match value_of(text) {
                                    Some((v, '%')) => v / 100.0,
                                    Some((v, _)) => v / self.maxes.get(i).copied().unwrap_or(1.0).max(1.0),
                                    None => 0.0,
                                };
                                bar.set_fraction(frac.clamp(0.0, 1.0));
                                let mut cls = vec!["vt-cellbar"];
                                if let Some(h) = heat(text) {
                                    cls.push(h);
                                }
                                bar.set_css_classes(&cls);
                            }
                        }
                        if let (Some(b), Some((t, cls))) = (&live.badge, badge) {
                            b.set_text(t);
                            b.set_css_classes(&["vt-pill", cls]);
                        }
                    }
                }
                Row::Note(_) | Row::Empty { .. } => {}
            }
        }
    }

    fn rebuild(&mut self, rows: &[&Row]) {
        while let Some(c) = self.root.first_child() {
            self.root.remove(&c);
        }
        self.live.clear();
        let vis = self.visible();
        // Leading icons are dropped on narrow windows to leave room for the name.
        let chips = self.layout.level >= 1;
        let compact = self.layout.compact;

        if !compact && rows.iter().any(|r| matches!(r, Row::Item { .. })) {
            let head = gtk::Box::builder().spacing(GAP).css_classes(["vt-thead"]).build();
            let h0 = self.head_button(self.first, NAME_COL, 0, false);
            h0.set_hexpand(true);
            if chips {
                h0.set_margin_start(CHIP + GAP);
            }
            head.append(&h0);
            for (i, w, numeric, title) in &vis {
                head.append(&self.head_button(title, *i, *w, *numeric));
            }
            head.append(&head_label("", ACTIONS_W, false));
            self.root.append(&head);
        }

        let mut card: Option<gtk::Box> = None;
        for row in rows.iter().copied() {
            match row {
                Row::Note(text) => {
                    card = None;
                    self.root.append(
                        &gtk::Label::builder()
                            .label(text)
                            .xalign(0.0)
                            .wrap(true)
                            .margin_top(12)
                            .margin_bottom(14)
                            .margin_start(16)
                            .margin_end(16)
                            .css_classes(["dim-label"])
                            .build(),
                    );
                }
                Row::Empty { icon, title, body } => {
                    card = None;
                    let b = gtk::Box::builder()
                        .orientation(gtk::Orientation::Vertical)
                        .spacing(8)
                        .halign(gtk::Align::Center)
                        .margin_top(56)
                        .margin_bottom(56)
                        .margin_start(32)
                        .margin_end(32)
                        .build();
                    b.append(&gtk::Image::builder().icon_name(*icon).pixel_size(56).css_classes(["vt-empty-icon"]).build());
                    b.append(&gtk::Label::builder().label(title).css_classes(["title-2"]).margin_top(8).build());
                    b.append(
                        &gtk::Label::builder()
                            .label(body)
                            .wrap(true)
                            .max_width_chars(52)
                            .justify(gtk::Justification::Center)
                            .css_classes(["dim-label"])
                            .build(),
                    );
                    self.root.append(&b);
                }
                Row::Group { key, title, icon, buttons, .. } => {
                    let c = new_card();
                    let head = gtk::Box::builder().spacing(8).css_classes(["vt-gh"]).build();
                    let folded = self.collapsed.borrow().contains(key);
                    let fold = gtk::Button::builder()
                        .icon_name(if folded { "pan-end-symbolic" } else { "pan-down-symbolic" })
                        .tooltip_text(if folded { "Show rows" } else { "Hide rows" })
                        .valign(gtk::Align::Center)
                        .css_classes(["flat", "circular", "vt-fold"])
                        .build();
                    {
                        let (set, key, cb) = (self.collapsed.clone(), key.clone(), self.on_change.clone());
                        fold.connect_clicked(move |_| {
                            {
                                let mut s = set.borrow_mut();
                                if !s.remove(&key) {
                                    s.insert(key.clone());
                                }
                            }
                            notify(&cb);
                        });
                    }
                    head.append(&fold);
                    head.append(&gtk::Image::from_icon_name(icon));
                    let title_l = gtk::Label::builder()
                        .label(title)
                        .xalign(0.0)
                        .hexpand(true)
                        .ellipsize(pango::EllipsizeMode::End)
                        .css_classes(["vt-gtitle"])
                        .build();
                    let summary = gtk::Label::builder().xalign(0.0).css_classes(["dim-label", "vt-num", "caption"]).build();
                    if compact {
                        // The totals go under the title, so the buttons still fit beside it.
                        let both = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).build();
                        summary.set_wrap(true);
                        both.append(&title_l);
                        both.append(&summary);
                        head.append(&both);
                    } else {
                        head.append(&title_l);
                        head.append(&summary);
                    }
                    for b in buttons {
                        head.append(&make_btn(b));
                    }
                    c.append(&head);
                    self.root.append(&c);
                    card = Some(c);
                    self.live.insert(format!("G|{key}"), Live { line: None, cols: vec![], badge: None, summary: Some(summary) });
                }
                Row::Item { key, name, sub, cols, badge, tip, buttons } => {
                    let c = card.get_or_insert_with(|| {
                        let c = new_card();
                        self.root.append(&c);
                        c
                    });
                    let line = gtk::Box::builder().spacing(GAP).css_classes(["vt-row"]).build();

                    let name_l = gtk::Label::builder()
                        .label(name)
                        .xalign(0.0)
                        .ellipsize(pango::EllipsizeMode::End)
                        .css_classes(["vt-name"])
                        .build();
                    let top = gtk::Box::builder().spacing(8).build();
                    top.append(&name_l);
                    let badge_l = badge.as_ref().map(|(t, cls)| {
                        let b = gtk::Label::builder().label(t).valign(gtk::Align::Center).halign(gtk::Align::Start).css_classes(["vt-pill", cls]).build();
                        if !compact {
                            top.append(&b);
                        }
                        b
                    });
                    let namebox = gtk::Box::builder()
                        .orientation(gtk::Orientation::Vertical)
                        .spacing(2)
                        .hexpand(true)
                        .valign(gtk::Align::Center)
                        .build();
                    namebox.append(&top);
                    if let Some(s) = sub {
                        namebox.append(
                            &gtk::Label::builder()
                                .label(s)
                                .xalign(0.0)
                                .ellipsize(pango::EllipsizeMode::Middle)
                                .css_classes(["dim-label", "caption"])
                                .build(),
                        );
                    }
                    if !tip.is_empty() {
                        namebox.set_tooltip_text(Some(tip));
                    }
                    let value_line = compact.then(|| {
                        let shown: Vec<(usize, &'static str)> = vis.iter().map(|(i, _, _, title)| (*i, *title)).collect();
                        let l = gtk::Label::builder()
                            .label(compact_line(cols, &shown))
                            .xalign(0.0)
                            .wrap(true)
                            .css_classes(["caption", "vt-num"])
                            .build();
                        namebox.append(&l);
                        if let Some(b) = &badge_l {
                            namebox.append(b);
                        }
                        (l, shown)
                    });
                    if chips {
                        let icon = (self.icon)(cols);
                        let chip = gtk::Image::builder()
                            .icon_name(icon)
                            .pixel_size(16)
                            .width_request(CHIP)
                            .height_request(CHIP)
                            .valign(gtk::Align::Center)
                            .css_classes(["vt-chip"])
                            .build();
                        line.append(&chip);
                    }
                    line.append(&namebox);

                    let mut labels = Vec::new();
                    for (i, w, numeric, _) in vis.iter().filter(|_| !compact) {
                        let l = gtk::Label::builder()
                            .label(cols.get(*i).map(String::as_str).unwrap_or(""))
                            .xalign(if *numeric { 1.0 } else { 0.0 })
                            .valign(gtk::Align::Center)
                            .ellipsize(pango::EllipsizeMode::End)
                            .css_classes(cell_classes(*numeric, cols.get(*i).map(String::as_str).unwrap_or("")))
                            .build();
                        if self.cols[*i].meter && self.layout.level >= 2 {
                            let bar = gtk::ProgressBar::builder().width_request(40).valign(gtk::Align::Center).css_classes(["vt-cellbar"]).build();
                            let cell = gtk::Box::builder().spacing(10).width_request(*w).build();
                            l.set_hexpand(true);
                            // Keep the cell at its fixed width so columns stay aligned.
                            cell.set_hexpand(false);
                            cell.append(&bar);
                            cell.append(&l);
                            line.append(&cell);
                            labels.push((*i, *numeric, l, Some(bar)));
                        } else {
                            l.set_width_request(*w);
                            line.append(&l);
                            labels.push((*i, *numeric, l, None));
                        }
                    }

                    let actions = gtk::Box::builder().spacing(6).valign(gtk::Align::Center).build();
                    if !compact {
                        actions.set_width_request(ACTIONS_W);
                        actions.append(&gtk::Label::builder().hexpand(true).build());
                    }
                    actions.set_hexpand(false);
                    let menu: Vec<&Btn> = buttons.iter().filter(|b| b.icon.is_some()).collect();
                    if !menu.is_empty() {
                        actions.append(&make_menu(&menu));
                    }
                    for b in buttons.iter().filter(|b| b.icon.is_none()) {
                        actions.append(&make_btn(b));
                    }
                    line.append(&actions);
                    c.append(&line);
                    self.live.insert(format!("I|{key}"), Live { line: value_line, cols: labels, badge: badge_l, summary: None });
                }
            }
        }
    }
}

// Append to src/table.rs. No change to the module is needed for these.
#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &str, name: &str, cols: &[&str]) -> Row {
        Row::Item { key: key.into(), name: name.into(), sub: None, cols: cols.iter().map(|s| s.to_string()).collect(), badge: None, tip: String::new(), buttons: vec![] }
    }

    #[test]
    fn values_percent() {
        assert_eq!(value_of("12%"), Some((12.0, '%')));
        assert_eq!(value_of(" 0.5% "), Some((0.5, '%')));
        assert_eq!(value_of("250%"), Some((250.0, '%')));
        assert_eq!(value_of("%"), None);
        assert_eq!(value_of("abc%"), None);
    }

    #[test]
    fn values_sizes_are_in_kb() {
        assert_eq!(value_of("12 KB"), Some((12.0, 'k')));
        assert_eq!(value_of("300 MB"), Some((307_200.0, 'k')));
        assert_eq!(value_of("1.5 GB"), Some((1_572_864.0, 'k')));
        assert_eq!(value_of("lots MB"), None);
    }

    #[test]
    fn values_durations_are_in_minutes() {
        assert_eq!(value_of("0 min"), Some((0.0, 't')));
        assert_eq!(value_of("59 min"), Some((59.0, 't')));
        assert_eq!(value_of("1 h 5 min"), Some((65.0, 't')));
        assert_eq!(value_of("2 d 3 h"), Some((3060.0, 't')));
    }

    #[test]
    fn values_agree_with_the_formatters() {
        // Sorting only works if every text the formatters produce can be read back.
        use crate::collect::{fmt_dur, fmt_kb};
        let mut last = -1.0;
        for kb in [0u64, 1, 1023, 1024, 500_000, 1_048_575, 1_048_576, 9_000_000, u64::MAX / 2] {
            let (v, unit) = value_of(&fmt_kb(kb)).unwrap_or_else(|| panic!("{} is not readable", fmt_kb(kb)));
            assert_eq!(unit, 'k');
            assert!(v >= last, "{} sorts below a smaller size", fmt_kb(kb));
            last = v;
        }
        let mut last = -1.0;
        for secs in [0u64, 59, 60, 3599, 3600, 86_399, 86_400, 1_000_000, u64::MAX] {
            let (v, unit) = value_of(&fmt_dur(secs)).unwrap_or_else(|| panic!("{} is not readable", fmt_dur(secs)));
            assert_eq!(unit, 't');
            assert!(v >= last, "{} sorts below a shorter time", fmt_dur(secs));
            last = v;
        }
    }

    #[test]
    fn values_plain_numbers_and_text() {
        assert_eq!(value_of("42"), Some((42.0, 'n')));
        assert_eq!(value_of("3000, 3001"), Some((3000.0, 'n')));
        for text in ["", "-", "node", "enabled", "Dev server", "my dog", "api (node)"] {
            assert_eq!(value_of(text), None, "{text:?}");
        }
    }

    #[test]
    fn values_are_always_finite() {
        for text in ["NaN%", "inf%", "-inf%", "NaN", "inf MB"] {
            assert!(value_of(text).map_or(true, |(v, _)| v.is_finite()), "{text:?}");
        }
    }

    #[test]
    fn values_do_not_read_ordinary_names_as_durations() {
        assert_eq!(value_of("5 dogs"), None);
        assert_eq!(value_of("3 days left"), None);
    }

    #[test]
    fn heat_thresholds() {
        assert_eq!(heat("14%"), None);
        assert_eq!(heat("15%"), Some("heat-warm"));
        assert_eq!(heat("49%"), Some("heat-warm"));
        assert_eq!(heat("50%"), Some("heat-hot"));
        assert_eq!(heat("599 MB"), None);
        assert_eq!(heat("600 MB"), Some("heat-warm"));
        assert_eq!(heat("1.9 GB"), Some("heat-warm"));
        assert_eq!(heat("2.0 GB"), Some("heat-hot"));
        // Times, counts and text are never coloured.
        for calm in ["99 min", "5 d 2 h", "8080", "-", "", "enabled"] {
            assert_eq!(heat(calm), None, "{calm:?}");
        }
    }

    #[test]
    fn classes() {
        assert!(cell_classes(false, "99%").is_empty());
        assert_eq!(cell_classes(true, "3%"), ["vt-num"]);
        assert_eq!(cell_classes(true, "99%"), ["vt-num", "heat-hot"]);
    }

    #[test]
    fn cell_texts() {
        let r = item("k", "api", &["Dev server", "3000"]);
        assert_eq!(cell_text(&r, NAME_COL), "api");
        assert_eq!(cell_text(&r, 0), "Dev server");
        assert_eq!(cell_text(&r, 1), "3000");
        assert_eq!(cell_text(&r, 2), "");
        assert_eq!(cell_text(&Row::Note("n".into()), 0), "");
    }

    #[test]
    fn signature_ignores_live_numbers_but_not_structure() {
        // Changing numbers must update cells in place; only a change of shape rebuilds the table.
        assert_eq!(row_sig(&item("k", "api", &["1%", "10 MB"])), row_sig(&item("k", "api", &["99%", "2.0 GB"])));
        assert_ne!(row_sig(&item("k", "api", &[])), row_sig(&item("k2", "api", &[])));
        assert_ne!(row_sig(&item("k", "api", &[])), row_sig(&item("k", "web", &[])));
        assert_ne!(row_sig(&Row::Note("a".into())), row_sig(&Row::Note("b".into())));
        let with = |label: &str, kind, icon| Row::Item {
            key: "k".into(),
            name: "api".into(),
            sub: None,
            cols: vec![],
            badge: None,
            tip: String::new(),
            buttons: vec![Btn { label: label.into(), kind, icon, tag: String::new(), cb: Rc::new(|| {}) }],
        };
        assert_ne!(row_sig(&with("Stop", BtnKind::Danger, None)), row_sig(&item("k", "api", &[])));
        assert_ne!(row_sig(&with("Stop", BtnKind::Danger, None)), row_sig(&with("Run", BtnKind::Danger, None)));
        assert_ne!(row_sig(&with("Stop", BtnKind::Danger, None)), row_sig(&with("Stop", BtnKind::Normal, None)));
        assert_ne!(row_sig(&with("Stop", BtnKind::Danger, None)), row_sig(&with("Stop", BtnKind::Danger, Some("x"))));
    }

    #[test]
    fn phone_line_names_each_value_and_skips_unknown_ones() {
        let cols: Vec<String> = ["Dev server", "5173", "3%", "412 MB", "-"].iter().map(|s| s.to_string()).collect();
        let shown = [(1, "Port"), (2, "CPU"), (3, "Memory"), (4, "Uptime")];
        assert_eq!(compact_line(&cols, &shown), "port 5173  \u{b7}  CPU 3%  \u{b7}  412 MB");
        assert_eq!(compact_line(&[], &shown), "");
    }
}
