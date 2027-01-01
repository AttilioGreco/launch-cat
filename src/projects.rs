use crate::config::{self, Config as Settings};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const CONFIG: &str = ".workspace.toml";
const SINGLE_TERMINAL: &[u8] = b"layout = 'shell'\n[windows.shell]\nterminal = true\n";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum Layout {
    Leaf(String),
    Split {
        axis: String,
        ratio: f32,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub argv: Vec<String>,
    pub terminal: bool,
    /// Also accept a new window with this app_id: the command may hand over to a
    /// process that is already running, as VS Code does.
    pub app_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub dir: PathBuf,
    pub name: String,
    pub layout: Layout,
    pub windows: BTreeMap<String, Window>,
    /// Filled by `discover` only.
    pub languages: Vec<String>,
    /// Preferred MangoWM tag, used when free.
    pub tag: Option<u64>,
    /// None while the project has no file of its own: the layout then comes from
    /// the user's template, or is a single terminal, and needs no approval.
    digest: Option<String>,
}

/// True when the file on disk now is approved, or there is none to approve.
/// Only for display: it does not say which contents were read before.
pub fn approved(dir: &Path) -> bool {
    match std::fs::read(dir.join(CONFIG)) {
        Ok(bytes) => approval_path(dir)
            .and_then(|path| std::fs::read_to_string(path).ok())
            .is_some_and(|approval| approval == fingerprint(dir, &bytes)),
        Err(_) => std::fs::symlink_metadata(dir.join(CONFIG)).is_err(),
    }
}

impl Project {
    /// True only while both the canonical directory and exact config bytes match the approval.
    pub fn trusted(&self) -> bool {
        let Ok(dir) = self.dir.canonicalize() else {
            return false;
        };
        if dir != self.dir {
            return false;
        }
        let Some(digest) = &self.digest else {
            return std::fs::symlink_metadata(dir.join(CONFIG)).is_err();
        };
        let Ok(bytes) = std::fs::read(dir.join(CONFIG)) else {
            return false;
        };
        if fingerprint(&dir, &bytes) != *digest {
            return false;
        }
        let Some(approval) = approval_path(&dir) else {
            return false;
        };
        std::fs::read_to_string(approval)
            .map(|s| s == *digest)
            .unwrap_or(false)
    }
}

#[derive(Deserialize)]
struct Config {
    #[serde(default)]
    project: ProjectConfig,
    windows: BTreeMap<String, WindowConfig>,
    layout: RawLayout,
}
#[derive(Default, Deserialize)]
struct ProjectConfig {
    /// Defaults to the directory name.
    name: Option<String>,
    tag: Option<u64>,
}
#[derive(Deserialize)]
struct WindowConfig {
    #[serde(default)]
    argv: Vec<String>,
    #[serde(default)]
    terminal: bool,
    app_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum RawLayout {
    Leaf(String),
    Split {
        axis: String,
        ratio: f32,
        first: Box<RawLayout>,
        second: Box<RawLayout>,
    },
}

fn convert_layout(
    raw: &RawLayout,
    windows: &BTreeMap<String, Window>,
    used: &mut BTreeSet<String>,
) -> Result<Layout, String> {
    match raw {
        RawLayout::Leaf(name) => {
            if !windows.contains_key(name) {
                return Err(format!("layout references unknown window {name:?}"));
            }
            if !used.insert(name.clone()) {
                return Err(format!("layout references window {name:?} more than once"));
            }
            Ok(Layout::Leaf(name.clone()))
        }
        RawLayout::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            if axis != "x" && axis != "y" {
                return Err("layout axis must be 'x' or 'y'".into());
            }
            if !ratio.is_finite() || *ratio <= 0.0 || *ratio >= 1.0 {
                return Err("layout ratio must be between 0 and 1".into());
            }
            Ok(Layout::Split {
                axis: axis.clone(),
                ratio: *ratio,
                first: Box::new(convert_layout(first, windows, used)?),
                second: Box::new(convert_layout(second, windows, used)?),
            })
        }
    }
}

/// Read a project. A Git repository without a file gets the layout of its template.
pub fn parse(dir: &Path, settings: &Settings) -> Result<Project, String> {
    let canonical = dir.canonicalize().map_err(|e| e.to_string())?;
    match std::fs::read(canonical.join(CONFIG)) {
        Ok(bytes) => {
            let mut project = parse_bytes(&canonical, &bytes)?;
            project.digest = Some(fingerprint(&canonical, &bytes));
            Ok(project)
        }
        Err(e) if e.kind() == ErrorKind::NotFound && canonical.join(".git").exists() => {
            match settings
                .template(&canonical)
                .and_then(|t| t.read(CONFIG, &canonical, settings))
            {
                Some(bytes) => parse_bytes(&canonical, &bytes?),
                None => parse_bytes(&canonical, SINGLE_TERMINAL),
            }
        }
        Err(e) => Err(format!("{}: {e}", canonical.join(CONFIG).display())),
    }
}

/// Create the files of the matching template, only when the project has none yet.
/// The layout just written is the user's own, so it is approved.
pub fn generate(dir: &Path, settings: &Settings) -> Result<(), String> {
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    if std::fs::symlink_metadata(dir.join(CONFIG)).is_ok() || !dir.join(".git").exists() {
        return Ok(());
    }
    let Some(template) = settings.template(&dir) else {
        return Ok(());
    };
    // Always written: it also marks that the template has already been applied.
    let workspace = template
        .read(CONFIG, &dir, settings)
        .unwrap_or_else(|| Ok(SINGLE_TERMINAL.to_vec()))?;
    parse_bytes(&dir, &workspace).map_err(|e| format!("template {}: {e}", template.name))?;
    template.write_missing(&dir, settings, CONFIG)?;
    if config::create(&dir, CONFIG, &workspace)? {
        approve(&dir, &fingerprint(&dir, &workspace))?;
    }
    Ok(())
}

fn parse_bytes(canonical: &Path, bytes: &[u8]) -> Result<Project, String> {
    let cfg: Config = toml::from_str(std::str::from_utf8(bytes).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let name = cfg.project.name.unwrap_or_else(|| {
        canonical
            .file_name()
            .unwrap_or(canonical.as_os_str())
            .to_string_lossy()
            .into_owned()
    });
    if name.trim().is_empty() {
        return Err("project name cannot be empty".into());
    }
    if cfg.project.tag.is_some_and(|tag| !(1..=5).contains(&tag)) {
        return Err("project tag must be between 1 and 5".into());
    }
    if cfg.windows.is_empty() {
        return Err("project must define at least one window".into());
    }
    let windows: BTreeMap<_, _> = cfg
        .windows
        .into_iter()
        .map(|(k, v)| {
            (
                k,
                Window {
                    argv: v.argv,
                    terminal: v.terminal,
                    app_id: v.app_id,
                },
            )
        })
        .collect();
    for (name, window) in &windows {
        if name.trim().is_empty() {
            return Err("window name cannot be empty".into());
        }
        if window.argv.is_empty() && !window.terminal {
            return Err(format!("window {name:?} needs argv or terminal=true"));
        }
        if window.argv.iter().any(|arg| arg.is_empty()) {
            return Err(format!("window {name:?} has an empty argument"));
        }
        if window.app_id.as_deref() == Some("") {
            return Err(format!("window {name:?} has an empty app_id"));
        }
    }
    let mut used = BTreeSet::new();
    let layout = convert_layout(&cfg.layout, &windows, &mut used)?;
    if used.len() != windows.len() {
        return Err("every window must appear in the layout".into());
    }
    Ok(Project {
        dir: canonical.to_path_buf(),
        name,
        languages: vec![],
        tag: cfg.project.tag,
        layout,
        windows,
        digest: None,
    })
}

fn fingerprint(dir: &Path, bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(dir.as_os_str().as_encoded_bytes());
    h.update([0]);
    h.update(bytes);
    format!("{:x}", h.finalize())
}
fn approval_path(dir: &Path) -> Option<PathBuf> {
    Some(
        config::root()?
            .join("approved")
            .join(fingerprint(dir, b"path")),
    )
}

/// Discover Git repositories and project files under LAUNCH_CAT_PROJECTS_DIRS (colon
/// separated), or the default folders. Scanning only reads configuration.
pub fn discover(settings: &Settings) -> Vec<Project> {
    let roots: Vec<PathBuf> = std::env::var_os("LAUNCH_CAT_PROJECTS_DIRS")
        .map(|v| std::env::split_paths(&v).collect::<Vec<PathBuf>>())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| {
                    let home = PathBuf::from(h);
                    ["Develop", "Develop_tmp", "Work"]
                        .iter()
                        .map(|name| home.join(name))
                        .collect::<Vec<PathBuf>>()
                })
                .unwrap_or_default()
        });
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for root in roots {
        scan(&root, 0, false, settings, &mut seen, &mut out);
    }
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.dir.cmp(&b.dir))
    });
    out
}
fn scan(
    path: &Path,
    depth: usize,
    nested: bool,
    settings: &Settings,
    seen: &mut BTreeSet<PathBuf>,
    out: &mut Vec<Project>,
) {
    if depth > 3 {
        return;
    }
    if std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
    {
        return;
    }
    let Ok(canonical) = path.canonicalize() else {
        return;
    };
    if !seen.insert(canonical.clone()) {
        return;
    }
    // Inside a repository a `.git` file marks a submodule, not a project.
    let git = canonical.join(".git");
    let repository = if nested { git.is_dir() } else { git.exists() };
    if repository || canonical.join(CONFIG).is_file() {
        let project = match parse(&canonical, settings) {
            Ok(p) => Some(p),
            // Keep it listed: opening it reports the error to the user.
            Err(e) => {
                eprintln!("launch-cat: {}: {e}", canonical.display());
                parse_bytes(&canonical, SINGLE_TERMINAL).ok()
            }
        };
        out.extend(project.map(|p| Project {
            languages: settings.languages(&canonical),
            ..p
        }));
    }
    let nested = nested || repository;
    let Ok(entries) = std::fs::read_dir(canonical) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if config::skipped(&entry.file_name().to_string_lossy()) {
            continue;
        }
        if entry
            .file_type()
            .map(|t| t.is_dir() && !t.is_symlink())
            .unwrap_or(false)
        {
            scan(&p, depth + 1, nested, settings, seen, out);
        }
    }
}

/// Approve the current exact file contents for this canonical project path.
pub fn allow(dir: &Path) -> Result<(), String> {
    let project = parse(dir, &Settings::default())?;
    let digest = project
        .digest
        .ok_or(format!("{CONFIG} assente: non c'è nulla da autorizzare"))?;
    approve(&project.dir, &digest)
}

fn approve(dir: &Path, digest: &str) -> Result<(), String> {
    let path = approval_path(dir).ok_or("HOME or XDG_CONFIG_HOME is not set")?;
    std::fs::create_dir_all(path.parent().ok_or("invalid approval path")?)
        .map_err(|e| e.to_string())?;
    std::fs::write(path, digest).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "launch-cat-project-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join(CONFIG), "[project]\nname='demo'\n[windows.editor]\nargv=['nvim','.']\nterminal=true\n[windows.shell]\nterminal=true\n[layout]\naxis='x'\nratio=0.6\nfirst='editor'\nsecond='shell'\n").unwrap();
        p
    }
    #[test]
    fn parses_layout_and_detects_changes() {
        let p = fixture();
        let project = parse(&p, &Settings::default()).unwrap();
        assert_eq!(project.name, "demo");
        assert!(matches!(project.layout, Layout::Split { .. }));
        std::fs::write(p.join(CONFIG), "broken").unwrap();
        assert!(parse(&p, &Settings::default()).is_err());
        let _ = std::fs::remove_dir_all(p);
    }
    #[test]
    fn repository_without_file_is_one_trusted_terminal() {
        let p = fixture();
        std::fs::remove_file(p.join(CONFIG)).unwrap();
        assert!(parse(&p, &Settings::default()).is_err());
        std::fs::create_dir(p.join(".git")).unwrap();
        let project = parse(&p, &Settings::default()).unwrap();
        assert_eq!(project.layout, Layout::Leaf("shell".into()));
        assert_eq!(project.name, p.file_name().unwrap().to_str().unwrap());
        assert!(project.trusted());
        // A file that appears later belongs to the repository: approval is needed.
        std::fs::write(p.join(CONFIG), "x").unwrap();
        assert!(!project.trusted());
        let _ = std::fs::remove_dir_all(p);
    }
    #[test]
    fn finds_nested_repositories_but_not_submodules() {
        let p = fixture();
        for dir in [".git", "nested/.git", "sub", "node_modules/x/.git"] {
            std::fs::create_dir_all(p.join(dir)).unwrap();
        }
        std::fs::write(p.join("sub/.git"), "gitdir: x").unwrap();
        std::fs::write(p.join("nested").join(CONFIG), "broken").unwrap();
        let (mut seen, mut out) = (BTreeSet::new(), vec![]);
        scan(&p, 0, false, &Settings::default(), &mut seen, &mut out);
        let names: Vec<_> = out.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["demo", "nested"]);
        let _ = std::fs::remove_dir_all(p);
    }
    #[test]
    fn rejects_bad_ratio_and_references() {
        let p = fixture();
        std::fs::write(p.join(CONFIG), "[project]\nname='x'\n[windows.a]\n[layout]\naxis='x'\nratio=1.0\nfirst='a'\nsecond='missing'\n").unwrap();
        assert!(parse(&p, &Settings::default()).is_err());
        let _ = std::fs::remove_dir_all(p);
    }
}
