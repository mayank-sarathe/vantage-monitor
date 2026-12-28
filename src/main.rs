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
    let val = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();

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

    let size = val("--size").and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    });
    let _ = app::OPTS.set(app::Opts {
        page: val("--page"),
        shot: val("--screenshot"),
        theme: val("--theme"),
        size,
        system: args.iter().any(|a| a == "--system"),
    });
    app::run()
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
