//! Everything that changes something on the system. Each action asks first, and runs
//! off the UI thread. Failures from worker threads come back through `errors`.

use crate::compat::{self, Tone};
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
        // A toast title is read as markup, and names and error text come from outside:
        // escape them, and keep the message to a readable length.
        let short: String = if msg.chars().count() > 200 { msg.chars().take(197).chain("...".chars()).collect() } else { msg.to_string() };
        self.toasts.add_toast(adw::Toast::new(&gtk::glib::markup_escape_text(&short)));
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
    let c2 = ctx.clone();
    compat::ask(
        &ctx.window,
        &format!("Stop {name}?"),
        &format!("{body}\n\nForce stop ends it at once, without letting it clean up. Use it only when a normal stop doesn't work."),
        &[("cancel", "Cancel", Tone::Plain), ("force", "Force stop", Tone::Plain), ("ok", "Stop", Tone::Danger)],
        move |r| match r {
            "ok" => do_stop(&c2, &targets, false),
            "force" => do_stop(&c2, &targets, true),
            _ => {}
        },
    );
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
    let mut failed = 0;
    for t in targets {
        match t {
            Target::Pid(p) => {
                let list: Vec<String> = process_tree(*p).iter().map(|x| x.to_string()).collect();
                let ok = Command::new("kill").arg(if force { "-KILL" } else { "-TERM" }).args(list).status().map(|s| s.success()).unwrap_or(false);
                // Say so when the signal did not go through (already gone, or not yours).
                if !ok {
                    failed += 1;
                }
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
    if failed > 0 {
        ctx.toast("Could not signal the process. It may already have stopped, or belong to another user.");
    } else {
        ctx.toast(if force { "Force stopping…" } else { "Stopping…" });
    }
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

/// A systemd service name as systemd itself allows it. Anything else is never passed to root.
fn unit_name_ok(unit: &str) -> bool {
    unit.ends_with(".service")
        && unit.len() <= 255
        && !unit.starts_with('-')
        && unit.chars().all(|c| c.is_ascii_alphanumeric() || "@_.:-\\".contains(c))
}

/// Stops a system service through polkit, so you see the system's own password prompt.
pub fn service_dialog(ctx: &Rc<Ctx>, unit: &str) {
    let c2 = ctx.clone();
    let unit = unit.to_string();
    compat::ask(
        &ctx.window,
        &format!("Stop {unit}?"),
        "This is a system service. Your system will ask for your password. Stop only what you recognise.",
        &[("cancel", "Cancel", Tone::Plain), ("stop", "Stop now", Tone::Danger), ("disable", "Stop and don't start at boot", Tone::Danger)],
        move |r| {
            let args: Vec<&str> = match r {
                "stop" => vec!["stop", "--"],
                "disable" => vec!["disable", "--now", "--"],
                _ => return,
            };
            let args: Vec<String> = args.into_iter().map(String::from).chain([unit.clone()]).collect();
            let errs = c2.errors.clone();
            let u = unit.clone();
            thread::spawn(move || {
                // Root runs exactly one fixed program on one checked unit name: a full path so
                // PATH cannot redirect it, and "--" so the name can never be read as an option.
                let ok = unit_name_ok(&u)
                    && Command::new("pkexec").arg("/usr/bin/systemctl").args(&args).status().map(|s| s.success()).unwrap_or(false);
                if !ok {
                    errs.lock().unwrap().push(format!("{u} was not changed (cancelled or not allowed)."));
                }
            });
            c2.toast("Waiting for your system password…");
            poke_soon(&c2);
        },
    );
}

/// The parent's PID from the text of /proc/PID/stat. The name in brackets may hold spaces and brackets.
fn ppid_of(stat: &str) -> Option<u32> {
    let r = stat.rfind(')')?;
    stat.get(r + 2..)?.split_whitespace().nth(1)?.parse().ok()
}

/// True for launchers that only exist to start a dev server: npm, and `sh -c ...`.
fn is_wrapper(comm: &str, cmd: &str) -> bool {
    comm.starts_with("npm") || (comm == "sh" && cmd.contains(" -c"))
}

/// The process plus the wrappers that started it in the same folder (npm, `sh -c`),
/// so stopping a dev server doesn't leave its launcher behind. Read live from /proc.
pub fn process_tree(pid: u32) -> Vec<u32> {
    let mut v = vec![pid];
    let cwd = fs::read_link(format!("/proc/{pid}/cwd")).ok();
    let mut cur = pid;
    for _ in 0..4 {
        let Some(pp) = crate::collect::read_lossy(&format!("/proc/{cur}/stat")).and_then(|s| ppid_of(&s)) else { break };
        if pp <= 1 {
            break;
        }
        let comm = fs::read_to_string(format!("/proc/{pp}/comm")).unwrap_or_default();
        let comm = comm.trim();
        let cmd = fs::read(format!("/proc/{pp}/cmdline")).map(|b| String::from_utf8_lossy(&b).replace('\0', " ")).unwrap_or_default();
        let same = cwd.is_some() && fs::read_link(format!("/proc/{pp}/cwd")).ok() == cwd;
        let wrapper = is_wrapper(comm, &cmd);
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
        Err(_) => "No log yet. Vantage Monitor keeps a log only for things you start from Vantage Monitor.".into(),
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
    compat::sheet(&ctx.window, &header, &scroll, 820, 560);
}

// Append to src/actions.rs (needs patches/actions.rs.diff applied first).
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vantage-actions-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parent_pid() {
        assert_eq!(ppid_of("4242 (node) S 4000 4242 4242 0 -1 4194304"), Some(4000));
        // The name may hold spaces, brackets and numbers that look like the fields after it.
        assert_eq!(ppid_of("7 (a) R 999 (b) S 3 7 7 0"), Some(3));
        assert_eq!(ppid_of("7 (Web Content) S 12 7 7"), Some(12));
        assert_eq!(ppid_of("1 (systemd) S 0 1 1"), Some(0));
    }

    #[test]
    fn parent_pid_of_broken_text() {
        for bad in ["", "7", "7 (node", "7 (node)", "7 (node) S", "7 (node) S x 1 1", "7 (node) S -1 1 1"] {
            assert_eq!(ppid_of(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn wrappers() {
        assert!(is_wrapper("npm run dev", "npm run dev "));
        assert!(is_wrapper("npm", ""));
        assert!(is_wrapper("sh", "sh -c vite "));
        // A shell the user is typing in is not a wrapper, and neither are other programs.
        assert!(!is_wrapper("sh", "sh "));
        assert!(!is_wrapper("bash", "bash -c vite "));
        assert!(!is_wrapper("zsh", "-zsh "));
        assert!(!is_wrapper("node", "node server.js -c "));
        assert!(!is_wrapper("", ""));
    }

    #[test]
    fn tail_of_a_missing_or_empty_log() {
        let d = tmp("tail-empty");
        assert!(tail(&d.join("nope.log"), 400).starts_with("No log yet."));
        fs::write(d.join("empty.log"), "").unwrap();
        assert_eq!(tail(&d.join("empty.log"), 400), "The log is empty.");
        // A folder is not a log.
        assert!(tail(&d, 400).starts_with("No log yet."));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        let d = tmp("tail-last");
        let p = d.join("a.log");
        fs::write(&p, (1..=500).map(|i| format!("line {i}\n")).collect::<String>()).unwrap();
        let t = tail(&p, 400);
        assert_eq!(t.lines().count(), 400);
        assert!(t.starts_with("line 101\n") && t.ends_with("line 500"));
        assert_eq!(tail(&p, 1), "line 500");
        assert_eq!(tail(&p, 100_000).lines().count(), 500);
        assert_eq!(tail(&p, 0), "");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn tail_of_bytes_that_are_not_text() {
        let d = tmp("tail-binary");
        let p = d.join("b.log");
        fs::write(&p, [b'o', b'k', b'\n', 0xff, 0xfe, 0x00, b'\n', 0x1b, b'[', b'3', b'1', b'm', b'r', b'e', b'd']).unwrap();
        let t = tail(&p, 400);
        assert_eq!(t.lines().count(), 3);
        assert!(t.starts_with("ok\n"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn unit_names_passed_to_root_are_checked() {
        for ok in ["cron.service", "user@1000.service", "systemd-timesyncd.service", "dbus-org.freedesktop.x.service", "a\\x2db.service"] {
            assert!(unit_name_ok(ok), "{ok}");
        }
        for bad in ["", "cron", "-rf.service", "--now.service", "a b.service", "a;reboot.service", "../x.service", "a\nb.service", "cron.timer"] {
            assert!(!unit_name_ok(bad), "{bad:?}");
        }
    }
}
