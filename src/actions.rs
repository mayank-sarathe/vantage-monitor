//! Everything that changes something on the system. Each action asks first, and runs
//! off the UI thread. Failures from worker threads come back through `errors`.

use crate::docker;
use crate::projects::{self, Spec};
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::fs;
use std::process::Command;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub struct Ctx {
    pub window: adw::ApplicationWindow,
    pub toasts: adw::ToastOverlay,
    pub poke: RefCell<Option<Rc<dyn Fn()>>>,
    pub errors: Arc<Mutex<Vec<String>>>,
}

impl Ctx {
    pub fn toast(&self, msg: &str) {
        self.toasts.add_toast(adw::Toast::new(msg));
    }

    /// Shows errors reported by worker threads. Called from the refresh timer.
    pub fn flush_errors(&self) {
        let list: Vec<String> = std::mem::take(&mut *self.errors.lock().unwrap());
        for e in list {
            self.toast(&e);
        }
    }
}

/// Refresh again shortly, so the table shows the result of an action.
pub fn poke_soon(ctx: &Rc<Ctx>) {
    for ms in [1500u64, 4500] {
        let c = ctx.clone();
        glib::timeout_add_local_once(Duration::from_millis(ms), move || {
            let f = c.poke.borrow().clone();
            if let Some(f) = f {
                f();
            }
        });
    }
}

#[derive(Clone)]
pub enum Target {
    Pid(u32),
    Container(String),
}

pub fn stop_targets(ctx: &Rc<Ctx>, name: &str, targets: Vec<Target>) {
    let procs = targets.iter().filter(|t| matches!(t, Target::Pid(_))).count();
    let boxes = targets.len() - procs;
    let body = match (procs, boxes) {
        (_, 0) if procs == 1 => "Sends a normal stop request (SIGTERM). Unsaved work in it may be lost.".to_string(),
        (0, 1) => "Docker stops the container. Its data volumes are kept.".to_string(),
        (p, c) => format!("This stops {p} process(es) and {c} container(s). Docker data volumes are kept."),
    };
    let d = adw::AlertDialog::new(Some(&format!("Stop {name}?")), Some(&format!("{body}\n\nForce stop ends it at once, without letting it clean up. Use it only when a normal stop doesn't work.")));
    d.add_responses(&[("cancel", "Cancel"), ("force", "Force stop"), ("ok", "Stop")]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    let c2 = ctx.clone();
    d.connect_response(None, move |_, r| match r {
        "ok" => do_stop(&c2, &targets, false),
        "force" => do_stop(&c2, &targets, true),
        _ => {}
    });
    d.present(Some(&ctx.window));
}

pub fn restart_container(ctx: &Rc<Ctx>, id: &str, name: &str) {
    let id = id.to_string();
    let errs = ctx.errors.clone();
    thread::spawn(move || {
        if let Err(e) = docker::action(&id, "restart") {
            errs.lock().unwrap().push(e);
        }
    });
    ctx.toast(&format!("Restarting {name}…"));
    poke_soon(ctx);
}

fn do_stop(ctx: &Rc<Ctx>, targets: &[Target], force: bool) {
    for t in targets {
        match t {
            Target::Pid(p) => {
                let list: Vec<String> = process_tree(*p).iter().map(|x| x.to_string()).collect();
                let _ = Command::new("kill").arg(if force { "-KILL" } else { "-TERM" }).args(list).status();
            }
            Target::Container(id) => {
                let id = id.clone();
                let errs = ctx.errors.clone();
                thread::spawn(move || {
                    if let Err(e) = docker::action(&id, if force { "kill" } else { "stop" }) {
                        errs.lock().unwrap().push(e);
                    }
                });
            }
        }
    }
    ctx.toast(if force { "Force stopping…" } else { "Stopping…" });
    poke_soon(ctx);
}

pub fn start_container(ctx: &Rc<Ctx>, id: &str, name: &str) {
    let id = id.to_string();
    let errs = ctx.errors.clone();
    thread::spawn(move || {
        if let Err(e) = docker::action(&id, "start") {
            errs.lock().unwrap().push(e);
        }
    });
    ctx.toast(&format!("Starting {name}…"));
    poke_soon(ctx);
}

pub fn run_specs(ctx: &Rc<Ctx>, project: &str, specs: Vec<Spec>) {
    ctx.toast(&format!("Starting {project}…"));
    for s in specs {
        let p = project.to_string();
        let errs = ctx.errors.clone();
        thread::spawn(move || {
            if let Err(e) = projects::start(&p, &s) {
                errs.lock().unwrap().push(format!("{}: {e}", s.label));
            }
        });
    }
    poke_soon(ctx);
}

/// Stops a system service through polkit, so you see the system's own password prompt.
pub fn service_dialog(ctx: &Rc<Ctx>, unit: &str) {
    let d = adw::AlertDialog::new(
        Some(&format!("Stop {unit}?")),
        Some("This is a system service. Your system will ask for your password. Stop only what you recognise."),
    );
    d.add_responses(&[("cancel", "Cancel"), ("stop", "Stop now"), ("disable", "Stop and don't start at boot")]);
    d.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
    d.set_response_appearance("disable", adw::ResponseAppearance::Destructive);
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    let c2 = ctx.clone();
    let unit = unit.to_string();
    d.connect_response(None, move |_, r| {
        let args: Vec<&str> = match r {
            "stop" => vec!["systemctl", "stop"],
            "disable" => vec!["systemctl", "disable", "--now"],
            _ => return,
        };
        let args: Vec<String> = args.into_iter().map(String::from).chain([unit.clone()]).collect();
        let errs = c2.errors.clone();
        let u = unit.clone();
        thread::spawn(move || {
            let ok = Command::new("pkexec").args(&args).status().map(|s| s.success()).unwrap_or(false);
            if !ok {
                errs.lock().unwrap().push(format!("{u} was not changed (cancelled or not allowed)."));
            }
        });
        c2.toast("Waiting for your system password…");
        poke_soon(&c2);
    });
    d.present(Some(&ctx.window));
}

fn stat_after_paren(pid: u32) -> Option<Vec<String>> {
    let s = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let r = s.rfind(')')?;
    Some(s.get(r + 2..)?.split_whitespace().map(String::from).collect())
}

/// The process plus the wrappers that started it in the same folder (npm, `sh -c`),
/// so stopping a dev server doesn't leave its launcher behind. Read live from /proc.
pub fn process_tree(pid: u32) -> Vec<u32> {
    let mut v = vec![pid];
    let cwd = fs::read_link(format!("/proc/{pid}/cwd")).ok();
    let mut cur = pid;
    for _ in 0..4 {
        let Some(pp) = stat_after_paren(cur).and_then(|f| f.get(1).and_then(|x| x.parse::<u32>().ok())) else { break };
        if pp <= 1 {
            break;
        }
        let comm = fs::read_to_string(format!("/proc/{pp}/comm")).unwrap_or_default();
        let comm = comm.trim();
        let cmd = fs::read(format!("/proc/{pp}/cmdline")).map(|b| String::from_utf8_lossy(&b).replace('\0', " ")).unwrap_or_default();
        let same = cwd.is_some() && fs::read_link(format!("/proc/{pp}/cwd")).ok() == cwd;
        let wrapper = comm.starts_with("npm") || (comm == "sh" && cmd.contains(" -c"));
        if same && wrapper {
            v.push(pp);
            cur = pp;
        } else {
            break;
        }
    }
    v
}

pub fn open_uri(ctx: &Rc<Ctx>, uri: &str) {
    if let Err(e) = gtk::gio::AppInfo::launch_default_for_uri(uri, None::<&gtk::gio::AppLaunchContext>) {
        ctx.toast(&format!("Couldn't open {uri}: {e}"));
    }
}

pub fn open_folder(ctx: &Rc<Ctx>, dir: &std::path::Path) {
    open_uri(ctx, &gtk::gio::File::for_path(dir).uri());
}

pub fn copy(ctx: &Rc<Ctx>, text: &str) {
    ctx.window.clipboard().set_text(text);
    ctx.toast("Copied");
}

fn tail(path: &std::path::Path, lines: usize) -> String {
    match fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let all: Vec<&str> = text.lines().collect();
            let from = all.len().saturating_sub(lines);
            if all.is_empty() { "The log is empty.".into() } else { all[from..].join("\n") }
        }
        Err(_) => "No log yet. Vantage keeps a log only for things you start from Vantage.".into(),
    }
}

/// Shows the last lines of a log file, with a refresh button.
pub fn show_log(ctx: &Rc<Ctx>, title: &str, path: std::path::PathBuf) {
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(12)
        .bottom_margin(12)
        .left_margin(14)
        .right_margin(14)
        .build();
    let scroll = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
    let load = {
        let (view, path, scroll) = (view.clone(), path.clone(), scroll.clone());
        move || {
            view.buffer().set_text(&tail(&path, 400));
            let adj = scroll.vadjustment();
            glib::idle_add_local_once(move || adj.set_value(adj.upper()));
        }
    };
    load();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(title, &path.display().to_string().replace(&std::env::var("HOME").unwrap_or_default(), "~"))));
    let refresh = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text("Reload").build();
    refresh.connect_clicked(move |_| load());
    header.pack_start(&refresh);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&scroll));
    let d = adw::Dialog::builder().content_width(820).content_height(560).child(&tv).build();
    d.present(Some(&ctx.window));
}
