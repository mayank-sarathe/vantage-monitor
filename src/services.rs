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
            self.desc.clear();
            for l in String::from_utf8_lossy(&o.stdout).lines() {
                let f: Vec<&str> = l.split_whitespace().collect();
                if f.len() >= 5 {
                    self.desc.insert(f[0].to_string(), f[4..].join(" "));
                }
            }
        }
        if let Ok(o) = Command::new("systemctl")
            .args(["list-unit-files", "--type=service", "--no-legend", "--plain", "--no-pager"])
            .output()
        {
            self.boot.clear();
            for l in String::from_utf8_lossy(&o.stdout).lines() {
                let f: Vec<&str> = l.split_whitespace().collect();
                if f.len() >= 2 {
                    self.boot.insert(f[0].to_string(), f[1].to_string());
                }
            }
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
            let file_cache: u64 = fs::read_to_string(format!("{cg}/memory.stat"))
                .map(|s| {
                    s.lines()
                        .filter_map(|l| l.split_once(' '))
                        .filter(|(k, _)| matches!(*k, "inactive_file" | "active_file" | "slab_reclaimable"))
                        .filter_map(|(_, v)| v.trim().parse::<u64>().ok())
                        .sum()
                })
                .unwrap_or(0);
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
