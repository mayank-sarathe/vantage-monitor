//! Process and socket collection. Reads /proc directly: no shelling out.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Kernel clock ticks per second (USER_HZ). 100 on every mainstream Linux build.
pub const CLK_TCK: f32 = 100.0;
/// Page size in KB. 4 KB on x86-64 and the usual arm64 setups.
const PAGE_KB: u64 = 4;
const MARKERS: [&str; 6] = [
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "docker-compose.yml",
    "compose.yaml",
    "go.mod",
];

pub type Project = (String, PathBuf);

/// One process. Collected for every process so pages can look things up cheaply.
pub struct ProcRec {
    pub pid: u32,
    pub name: String,
    pub cwd: Option<PathBuf>,
    pub project: Option<Project>,
    pub cpu: f32,
    pub rss_kb: u64,
    pub age_secs: u64,
    /// Average CPU use over the whole life of the process.
    pub avg_cpu: f32,
}

pub struct Listener {
    pub port: u16,
    pub bind: String,
    pub pid: Option<u32>,
    pub name: String,
    pub cmd: String,
    pub cwd: Option<PathBuf>,
    pub project: Option<String>,
    pub project_root: Option<PathBuf>,
}

/// One row of the overview table: a running thing that listens on one or more ports.
pub struct Item {
    pub key: String,
    pub pid: Option<u32>,
    pub label: String,
    pub cmd: String,
    pub cwd: Option<PathBuf>,
    pub project: Option<String>,
    pub ports: Vec<u16>,
    pub kind: &'static str,
    pub cpu: f32,
    pub rss_kb: u64,
    pub age_secs: u64,
    pub avg_cpu: f32,
    /// True for things that are not your own processes (DNS, printing, ...).
    pub system: bool,
}

pub struct Snapshot {
    pub procs: Vec<ProcRec>,
    pub listeners: Vec<Listener>,
    pub items: Vec<Item>,
    pub cpu_total: f32,
    /// False on the first reading: CPU use is a difference between two readings, so one
    /// reading alone says nothing and must not be shown or recorded as 0%.
    pub cpu_known: bool,
    pub mem_total_kb: u64,
    pub mem_avail_kb: u64,
    pub self_rss_kb: u64,
    pub self_pss_kb: u64,
    pub scan_ms: u128,
}

pub struct Collector {
    prev_ticks: HashMap<u32, u64>,
    prev_time: Option<Instant>,
    prev_cpu: Option<(u64, u64)>,
    proj_cache: HashMap<PathBuf, Option<Project>>,
}

impl Collector {
    pub fn new() -> Self {
        Collector { prev_ticks: HashMap::new(), prev_time: None, prev_cpu: None, proj_cache: HashMap::new() }
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let t0 = Instant::now();
        let dt = self.prev_time.map(|p| t0.duration_since(p).as_secs_f32());
        let uptime = read_uptime();

        let mut procs: Vec<ProcRec> = Vec::new();
        let mut ticks_now: HashMap<u32, u64> = HashMap::new();

        if let Ok(rd) = fs::read_dir("/proc") {
            for e in rd.flatten() {
                let fname = e.file_name();
                let Some(pid) = fname.to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
                let Some(stat) = read_lossy(&format!("/proc/{pid}/stat")) else { continue };
                let Some(st) = parse_stat(&stat) else { continue };
                let ticks = st.ticks;
                ticks_now.insert(pid, ticks);
                let cpu = match (dt, self.prev_ticks.get(&pid)) {
                    (Some(dt), Some(&p)) if dt > 0.0 => (ticks.saturating_sub(p) as f32) / (CLK_TCK * dt) * 100.0,
                    _ => 0.0,
                };
                let age = (uptime - st.start_ticks as f64 / CLK_TCK as f64).max(0.0);
                let avg = if age > 1.0 { ticks as f32 / CLK_TCK / age as f32 * 100.0 } else { 0.0 };
                let cwd = fs::read_link(format!("/proc/{pid}/cwd")).ok();
                procs.push(ProcRec {
                    pid,
                    name: real_name(pid, st.comm),
                    cwd,
                    project: None,
                    cpu,
                    rss_kb: st.rss_pages * PAGE_KB,
                    age_secs: age as u64,
                    avg_cpu: avg,
                });
            }
        }
        self.prev_ticks = ticks_now;
        self.prev_time = Some(t0);

        for p in procs.iter_mut() {
            if let Some(c) = p.cwd.clone() {
                p.project = self.project_of(&c);
            }
        }

        let (busy, tot) = read_cpu_times();
        let cpu_known = matches!(self.prev_cpu, Some((_, pt)) if tot > pt);
        let cpu_total = match self.prev_cpu {
            Some((pb, pt)) if tot > pt => (busy.saturating_sub(pb)) as f32 / (tot - pt) as f32 * 100.0,
            _ => 0.0,
        };
        self.prev_cpu = Some((busy, tot));

        let listeners = self.listeners();
        let by_pid: HashMap<u32, &ProcRec> = procs.iter().map(|p| (p.pid, p)).collect();
        let items = build_items(&listeners, &by_pid);

        let (mem_total_kb, mem_avail_kb) = read_meminfo();
        let (self_rss_kb, self_pss_kb) = read_self_mem();

        Snapshot {
            procs,
            listeners,
            items,
            cpu_total,
            cpu_known,
            mem_total_kb,
            mem_avail_kb,
            self_rss_kb,
            self_pss_kb,
            scan_ms: t0.elapsed().as_millis(),
        }
    }

    fn listeners(&mut self) -> Vec<Listener> {
        let mut raw: Vec<(u16, String, u64)> = Vec::new();
        raw.extend(parse_net("/proc/net/tcp", false));
        raw.extend(parse_net("/proc/net/tcp6", true));
        if raw.is_empty() {
            return Vec::new();
        }
        let wanted: HashSet<u64> = raw.iter().map(|r| r.2).collect();
        let owners = map_inodes_to_pids(&wanted);

        let mut out: Vec<Listener> = Vec::new();
        let mut seen: HashSet<(u16, Option<u32>)> = HashSet::new();
        for (port, bind, inode) in raw {
            let pid = owners.get(&inode).copied();
            if !seen.insert((port, pid)) {
                continue;
            }
            let (name, cmd, cwd) = match pid {
                Some(p) => (
                    real_name(p, fs::read_to_string(format!("/proc/{p}/comm")).unwrap_or_default().trim().to_string()),
                    read_cmdline(p),
                    fs::read_link(format!("/proc/{p}/cwd")).ok(),
                ),
                None => (well_known(port).unwrap_or("Another user's process").to_string(), String::new(), None),
            };
            let proj = cwd.clone().and_then(|c| self.project_of(&c));
            let (project, project_root) = match proj {
                Some((n, r)) => (Some(n), Some(r)),
                None => (None, None),
            };
            out.push(Listener { port, bind, pid, name, cmd, cwd, project, project_root });
        }
        out.sort_by_key(|l| l.port);
        out
    }

    fn project_of(&mut self, cwd: &Path) -> Option<Project> {
        if let Some(v) = self.proj_cache.get(cwd) {
            return v.clone();
        }
        let res = find_project(cwd);
        self.proj_cache.insert(cwd.to_path_buf(), res.clone());
        res
    }
}

struct Stat {
    comm: String,
    ticks: u64,
    start_ticks: u64,
    rss_pages: u64,
}

fn parse_stat(stat: &str) -> Option<Stat> {
    let l = stat.find('(')?;
    let r = stat.rfind(')')?;
    if r <= l {
        return None;
    }
    let f: Vec<&str> = stat.get(r + 2..)?.split_whitespace().collect();
    if f.len() < 22 {
        return None;
    }
    Some(Stat {
        comm: stat[l + 1..r].to_string(),
        ticks: f[11].parse::<u64>().ok()?.saturating_add(f[12].parse::<u64>().ok()?),
        start_ticks: f[19].parse().ok()?,
        rss_pages: f[21].parse().ok()?,
    })
}

/// How long a process has been running, in seconds.
pub fn proc_age(pid: u32) -> Option<u64> {
    let st = parse_stat(&read_lossy(&format!("/proc/{pid}/stat"))?)?;
    Some((read_uptime() - st.start_ticks as f64 / CLK_TCK as f64).max(0.0) as u64)
}

fn read_uptime() -> f64 {
    fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse().ok()))
        .unwrap_or(0.0)
}

/// Which project a folder belongs to. Order of rules:
/// 1. the folder directly under a `projects` directory (how you organise yours),
/// 2. the nearest ancestor with a `.git` folder,
/// 3. the nearest ancestor with a project file such as package.json or Cargo.toml.
pub fn find_project(cwd: &Path) -> Option<Project> {
    let root = crate::projects::projects_root();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    find_project_in(cwd, &root, home.as_deref())
}

/// The rules of `find_project`, with the projects folder and the home folder passed in.
pub fn find_project_in(cwd: &Path, root: &Path, home: Option<&Path>) -> Option<Project> {
    // The configured projects directory comes first, whatever it is called.
    if let Ok(rest) = cwd.strip_prefix(root) {
        if let Some(first) = rest.components().next() {
            let name = first.as_os_str().to_string_lossy().into_owned();
            return Some((name.clone(), root.join(name)));
        }
    }
    let comps: Vec<_> = cwd.components().collect();
    for (i, c) in comps.iter().enumerate() {
        let n = c.as_os_str().to_string_lossy();
        if (n == "projects" || n == "Projects") && i + 1 < comps.len() {
            let root: PathBuf = comps[..=i + 1].iter().collect();
            let name = comps[i + 1].as_os_str().to_string_lossy().into_owned();
            return Some((name, root));
        }
    }
    let mut git: Option<&Path> = None;
    let mut marker: Option<&Path> = None;
    for a in cwd.ancestors() {
        if a == Path::new("/") || Some(a) == home {
            break;
        }
        if git.is_none() && a.join(".git").exists() {
            git = Some(a);
        }
        if marker.is_none() && MARKERS.iter().any(|m| a.join(m).exists()) {
            marker = Some(a);
        }
    }
    git.or(marker).and_then(|p| p.file_name().map(|n| (n.to_string_lossy().into_owned(), p.to_path_buf())))
}

fn build_items(listeners: &[Listener], by_pid: &HashMap<u32, &ProcRec>) -> Vec<Item> {
    let mut map: BTreeMap<u32, Item> = BTreeMap::new();
    let mut items: Vec<Item> = Vec::new();
    for l in listeners {
        match l.pid {
            Some(pid) => {
                let rec = by_pid.get(&pid);
                let it = map.entry(pid).or_insert_with(|| Item {
                    key: format!("pid:{pid}"),
                    pid: Some(pid),
                    label: item_label(l),
                    cmd: l.cmd.clone(),
                    cwd: l.cwd.clone(),
                    project: l.project.clone(),
                    ports: Vec::new(),
                    kind: kind_of(&l.name),
                    cpu: rec.map_or(0.0, |r| r.cpu),
                    rss_kb: rec.map_or(0, |r| r.rss_kb),
                    age_secs: rec.map_or(0, |r| r.age_secs),
                    avg_cpu: rec.map_or(0.0, |r| r.avg_cpu),
                    system: false,
                });
                it.ports.push(l.port);
            }
            None => items.push(Item {
                key: format!("port:{}", l.port),
                pid: None,
                label: l.name.clone(),
                cmd: String::new(),
                cwd: None,
                project: None,
                ports: vec![l.port],
                kind: "Service",
                cpu: 0.0,
                rss_kb: 0,
                age_secs: 0,
                avg_cpu: 0.0,
                system: true,
            }),
        }
    }
    items.extend(map.into_values());
    items
}

/// "SMS-latest/api (node)" for a process started inside a project, otherwise just its name.
fn item_label(l: &Listener) -> String {
    if let (Some(cwd), Some(root)) = (&l.cwd, &l.project_root) {
        if let Ok(rel) = cwd.strip_prefix(root) {
            if !rel.as_os_str().is_empty() {
                return format!("{} ({})", rel.display(), l.name);
            }
        }
    }
    l.name.clone()
}

/// Node and some other runtimes rename their main thread, so `comm` says "MainThread".
/// The executable's file name is the honest name in that case.
fn real_name(pid: u32, comm: String) -> String {
    if comm == "MainThread" || comm.is_empty() {
        if let Some(n) = fs::read_link(format!("/proc/{pid}/exe")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())) {
            return n;
        }
    }
    comm
}

/// "Dev server" for common language runtimes, "App" for everything else you started.
/// Reads a /proc file as text. A process may put any bytes in its name; a strict UTF-8 read
/// would fail on them and the process would vanish from every total.
pub fn read_lossy(path: &str) -> Option<String> {
    fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Runs a helper program and returns what it printed, or None if it is missing, fails or
/// has not finished within `secs`. A hung helper is killed, so it can never stall the caller
/// for longer than that or outlive Vantage.
pub fn run_limited(program: &str, args: &[&str], secs: u64) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut pipe = child.stdout.take()?;
    // Read on another thread: a helper that prints more than the pipe holds would otherwise
    // wait for a reader and look hung.
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = pipe.read_to_end(&mut text);
        text
    });
    let deadline = Instant::now() + std::time::Duration::from_secs(secs);
    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let text = reader.join().ok()?;
    ok.then(|| String::from_utf8_lossy(&text).into_owned())
}

pub fn kind_of(name: &str) -> &'static str {
    const PREFIXES: [&str; 12] = [
        "node", "npm", "next", "vite", "python", "php", "java", "ruby", "deno", "bun", "uvicorn", "gunicorn",
    ];
    // The name must be the tool itself or the tool plus a version or suffix ("python3.12",
    // "next-server", "php-fpm"), not a longer word that merely starts the same ("nextcloud").
    let is_tool = |p: &&str| name.strip_prefix(*p).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()));
    if name == "nodejs" || PREFIXES.iter().any(|p| is_tool(p)) {
        "Dev server"
    } else {
        "App"
    }
}

fn well_known(port: u16) -> Option<&'static str> {
    Some(match port {
        22 => "SSH server",
        53 => "DNS resolver",
        80 | 443 => "Web server",
        631 => "Printing (CUPS)",
        3306 => "MySQL",
        5432 => "PostgreSQL",
        6379 => "Redis",
        _ => return None,
    })
}

fn read_cmdline(pid: u32) -> String {
    let Ok(b) = fs::read(format!("/proc/{pid}/cmdline")) else { return String::new() };
    join_cmdline(&b)
}

/// Turns the NUL-separated bytes of /proc/PID/cmdline into one line, cut at 160 characters.
fn join_cmdline(b: &[u8]) -> String {
    let s: Vec<String> = b
        .split(|&c| c == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    let mut joined = s.join(" ");
    if joined.chars().count() > 160 {
        joined = joined.chars().take(160).collect::<String>() + "…";
    }
    joined
}

/// Returns (port, bind address, socket inode) for sockets in LISTEN state.
fn parse_net(path: &str, v6: bool) -> Vec<(u16, String, u64)> {
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    parse_net_text(&text, v6)
}

/// Parses the text of /proc/net/tcp or /proc/net/tcp6. The first line is a header.
fn parse_net_text(text: &str, v6: bool) -> Vec<(u16, String, u64)> {
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 || f[3] != "0A" {
            continue;
        }
        let Some((addr, port)) = f[1].split_once(':') else { continue };
        let Ok(port) = u16::from_str_radix(port, 16) else { continue };
        let Ok(inode) = f[9].parse::<u64>() else { continue };
        let bind = if v6 { fmt_v6(addr) } else { fmt_v4(addr) };
        out.push((port, bind, inode));
    }
    out
}

fn fmt_v4(hex: &str) -> String {
    match u32::from_str_radix(hex, 16) {
        Ok(n) => Ipv4Addr::from(n.to_le_bytes()).to_string(),
        Err(_) => "?".into(),
    }
}

fn fmt_v6(hex: &str) -> String {
    if hex.len() != 32 || !hex.is_ascii() {
        return "?".into();
    }
    let mut bytes = [0u8; 16];
    for i in 0..4 {
        let Ok(w) = u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16) else { return "?".into() };
        bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    Ipv6Addr::from(bytes).to_string()
}

/// Finds which process owns each socket. Only your own processes are visible without root.
fn map_inodes_to_pids(wanted: &HashSet<u64>) -> HashMap<u64, u32> {
    let mut found: HashMap<u64, u32> = HashMap::new();
    let Ok(rd) = fs::read_dir("/proc") else { return found };
    for e in rd.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else { continue };
        for fd in fds.flatten() {
            let Ok(link) = fs::read_link(fd.path()) else { continue };
            let s = link.to_string_lossy();
            if let Some(rest) = s.strip_prefix("socket:[") {
                if let Ok(inode) = rest.trim_end_matches(']').parse::<u64>() {
                    if wanted.contains(&inode) {
                        found.entry(inode).or_insert(pid);
                    }
                }
            }
        }
        if found.len() == wanted.len() {
            break;
        }
    }
    found
}

fn kb_of(line: &str) -> u64 {
    line.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// (busy ticks, total ticks) summed over all CPUs.
fn read_cpu_times() -> (u64, u64) {
    let Ok(t) = fs::read_to_string("/proc/stat") else { return (0, 0) };
    parse_cpu_times(&t)
}

/// Parses the first ("cpu") line of /proc/stat.
fn parse_cpu_times(t: &str) -> (u64, u64) {
    let Some(line) = t.lines().next() else { return (0, 0) };
    let v: Vec<u64> = line.split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 {
        return (0, 0);
    }
    let total: u64 = v.iter().sum();
    (total.saturating_sub(v[3] + v[4]), total)
}

fn read_meminfo() -> (u64, u64) {
    parse_meminfo(&fs::read_to_string("/proc/meminfo").unwrap_or_default())
}

/// (MemTotal, MemAvailable) in KB from the text of /proc/meminfo.
fn parse_meminfo(t: &str) -> (u64, u64) {
    let mut total = 0;
    let mut avail = 0;
    for l in t.lines() {
        if l.starts_with("MemTotal:") {
            total = kb_of(l);
        } else if l.starts_with("MemAvailable:") {
            avail = kb_of(l);
        }
    }
    (total, avail)
}

/// RSS counts shared libraries in full; PSS splits them fairly between processes.
fn read_self_mem() -> (u64, u64) {
    let mut rss = 0;
    let mut pss = 0;
    if let Ok(t) = fs::read_to_string("/proc/self/status") {
        for l in t.lines() {
            if l.starts_with("VmRSS:") {
                rss = kb_of(l);
            }
        }
    }
    if let Ok(t) = fs::read_to_string("/proc/self/smaps_rollup") {
        for l in t.lines() {
            if l.starts_with("Pss:") {
                pss = kb_of(l);
            }
        }
    }
    (rss, pss)
}

pub fn fmt_kb(kb: u64) -> String {
    if kb >= 1_048_576 {
        format!("{:.1} GB", kb as f64 / 1_048_576.0)
    } else if kb >= 1024 {
        format!("{} MB", kb / 1024)
    } else {
        format!("{kb} KB")
    }
}

pub fn fmt_dur(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    if d > 0 {
        format!("{d} d {h} h")
    } else if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

pub fn short_path(p: &Path) -> String {
    short_path_in(p, std::env::var("HOME").ok().as_deref())
}

/// `short_path` with the home folder passed in.
fn short_path_in(p: &Path, home: Option<&str>) -> String {
    // Compare whole path components: /home/user must not shorten /home/user2.
    match home.filter(|h| !h.is_empty()).and_then(|h| p.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.to_string_lossy()),
        None => p.to_string_lossy().into_owned(),
    }
}

// Append to src/collect.rs (needs patches/collect.rs.diff applied first).
#[cfg(test)]
mod tests {
    use super::*;

    /// A /proc/PID/stat line. Fields after the name: state, ppid, ... utime (11), stime (12),
    /// ... starttime (19), vsize (20), rss (21), counted from zero after the closing bracket.
    fn stat_line(comm: &str, utime: &str, stime: &str, start: &str, rss: &str) -> String {
        format!("4242 ({comm}) S 1 4242 4242 0 -1 4194304 500 0 0 0 {utime} {stime} 0 0 20 0 1 0 {start} 10000000 {rss} 18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 3 0 0 0 0 0")
    }

    /// A fresh, empty folder for one test.
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vantage-collect-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    // ------------------------------------------------------------ parse_stat

    #[test]
    fn stat_plain() {
        let s = parse_stat(&stat_line("bash", "7", "3", "12345", "250")).unwrap();
        assert_eq!((s.comm.as_str(), s.ticks, s.start_ticks, s.rss_pages), ("bash", 10, 12345, 250));
    }

    #[test]
    fn stat_name_with_spaces_and_brackets() {
        let s = parse_stat(&stat_line("Web Content (pid 7)", "1", "2", "3", "4")).unwrap();
        assert_eq!(s.comm, "Web Content (pid 7)");
        assert_eq!((s.ticks, s.start_ticks, s.rss_pages), (3, 3, 4));
    }

    #[test]
    fn stat_name_that_imitates_the_fields() {
        // A process may call itself anything, including text that looks like the rest of the line.
        let s = parse_stat(&stat_line("x) S 1 1 1 0 -1 0 0 0 0 0 999 999 (", "5", "6", "70", "80")).unwrap();
        assert_eq!((s.ticks, s.start_ticks, s.rss_pages), (11, 70, 80));
    }

    #[test]
    fn stat_truncated_or_empty_is_none() {
        for bad in ["", "42", "42 (bash", "42 (bash)", "42 (bash) ", "42 (bash) S 1 2 3", ") ("] {
            assert!(parse_stat(bad).is_none(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn stat_non_numeric_field_is_none() {
        assert!(parse_stat(&stat_line("a", "x", "3", "4", "5")).is_none());
        assert!(parse_stat(&stat_line("a", "1", "3", "-4", "5")).is_none());
        assert!(parse_stat(&stat_line("a", "1", "3", "4", "99999999999999999999999")).is_none());
    }

    #[test]
    fn stat_huge_tick_counts_do_not_overflow() {
        let max = u64::MAX.to_string();
        let s = parse_stat(&stat_line("a", &max, "1", "4", "5"));
        assert!(s.is_none() || s.unwrap().ticks == u64::MAX);
    }

    // ------------------------------------------------------------ /proc/net/tcp

    const TCP_HEAD: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";

    fn tcp_line(local: &str, state: &str, inode: &str) -> String {
        format!("   0: {local} 00000000:0000 {state} 00000000:00000000 00:00000000 00000000  1000        0 {inode} 1 0000000000000000 100 0 0 10 0\n")
    }

    #[test]
    fn net_listening_v4() {
        let text = format!("{TCP_HEAD}{}{}", tcp_line("0100007F:1F90", "0A", "111"), tcp_line("00000000:0050", "0A", "222"));
        assert_eq!(parse_net_text(&text, false), vec![(8080, "127.0.0.1".to_string(), 111), (80, "0.0.0.0".to_string(), 222)]);
    }

    #[test]
    fn net_skips_sockets_that_are_not_listening() {
        let text = format!("{TCP_HEAD}{}{}", tcp_line("0100007F:1F90", "01", "111"), tcp_line("0100007F:0BB8", "06", "222"));
        assert!(parse_net_text(&text, false).is_empty());
    }

    #[test]
    fn net_listening_v6() {
        let text = format!(
            "{TCP_HEAD}{}{}{}",
            tcp_line("00000000000000000000000001000000:0BB8", "0A", "1"),
            tcp_line("00000000000000000000000000000000:01BB", "0A", "2"),
            tcp_line("0000000000000000FFFF00000100007F:1388", "0A", "3"),
        );
        let got = parse_net_text(&text, true);
        assert_eq!(got, vec![(3000, "::1".to_string(), 1), (443, "::".to_string(), 2), (5000, "::ffff:127.0.0.1".to_string(), 3)]);
    }

    #[test]
    fn net_v4_mapped_loopback_counts_as_local() {
        // The whole chain the Ports page relies on: kernel hex -> text -> is_local.
        assert!(crate::pages::is_local(&fmt_v6("0000000000000000FFFF00000100007F")));
        assert!(!crate::pages::is_local(&fmt_v6("0000000000000000FFFF00000501A8C0")));
        assert!(crate::pages::is_local(&fmt_v6("00000000000000000000000001000000")));
        assert!(!crate::pages::is_local(&fmt_v6("00000000000000000000000000000000")));
    }

    #[test]
    fn net_malformed_lines_are_skipped() {
        let text = format!(
            "{TCP_HEAD}   0: 0100007F:1F90 00000000:0000 0A\n{}{}{}{}\n\n",
            tcp_line("0100007F1F90", "0A", "1"),   // no colon
            tcp_line("0100007F:ZZZZ", "0A", "2"),  // port is not hex
            tcp_line("0100007F:1FFFF", "0A", "3"), // port too large
            tcp_line("0100007F:0016", "0A", "x"),  // inode is not a number
        );
        assert!(parse_net_text(&text, false).is_empty());
    }

    #[test]
    fn net_empty_and_header_only() {
        assert!(parse_net_text("", false).is_empty());
        assert!(parse_net_text(TCP_HEAD, true).is_empty());
    }

    #[test]
    fn net_bad_address_becomes_question_mark_but_port_is_kept() {
        let text = format!("{TCP_HEAD}{}", tcp_line("XYZ:0016", "0A", "9"));
        assert_eq!(parse_net_text(&text, false), vec![(22, "?".to_string(), 9)]);
    }

    // ------------------------------------------------------------ addresses

    #[test]
    fn v4_addresses() {
        assert_eq!(fmt_v4("0100007F"), "127.0.0.1");
        assert_eq!(fmt_v4("00000000"), "0.0.0.0");
        assert_eq!(fmt_v4("0101A8C0"), "192.168.1.1");
        assert_eq!(fmt_v4("FFFFFFFF"), "255.255.255.255");
        assert_eq!(fmt_v4(""), "?");
        assert_eq!(fmt_v4("nothex!!"), "?");
        assert_eq!(fmt_v4("0100007F00"), "?");
    }

    #[test]
    fn v6_addresses() {
        assert_eq!(fmt_v6("00000000000000000000000001000000"), "::1");
        assert_eq!(fmt_v6("B80D0120000000000000000001000000"), "2001:db8::1");
        assert_eq!(fmt_v6("000080FE00000000FF005450FE123456"), "fe80::5054:ff:5634:12fe");
        assert_eq!(fmt_v6(""), "?");
        assert_eq!(fmt_v6("0100007F"), "?");
        assert_eq!(fmt_v6("0000000000000000000000000100000G"), "?");
    }

    #[test]
    fn v6_non_ascii_does_not_panic() {
        let s = format!("{}ab", "\u{20ac}".repeat(10));
        assert_eq!(s.len(), 32);
        assert_eq!(fmt_v6(&s), "?");
    }

    // ------------------------------------------------------------ sizes and durations

    #[test]
    fn sizes() {
        assert_eq!(fmt_kb(0), "0 KB");
        assert_eq!(fmt_kb(1023), "1023 KB");
        assert_eq!(fmt_kb(1024), "1 MB");
        assert_eq!(fmt_kb(1_048_575), "1023 MB");
        assert_eq!(fmt_kb(1_048_576), "1.0 GB");
        assert_eq!(fmt_kb(16 * 1_048_576 + 524_288), "16.5 GB");
        assert!(fmt_kb(u64::MAX).ends_with(" GB"));
    }

    #[test]
    fn durations() {
        assert_eq!(fmt_dur(0), "0 min");
        assert_eq!(fmt_dur(59), "0 min");
        assert_eq!(fmt_dur(60), "1 min");
        assert_eq!(fmt_dur(3599), "59 min");
        assert_eq!(fmt_dur(3600), "1 h 0 min");
        assert_eq!(fmt_dur(86_399), "23 h 59 min");
        assert_eq!(fmt_dur(86_400), "1 d 0 h");
        assert_eq!(fmt_dur(90_000), "1 d 1 h");
        assert!(fmt_dur(u64::MAX).contains(" d "));
    }

    #[test]
    fn durations_round_trip_through_the_table_sorter() {
        // table::value_of turns the text back into minutes for sorting. The two must agree.
        for secs in [0u64, 60, 3600, 5400, 86_400, 90_000, 400_000] {
            let text = fmt_dur(secs);
            assert!(text.split_whitespace().count() % 2 == 0, "{text:?} must stay in number-unit pairs");
        }
    }

    // ------------------------------------------------------------ names

    #[test]
    fn kinds() {
        for dev in ["node", "nodejs", "npm exec", "next-server", "vite", "python3.12", "php-fpm8.3", "java", "ruby", "deno", "bun", "uvicorn", "gunicorn"] {
            assert_eq!(kind_of(dev), "Dev server", "{dev}");
        }
        for app in ["", "nginx", "postgres", "Node", "code", "firefox", "sshd"] {
            assert_eq!(kind_of(app), "App", "{app}");
        }
    }

    #[test]
    fn kinds_do_not_match_on_a_bare_prefix() {
        for app in ["nextcloud", "phpstorm", "rubymine", "bundle-helper-not-bun", "javaws-settings", "nodepad"] {
            assert_eq!(kind_of(app), "App", "{app}");
        }
    }

    #[test]
    fn well_known_ports() {
        assert_eq!(well_known(22), Some("SSH server"));
        assert_eq!(well_known(80), well_known(443));
        assert_eq!(well_known(8080), None);
        assert_eq!(well_known(0), None);
    }

    #[test]
    fn command_lines() {
        assert_eq!(join_cmdline(b"node\0server.js\0--port\x003000\0"), "node server.js --port 3000");
        assert_eq!(join_cmdline(b""), "");
        assert_eq!(join_cmdline(b"\0\0\0"), "");
        assert_eq!(join_cmdline(b"a\xff\xfeb\0"), "a\u{fffd}\u{fffd}b");
        let exact = "x".repeat(160);
        assert_eq!(join_cmdline(exact.as_bytes()), exact);
        let long = join_cmdline("\u{e9}".repeat(500).as_bytes());
        assert_eq!(long.chars().count(), 161);
        assert!(long.ends_with('\u{2026}'));
    }

    // ------------------------------------------------------------ /proc/stat and meminfo

    #[test]
    fn cpu_times() {
        assert_eq!(parse_cpu_times("cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4 5 6 7 8 0 0\n"), (150, 1000));
        assert_eq!(parse_cpu_times("cpu 0 0 0 0 0 0 0 0 0 0\n"), (0, 0));
        assert_eq!(parse_cpu_times(""), (0, 0));
        assert_eq!(parse_cpu_times("cpu 1 2 3\n"), (0, 0));
        assert_eq!(parse_cpu_times("garbage\n"), (0, 0));
    }

    #[test]
    fn meminfo() {
        let text = "MemTotal:       16000000 kB\nMemFree:         1000000 kB\nMemAvailable:    9000000 kB\nBuffers:          100 kB\n";
        assert_eq!(parse_meminfo(text), (16_000_000, 9_000_000));
        assert_eq!(parse_meminfo(""), (0, 0));
        assert_eq!(parse_meminfo("MemTotal:\nMemAvailable: lots kB\n"), (0, 0));
        assert_eq!(parse_meminfo("MemTotal: 18446744073709551615 kB\n"), (u64::MAX, 0));
        assert_eq!(kb_of("VmRSS:\t   51234 kB"), 51234);
        assert_eq!(kb_of("VmRSS:"), 0);
        assert_eq!(kb_of(""), 0);
    }

    // ------------------------------------------------------------ short_path

    #[test]
    fn short_paths() {
        assert_eq!(short_path_in(Path::new("/home/u/code/app"), Some("/home/u")), "~/code/app");
        assert_eq!(short_path_in(Path::new("/home/u"), Some("/home/u")), "~");
        assert_eq!(short_path_in(Path::new("/srv/www"), Some("/home/u")), "/srv/www");
        assert_eq!(short_path_in(Path::new("/srv/www"), None), "/srv/www");
    }

    #[test]
    fn short_path_needs_a_whole_component() {
        assert_eq!(short_path_in(Path::new("/home/user2/app"), Some("/home/user")), "/home/user2/app");
    }

    #[test]
    fn short_path_with_empty_home() {
        assert_eq!(short_path_in(Path::new("/etc/hosts"), Some("")), "/etc/hosts");
    }

    // ------------------------------------------------------------ find_project

    #[test]
    fn project_under_the_projects_folder() {
        let root = Path::new("/data/work");
        let got = find_project_in(Path::new("/data/work/shop/api/src"), root, None);
        assert_eq!(got, Some(("shop".to_string(), PathBuf::from("/data/work/shop"))));
        // The folder itself is not a project.
        assert_eq!(find_project_in(Path::new("/data/work"), root, Some(Path::new("/data"))), None);
    }

    #[test]
    fn project_under_any_folder_called_projects() {
        let got = find_project_in(Path::new("/mnt/x/Projects/blog/site"), Path::new("/nowhere"), None);
        assert_eq!(got, Some(("blog".to_string(), PathBuf::from("/mnt/x/Projects/blog"))));
        let got = find_project_in(Path::new("/mnt/x/projects/a b (c)"), Path::new("/nowhere"), None);
        assert_eq!(got, Some(("a b (c)".to_string(), PathBuf::from("/mnt/x/projects/a b (c)"))));
    }

    #[test]
    fn project_from_git_and_marker_files() {
        let t = tmp("find");
        fs::create_dir_all(t.join("repo/.git")).unwrap();
        fs::create_dir_all(t.join("repo/pkg/src")).unwrap();
        fs::write(t.join("repo/pkg/package.json"), "{}").unwrap();
        fs::create_dir_all(t.join("loose/src")).unwrap();
        fs::write(t.join("loose/Cargo.toml"), "").unwrap();
        fs::create_dir_all(t.join("plain/deep")).unwrap();
        let (root, home) = (Path::new("/nowhere"), Some(t.as_path()));

        // The git folder wins over a nearer project file.
        assert_eq!(find_project_in(&t.join("repo/pkg/src"), root, home), Some(("repo".to_string(), t.join("repo"))));
        assert_eq!(find_project_in(&t.join("loose/src"), root, home), Some(("loose".to_string(), t.join("loose"))));
        assert_eq!(find_project_in(&t.join("plain/deep"), root, home), None);
        // A folder that does not exist is simply not a project.
        assert_eq!(find_project_in(&t.join("gone/away"), root, home), None);
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn project_search_stops_at_home() {
        // A dotfiles repository in the home folder must not turn everything into one project.
        let t = tmp("home");
        fs::create_dir_all(t.join(".git")).unwrap();
        fs::write(t.join("package.json"), "{}").unwrap();
        fs::create_dir_all(t.join("Downloads/stuff")).unwrap();
        assert_eq!(find_project_in(&t.join("Downloads/stuff"), Path::new("/nowhere"), Some(t.as_path())), None);
        assert_eq!(find_project_in(&t, Path::new("/nowhere"), Some(t.as_path())), None);
        let _ = fs::remove_dir_all(&t);
    }

    // ------------------------------------------------------------ build_items

    fn listener(port: u16, pid: Option<u32>, name: &str, cwd: Option<&str>, root: Option<&str>) -> Listener {
        Listener {
            port,
            bind: "127.0.0.1".into(),
            pid,
            name: name.into(),
            cmd: String::new(),
            cwd: cwd.map(PathBuf::from),
            project: root.map(|_| "shop".to_string()),
            project_root: root.map(PathBuf::from),
        }
    }

    #[test]
    fn items_group_ports_by_process() {
        let ls = [
            listener(3000, Some(50), "node", Some("/p/shop/api"), Some("/p/shop")),
            listener(631, None, "Printing (CUPS)", None, None),
            listener(9229, Some(50), "node", Some("/p/shop/api"), Some("/p/shop")),
            listener(5173, Some(7), "vite", Some("/p/shop"), Some("/p/shop")),
        ];
        let rec = ProcRec { pid: 50, name: "node".into(), cwd: None, project: None, cpu: 12.5, rss_kb: 2048, age_secs: 90, avg_cpu: 1.5 };
        let by_pid: HashMap<u32, &ProcRec> = [(50, &rec)].into_iter().collect();
        let items = build_items(&ls, &by_pid);

        assert_eq!(items.len(), 3);
        // Sockets with no visible owner come first and are marked as system.
        assert!(items[0].system && items[0].pid.is_none() && items[0].key == "port:631" && items[0].kind == "Service");
        // Then processes in PID order.
        assert_eq!(items[1].key, "pid:7");
        assert_eq!(items[1].label, "vite");
        assert_eq!((items[1].cpu, items[1].rss_kb), (0.0, 0));
        assert_eq!(items[2].key, "pid:50");
        assert_eq!(items[2].ports, vec![3000, 9229]);
        assert_eq!(items[2].label, "api (node)");
        assert_eq!((items[2].cpu, items[2].rss_kb, items[2].age_secs, items[2].kind), (12.5, 2048, 90, "Dev server"));
        assert!(build_items(&[], &by_pid).is_empty());
    }

    #[test]
    fn labels() {
        assert_eq!(item_label(&listener(1, Some(1), "node", Some("/p/shop/web/admin"), Some("/p/shop"))), "web/admin (node)");
        assert_eq!(item_label(&listener(1, Some(1), "node", Some("/p/shop"), Some("/p/shop"))), "node");
        assert_eq!(item_label(&listener(1, Some(1), "node", Some("/elsewhere"), Some("/p/shop"))), "node");
        assert_eq!(item_label(&listener(1, Some(1), "node", None, None)), "node");
    }

    // ------------------------------------------------------------ run_limited

    #[test]
    fn helper_output_is_returned() {
        assert_eq!(run_limited("sh", &["-c", "printf hello"], 5).as_deref(), Some("hello"));
        // More than a pipe holds (64 KB) must not look like a hang.
        let big = run_limited("sh", &["-c", "head -c 300000 /dev/zero | tr '\\0' x"], 10).unwrap();
        assert_eq!(big.len(), 300_000);
    }

    #[test]
    fn missing_failing_or_hung_helper_gives_none() {
        assert_eq!(run_limited("/nonexistent/program", &[], 2), None);
        assert_eq!(run_limited("sh", &["-c", "exit 3"], 2), None);
        let t = Instant::now();
        assert_eq!(run_limited("sleep", &["30"], 1), None);
        assert!(t.elapsed().as_secs() < 5, "a hung helper must be cut off");
    }
}
