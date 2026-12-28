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

fn main() -> gtk::glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let val = |flag: &str| flag_value(&args, flag);

    if args.iter().any(|a| a == "--text") {
        run_text();
        return gtk::glib::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--projects") {
        list_projects();
        return gtk::glib::ExitCode::SUCCESS;
    }
    if let Some(dir) = val("--start") {
        // Test hook for the Run button: vantage --start <folder>
        let spec = projects::discover()
            .into_iter()
            .flat_map(|p| p.specs.into_iter().map(move |s| (p.name.clone(), s)))
            .find(|(_, s)| s.dir.to_string_lossy() == dir);
        match spec {
            Some((p, s)) => outln!("{:?}", projects::start(&p, &s)),
            None => outln!("no runnable project at {dir}"),
        }
        return gtk::glib::ExitCode::SUCCESS;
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
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
}

/// "1440x900" as (width, height).
fn parse_size(s: &str) -> Option<(i32, i32)> {
    let (w, h) = s.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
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
        outln!(
            "  {:<34} {:<11} {:<12} {:>5.1}% {:>8}  up {:<9} avg {:>4.1}%  project={}{}",
            it.label,
            it.kind,
            it.ports.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(","),
            it.cpu,
            fmt_kb(it.rss_kb),
            fmt_dur(it.age_secs),
            it.avg_cpu,
            it.project.as_deref().unwrap_or("-"),
            if it.system { "  [system]" } else { "" }
        );
    }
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
    #[ignore = "BUG main.rs:31: a flag with its value missing swallows the next flag ('--page --screenshot out.png' shows a page called '--screenshot')"]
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
    #[ignore = "GAP main.rs:54: a zero or negative --size is accepted without a message; GTK then falls back to the 620x480 minimum"]
    fn sizes_must_be_positive() {
        assert_eq!(parse_size("0x0"), None);
        assert_eq!(parse_size("-800x-600"), None);
        assert_eq!(parse_size("+800x600"), None);
    }
}
