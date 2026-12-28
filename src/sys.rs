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

/// (user %, system %, busy % of each core) between two readings of the "cpu" lines of /proc/stat.
/// The first entry of each reading is the whole machine; the rest are the cores.
fn cpu_split(prev: &[Ticks], now: &[Ticks]) -> (f32, f32, Vec<f32>) {
    let (mut user, mut system, mut cores) = (0.0, 0.0, Vec::new());
    if prev.len() == now.len() {
        for (i, (n, p)) in now.iter().zip(prev).enumerate() {
            let dt = n.3.saturating_sub(p.3) as f32;
            if dt <= 0.0 {
                if i > 0 {
                    cores.push(0.0);
                }
                continue;
            }
            if i == 0 {
                user = n.0.saturating_sub(p.0) as f32 / dt * 100.0;
                system = n.1.saturating_sub(p.1) as f32 / dt * 100.0;
            } else {
                cores.push((1.0 - n.2.saturating_sub(p.2) as f32 / dt).clamp(0.0, 1.0) * 100.0);
            }
        }
    } else {
        cores = vec![0.0; now.len().saturating_sub(1)];
    }
    (user, system, cores)
}

/// Fills the memory and swap fields from the text of /proc/meminfo.
fn fill_mem(s: &mut Sys, mem: &str) {
    let get = |key: &str| -> u64 {
        mem.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
            .unwrap_or(0)
    };
    s.total_kb = get("MemTotal:");
    // Without a MemAvailable line (a cut-short read), estimate it from free plus cache
    // rather than reporting every byte as used.
    let has_avail = mem.lines().any(|l| l.starts_with("MemAvailable:"));
    let avail = if has_avail { get("MemAvailable:") } else { (get("MemFree:") + get("Cached:") + get("Buffers:")).min(get("MemTotal:")) };
    s.used_kb = s.total_kb.saturating_sub(avail);
    s.cache_kb = (get("Cached:") + get("Buffers:") + get("SReclaimable:")).min(avail);
    s.free_kb = avail.saturating_sub(s.cache_kb);
    s.swap_total_kb = get("SwapTotal:");
    s.swap_used_kb = s.swap_total_kb.saturating_sub(get("SwapFree:"));
}

/// (total KB, used KB) from the output of `df -Pk /`.
fn parse_df(text: &str) -> Option<(u64, u64)> {
    let f: Vec<&str> = text.lines().nth(1)?.split_whitespace().collect();
    if f.len() < 4 {
        return None;
    }
    Some((f[1].parse().unwrap_or(0), f[2].parse().unwrap_or(0)))
}

/// PRETTY_NAME from the text of /etc/os-release.
fn parse_os_name(text: &str) -> Option<String> {
    text.lines().find(|l| l.starts_with("PRETTY_NAME=")).map(|l| l[12..].trim_matches('"').to_string())
}

impl Sampler {
    pub fn sample(&mut self) -> Sys {
        let mut s = Sys::default();
        let stat = fs::read_to_string("/proc/stat").unwrap_or_default();
        let now: Vec<Ticks> = stat.lines().take_while(|l| l.starts_with("cpu")).filter_map(parse_line).collect();
        (s.user, s.system, s.cores) = cpu_split(&self.prev, &now);
        self.prev = now;

        s.load1 = fs::read_to_string("/proc/loadavg").ok().and_then(|t| t.split_whitespace().next()?.parse().ok()).unwrap_or(0.0);
        s.uptime_secs = fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0) as u64;

        fill_mem(&mut s, &fs::read_to_string("/proc/meminfo").unwrap_or_default());

        // Disk use changes slowly, so ask only once a minute.
        if self.tick % 20 == 0 {
            // Cut off after two seconds: a stuck mount must not freeze the window.
            if let Some(d) = crate::collect::run_limited("df", &["-Pk", "/"], 2).and_then(|t| parse_df(&t)) {
                self.disk = d;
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
    fs::read_to_string("/etc/os-release").ok().and_then(|t| parse_os_name(&t)).unwrap_or_else(|| "Linux".into())
}

// Append to src/sys.rs (needs patches/sys.rs.diff applied first).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_line() {
        // user nice system idle iowait irq softirq steal
        assert_eq!(parse_line("cpu  10 20 30 40 50 60 70 80 0 0"), Some((30, 160, 90, 360)));
        assert_eq!(parse_line("cpu7 1 1 1 1 1 1 1 1"), Some((2, 3, 2, 8)));
        assert_eq!(parse_line("cpu 1 2 3 4 5 6 7"), None);
        assert_eq!(parse_line("cpu 1 2 x 4 5 6 7 8 9 10"), None);
        assert_eq!(parse_line(""), None);
    }

    #[test]
    fn split_between_two_readings() {
        let prev = [(0, 0, 0, 0), (0, 0, 0, 0), (0, 0, 0, 0)];
        let now = [(50, 25, 125, 200), (40, 10, 50, 100), (10, 15, 75, 100)];
        let (user, system, cores) = cpu_split(&prev, &now);
        assert_eq!((user, system), (25.0, 12.5));
        assert_eq!(cores, vec![50.0, 25.0]);
    }

    #[test]
    fn split_first_reading_and_hotplug() {
        // Nothing to compare with yet: zeros, one per core, never a made-up number.
        assert_eq!(cpu_split(&[], &[(1, 1, 1, 3), (1, 1, 1, 3), (1, 1, 1, 3)]), (0.0, 0.0, vec![0.0, 0.0]));
        // A core appeared or went away between readings.
        assert_eq!(cpu_split(&[(1, 1, 1, 3), (1, 1, 1, 3)], &[(2, 2, 2, 6)]), (0.0, 0.0, vec![]));
        assert_eq!(cpu_split(&[], &[]), (0.0, 0.0, vec![]));
    }

    #[test]
    fn split_no_time_passed_or_counters_went_back() {
        let same = [(5, 5, 5, 15), (5, 5, 5, 15)];
        assert_eq!(cpu_split(&same, &same), (0.0, 0.0, vec![0.0]));
        // After suspend some kernels report smaller numbers. No panic, no negative load.
        let (user, system, cores) = cpu_split(&[(90, 90, 90, 270), (90, 90, 90, 270)], &[(1, 1, 1, 3), (1, 1, 1, 3)]);
        assert_eq!((user, system, cores), (0.0, 0.0, vec![0.0]));
    }

    #[test]
    fn split_stays_between_0_and_100() {
        // Idle went up more than the total (inconsistent reading): clamp, don't go negative.
        let (_, _, cores) = cpu_split(&[(0, 0, 0, 0), (0, 0, 0, 0)], &[(0, 0, 500, 100), (0, 0, 500, 100)]);
        assert_eq!(cores, vec![0.0]);
        let (_, _, cores) = cpu_split(&[(0, 0, 0, 0), (0, 0, 0, 0)], &[(100, 0, 0, 100), (100, 0, 0, 100)]);
        assert_eq!(cores, vec![100.0]);
    }

    const MEMINFO: &str = "MemTotal:       16000000 kB\nMemFree:         1000000 kB\nMemAvailable:    9000000 kB\nBuffers:          500000 kB\nCached:          3000000 kB\nSwapCached:        77777 kB\nSwapTotal:       2000000 kB\nSwapFree:        1500000 kB\nSReclaimable:     500000 kB\n";

    #[test]
    fn memory() {
        let mut s = Sys::default();
        fill_mem(&mut s, MEMINFO);
        assert_eq!(s.total_kb, 16_000_000);
        assert_eq!(s.used_kb, 7_000_000);
        // Cached + Buffers + SReclaimable, and "SwapCached" must not be read as "Cached".
        assert_eq!(s.cache_kb, 4_000_000);
        assert_eq!(s.free_kb, 5_000_000);
        assert_eq!((s.swap_total_kb, s.swap_used_kb), (2_000_000, 500_000));
        // The three parts always add up to the total.
        assert_eq!(s.used_kb + s.cache_kb + s.free_kb, s.total_kb);
    }

    #[test]
    fn memory_cache_larger_than_available() {
        let mut s = Sys::default();
        fill_mem(&mut s, "MemTotal: 1000 kB\nMemAvailable: 100 kB\nCached: 900 kB\n");
        assert_eq!((s.used_kb, s.cache_kb, s.free_kb), (900, 100, 0));
    }

    #[test]
    fn memory_empty_or_broken() {
        let mut s = Sys::default();
        fill_mem(&mut s, "");
        assert_eq!((s.total_kb, s.used_kb, s.cache_kb, s.free_kb, s.swap_total_kb, s.swap_used_kb), (0, 0, 0, 0, 0, 0));
        // Available larger than total, swap free larger than swap total: no underflow.
        fill_mem(&mut s, "MemTotal: 10 kB\nMemAvailable: 99 kB\nSwapTotal: 1 kB\nSwapFree: 5 kB\nCached: junk kB\n");
        assert_eq!((s.used_kb, s.swap_used_kb), (0, 0));
    }

    #[test]
    fn memory_without_available_is_not_reported_as_full() {
        let mut s = Sys::default();
        fill_mem(&mut s, "MemTotal: 16000000 kB\nMemFree: 8000000 kB\n");
        assert!(s.used_kb < s.total_kb);
    }

    #[test]
    fn disk() {
        let out = "Filesystem     1024-blocks      Used Available Capacity Mounted on\n/dev/nvme0n1p2   490617784 210000000 255621456      46% /\n";
        assert_eq!(parse_df(out), Some((490_617_784, 210_000_000)));
        assert_eq!(parse_df("Filesystem 1024-blocks Used Available Capacity Mounted on\n"), None);
        assert_eq!(parse_df(""), None);
        assert_eq!(parse_df("head\nonly three fields\n"), None);
        assert_eq!(parse_df("head\n/dev/x - - - - /\n"), Some((0, 0)));
    }

    #[test]
    fn os_names() {
        assert_eq!(parse_os_name("NAME=\"Zorin OS\"\nPRETTY_NAME=\"Zorin OS 18\"\nID=zorin\n").as_deref(), Some("Zorin OS 18"));
        assert_eq!(parse_os_name("PRETTY_NAME=Arch Linux\n").as_deref(), Some("Arch Linux"));
        assert_eq!(parse_os_name("PRETTY_NAME=\n").as_deref(), Some(""));
        assert_eq!(parse_os_name("NAME=x\n"), None);
        assert_eq!(parse_os_name(""), None);
    }
}
