//! Turns the collected data into table rows, one function per page.

use crate::actions::{self, Ctx, Target};
use crate::bg::Bg;
use crate::collect::{find_project, fmt_dur, fmt_kb, kind_of, short_path, Snapshot};
use crate::docker::Container;
use crate::projects::{self, Kind, Spec};
use crate::table::{Btn, BtnKind, Row};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::rc::Rc;

/// Running this long with less CPU than the limit makes something a suspect.
pub const SUSPECT_SECS: u64 = 1800;
pub const SUSPECT_CPU: f32 = 1.0;

pub struct Data<'a> {
    pub snap: &'a Snapshot,
    pub bg: &'a Bg,
    pub ctx: &'a Rc<Ctx>,
    /// Lower-case search text.
    pub filter: &'a str,
    pub show_sys: bool,
    /// Projects and Containers: hide everything that is stopped.
    pub only_running: bool,
}

fn pct(v: f32) -> String {
    // Anything that rounds to zero is zero; a tiny negative must not print as "-0%".
    format!("{:.0}%", if v.abs() < 0.5 { 0.0 } else { v })
}

/// CPU use for a process row. Before a second reading exists there is no figure to show.
fn cpu_txt(d: &Data, v: f32) -> String {
    if d.snap.cpu_known { pct(v) } else { "-".into() }
}

fn ports_txt(p: &[u16]) -> String {
    if p.is_empty() {
        "-".into()
    } else {
        p.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")
    }
}

fn hit(filter: &str, fields: &[&str]) -> bool {
    filter.is_empty() || fields.iter().any(|f| f.to_lowercase().contains(filter))
}

fn btn(label: &str, kind: BtnKind, cb: impl Fn() + 'static) -> Btn {
    Btn { label: label.into(), kind, icon: None, tag: String::new(), cb: Rc::new(cb) }
}

/// An entry for a row's "more" menu.
fn mi(label: &str, icon: &'static str, cb: impl Fn() + 'static) -> Btn {
    Btn { label: label.into(), kind: BtnKind::Normal, icon: Some(icon), tag: String::new(), cb: Rc::new(cb) }
}

/// The first port that is likely a web page, skipping databases and mail.
fn web_port(ports: &[u16]) -> Option<u16> {
    ports.iter().copied().find(|p| !matches!(p, 22 | 25 | 1025 | 3306 | 5432 | 6379 | 27017))
}

fn m_open(ctx: &Rc<Ctx>, port: u16) -> Btn {
    let ctx = ctx.clone();
    mi(&format!("Open localhost:{port}"), "web-browser-symbolic", move || actions::open_uri(&ctx, &format!("http://localhost:{port}")))
}

fn m_folder(ctx: &Rc<Ctx>, dir: &Path) -> Btn {
    let (ctx, dir) = (ctx.clone(), dir.to_path_buf());
    mi("Open folder", "folder-open-symbolic", move || actions::open_folder(&ctx, &dir))
}

fn m_copy(ctx: &Rc<Ctx>, label: &str, text: &str) -> Btn {
    let (ctx, text) = (ctx.clone(), text.to_string());
    mi(label, "edit-copy-symbolic", move || actions::copy(&ctx, &text))
}

fn stop_btn(ctx: &Rc<Ctx>, name: &str, targets: Vec<Target>) -> Btn {
    let (ctx, name) = (ctx.clone(), name.to_string());
    let tag: Vec<String> = targets
        .iter()
        .map(|t| match t {
            Target::Pid(p) => p.to_string(),
            Target::Container(id) => id.clone(),
        })
        .collect();
    let mut b = btn("Stop", BtnKind::Danger, move || actions::stop_targets(&ctx, &name, targets.clone()));
    b.tag = tag.join(" ");
    b
}

fn is_suspect(age: u64, avg_cpu: f32) -> bool {
    age >= SUSPECT_SECS && avg_cpu < SUSPECT_CPU
}

fn under(p: &Option<std::path::PathBuf>, dir: &Path) -> bool {
    p.as_ref().map_or(false, |c| c.starts_with(dir))
}

/// The project a container belongs to, from its Compose working folder.
fn container_project(d: &Data, c: &Container) -> Option<String> {
    let wd = c.work_dir.as_ref()?;
    d.bg.projects
        .iter()
        .find(|p| wd.starts_with(&p.root))
        .map(|p| p.name.clone())
        .or_else(|| find_project(wd).map(|x| x.0))
}

fn docker_ports(d: &Data) -> HashSet<u16> {
    d.bg.docker.containers.iter().filter(|c| c.running).flat_map(|c| c.ports.iter().copied()).collect()
}

// ---------------------------------------------------------------- Overview

struct Entry {
    group: String,
    icon: &'static str,
    key: String,
    name: String,
    sub: Option<String>,
    kind: &'static str,
    ports: Vec<u16>,
    cpu: f32,
    mem: u64,
    age: u64,
    suspect: bool,
    target: Option<Target>,
    tip: String,
    dir: Option<std::path::PathBuf>,
    cmd: String,
}

const LOOSE: &str = "Not tied to a project";
const SYSTEM: &str = "System services";

fn overview_entries(d: &Data) -> Vec<Entry> {
    let dports = docker_ports(d);
    let mut v = Vec::new();
    for it in &d.snap.items {
        if it.system && (it.ports.iter().all(|p| dports.contains(p)) || !d.show_sys) {
            continue;
        }
        let (group, icon) = if it.system {
            (SYSTEM.to_string(), "emblem-system-symbolic")
        } else if let Some(p) = &it.project {
            (p.clone(), "folder-symbolic")
        } else {
            (LOOSE.to_string(), "dialog-question-symbolic")
        };
        let mut tip = it.cmd.clone();
        if let Some(c) = &it.cwd {
            tip.push_str(&format!("\nfolder: {}", short_path(c)));
        }
        v.push(Entry {
            group,
            icon,
            key: it.key.clone(),
            name: it.label.clone(),
            sub: it.cwd.as_ref().map(|c| short_path(c)),
            kind: it.kind,
            ports: it.ports.clone(),
            cpu: it.cpu,
            mem: it.rss_kb,
            age: it.age_secs,
            suspect: !it.system && it.kind == "Dev server" && is_suspect(it.age_secs, it.avg_cpu),
            target: it.pid.map(Target::Pid),
            tip: tip.trim().to_string(),
            dir: it.cwd.clone(),
            cmd: it.cmd.clone(),
        });
    }
    for c in d.bg.docker.containers.iter().filter(|c| c.running) {
        let group = container_project(d, c)
            .or_else(|| c.compose.as_ref().map(|n| format!("Docker: {n}")))
            .unwrap_or_else(|| LOOSE.to_string());
        let icon = if group == LOOSE { "dialog-question-symbolic" } else { "folder-symbolic" };
        v.push(Entry {
            group,
            icon,
            key: format!("c:{}", c.id),
            name: c.name.clone(),
            sub: Some(c.image.clone()),
            kind: "Container",
            ports: c.ports.clone(),
            cpu: c.cpu,
            mem: c.mem_kb,
            age: c.age_secs,
            suspect: is_suspect(c.age_secs, c.avg_cpu),
            target: Some(Target::Container(c.id.clone())),
            tip: format!("image: {}", c.image),
            dir: None,
            cmd: String::new(),
        });
    }
    v
}

/// (things running, listening ports, suspects) for the metric cards and the banner.
pub fn counts(d: &Data) -> (usize, usize, usize) {
    let dd = Data { show_sys: false, filter: "", ..*d };
    let e = overview_entries(&dd);
    (e.len(), d.snap.listeners.len(), suspects(d).len())
}

pub fn overview_rows(d: &Data) -> Vec<Row> {
    let mut groups: BTreeMap<String, (&'static str, Vec<Entry>)> = BTreeMap::new();
    for e in overview_entries(d) {
        if !hit(d.filter, &[&e.name, &e.group, &ports_txt(&e.ports), e.kind]) {
            continue;
        }
        groups.entry(e.group.clone()).or_insert((e.icon, Vec::new())).1.push(e);
    }
    let mut list: Vec<(String, &'static str, Vec<Entry>)> = groups.into_iter().map(|(k, (i, v))| (k, i, v)).collect();
    let weight = |t: &str| if t == SYSTEM { 2 } else if t == LOOSE { 1 } else { 0 };
    list.sort_by_key(|(t, _, v)| (weight(t), std::cmp::Reverse(v.iter().map(|e| e.mem).sum::<u64>())));

    let mut rows = Vec::new();
    for (title, icon, items) in list {
        let cpu: f32 = items.iter().map(|e| e.cpu).sum();
        let mem: u64 = items.iter().map(|e| e.mem).sum();
        let targets: Vec<Target> = items.iter().filter_map(|e| e.target.clone()).collect();
        let buttons = if weight(&title) == 0 && !targets.is_empty() {
            vec![stop_btn(d.ctx, &title, targets)]
        } else {
            vec![]
        };
        rows.push(Row::Group {
            key: title.clone(),
            title: title.clone(),
            icon,
            summary: format!("{} · {} CPU · {}", items.len(), cpu_txt(d, cpu), fmt_kb(mem)),
            buttons,
        });
        for e in items {
            let mut buttons = Vec::new();
            if e.kind != "App" {
                if let Some(p) = web_port(&e.ports) {
                    buttons.push(m_open(d.ctx, p));
                }
            }
            if let Some(dir) = &e.dir {
                buttons.push(m_folder(d.ctx, dir));
            }
            if !e.cmd.is_empty() {
                buttons.push(m_copy(d.ctx, "Copy command", &e.cmd));
            }
            if let Some(t) = &e.target {
                buttons.push(stop_btn(d.ctx, &e.name, vec![t.clone()]));
            }
            rows.push(Row::Item {
                key: e.key.clone(),
                name: e.name.clone(),
                sub: e.sub.clone(),
                cols: vec![e.kind.into(), ports_txt(&e.ports), cpu_txt(d, e.cpu), if e.mem == 0 { "-".into() } else { fmt_kb(e.mem) }, if e.target.is_some() { fmt_dur(e.age) } else { "-".into() }],
                badge: e.suspect.then(|| ("idle".to_string(), "pill-idle")),
                tip: e.tip.clone(),
                buttons,
            });
        }
    }
    if rows.is_empty() {
        rows.push(Row::Empty { icon: "emblem-ok-symbolic", title: "Nothing is running".into(), body: "No dev servers, containers or apps with open ports. Open Projects to start something.".into() });
    }
    rows
}

// ---------------------------------------------------------------- Projects

struct SpecView {
    spec: Spec,
    targets: Vec<Target>,
    ports: Vec<u16>,
    cpu: f32,
    mem: u64,
    age: u64,
}

impl SpecView {
    fn running(&self) -> bool {
        !self.targets.is_empty()
    }
}

fn spec_view(d: &Data, spec: &Spec) -> SpecView {
    let mut v = SpecView { spec: spec.clone(), targets: vec![], ports: vec![], cpu: 0.0, mem: 0, age: 0 };
    match spec.kind {
        Kind::Npm(_) => {
            for r in d.snap.procs.iter().filter(|r| under(&r.cwd, &spec.dir) && kind_of(&r.name) == "Dev server") {
                v.targets.push(Target::Pid(r.pid));
                v.cpu += r.cpu;
                v.mem += r.rss_kb;
                v.age = v.age.max(r.age_secs);
            }
            for it in d.snap.items.iter().filter(|i| !i.system && under(&i.cwd, &spec.dir)) {
                v.ports.extend(&it.ports);
            }
        }
        Kind::Compose => {
            for c in d.bg.docker.containers.iter().filter(|c| c.running && c.work_dir.as_ref().map_or(false, |w| w.starts_with(&spec.dir))) {
                v.targets.push(Target::Container(c.id.clone()));
                v.cpu += c.cpu;
                v.mem += c.mem_kb;
                v.age = v.age.max(c.age_secs);
                v.ports.extend(&c.ports);
            }
        }
    }
    v.ports.sort_unstable();
    v.ports.dedup();
    v
}

pub fn projects_rows(d: &Data) -> Vec<Row> {
    struct PV<'a> {
        p: &'a projects::Project,
        specs: Vec<SpecView>,
        extra: Vec<&'a Container>,
    }
    let mut views: Vec<PV> = Vec::new();
    for p in &d.bg.projects {
        if !hit(d.filter, &[&p.name]) && !p.specs.iter().any(|s| hit(d.filter, &[&s.label])) {
            continue;
        }
        let specs: Vec<SpecView> = p.specs.iter().map(|s| spec_view(d, s)).collect();
        let compose_dirs: Vec<&Path> = p.specs.iter().filter(|s| s.kind == Kind::Compose).map(|s| s.dir.as_path()).collect();
        let extra: Vec<&Container> = d
            .bg
            .docker
            .containers
            .iter()
            .filter(|c| {
                c.work_dir.as_ref().map_or(false, |w| w.starts_with(&p.root)) && !compose_dirs.iter().any(|dir| c.work_dir.as_ref().unwrap().starts_with(dir))
            })
            .collect();
        views.push(PV { p, specs, extra });
    }
    let running_of = |v: &PV| v.specs.iter().filter(|s| s.running()).count() + v.extra.iter().filter(|c| c.running).count();
    views.sort_by_key(|v| (running_of(v) == 0, v.p.name.to_lowercase()));

    let mut rows = Vec::new();
    if !d.bg.ready {
        return vec![Row::Note("Looking for your projects…".into())];
    }
    let mut plain: Vec<&projects::Project> = Vec::new();
    if d.only_running && !views.iter().any(|v| running_of(v) > 0) {
        return vec![Row::Empty {
            icon: "media-playback-stop-symbolic",
            title: "No project is running".into(),
            body: "Turn off \"Running only\" to see every project and start one.".into(),
        }];
    }
    for v in &views {
        if d.only_running && running_of(v) == 0 {
            continue;
        }
        if v.specs.is_empty() && v.extra.is_empty() {
            plain.push(v.p);
            continue;
        }
        let run_n = running_of(v);
        let total = v.specs.len() + v.extra.len();
        let mem: u64 = v.specs.iter().map(|s| s.mem).sum::<u64>() + v.extra.iter().filter(|c| c.running).map(|c| c.mem_kb).sum::<u64>();
        let stopped: Vec<Spec> = v.specs.iter().filter(|s| !s.running()).map(|s| s.spec.clone()).collect();

        let mut buttons = Vec::new();
        if run_n > 0 {
            let mut t: Vec<Target> = v.specs.iter().flat_map(|s| s.targets.clone()).collect();
            t.extend(v.extra.iter().filter(|c| c.running).map(|c| Target::Container(c.id.clone())));
            buttons.push(stop_btn(d.ctx, &v.p.name, t));
        }
        if !stopped.is_empty() {
            let (ctx, name) = (d.ctx.clone(), v.p.name.clone());
            let label = if run_n == 0 { "Run" } else { "Run rest" };
            buttons.push(btn(label, BtnKind::Suggested, move || actions::run_specs(&ctx, &name, stopped.clone())));
        }
        rows.push(Row::Group {
            key: v.p.name.clone(),
            title: v.p.name.clone(),
            icon: "folder-symbolic",
            summary: if run_n > 0 { format!("Running · {run_n} of {total} · {}", fmt_kb(mem)) } else { "Stopped".into() },
            buttons,
        });
        for s in &v.specs {
            let kind = if s.spec.kind == Kind::Compose { "Compose" } else { "Dev server" };
            let running = s.running();
            let buttons = if running {
                vec![stop_btn(d.ctx, &s.spec.label, s.targets.clone())]
            } else {
                let (ctx, name, spec) = (d.ctx.clone(), v.p.name.clone(), s.spec.clone());
                vec![btn("Run", BtnKind::Suggested, move || actions::run_specs(&ctx, &name, vec![spec.clone()]))]
            };
            let mut menu = Vec::new();
            if running {
                if let Some(p) = web_port(&s.ports) {
                    menu.push(m_open(d.ctx, p));
                }
            }
            menu.push(m_folder(d.ctx, &s.spec.dir));
            {
                let (ctx, title, path) = (d.ctx.clone(), format!("{} · {}", v.p.name, s.spec.label), projects::log_path(&v.p.name, &s.spec));
                menu.push(mi("Show log", "text-x-generic-symbolic", move || actions::show_log(&ctx, &title, path.clone())));
            }
            menu.push(m_copy(d.ctx, "Copy command", &format!("cd {} && {}", projects::sh_quote(&s.spec.dir.to_string_lossy()), projects::command_line(&s.spec))));
            menu.extend(buttons);
            let buttons = menu;
            rows.push(Row::Item {
                key: format!("{}|{}|{kind}", v.p.name, s.spec.label),
                name: s.spec.label.clone(),
                sub: Some(projects::command_line(&s.spec)),
                cols: vec![kind.into(), ports_txt(&s.ports), if running { cpu_txt(d, s.cpu) } else { "-".into() }, if running { fmt_kb(s.mem) } else { "-".into() }, if running { fmt_dur(s.age) } else { "-".into() }],
                badge: Some(if running { ("Running".into(), "pill-ok") } else { ("Stopped".into(), "pill-off") }),
                tip: short_path(&s.spec.dir),
                buttons,
            });
        }
        for c in &v.extra {
            rows.push(container_row(d, c, &v.p.name));
        }
    }
    if !plain.is_empty() {
        rows.push(Row::Group {
            key: "_plain".into(),
            title: "Nothing to run".into(),
            icon: "folder-symbolic",
            summary: format!("{} folders", plain.len()),
            buttons: vec![],
        });
        for p in plain {
            rows.push(Row::Item {
                key: format!("_plain|{}", p.name),
                name: p.name.clone(),
                sub: Some(short_path(&p.root)),
                cols: vec![],
                badge: None,
                tip: String::new(),
                buttons: vec![m_folder(d.ctx, &p.root)],
            });
        }
    }
    if views.is_empty() {
        rows.push(Row::Empty {
            icon: "folder-symbolic",
            title: "No projects found".into(),
            body: format!("Vantage Monitor looks in {}.", short_path(&projects::projects_root())),
        });
    }
    rows
}

fn container_row(d: &Data, c: &Container, scope: &str) -> Row {
    let buttons = if c.running {
        vec![stop_btn(d.ctx, &c.name, vec![Target::Container(c.id.clone())])]
    } else {
        let (ctx, id, name) = (d.ctx.clone(), c.id.clone(), c.name.clone());
        vec![btn("Start", BtnKind::Suggested, move || actions::start_container(&ctx, &id, &name))]
    };
    let mut menu = Vec::new();
    if c.running {
        if let Some(p) = web_port(&c.ports) {
            menu.push(m_open(d.ctx, p));
        }
    }
    if c.running {
        let (ctx, id, name) = (d.ctx.clone(), c.id.clone(), c.name.clone());
        menu.push(mi("Restart", "view-refresh-symbolic", move || actions::restart_container(&ctx, &id, &name)));
    }
    menu.push(m_copy(d.ctx, "Copy name", &c.name));
    menu.extend(buttons);
    let buttons = menu;
    Row::Item {
        key: format!("{scope}|c:{}", c.id),
        name: c.name.clone(),
        sub: Some(c.image.clone()),
        cols: vec![
            "Container".into(),
            ports_txt(&c.ports),
            if c.running { pct(c.cpu) } else { "-".into() },
            if c.running { fmt_kb(c.mem_kb) } else { "-".into() },
            if c.running { fmt_dur(c.age_secs) } else { "-".into() },
        ],
        badge: Some(if c.running { ("Running".into(), "pill-ok") } else { ("Stopped".into(), "pill-off") }),
        tip: format!("image: {}", c.image),
        buttons,
    }
}

// -------------------------------------------------------------- Containers

pub fn containers_rows(d: &Data) -> Vec<Row> {
    if let Some(e) = &d.bg.docker.error {
        return vec![Row::Empty { icon: "dialog-warning-symbolic", title: "Docker isn't available".into(), body: e.clone() }];
    }
    if !d.bg.ready {
        return vec![Row::Note("Asking Docker…".into())];
    }
    let mut groups: BTreeMap<String, Vec<&Container>> = BTreeMap::new();
    for c in &d.bg.docker.containers {
        if !hit(d.filter, &[&c.name, &c.image, c.compose.as_deref().unwrap_or("")]) || (d.only_running && !c.running) {
            continue;
        }
        let g = container_project(d, c).or_else(|| c.compose.clone()).unwrap_or_else(|| "Standalone containers".into());
        groups.entry(g).or_default().push(c);
    }
    let mut rows = Vec::new();
    for (title, list) in groups {
        let run = list.iter().filter(|c| c.running).count();
        let mem: u64 = list.iter().filter(|c| c.running).map(|c| c.mem_kb).sum();
        let targets: Vec<Target> = list.iter().filter(|c| c.running).map(|c| Target::Container(c.id.clone())).collect();
        let buttons = if targets.is_empty() { vec![] } else { vec![stop_btn(d.ctx, &title, targets)] };
        rows.push(Row::Group {
            key: title.clone(),
            title,
            icon: "package-x-generic-symbolic",
            summary: if run == 0 { format!("{} stopped", list.len()) } else { format!("{run} of {} running · {}", list.len(), fmt_kb(mem)) },
            buttons,
        });
        for c in list {
            rows.push(container_row(d, c, "page"));
        }
    }
    if rows.is_empty() {
        rows.push(if d.only_running {
            Row::Empty { icon: "media-playback-stop-symbolic", title: "No container is running".into(), body: "Turn off \"Running only\" to see stopped containers.".into() }
        } else {
            Row::Empty { icon: "package-x-generic-symbolic", title: "No containers".into(), body: "Docker is running, but no containers exist yet.".into() }
        });
    }
    rows
}

// ------------------------------------------------------------------- Ports

pub fn ports_rows(d: &Data) -> Vec<Row> {
    let dock: Vec<&Container> = d.bg.docker.containers.iter().filter(|c| c.running).collect();
    let mut own = Vec::new();
    let mut other = Vec::new();
    for l in &d.snap.listeners {
        let docker_name = dock.iter().find(|c| c.ports.contains(&l.port)).map(|c| (c.name.clone(), c.image.clone()));
        let (name, sub) = match (&l.pid, &docker_name) {
            (None, Some((n, img))) => (format!("{n} (Docker)"), Some(img.clone())),
            _ => (l.name.clone(), l.cwd.as_ref().map(|c| short_path(c)).or_else(|| (!l.cmd.is_empty()).then(|| l.cmd.clone()))),
        };
        let project = l.project.clone().unwrap_or_else(|| "-".into());
        if !hit(d.filter, &[&name, &project, &l.port.to_string(), &l.bind]) {
            continue;
        }
        let row = Row::Item {
            key: format!("{}:{:?}", l.port, l.pid),
            name: name.clone(),
            sub,
            cols: vec![l.port.to_string(), l.bind.clone(), project, l.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into())],
            badge: Some(if is_local(&l.bind) { ("Local only".into(), "pill-off") } else { ("Open to network".into(), "pill-idle") }),
            tip: l.cmd.clone(),
            buttons: {
                let mut b = vec![m_open(d.ctx, l.port), m_copy(d.ctx, "Copy address", &format!("{}:{}", l.bind, l.port))];
                if let Some(p) = l.pid {
                    b.push(stop_btn(d.ctx, &name, vec![Target::Pid(p)]));
                }
                b
            },
        };
        if l.pid.is_some() { own.push(row) } else { other.push(row) }
    }
    let mut rows = Vec::new();
    for (key, title, icon, list) in [("own", "Your processes", "utilities-terminal-symbolic", own), ("sys", "System and Docker", "emblem-system-symbolic", other)] {
        if list.is_empty() {
            continue;
        }
        rows.push(Row::Group { key: key.into(), title: title.into(), icon, summary: format!("{} ports", list.len()), buttons: vec![] });
        rows.extend(list);
    }
    if rows.is_empty() {
        rows.push(Row::Empty { icon: "network-wired-symbolic", title: "No open ports".into(), body: "Nothing is listening on a TCP port.".into() });
    }
    rows
}

// ---------------------------------------------------------------- Services

pub fn services_rows(d: &Data) -> Vec<Row> {
    if !d.bg.ready {
        return vec![Row::Note("Reading services…".into())];
    }
    let mut rows = Vec::new();
    let list: Vec<_> = d.bg.services.iter().filter(|s| hit(d.filter, &[&s.unit, &s.desc])).collect();
    if list.is_empty() {
        return vec![Row::Empty {
            icon: "emblem-system-symbolic",
            title: if d.filter.is_empty() { "No services found".into() } else { "No service matches your search".into() },
            body: if d.filter.is_empty() {
                "Vantage Monitor lists services managed by systemd. None are running here, or this system does not use systemd.".into()
            } else {
                "Try a shorter search.".into()
            },
        }];
    }
    let mem: u64 = list.iter().map(|s| s.mem_kb).sum();
    rows.push(Row::Group {
        key: "svc".into(),
        title: "Running services".into(),
        icon: "emblem-system-symbolic",
        summary: format!("{} · {}", list.len(), fmt_kb(mem)),
        buttons: vec![],
    });
    for s in list {
        let name = s.unit.trim_end_matches(".service").to_string();
        let boot = match s.boot.as_str() {
            "enabled" => "At boot",
            "static" => "Dependency",
            "disabled" => "Manual",
            "" => "-",
            "indirect" | "alias" => "Indirect",
            _ => "On demand",
        };
        let (ctx, unit) = (d.ctx.clone(), s.unit.clone());
        rows.push(Row::Item {
            key: s.unit.clone(),
            name,
            sub: (!s.desc.is_empty()).then(|| s.desc.clone()),
            cols: vec![boot.into(), pct(s.cpu), fmt_kb(s.mem_kb), s.tasks.to_string()],
            badge: None,
            tip: s.unit.clone(),
            buttons: vec![m_copy(d.ctx, "Copy unit name", &s.unit), btn("Stop…", BtnKind::Danger, move || actions::service_dialog(&ctx, &unit))],
        });
    }
    rows
}

// ---------------------------------------------------------------- Suspects

pub struct Suspect {
    pub key: String,
    pub name: String,
    pub sub: Option<String>,
    pub age: u64,
    pub avg: f32,
    pub mem: u64,
    pub target: Target,
}

pub fn suspects(d: &Data) -> Vec<Suspect> {
    let dd = Data { show_sys: false, filter: "", ..*d };
    let mut v: Vec<Suspect> = Vec::new();
    for it in d.snap.items.iter().filter(|i| !i.system && i.kind == "Dev server" && is_suspect(i.age_secs, i.avg_cpu)) {
        if let Some(pid) = it.pid {
            v.push(Suspect {
                key: it.key.clone(),
                name: it.label.clone(),
                sub: Some(match &it.project {
                    Some(p) => format!("{p} · {}", it.cwd.as_ref().map(|c| short_path(c)).unwrap_or_default()),
                    None => it.cwd.as_ref().map(|c| short_path(c)).unwrap_or_default(),
                }),
                age: it.age_secs,
                avg: it.avg_cpu,
                mem: it.rss_kb,
                target: Target::Pid(pid),
            });
        }
    }
    for c in d.bg.docker.containers.iter().filter(|c| c.running && is_suspect(c.age_secs, c.avg_cpu)) {
        v.push(Suspect {
            key: format!("c:{}", c.id),
            name: c.name.clone(),
            sub: Some(match container_project(&dd, c) {
                Some(p) => format!("{p} · container · {}", c.image),
                None => format!("container · {}", c.image),
            }),
            age: c.age_secs,
            avg: c.avg_cpu,
            mem: c.mem_kb,
            target: Target::Container(c.id.clone()),
        });
    }
    v.sort_by_key(|s| std::cmp::Reverse(s.mem));
    v
}

pub fn suspects_rows(d: &Data) -> Vec<Row> {
    let mut rows = Vec::new();
    let list: Vec<Suspect> = suspects(d).into_iter().filter(|s| hit(d.filter, &[&s.name, s.sub.as_deref().unwrap_or("")])).collect();
    if list.is_empty() {
        rows.push(Row::Empty {
            icon: "emblem-ok-symbolic",
            title: "No suspects".into(),
            body: format!(
                "Dev servers and containers show up here after running {} or more at under {SUSPECT_CPU:.0}% average CPU. Vantage Monitor never stops anything without asking.",
                fmt_dur(SUSPECT_SECS)
            ),
        });
        return rows;
    }
    let mem: u64 = list.iter().map(|s| s.mem).sum();
    rows.push(Row::Group {
        key: "sus".into(),
        title: "Possibly forgotten".into(),
        icon: "dialog-warning-symbolic",
        summary: format!("{} · {}", list.len(), fmt_kb(mem)),
        buttons: vec![],
    });
    for s in list {
        rows.push(Row::Item {
            key: s.key.clone(),
            name: s.name.clone(),
            sub: s.sub.clone(),
            cols: vec![fmt_dur(s.age), format!("{:.1}%", s.avg), fmt_kb(s.mem)],
            badge: None,
            tip: String::new(),
            buttons: vec![stop_btn(d.ctx, &s.name, vec![s.target.clone()])],
        });
    }
    rows
}

/// Counts for the sidebar badges: (projects running, containers running, open ports, suspects).
pub fn nav_counts(d: &Data) -> (usize, usize, usize, usize) {
    let projects = d.bg.projects.iter().filter(|p| p.specs.iter().any(|s| spec_view(d, s).running())).count();
    let boxes = d.bg.docker.containers.iter().filter(|c| c.running).count();
    (projects, boxes, d.snap.listeners.len(), suspects(d).len())
}

/// Numbers for the small overview cards:
/// [dev servers, containers, apps, your ports, system ports, ports open to the network].
pub fn breakdown(d: &Data) -> [usize; 6] {
    let dd = Data { show_sys: false, filter: "", ..*d };
    let e = overview_entries(&dd);
    let dev = e.iter().filter(|x| x.kind == "Dev server").count();
    let boxes = e.iter().filter(|x| x.kind == "Container").count();
    let own = d.snap.listeners.iter().filter(|l| l.pid.is_some()).count();
    let exposed = d.snap.listeners.iter().filter(|l| !is_local(&l.bind)).count();
    [dev, boxes, e.len() - dev - boxes, own, d.snap.listeners.len() - own, exposed]
}

/// True when only this computer can reach the address.
pub fn is_local(bind: &str) -> bool {
    // An IPv4 loopback address can arrive wrapped as IPv6 ("::ffff:127.0.0.1").
    let bind = bind.strip_prefix("::ffff:").unwrap_or(bind);
    bind.starts_with("127.") || bind == "::1" || bind == "localhost"
}

/// The four summary numbers at the top of a page, as (value, caption).
pub fn page_stats(d: &Data, page: &str) -> Vec<(String, String)> {
    let p = |a: String, b: &str| (a, b.to_string());
    // Until the source has answered there is nothing to count, and "0" would be a claim.
    let unknown = |why: &str| vec![p("-".into(), why); 4];
    let waiting = matches!(page, "projects" | "containers" | "services") && !d.bg.ready;
    if waiting {
        return unknown("not read yet");
    }
    if page == "containers" && d.bg.docker.error.is_some() {
        return unknown("Docker is not answering");
    }
    match page {
        "projects" => {
            let total = d.bg.projects.len();
            let running = d.bg.projects.iter().filter(|p| p.specs.iter().any(|s| spec_view(d, s).running())).count();
            let parts: usize = d.bg.projects.iter().map(|p| p.specs.len()).sum();
            let live: usize = d.bg.projects.iter().map(|p| p.specs.iter().filter(|s| spec_view(d, s).running()).count()).sum();
            vec![
                p(total.to_string(), "folders found"),
                p(running.to_string(), "with something running"),
                p((total - running).to_string(), "not running"),
                (parts.to_string(), format!("things you can run  ·  {live} running")),
            ]
        }
        "containers" => {
            let all = &d.bg.docker.containers;
            let running = all.iter().filter(|c| c.running).count();
            let mem: u64 = all.iter().filter(|c| c.running).map(|c| c.mem_kb).sum();
            vec![
                p(all.len().to_string(), "created in Docker"),
                p(running.to_string(), "up right now"),
                p((all.len() - running).to_string(), "stopped, data kept"),
                p(if running > 0 { fmt_kb(mem) } else { "0 MB".into() }, "used by running containers"),
            ]
        }
        "ports" => {
            let b = breakdown(d);
            vec![
                p(d.snap.listeners.len().to_string(), "listening for connections"),
                p(b[3].to_string(), "opened by your programs"),
                p(b[4].to_string(), "opened by the system"),
                p(b[5].to_string(), if b[5] > 0 { "reachable from other devices" } else { "all ports are local only" }),
            ]
        }
        "services" => {
            let s = &d.bg.services;
            let mem: u64 = s.iter().map(|x| x.mem_kb).sum();
            let cpu: f32 = s.iter().map(|x| x.cpu).sum();
            let boot = s.iter().filter(|x| x.boot == "enabled").count();
            vec![
                p(s.len().to_string(), "running now"),
                p(fmt_kb(mem), "used by all services"),
                p(boot.to_string(), "start when the computer boots"),
                // Rounding can leave a negative zero, which would print as "-0.0%".
                p(format!("{:.1}%", if cpu > 0.05 { cpu } else { 0.0 }), "used by all services"),
            ]
        }
        _ => Vec::new(),
    }
}

// Append to src/pages.rs. No change to the module is needed for these.
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn local_addresses() {
        for local in ["127.0.0.1", "127.0.0.53", "127.255.255.254", "::1", "::ffff:127.0.0.1", "localhost"] {
            assert!(is_local(local), "{local} can only be reached from this computer");
        }
    }

    #[test]
    fn addresses_other_devices_can_reach() {
        for open in ["0.0.0.0", "::", "192.168.1.20", "10.0.0.5", "172.17.0.1", "::ffff:192.168.1.20", "::ffff:0.0.0.0", "fe80::1", "2001:db8::1", "12.7.0.1", "1.127.0.1"] {
            assert!(!is_local(open), "{open} is reachable from the network");
        }
    }

    #[test]
    fn unknown_address_is_treated_as_exposed() {
        // The safe side: something Vantage could not read is never called "local only".
        assert!(!is_local("?"));
        assert!(!is_local(""));
    }

    #[test]
    fn suspect_rule() {
        assert!(is_suspect(SUSPECT_SECS, 0.0));
        assert!(is_suspect(SUSPECT_SECS, 0.99));
        assert!(is_suspect(u64::MAX, 0.5));
        // Too young, or busy enough.
        assert!(!is_suspect(SUSPECT_SECS - 1, 0.0));
        assert!(!is_suspect(0, 0.0));
        assert!(!is_suspect(SUSPECT_SECS, SUSPECT_CPU));
        assert!(!is_suspect(u64::MAX, 100.0));
        // A number that could not be worked out never accuses anything.
        assert!(!is_suspect(u64::MAX, f32::NAN));
        assert!(!is_suspect(u64::MAX, f32::INFINITY));
    }

    #[test]
    fn web_ports() {
        assert_eq!(web_port(&[5432, 3000, 8080]), Some(3000));
        assert_eq!(web_port(&[80]), Some(80));
        assert_eq!(web_port(&[22, 25, 1025, 3306, 5432, 6379, 27017]), None);
        assert_eq!(web_port(&[]), None);
    }

    #[test]
    fn port_lists() {
        assert_eq!(ports_txt(&[]), "-");
        assert_eq!(ports_txt(&[80]), "80");
        assert_eq!(ports_txt(&[80, 443, 65535]), "80, 443, 65535");
    }

    #[test]
    fn search() {
        assert!(hit("", &[]));
        assert!(hit("", &["anything"]));
        assert!(hit("api", &["web", "My-API (node)"]));
        assert!(hit("3000", &["node", "3000, 3001"]));
        assert!(!hit("api", &[]));
        assert!(!hit("api", &["web", "db"]));
        // The caller passes the search text in lower case; upper case never matches.
        assert!(!hit("API", &["My-API"]));
        // Text that would be special in a pattern is only text here.
        assert!(hit(".*", &["a.*b"]));
        assert!(!hit(".*", &["anything"]));
    }

    #[test]
    fn percent() {
        assert_eq!(pct(0.0), "0%");
        assert_eq!(pct(12.4), "12%");
        assert_eq!(pct(99.6), "100%");
        assert_eq!(pct(250.0), "250%");
    }

    #[test]
    fn percent_never_shows_minus_zero() {
        assert_eq!(pct(-0.0), "0%");
        assert_eq!(pct(Vec::<f32>::new().into_iter().sum()), "0%");
    }

    #[test]
    fn folder_containment() {
        let dir = Path::new("/p/shop");
        assert!(under(&Some(PathBuf::from("/p/shop")), dir));
        assert!(under(&Some(PathBuf::from("/p/shop/api/src")), dir));
        assert!(!under(&None, dir));
        assert!(!under(&Some(PathBuf::from("/p")), dir));
        // A neighbour whose name only starts the same is a different project.
        assert!(!under(&Some(PathBuf::from("/p/shop-admin")), dir));
        assert!(!under(&Some(PathBuf::from("/p/shop2/api")), dir));
    }
}
