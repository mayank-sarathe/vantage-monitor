//! Your projects: folders under the projects directory, and how to start each one.
//! Vantage only offers "Run" where it finds a command it understands:
//! a package.json script (dev, start or start:dev) or a docker compose file.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, PartialEq)]
pub enum Kind {
    Npm(String),
    Compose,
}

#[derive(Clone)]
pub struct Spec {
    pub label: String,
    pub dir: PathBuf,
    pub kind: Kind,
}

#[derive(Clone)]
pub struct Project {
    pub name: String,
    pub root: PathBuf,
    pub specs: Vec<Spec>,
}

const SKIP: [&str; 9] = ["node_modules", "target", "dist", "build", "venv", ".venv", "__pycache__", "vendor", "coverage"];
const COMPOSE_FILES: [&str; 4] = ["docker-compose.yml", "docker-compose.yaml", "compose.yml", "compose.yaml"];
const MAX_SPECS: usize = 16;

pub fn projects_root() -> PathBuf {
    if let Some(p) = std::env::var_os("VANTAGE_PROJECTS") {
        return PathBuf::from(p);
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    // A folder saved in ~/.config/vantage/projects_dir wins over guessing.
    if let Ok(saved) = fs::read_to_string(home.join(".config/vantage/projects_dir")) {
        let saved = saved.trim();
        if !saved.is_empty() {
            return PathBuf::from(saved.replacen('~', &home.to_string_lossy(), 1));
        }
    }
    // Otherwise the first common projects folder that exists.
    for c in ["Development/projects", "Projects", "projects", "Code", "code", "dev", "src", "workspace"] {
        let p = home.join(c);
        if p.is_dir() {
            return p;
        }
    }
    home.join("Projects")
}

pub fn discover() -> Vec<Project> {
    let root = projects_root();
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(&root) else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let dir = e.path();
        let mut specs = Vec::new();
        scan(&dir, &dir, &name, 0, &mut specs);
        specs.sort_by(|a, b| a.label.cmp(&b.label));
        specs.truncate(MAX_SPECS);
        out.push(Project { name, root: dir, specs });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn scan(root: &Path, dir: &Path, project: &str, depth: usize, out: &mut Vec<Spec>) {
    let label = match dir.strip_prefix(root) {
        Ok(r) if !r.as_os_str().is_empty() => r.display().to_string(),
        _ => project.to_string(),
    };
    if COMPOSE_FILES.iter().any(|f| dir.join(f).is_file()) {
        out.push(Spec { label: label.clone(), dir: dir.to_path_buf(), kind: Kind::Compose });
    }
    if let Some(script) = npm_script(dir) {
        out.push(Spec { label: label.clone(), dir: dir.to_path_buf(), kind: Kind::Npm(script) });
    }
    if depth >= 2 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with('.') || SKIP.contains(&n.as_str()) || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        scan(root, &e.path(), project, depth + 1, out);
    }
}

fn npm_script(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("package.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    ["dev", "start", "start:dev"]
        .iter()
        .find(|s| v["scripts"][**s].is_string())
        .map(|s| s.to_string())
}

pub fn command_line(spec: &Spec) -> String {
    match &spec.kind {
        Kind::Npm(s) => format!("npm run {s}"),
        Kind::Compose => "docker compose up -d".to_string(),
    }
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Where the output of something started from Vantage is kept.
pub fn log_path(project: &str, spec: &Spec) -> PathBuf {
    let clean: String = format!("{project}-{}", spec.label)
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' })
        .collect();
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state/vantage/logs").join(format!("{clean}.log"))
}

fn log_for(project: &str, spec: &Spec) -> Result<fs::File, String> {
    let path = log_path(project, spec);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| e.to_string())
}

/// Starts one runnable part of a project, detached from Vantage so it keeps running if Vantage closes.
/// Output goes to ~/.local/state/vantage/logs. Blocking, so call it from a worker thread.
pub fn start(project: &str, spec: &Spec) -> Result<(), String> {
    let log = log_for(project, spec)?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    match &spec.kind {
        Kind::Compose => {
            let st = Command::new("docker")
                .args(["compose", "up", "-d"])
                .current_dir(&spec.dir)
                .stdin(Stdio::null())
                .stdout(log)
                .stderr(log2)
                .status()
                .map_err(|e| e.to_string())?;
            if st.success() { Ok(()) } else { Err("docker compose failed. See the log in ~/.local/state/vantage/logs".into()) }
        }
        Kind::Npm(script) => {
            // A login, interactive shell so tools installed with nvm are on PATH, as in your terminal.
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
            let cmd = format!("cd {} && exec npm run {}", sh_quote(&spec.dir.to_string_lossy()), script);
            Command::new("setsid")
                .arg("-f")
                .arg(shell)
                .args(["-l", "-i", "-c", &cmd])
                .stdin(Stdio::null())
                .stdout(log)
                .stderr(log2)
                .status()
                .map_err(|e| e.to_string())?;
            Ok(())
        }
    }
}
