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

/// The largest answer accepted. A list of thousands of containers is well under this; more
/// means the other end is not behaving, and reading on would only use memory.
const MAX_REPLY: u64 = 16 * 1024 * 1024;

fn request(method: &str, path: &str) -> Result<(u16, Vec<u8>), std::io::Error> {
    request_within(method, path, 8)
}

/// `request` with the read timeout in seconds. Stopping a container can take Docker 10 s,
/// so actions wait longer than queries.
fn request_within(method: &str, path: &str, secs: u64) -> Result<(u16, Vec<u8>), std::io::Error> {
    let mut s = UnixStream::connect(SOCK)?;
    s.set_read_timeout(Some(Duration::from_secs(secs)))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    let req = format!("{method} {path} HTTP/1.1\r\nHost: docker\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    s.write_all(req.as_bytes())?;
    let mut buf = Vec::new();
    s.take(MAX_REPLY).read_to_end(&mut buf)?;
    parse_response(&buf)
}

/// Splits a raw HTTP/1.1 answer into (status code, body), undoing chunked encoding.
fn parse_response(buf: &[u8]) -> Result<(u16, Vec<u8>), std::io::Error> {
    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad response"))?;
    let head = String::from_utf8_lossy(&buf[..split]).to_lowercase();
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let body = &buf[split + 4..];
    let chunked = head.lines().any(|l| l.split_once(':').is_some_and(|(k, v)| k.trim() == "transfer-encoding" && v.contains("chunked")));
    let body = if chunked { dechunk(body) } else { body.to_vec() };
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
        let Some(mut out) = parse_containers(&body) else {
            return DockerState { error: Some("Docker sent an answer Vantage Monitor couldn't read.".into()), containers: Vec::new() };
        };

        let now = Instant::now();
        let mut live_ids = Vec::new();
        for ct in out.iter_mut() {
            let id = ct.id.clone();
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
        }
        self.prev.retain(|k, _| live_ids.contains(k));
        out.sort_by(|a, b| b.running.cmp(&a.running).then(a.name.cmp(&b.name)));
        DockerState { error: None, containers: out }
    }
}

/// Reads the answer of `GET /containers/json`. None when it is not a JSON list.
/// CPU, memory and age are left at zero; `Sampler::sample` fills them from the cgroup.
fn parse_containers(body: &[u8]) -> Option<Vec<Container>> {
    let Ok(Value::Array(list)) = serde_json::from_slice::<Value>(body) else { return None };
    let mut out = Vec::new();
    for c in list {
        let id = c["Id"].as_str().unwrap_or_default().to_string();
        let name = c["Names"][0].as_str().unwrap_or_default().trim_start_matches('/').to_string();
        let mut ports: Vec<u16> = c["Ports"]
            .as_array()
            .map(|a| a.iter().filter_map(|p| p["PublicPort"].as_u64()).filter_map(|p| u16::try_from(p).ok()).collect())
            .unwrap_or_default();
        ports.sort_unstable();
        ports.dedup();
        let labels = &c["Labels"];
        out.push(Container {
            id,
            name,
            image: c["Image"].as_str().unwrap_or_default().to_string(),
            running: c["State"].as_str() == Some("running"),
            ports,
            compose: labels["com.docker.compose.project"].as_str().map(String::from),
            work_dir: labels["com.docker.compose.project.working_dir"].as_str().map(PathBuf::from),
            ..Default::default()
        });
    }
    Some(out)
}

/// Memory the way `docker stats` reports it: current usage minus reclaimable file cache.
fn read_mem_kb(cg: &str) -> u64 {
    mem_kb_of(
        &fs::read_to_string(format!("{cg}/memory.current")).unwrap_or_default(),
        &fs::read_to_string(format!("{cg}/memory.stat")).unwrap_or_default(),
    )
}

/// `current` is the text of memory.current, `stat` the text of memory.stat.
fn mem_kb_of(current: &str, stat: &str) -> u64 {
    let cur: u64 = current.trim().parse().unwrap_or(0);
    let inactive: u64 =
        stat.lines().find_map(|l| l.strip_prefix("inactive_file ").and_then(|v| v.trim().parse().ok())).unwrap_or(0);
    cur.saturating_sub(inactive) / 1024
}

pub fn read_usage_usec(cg: &str) -> Option<u64> {
    parse_usage_usec(&fs::read_to_string(format!("{cg}/cpu.stat")).ok()?)
}

/// Total CPU time in microseconds from the text of a cgroup's cpu.stat.
pub fn parse_usage_usec(text: &str) -> Option<u64> {
    text.lines().find_map(|l| l.strip_prefix("usage_usec ").and_then(|v| v.trim().parse().ok()))
}

fn action_path(id: &str, verb: &str) -> String {
    // The id goes into the request line, so it must be a plain Docker id or name. Anything
    // else is replaced by a name Docker will not know, and its "no such container" is shown.
    let plain = !id.is_empty() && !id.contains("..") && id.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
    let id = if plain { id } else { "invalid-id" };
    if verb == "stop" {
        format!("/containers/{id}/stop?t=10")
    } else {
        format!("/containers/{id}/{verb}")
    }
}

/// verb is "start" or "stop".
pub fn action(id: &str, verb: &str) -> Result<(), String> {
    match request_within("POST", &action_path(id, verb), 20) {
        Ok((204, _)) | Ok((304, _)) => Ok(()),
        Ok((code, body)) => Err(format!("Docker said {code}: {}", String::from_utf8_lossy(&body).trim())),
        Err(e) => Err(friendly_error(&e)),
    }
}

// Append to src/docker.rs (needs patches/docker.rs.diff applied first).
#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------ dechunk

    #[test]
    fn dechunk_one_and_many() {
        assert_eq!(dechunk(b"5\r\nhello\r\n0\r\n\r\n"), b"hello");
        assert_eq!(dechunk(b"3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"), b"abcde");
        assert_eq!(dechunk(b"A\r\n0123456789\r\n0\r\n\r\n"), b"0123456789");
        assert_eq!(dechunk(b"a\r\n0123456789\r\n0\r\n\r\n"), b"0123456789");
    }

    #[test]
    fn dechunk_extension_and_embedded_line_breaks() {
        assert_eq!(dechunk(b"5;name=value\r\nhello\r\n0\r\n\r\n"), b"hello");
        assert_eq!(dechunk(b"4\r\na\r\nb\r\n0\r\n\r\n"), b"a\r\nb");
    }

    #[test]
    fn dechunk_zero_length_first_chunk_is_empty() {
        assert_eq!(dechunk(b"0\r\n\r\n"), b"");
        assert_eq!(dechunk(b""), b"");
        assert_eq!(dechunk(b"\r\n"), b"");
    }

    #[test]
    fn dechunk_oversized_chunk_stops_without_reading_past_the_end() {
        assert_eq!(dechunk(b"ff\r\nshort"), b"");
        assert_eq!(dechunk(b"ffffffffffffffff\r\nabc\r\n0\r\n\r\n"), b"");
        assert_eq!(dechunk(b"fffffffffffffffffffff\r\nabc\r\n"), b"");
        // What arrived before the bad chunk is kept.
        assert_eq!(dechunk(b"2\r\nok\r\n9999\r\nxx"), b"ok");
    }

    #[test]
    fn dechunk_garbage() {
        assert_eq!(dechunk(b"zz\r\nabc\r\n"), b"");
        assert_eq!(dechunk(b"-5\r\nabc\r\n"), b"");
        assert_eq!(dechunk(b"no line break at all"), b"");
        assert_eq!(dechunk(&[0xff, 0xfe, b'\r', b'\n', 1, 2, 3]), b"");
    }

    #[test]
    fn dechunk_missing_final_line_break() {
        assert_eq!(dechunk(b"3\r\nabc"), b"abc");
        assert_eq!(dechunk(b"3\r\nabc\r\n"), b"abc");
    }

    // ------------------------------------------------------------ parse_response

    #[test]
    fn response_plain() {
        let (code, body) = parse_response(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n[]").unwrap();
        assert_eq!((code, body.as_slice()), (200, b"[]".as_slice()));
    }

    #[test]
    fn response_chunked_any_letter_case() {
        let raw = b"HTTP/1.1 200 OK\r\nTRANSFER-ENCODING: Chunked\r\n\r\n2\r\n[]\r\n0\r\n\r\n";
        assert_eq!(parse_response(raw).unwrap(), (200, b"[]".to_vec()));
    }

    #[test]
    fn response_without_a_body() {
        assert_eq!(parse_response(b"HTTP/1.1 204 No Content\r\nServer: Docker\r\n\r\n").unwrap(), (204, Vec::new()));
        assert_eq!(parse_response(b"HTTP/1.1 304 Not Modified\r\n\r\n").unwrap().0, 304);
    }

    #[test]
    fn response_that_is_not_http() {
        assert!(parse_response(b"").is_err());
        assert!(parse_response(b"HTTP/1.1 200 OK\r\nno end of headers").is_err());
        assert_eq!(parse_response(b"hello\r\n\r\nbody").unwrap(), (0, b"body".to_vec()));
        assert_eq!(parse_response(b"HTTP/1.1 abc\r\n\r\n").unwrap().0, 0);
        assert_eq!(parse_response(b"HTTP/1.1 99999\r\n\r\n").unwrap().0, 0);
    }

    #[test]
    fn response_body_is_not_mistaken_for_a_header() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 30\r\n\r\ntransfer-encoding: chunked\r\n\r\nx";
        assert_eq!(parse_response(raw).unwrap().1, b"transfer-encoding: chunked\r\n\r\nx");
    }

    #[test]
    fn response_chunked_header_without_space() {
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding:chunked\r\n\r\n2\r\n[]\r\n0\r\n\r\n";
        assert_eq!(parse_response(raw).unwrap().1, b"[]");
    }

    // ------------------------------------------------------------ parse_containers

    const LIST: &str = r#"[
      {"Id":"aaa111","Names":["/shop-db-1"],"Image":"postgres:16","State":"running",
       "Ports":[{"IP":"0.0.0.0","PrivatePort":5432,"PublicPort":5433,"Type":"tcp"},
                {"IP":"::","PrivatePort":5432,"PublicPort":5433,"Type":"tcp"},
                {"PrivatePort":9000,"Type":"tcp"},
                {"IP":"0.0.0.0","PrivatePort":80,"PublicPort":80,"Type":"tcp"}],
       "Labels":{"com.docker.compose.project":"shop","com.docker.compose.project.working_dir":"/home/u/Projects/shop"}},
      {"Id":"bbb222","Names":["/old (copy) one"],"Image":"sha256:0123","State":"exited","Ports":[],"Labels":{}}
    ]"#;

    #[test]
    fn containers_typical_answer() {
        let v = parse_containers(LIST.as_bytes()).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].id.as_str(), v[0].name.as_str(), v[0].image.as_str(), v[0].running), ("aaa111", "shop-db-1", "postgres:16", true));
        // Sorted, without the duplicate IPv4/IPv6 entry and without the unpublished port.
        assert_eq!(v[0].ports, vec![80, 5433]);
        assert_eq!(v[0].compose.as_deref(), Some("shop"));
        assert_eq!(v[0].work_dir, Some(PathBuf::from("/home/u/Projects/shop")));
        assert_eq!((v[1].name.as_str(), v[1].running), ("old (copy) one", false));
        assert!(v[1].ports.is_empty() && v[1].compose.is_none() && v[1].work_dir.is_none());
        // Nothing is measured here: numbers stay at zero until the cgroup is read.
        assert_eq!((v[0].cpu, v[0].mem_kb, v[0].age_secs, v[0].avg_cpu), (0.0, 0, 0, 0.0));
    }

    #[test]
    fn containers_not_a_list() {
        assert!(parse_containers(br#"{"message":"page not found"}"#).is_none());
        assert!(parse_containers(b"").is_none());
        assert!(parse_containers(b"[{\"Id\":").is_none());
        assert!(parse_containers(b"<html>502 Bad Gateway</html>").is_none());
        assert!(parse_containers(&[0xff, 0xfe, 0x00]).is_none());
        assert_eq!(parse_containers(b"[]").unwrap().len(), 0);
    }

    #[test]
    fn containers_missing_or_wrong_typed_fields() {
        let v = parse_containers(br#"[{}, 7, null, {"Id":5,"Names":[],"State":"Running","Ports":"none","Labels":null}]"#).unwrap();
        assert_eq!(v.len(), 4);
        for c in &v {
            assert!(c.id.is_empty() && c.name.is_empty() && !c.running && c.ports.is_empty() && c.compose.is_none());
        }
    }

    #[test]
    fn containers_only_running_counts_as_running() {
        for state in ["created", "restarting", "paused", "exited", "dead", "removing", ""] {
            let v = parse_containers(format!(r#"[{{"Id":"x","State":"{state}"}}]"#).as_bytes()).unwrap();
            assert!(!v[0].running, "{state}");
        }
    }

    #[test]
    fn containers_large_answer() {
        let one = r#"{"Id":"0123456789abcdef","Names":["/n"],"Image":"i","State":"running","Ports":[{"PublicPort":8080}],"Labels":{}}"#;
        let body = format!("[{}]", vec![one; 5000].join(","));
        assert_eq!(parse_containers(body.as_bytes()).unwrap().len(), 5000);
    }

    #[test]
    fn containers_port_out_of_range_is_dropped() {
        let v = parse_containers(br#"[{"Id":"x","State":"running","Ports":[{"PublicPort":70000},{"PublicPort":443}]}]"#).unwrap();
        assert_eq!(v[0].ports, vec![443]);
    }

    // ------------------------------------------------------------ cgroup files

    #[test]
    fn cgroup_memory() {
        assert_eq!(mem_kb_of("1048576\n", "anon 5\ninactive_file 524288\nactive_file 1\n"), 512);
        assert_eq!(mem_kb_of("1048576\n", ""), 1024);
        // More cache than usage must not go below zero.
        assert_eq!(mem_kb_of("100\n", "inactive_file 99999\n"), 0);
        assert_eq!(mem_kb_of("", ""), 0);
        assert_eq!(mem_kb_of("max\n", "inactive_file x\n"), 0);
        assert_eq!(mem_kb_of("18446744073709551615", "inactive_file 0"), u64::MAX / 1024);
    }

    #[test]
    fn cgroup_cpu() {
        assert_eq!(parse_usage_usec("usage_usec 123456\nuser_usec 100000\nsystem_usec 23456\n"), Some(123456));
        assert_eq!(parse_usage_usec("user_usec 1\n"), None);
        assert_eq!(parse_usage_usec("usage_usec lots\n"), None);
        assert_eq!(parse_usage_usec("usage_usec -1\n"), None);
        assert_eq!(parse_usage_usec(""), None);
    }

    // ------------------------------------------------------------ messages and paths

    #[test]
    fn errors_are_explained() {
        use std::io::{Error, ErrorKind};
        assert!(friendly_error(&Error::from(ErrorKind::NotFound)).contains("isn't installed or isn't running"));
        assert!(friendly_error(&Error::from(ErrorKind::PermissionDenied)).contains("docker group"));
        assert!(friendly_error(&Error::new(ErrorKind::TimedOut, "took too long")).contains("took too long"));
    }

    #[test]
    fn action_paths() {
        assert_eq!(action_path("abc", "stop"), "/containers/abc/stop?t=10");
        assert_eq!(action_path("abc", "start"), "/containers/abc/start");
        assert_eq!(action_path("abc", "kill"), "/containers/abc/kill");
        assert_eq!(action_path("abc", "restart"), "/containers/abc/restart");
    }

    #[test]
    fn action_path_rejects_ids_that_are_not_plain() {
        for bad in ["a b", "a\r\nX-Injected: 1", "../../version?", ""] {
            let p = action_path(bad, "start");
            assert!(!p.contains(' ') && !p.contains('\r') && !p.contains("..") && p != "/containers//start", "{p:?}");
        }
    }
}
