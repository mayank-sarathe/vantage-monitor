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
                let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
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
    let f: Vec<&str> = stat.get(r + 2..)?.split_whitespace().collect();
    if f.len() < 22 {
        return None;
    }
    Some(Stat {
        comm: stat[l + 1..r].to_string(),
        ticks: f[11].parse::<u64>().ok()? + f[12].parse::<u64>().ok()?,
        start_ticks: f[19].parse().ok()?,
        rss_pages: f[21].parse().ok()?,
    })
}

/// How long a process has been running, in seconds.
pub fn proc_age(pid: u32) -> Option<u64> {
    let st = parse_stat(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)?;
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
    // The configured projects directory comes first, whatever it is called.
    let root = crate::projects::projects_root();
    if let Ok(rest) = cwd.strip_prefix(&root) {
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
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut git: Option<&Path> = None;
    let mut marker: Option<&Path> = None;
    for a in cwd.ancestors() {
        if a == Path::new("/") || Some(a) == home.as_deref() {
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
pub fn kind_of(name: &str) -> &'static str {
    const PREFIXES: [&str; 12] = [
        "node", "npm", "next", "vite", "python", "php", "java", "ruby", "deno", "bun", "uvicorn", "gunicorn",
    ];
    if PREFIXES.iter().any(|p| name.starts_with(p)) {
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
    if hex.len() != 32 {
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
    let Some(line) = t.lines().next() else { return (0, 0) };
    let v: Vec<u64> = line.split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 {
        return (0, 0);
    }
    let total: u64 = v.iter().sum();
    (total.saturating_sub(v[3] + v[4]), total)
}

fn read_meminfo() -> (u64, u64) {
    let mut total = 0;
    let mut avail = 0;
    if let Ok(t) = fs::read_to_string("/proc/meminfo") {
        for l in t.lines() {
            if l.starts_with("MemTotal:") {
                total = kb_of(l);
            } else if l.starts_with("MemAvailable:") {
                avail = kb_of(l);
            }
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
    let s = p.to_string_lossy().into_owned();
    match std::env::var("HOME") {
        Ok(h) if s.starts_with(&h) => format!("~{}", &s[h.len()..]),
        _ => s,
    }
}
