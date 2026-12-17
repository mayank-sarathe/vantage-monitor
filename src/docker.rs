//! Docker, read through its local socket. CPU and memory come from the kernel's cgroup
//! files, so listing containers costs one cheap request and needs no per-container call.

use crate::collect::proc_age;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SOCK: &str = "/var/run/docker.sock";

#[derive(Clone, Default)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub running: bool,
    pub ports: Vec<u16>,
    pub compose: Option<String>,
    pub work_dir: Option<PathBuf>,
    pub cpu: f32,
    pub mem_kb: u64,
    pub age_secs: u64,
    pub avg_cpu: f32,
}

#[derive(Clone, Default)]
pub struct DockerState {
    pub error: Option<String>,
    pub containers: Vec<Container>,
}

fn request(method: &str, path: &str) -> Result<(u16, Vec<u8>), std::io::Error> {
    let mut s = UnixStream::connect(SOCK)?;
    s.set_read_timeout(Some(Duration::from_secs(8)))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    let req = format!("{method} {path} HTTP/1.1\r\nHost: docker\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    s.write_all(req.as_bytes())?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf)?;
    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad response"))?;
    let head = String::from_utf8_lossy(&buf[..split]).to_lowercase();
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let body = &buf[split + 4..];
    let body = if head.contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_vec() };
    Ok((status, body))
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(nl) = b.windows(2).position(|w| w == b"\r\n") else { break };
        let size_txt = String::from_utf8_lossy(&b[..nl]);
        let size = usize::from_str_radix(size_txt.split(';').next().unwrap_or("0").trim(), 16).unwrap_or(0);
        b = &b[nl + 2..];
        if size == 0 || b.len() < size {
            break;
        }
        out.extend_from_slice(&b[..size]);
        b = b.get(size + 2..).unwrap_or(&[]);
    }
    out
}

fn friendly_error(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "Docker isn't installed or isn't running.".into(),
        std::io::ErrorKind::PermissionDenied => "Your user can't use Docker. Add it to the docker group.".into(),
        _ => format!("Couldn't talk to Docker: {e}"),
    }
}

pub struct Sampler {
    prev: HashMap<String, (u64, Instant)>,
}

impl Sampler {
    pub fn new() -> Self {
        Sampler { prev: HashMap::new() }
    }

    pub fn sample(&mut self) -> DockerState {
        let (status, body) = match request("GET", "/containers/json?all=1") {
            Ok(r) => r,
            Err(e) => return DockerState { error: Some(friendly_error(&e)), containers: Vec::new() },
        };
        if status != 200 {
            return DockerState { error: Some(format!("Docker answered with status {status}.")), containers: Vec::new() };
        }
        let Ok(Value::Array(list)) = serde_json::from_slice::<Value>(&body) else {
            return DockerState { error: Some("Docker sent an answer Vantage couldn't read.".into()), containers: Vec::new() };
        };

        let now = Instant::now();
        let mut out = Vec::new();
        let mut live_ids = Vec::new();
        for c in list {
            let id = c["Id"].as_str().unwrap_or_default().to_string();
            let name = c["Names"][0].as_str().unwrap_or_default().trim_start_matches('/').to_string();
            let mut ports: Vec<u16> = c["Ports"]
                .as_array()
                .map(|a| a.iter().filter_map(|p| p["PublicPort"].as_u64()).map(|p| p as u16).collect())
                .unwrap_or_default();
            ports.sort_unstable();
            ports.dedup();
            let labels = &c["Labels"];
            let mut ct = Container {
                id: id.clone(),
                name,
                image: c["Image"].as_str().unwrap_or_default().to_string(),
                running: c["State"].as_str() == Some("running"),
                ports,
                compose: labels["com.docker.compose.project"].as_str().map(String::from),
                work_dir: labels["com.docker.compose.project.working_dir"].as_str().map(PathBuf::from),
                ..Default::default()
            };
            if ct.running {
                live_ids.push(id.clone());
                let cg = format!("/sys/fs/cgroup/system.slice/docker-{id}.scope");
                ct.mem_kb = read_mem_kb(&cg);
                if let Some(usec) = read_usage_usec(&cg) {
                    if let Some((p, t)) = self.prev.get(&id) {
                        let dt = now.duration_since(*t).as_secs_f64();
                        if dt > 0.0 {
                            ct.cpu = (usec.saturating_sub(*p) as f64 / 1e6 / dt * 100.0) as f32;
                        }
                    }
                    self.prev.insert(id.clone(), (usec, now));
                    let first_pid = fs::read_to_string(format!("{cg}/cgroup.procs"))
                        .ok()
                        .and_then(|s| s.lines().next().and_then(|l| l.parse::<u32>().ok()));
                    if let Some(age) = first_pid.and_then(proc_age) {
                        ct.age_secs = age;
                        if age > 1 {
                            ct.avg_cpu = (usec as f64 / 1e6 / age as f64 * 100.0) as f32;
                        }
                    }
                }
            }
            out.push(ct);
        }
        self.prev.retain(|k, _| live_ids.contains(k));
        out.sort_by(|a, b| b.running.cmp(&a.running).then(a.name.cmp(&b.name)));
        DockerState { error: None, containers: out }
    }
}

/// Memory the way `docker stats` reports it: current usage minus reclaimable file cache.
fn read_mem_kb(cg: &str) -> u64 {
    let cur: u64 = fs::read_to_string(format!("{cg}/memory.current"))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    let inactive: u64 = fs::read_to_string(format!("{cg}/memory.stat"))
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| l.strip_prefix("inactive_file ").and_then(|v| v.trim().parse().ok()))
        })
        .unwrap_or(0);
    cur.saturating_sub(inactive) / 1024
}

pub fn read_usage_usec(cg: &str) -> Option<u64> {
    fs::read_to_string(format!("{cg}/cpu.stat"))
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("usage_usec ").and_then(|v| v.trim().parse().ok()))
}

/// verb is "start" or "stop".
pub fn action(id: &str, verb: &str) -> Result<(), String> {
    let path = if verb == "stop" { format!("/containers/{id}/stop?t=10") } else { format!("/containers/{id}/{verb}") };
    match request("POST", &path) {
        Ok((204, _)) | Ok((304, _)) => Ok(()),
        Ok((code, body)) => Err(format!("Docker said {code}: {}", String::from_utf8_lossy(&body).trim())),
        Err(e) => Err(friendly_error(&e)),
    }
}
