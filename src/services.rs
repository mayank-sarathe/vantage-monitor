//! systemd services. CPU, memory and task counts come from each service's cgroup
//! (readable without root). Descriptions and "starts at boot" come from systemctl.

use crate::docker::read_usage_usec;
use std::collections::HashMap;
use std::fs;
use std::process::Command;
use std::time::Instant;

#[derive(Clone, Default)]
pub struct Service {
    pub unit: String,
    pub desc: String,
    pub boot: String,
    pub cpu: f32,
    pub mem_kb: u64,
    pub tasks: usize,
}

/// Unit name to description, from `systemctl list-units --plain --no-legend`.
fn parse_units(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() >= 5 {
            out.insert(f[0].to_string(), f[4..].join(" "));
        }
    }
    out
}

/// Unit name to state ("enabled", "disabled", "static", ...), from `systemctl list-unit-files`.
fn parse_unit_files(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() >= 2 {
            out.insert(f[0].to_string(), f[1].to_string());
        }
    }
    out
}

/// Bytes of page cache and reclaimable kernel cache in the text of a cgroup's memory.stat.
fn reclaimable_bytes(stat: &str) -> u64 {
    stat.lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(k, _)| matches!(*k, "inactive_file" | "active_file" | "slab_reclaimable"))
        .filter_map(|(_, v)| v.trim().parse::<u64>().ok())
        .sum()
}

pub struct Sampler {
    prev: HashMap<String, (u64, Instant)>,
    desc: HashMap<String, String>,
    boot: HashMap<String, String>,
    meta_at: Option<Instant>,
}

impl Sampler {
    pub fn new() -> Self {
        Sampler { prev: HashMap::new(), desc: HashMap::new(), boot: HashMap::new(), meta_at: None }
    }

    fn refresh_meta(&mut self) {
        if let Some(t) = self.meta_at {
            if t.elapsed().as_secs() < 30 {
                return;
            }
        }
        self.meta_at = Some(Instant::now());
        if let Ok(o) = Command::new("systemctl")
            .args(["list-units", "--type=service", "--state=running", "--no-legend", "--plain", "--no-pager"])
            .output()
        {
            self.desc = parse_units(&String::from_utf8_lossy(&o.stdout));
        }
        if let Ok(o) = Command::new("systemctl")
            .args(["list-unit-files", "--type=service", "--no-legend", "--plain", "--no-pager"])
            .output()
        {
            self.boot = parse_unit_files(&String::from_utf8_lossy(&o.stdout));
        }
    }

    pub fn sample(&mut self) -> Vec<Service> {
        self.refresh_meta();
        let now = Instant::now();
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir("/sys/fs/cgroup/system.slice") else { return out };
        let mut live = Vec::new();
        for e in rd.flatten() {
            let unit = e.file_name().to_string_lossy().into_owned();
            if !unit.ends_with(".service") {
                continue;
            }
            let cg = e.path().to_string_lossy().into_owned();
            // memory.current includes page cache and reclaimable kernel cache, which the kernel frees
            // on demand. They are not the service's own use, so they are left out.
            let current = fs::read_to_string(format!("{cg}/memory.current")).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
            let file_cache = reclaimable_bytes(&fs::read_to_string(format!("{cg}/memory.stat")).unwrap_or_default());
            let mem_kb = current.saturating_sub(file_cache) / 1024;
            let tasks = fs::read_to_string(format!("{cg}/cgroup.procs")).map(|s| s.lines().count()).unwrap_or(0);
            if tasks == 0 {
                continue;
            }
            let mut cpu = 0.0;
            if let Some(usec) = read_usage_usec(&cg) {
                if let Some((p, t)) = self.prev.get(&unit) {
                    let dt = now.duration_since(*t).as_secs_f64();
                    if dt > 0.0 {
                        cpu = (usec.saturating_sub(*p) as f64 / 1e6 / dt * 100.0) as f32;
                    }
                }
                self.prev.insert(unit.clone(), (usec, now));
            }
            live.push(unit.clone());
            out.push(Service {
                desc: self.desc.get(&unit).cloned().unwrap_or_default(),
                boot: self.boot.get(&unit).cloned().unwrap_or_default(),
                unit,
                cpu,
                mem_kb,
                tasks,
            });
        }
        self.prev.retain(|k, _| live.contains(k));
        out.sort_by(|a, b| b.mem_kb.cmp(&a.mem_kb));
        out
    }
}

// Append to src/services.rs (needs patches/services.rs.diff applied first).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units() {
        let text = "cron.service            loaded active running Regular background program processing daemon\n\
                    docker.service          loaded active running Docker Application Container Engine\n\
                    user@1000.service       loaded active running User Manager for UID 1000\n";
        let m = parse_units(text);
        assert_eq!(m.len(), 3);
        assert_eq!(m["cron.service"], "Regular background program processing daemon");
        assert_eq!(m["user@1000.service"], "User Manager for UID 1000");
    }

    #[test]
    fn units_short_or_empty_lines_are_skipped() {
        assert!(parse_units("").is_empty());
        assert!(parse_units("\n\n   \n").is_empty());
        assert!(parse_units("cron.service loaded active running\n").is_empty());
    }

    #[test]
    fn unit_files() {
        let m = parse_unit_files("cron.service enabled enabled\nfoo.service static -\nbar.service disabled enabled\n\nlonely\n");
        assert_eq!(m.len(), 3);
        assert_eq!((m["cron.service"].as_str(), m["foo.service"].as_str(), m["bar.service"].as_str()), ("enabled", "static", "disabled"));
        assert!(parse_unit_files("").is_empty());
    }

    #[test]
    fn reclaimable_memory() {
        let stat = "anon 4096\nfile 99\ninactive_anon 7\nactive_file 1000\ninactive_file 2000\nslab_reclaimable 300\nslab_unreclaimable 5\n";
        assert_eq!(reclaimable_bytes(stat), 3300);
        assert_eq!(reclaimable_bytes(""), 0);
        assert_eq!(reclaimable_bytes("inactive_file lots\nactive_file -4\nnospace\n"), 0);
    }
}
