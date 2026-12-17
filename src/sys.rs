//! Whole-machine details for the overview cards: CPU split and per-core load,
//! load average, memory breakdown, swap and uptime. All read from /proc.

use std::fs;

#[derive(Default, Clone)]
pub struct Sys {
    /// Share of CPU time spent in programs and in the kernel, in percent.
    pub user: f32,
    pub system: f32,
    /// Busy percent of each core.
    pub cores: Vec<f32>,
    pub load1: f32,
    pub total_kb: u64,
    /// Memory programs are really using.
    pub used_kb: u64,
    /// File cache the kernel can hand back at any time.
    pub cache_kb: u64,
    pub free_kb: u64,
    pub swap_total_kb: u64,
    pub swap_used_kb: u64,
    pub uptime_secs: u64,
    /// The root filesystem.
    pub disk_total_kb: u64,
    pub disk_used_kb: u64,
}

/// (user, system, idle, total) ticks of one /proc/stat line.
type Ticks = (u64, u64, u64, u64);

#[derive(Default)]
pub struct Sampler {
    prev: Vec<Ticks>,
    disk: (u64, u64),
    tick: u32,
}

fn parse_line(l: &str) -> Option<Ticks> {
    let v: Vec<u64> = l.split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 8 {
        return None;
    }
    Some((v[0] + v[1], v[2] + v[5] + v[6], v[3] + v[4], v.iter().sum()))
}

impl Sampler {
    pub fn sample(&mut self) -> Sys {
        let mut s = Sys::default();
        let stat = fs::read_to_string("/proc/stat").unwrap_or_default();
        let now: Vec<Ticks> = stat.lines().take_while(|l| l.starts_with("cpu")).filter_map(parse_line).collect();
        if self.prev.len() == now.len() {
            for (i, (n, p)) in now.iter().zip(&self.prev).enumerate() {
                let dt = n.3.saturating_sub(p.3) as f32;
                if dt <= 0.0 {
                    if i > 0 {
                        s.cores.push(0.0);
                    }
                    continue;
                }
                if i == 0 {
                    s.user = n.0.saturating_sub(p.0) as f32 / dt * 100.0;
                    s.system = n.1.saturating_sub(p.1) as f32 / dt * 100.0;
                } else {
                    s.cores.push((1.0 - n.2.saturating_sub(p.2) as f32 / dt).clamp(0.0, 1.0) * 100.0);
                }
            }
        } else {
            s.cores = vec![0.0; now.len().saturating_sub(1)];
        }
        self.prev = now;

        s.load1 = fs::read_to_string("/proc/loadavg").ok().and_then(|t| t.split_whitespace().next()?.parse().ok()).unwrap_or(0.0);
        s.uptime_secs = fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0) as u64;

        let mem = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let get = |key: &str| -> u64 {
            mem.lines()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
                .unwrap_or(0)
        };
        s.total_kb = get("MemTotal:");
        let avail = get("MemAvailable:");
        s.used_kb = s.total_kb.saturating_sub(avail);
        s.cache_kb = (get("Cached:") + get("Buffers:") + get("SReclaimable:")).min(avail);
        s.free_kb = avail.saturating_sub(s.cache_kb);
        s.swap_total_kb = get("SwapTotal:");
        s.swap_used_kb = s.swap_total_kb.saturating_sub(get("SwapFree:"));

        // Disk use changes slowly, so ask only once a minute.
        if self.tick % 20 == 0 {
            if let Ok(out) = std::process::Command::new("df").args(["-Pk", "/"]).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(f) = text.lines().nth(1).map(|l| l.split_whitespace().collect::<Vec<_>>()) {
                    if f.len() >= 4 {
                        self.disk = (f[1].parse().unwrap_or(0), f[2].parse().unwrap_or(0));
                    }
                }
            }
        }
        self.tick = self.tick.wrapping_add(1);
        s.disk_total_kb = self.disk.0;
        s.disk_used_kb = self.disk.1;
        s
    }
}

/// The distribution's display name, such as "Zorin OS 18".
pub fn os_name() -> String {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("PRETTY_NAME=")).map(|l| l[12..].trim_matches('"').to_string()))
        .unwrap_or_else(|| "Linux".into())
}
