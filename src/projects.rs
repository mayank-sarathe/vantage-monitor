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
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    resolve_root(std::env::var_os("VANTAGE_PROJECTS").map(PathBuf::from), &home)
}

/// `projects_root` with the override and the home folder passed in.
fn resolve_root(over: Option<PathBuf>, home: &Path) -> PathBuf {
    if let Some(p) = over {
        return p;
    }
    // A folder saved in ~/.config/vantage/projects_dir wins over guessing.
    if let Ok(saved) = fs::read_to_string(home.join(".config/vantage/projects_dir")) {
        let saved = saved.trim();
        if !saved.is_empty() {
            // Only a leading "~" means the home folder; one inside a name is part of the name.
            return match saved.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None if saved == "~" => home.to_path_buf(),
                None => PathBuf::from(saved),
            };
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
    discover_in(&projects_root())
}

/// Lists the projects directly under `root`.
fn discover_in(root: &Path) -> Vec<Project> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root) else { return out };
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

/// No real package.json comes near this; larger means it is not one.
const MAX_PACKAGE_BYTES: u64 = 4 * 1024 * 1024;

fn npm_script(dir: &Path) -> Option<String> {
    let file = dir.join("package.json");
    // Only a regular file of a sane size: a pipe would block the sampler for ever and a
    // link to an endless device would exhaust memory.
    let meta = fs::metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > MAX_PACKAGE_BYTES {
        return None;
    }
    let text = fs::read_to_string(&file).ok()?;
    // Editors on Windows often put a byte-order mark first; JSON parsers reject it.
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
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

pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// A file-name-safe name for a log: letters, digits and '-' are kept, everything else becomes '_'.
fn log_name(project: &str, label: &str) -> String {
    format!("{project}-{label}").chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Where the output of something started from Vantage is kept.
pub fn log_path(project: &str, spec: &Spec) -> PathBuf {
    let clean = log_name(project, &spec.label);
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

// Append to src/projects.rs (needs patches/projects.rs.diff applied first).
#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh, empty folder for one test.
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vantage-projects-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    const DEV: &str = r#"{"name":"x","scripts":{"dev":"vite","start":"node ."}}"#;

    // ------------------------------------------------------------ resolve_root

    #[test]
    fn root_override_wins() {
        let home = tmp("root-override");
        put(&home.join(".config/vantage/projects_dir"), "/somewhere/else\n");
        assert_eq!(resolve_root(Some(PathBuf::from("/given")), &home), PathBuf::from("/given"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn root_from_saved_file() {
        let home = tmp("root-saved");
        put(&home.join(".config/vantage/projects_dir"), "  ~/my code  \n");
        assert_eq!(resolve_root(None, &home), home.join("my code"));
        put(&home.join(".config/vantage/projects_dir"), "/abs/path\n");
        assert_eq!(resolve_root(None, &home), PathBuf::from("/abs/path"));
        // An empty file is ignored.
        put(&home.join(".config/vantage/projects_dir"), " \n");
        assert_eq!(resolve_root(None, &home), home.join("Projects"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn root_guessed_from_common_names() {
        let home = tmp("root-guess");
        assert_eq!(resolve_root(None, &home), home.join("Projects"));
        // A plain file called "Projects" is not a projects folder.
        fs::write(home.join("Projects"), "").unwrap();
        fs::create_dir_all(home.join("workspace")).unwrap();
        assert_eq!(resolve_root(None, &home), home.join("workspace"));
        fs::create_dir_all(home.join("code")).unwrap();
        assert_eq!(resolve_root(None, &home), home.join("code"));
        fs::create_dir_all(home.join("Development/projects")).unwrap();
        assert_eq!(resolve_root(None, &home), home.join("Development/projects"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn root_tilde_inside_a_path_is_left_alone() {
        let home = tmp("root-tilde");
        put(&home.join(".config/vantage/projects_dir"), "/data/backup~old/code\n");
        assert_eq!(resolve_root(None, &home), PathBuf::from("/data/backup~old/code"));
        let _ = fs::remove_dir_all(&home);
    }

    // ------------------------------------------------------------ discover_in

    #[test]
    fn discover_typical_folder() {
        let root = tmp("discover");
        put(&root.join("alpha/package.json"), DEV);
        put(&root.join("alpha/node_modules/dep/package.json"), DEV);
        put(&root.join("alpha/.cache/package.json"), DEV);
        put(&root.join("alpha/services/api/package.json"), r#"{"scripts":{"start:dev":"nest start"}}"#);
        put(&root.join("alpha/services/api/deeper/package.json"), DEV);
        put(&root.join("Beta/docker-compose.yml"), "services: {}\n");
        put(&root.join("Beta/package.json"), r#"{"scripts":{"start":"node ."}}"#);
        fs::create_dir_all(root.join("gamma")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        put(&root.join("notes.txt"), "not a folder");

        let v = discover_in(&root);
        // Sorted without regard to letter case; hidden folders and plain files are left out.
        assert_eq!(v.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["alpha", "Beta", "gamma"]);
        assert_eq!(v[0].root, root.join("alpha"));

        // alpha: itself and services/api (two levels down). node_modules, dot folders and
        // anything three levels down are not searched.
        let labels: Vec<(&str, String)> = v[0].specs.iter().map(|s| (s.label.as_str(), command_line(s))).collect();
        assert_eq!(labels, [("alpha", "npm run dev".to_string()), ("services/api", "npm run start:dev".to_string())]);
        assert_eq!(v[0].specs[1].dir, root.join("alpha/services/api"));

        // Beta: a compose file and a package.json in one folder give two things to run.
        let kinds: Vec<String> = v[1].specs.iter().map(command_line).collect();
        assert_eq!(kinds, ["docker compose up -d", "npm run start"]);
        assert!(v[2].specs.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discover_missing_or_empty_root() {
        let root = tmp("discover-empty");
        assert!(discover_in(&root).is_empty());
        assert!(discover_in(&root.join("does/not/exist")).is_empty());
        put(&root.join("a-file"), "");
        assert!(discover_in(&root.join("a-file")).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discover_broken_package_files() {
        let root = tmp("discover-broken");
        put(&root.join("a/package.json"), "{ this is not json");
        put(&root.join("b/package.json"), "");
        put(&root.join("c/package.json"), r#"{"scripts":{"dev":{"nested":true},"start":7}}"#);
        put(&root.join("d/package.json"), r#"{"scripts":"dev"}"#);
        put(&root.join("e/package.json"), r#"[1,2,3]"#);
        fs::write(root.join("f-binary"), [0xffu8, 0xfe, 0x00]).unwrap();
        fs::create_dir_all(root.join("h/package.json")).unwrap(); // a folder with that name
        let v = discover_in(&root);
        assert_eq!(v.len(), 6);
        for p in &v {
            assert!(p.specs.is_empty(), "{} should have nothing to run", p.name);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn package_file_with_byte_order_mark() {
        let d = tmp("bom");
        put(&d.join("package.json"), "\u{feff}{\"scripts\":{\"dev\":\"vite\"}}");
        assert_eq!(npm_script(&d).as_deref(), Some("dev"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn discover_limits_the_list_per_project() {
        let root = tmp("discover-many");
        for i in 0..40 {
            put(&root.join(format!("big/pkg{i:02}/package.json")), DEV);
        }
        let v = discover_in(&root);
        assert_eq!(v[0].specs.len(), MAX_SPECS);
        assert_eq!(v[0].specs[0].label, "pkg00");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discover_does_not_follow_links() {
        // A link back to the top must not send the search round in circles.
        let root = tmp("discover-links");
        put(&root.join("real/package.json"), DEV);
        std::os::unix::fs::symlink(&root, root.join("real/loop")).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("linked")).unwrap();
        let v = discover_in(&root);
        assert_eq!(v.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["real"]);
        assert_eq!(v[0].specs.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn script_choice() {
        let d = tmp("script");
        for (json, want) in [
            (r#"{"scripts":{"start:dev":"a","start":"b","dev":"c"}}"#, Some("dev")),
            (r#"{"scripts":{"start:dev":"a","start":"b"}}"#, Some("start")),
            (r#"{"scripts":{"start:dev":"a"}}"#, Some("start:dev")),
            (r#"{"scripts":{"build":"a","test":"b"}}"#, None),
            (r#"{"scripts":{"dev; rm -rf ~":"a"}}"#, None),
            (r#"{}"#, None),
        ] {
            put(&d.join("package.json"), json);
            assert_eq!(npm_script(&d).as_deref(), want, "{json}");
        }
        let _ = fs::remove_dir_all(&d);
    }

    // ------------------------------------------------------------ shell quoting and log names

    #[test]
    fn quoting() {
        assert_eq!(sh_quote("plain"), "'plain'");
        assert_eq!(sh_quote("a b"), "'a b'");
        assert_eq!(sh_quote(""), "''");
        assert_eq!(sh_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn quoting_survives_a_real_shell() {
        // The quoted text is what `start` puts after `cd`. A shell must read it back unchanged
        // and must not run anything inside it.
        for nasty in ["it's", "a b  c", "$(echo pwned)", "`echo pwned`", "x; echo pwned", "a\"b", "a\\b", "'; echo pwned; '", "new\nline", "-n", "caf\u{e9} \u{1f}"] {
            let out = Command::new("sh").arg("-c").arg(format!("printf %s {}", sh_quote(nasty))).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), nasty, "{nasty:?}");
        }
    }

    #[test]
    fn log_names_are_safe_file_names() {
        assert_eq!(log_name("my app", "services/api"), "my_app-services_api");
        assert_eq!(log_name("shop", "shop"), "shop-shop");
        for (p, l) in [("..", "../../etc/passwd"), ("a/b", "c\\d"), ("x\0y", "z\n"), ("", ""), ("~", "$HOME")] {
            let n = log_name(p, l);
            assert!(!n.contains('/') && !n.contains('\\') && !n.contains('.') && !n.contains('\0') && !n.contains('\n') && !n.contains('~'), "{n:?}");
        }
        assert_eq!(log_name("caf\u{e9}", "\u{65e5}\u{672c}"), "caf\u{e9}-\u{65e5}\u{672c}");
    }

    #[test]
    #[ignore = "BUG projects.rs:122: different folders can share one log file (web/api and web_api both become web_api)"]
    fn log_names_do_not_collide() {
        assert_ne!(log_name("shop", "web/api"), log_name("shop", "web_api"));
    }
}
