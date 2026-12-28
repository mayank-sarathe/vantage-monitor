mod actions;
mod app;
mod bg;
mod collect;
mod compat;
mod docker;
mod history;
mod pages;
mod projects;
mod services;
mod sys;
mod table;
mod theme;

use collect::{fmt_dur, fmt_kb, Collector};

/// Prints a line, and exits quietly if the reader has gone away (for example `vantage --text | head`).
/// Plain `println!` would abort with a crash report in that case.
macro_rules! outln {
    ($($arg:tt)*) => {{
        use std::io::Write;
        if writeln!(std::io::stdout(), $($arg)*).is_err() {
            std::process::exit(0);
        }
    }};
}
use std::time::Duration;

const PAGES: [&str; 7] = ["overview", "projects", "containers", "ports", "services", "history", "suspects"];
/// The window's smallest size (set in app.rs). A screenshot cannot be smaller than this.
const MIN_SIZE: (i32, i32) = (360, 480);
const MAX_SIZE: (i32, i32) = (8192, 8192);

const HELP: &str = "Vantage Monitor: see what is running on this computer.

Usage: vantage [OPTIONS]

With no options the window opens.

  --text                Print one snapshot as text and exit
  --projects            List the projects found and what each can run
  --page NAME           Open on a page: overview, projects, containers, ports,
                        services, history, suspects
  --theme NAME          light, dark or system, for this run only
  --system              Show system services in the lists
  --screenshot FILE     Draw the window to a PNG file and exit
  --size WxH            Window size for --screenshot, from 360x480 to 8192x8192
  -h, --help            Show this help
  -V, --version         Show the version";

/// Checks the command line before anything opens. An unknown option, a missing value or an
/// impossible value is an error with a message, never a silent fallback.
fn check_args(args: &[String]) -> Result<(), String> {
    const BARE: [&str; 3] = ["--text", "--projects", "--system"];
    const VALUED: [&str; 5] = ["--start", "--page", "--theme", "--screenshot", "--size"];
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if VALUED.contains(&a) {
            let v = args.get(i + 1).map(String::as_str).filter(|v| !v.is_empty() && !v.starts_with("--"));
            let Some(v) = v else { return Err(format!("{a} needs a value.")) };
            match a {
                "--page" if !PAGES.contains(&v) => return Err(format!("There is no page called \"{v}\". Pages: {}.", PAGES.join(", "))),
                "--theme" if !["light", "dark", "system"].contains(&v) => return Err(format!("There is no theme called \"{v}\". Use light, dark or system.")),
                "--size" => match parse_size(v) {
                    Some((w, h)) if w >= MIN_SIZE.0 && h >= MIN_SIZE.1 && w <= MAX_SIZE.0 && h <= MAX_SIZE.1 => {}
                    Some(_) => return Err(format!("--size {v} is outside what the window allows ({}x{} to {}x{}).", MIN_SIZE.0, MIN_SIZE.1, MAX_SIZE.0, MAX_SIZE.1)),
                    None => return Err(format!("--size needs WIDTHxHEIGHT in whole pixels, for example 1440x900 (got \"{v}\").")),
                },
                _ => {}
            }
            i += 2;
        } else if BARE.contains(&a) {
            i += 1;
        } else {
            return Err(format!("Unknown option \"{a}\"."));
        }
    }
    Ok(())
}

fn main() -> gtk::glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let val = |flag: &str| flag_value(&args, flag);

    if args.iter().any(|a| a == "--help" || a == "-h") {
        outln!("{HELP}");
        return gtk::glib::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        outln!("vantage {}", env!("CARGO_PKG_VERSION"));
        return gtk::glib::ExitCode::SUCCESS;
    }
    if let Err(e) = check_args(&args) {
        eprintln!("vantage: {e}\nTry \"vantage --help\".");
        return gtk::glib::ExitCode::from(2);
    }

    if args.iter().any(|a| a == "--text") {
        run_text();
        return gtk::glib::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--projects") {
        let root = projects::projects_root();
        if !root.is_dir() {
            eprintln!("vantage: the projects folder {} does not exist or is not a folder.", root.display());
            return gtk::glib::ExitCode::FAILURE;
        }
        list_projects();
        return gtk::glib::ExitCode::SUCCESS;
    }
    if let Some(dir) = val("--start") {
        // Test hook for the Run button: vantage --start <folder>
        let spec = projects::discover()
            .into_iter()
            .flat_map(|p| p.specs.into_iter().map(move |s| (p.name.clone(), s)))
            .find(|(_, s)| s.dir.to_string_lossy() == dir);
        return match spec {
            Some((p, s)) => {
                outln!("{:?}", projects::start(&p, &s));
                gtk::glib::ExitCode::SUCCESS
            }
            None => {
                eprintln!("vantage: no runnable project at {dir}");
                gtk::glib::ExitCode::FAILURE
            }
        };
    }

    let size = val("--size").and_then(|s| parse_size(&s));
    let _ = app::OPTS.set(app::Opts {
        page: val("--page"),
        shot: val("--screenshot"),
        theme: val("--theme"),
        size,
        system: args.iter().any(|a| a == "--system"),
    });
    app::run()
}

/// The argument that follows `flag`, if there is one.
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    // Another option is never a value: "--page --screenshot x" has no page.
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).filter(|v| !v.starts_with("--")).cloned()
}

/// "1440x900" as (width, height).
fn parse_size(s: &str) -> Option<(i32, i32)> {
    let (w, h) = s.split_once('x')?;
    // Digits only: no sign, no spaces, and never zero.
    let num = |t: &str| t.bytes().all(|b| b.is_ascii_digit()).then(|| t.parse::<i32>().ok()).flatten().filter(|n| *n > 0);
    Some((num(w)?, num(h)?))
}

fn list_projects() {
    for p in projects::discover() {
        outln!("{}  ({})", p.name, p.root.display());
        for s in &p.specs {
            outln!("    {:<28} {}", s.label, projects::command_line(s));
        }
    }
}

/// Headless mode: prints one snapshot. Handy for scripting and for testing without a display.
fn run_text() {
    let mut c = Collector::new();
    c.snapshot();
    std::thread::sleep(Duration::from_secs(1));
    let s = c.snapshot();
    outln!(
        "CPU {:.0}% | Memory: {} used of {} | {} processes | scan {} ms | vantage: RSS {} PSS {}",
        s.cpu_total,
        fmt_kb(s.mem_total_kb.saturating_sub(s.mem_avail_kb)),
        fmt_kb(s.mem_total_kb),
        s.procs.len(),
        s.scan_ms,
        fmt_kb(s.self_rss_kb),
        fmt_kb(s.self_pss_kb)
    );
    outln!("\nRunning things (listening on a port):");
    for it in &s.items {
        // A port whose owner is another user's process: its figures cannot be read, so they
        // are shown as unknown, never as zero.
        let seen = it.pid.is_some();
        let dash = || "-".to_string();
        outln!(
            "  {:<34} {:<11} {:<12} {:>6} {:>8}  up {:<9} avg {:>5}  project={}{}",
            printable(&it.label),
            it.kind,
            it.ports.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(","),
            if seen { format!("{:.1}%", it.cpu) } else { dash() },
            if seen { fmt_kb(it.rss_kb) } else { dash() },
            if seen { fmt_dur(it.age_secs) } else { dash() },
            if seen { format!("{:.1}%", it.avg_cpu) } else { dash() },
            printable(it.project.as_deref().unwrap_or("-")),
            if it.system { "  [system]" } else { "" }
        );
    }
}

/// A name made safe for a terminal: control characters (escape sequences, line breaks) that
/// a process put in its own name are shown as "?" and never reach the screen.
fn printable(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

// Append to src/main.rs (needs patches/main.rs.diff applied first).
#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flag_values() {
        let a = args(&["--theme", "dark", "--page", "ports", "--screenshot", "/tmp/out.png"]);
        assert_eq!(flag_value(&a, "--page").as_deref(), Some("ports"));
        assert_eq!(flag_value(&a, "--theme").as_deref(), Some("dark"));
        assert_eq!(flag_value(&a, "--screenshot").as_deref(), Some("/tmp/out.png"));
        assert_eq!(flag_value(&a, "--size"), None);
        assert_eq!(flag_value(&[], "--page"), None);
    }

    #[test]
    fn flag_at_the_end_has_no_value() {
        assert_eq!(flag_value(&args(&["--system", "--page"]), "--page"), None);
    }

    #[test]
    fn flag_given_twice_uses_the_first() {
        assert_eq!(flag_value(&args(&["--page", "ports", "--page", "history"]), "--page").as_deref(), Some("ports"));
    }

    #[test]
    fn flag_name_must_match_exactly() {
        let a = args(&["--pages", "x", "--page=ports", "-page", "y"]);
        assert_eq!(flag_value(&a, "--page"), None);
    }

    #[test]
    fn flag_does_not_take_another_flag_as_its_value() {
        assert_eq!(flag_value(&args(&["--page", "--screenshot", "out.png"]), "--page"), None);
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("1440x900"), Some((1440, 900)));
        assert_eq!(parse_size("640x800"), Some((640, 800)));
        for bad in ["", "x", "1440", "1440x", "x900", "1440X900", "1440*900", " 1440x900", "1440x900 ", "1e3x900", "1440.5x900", "99999999999x1", "1x2x3"] {
            assert_eq!(parse_size(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn sizes_must_be_positive() {
        assert_eq!(parse_size("0x0"), None);
        assert_eq!(parse_size("-800x-600"), None);
        assert_eq!(parse_size("+800x600"), None);
    }

    // ------------------------------------------------------------ check_args

    #[test]
    fn good_command_lines_pass() {
        for ok in [vec![], vec!["--text"], vec!["--page", "ports", "--theme", "dark"], vec!["--screenshot", "out.png", "--size", "620x480", "--system"]] {
            assert_eq!(check_args(&args(&ok)), Ok(()), "{ok:?}");
        }
    }

    #[test]
    fn bad_command_lines_are_refused_with_a_reason() {
        for bad in [
            vec!["--bogus"],
            vec!["extra"],
            vec!["--page"],
            vec!["--page", ""],
            vec!["--page", "nope"],
            vec!["--page", "HISTORY"],
            vec!["--theme", "nope"],
            vec!["--size", "abc"],
            vec!["--size", "0x0"],
            vec!["--size", "-100x-100"],
            vec!["--size", "620x400"],
            vec!["--size", "99999x99999"],
            vec!["--screenshot", "--page", "overview"],
            vec!["--start"],
        ] {
            let e = check_args(&args(&bad)).expect_err(&format!("{bad:?} should be refused"));
            assert!(!e.is_empty());
        }
    }

    #[test]
    fn names_are_made_safe_for_a_terminal() {
        assert_eq!(printable("node"), "node");
        assert_eq!(printable("a\x1b[31mred\nnext"), "a?[31mred?next");
        assert_eq!(printable("caf\u{e9}"), "caf\u{e9}");
    }
}
