//! `~/.config/launch-cat/config.toml`: file templates and activity hooks. Both
//! only run commands or copy files chosen by the user, never by a project.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default, rename = "template")]
    templates: Vec<Template>,
    #[serde(default)]
    pub hooks: Hooks,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub name: String,
    /// The template applies when any of these paths exists; empty means always.
    #[serde(default, rename = "match")]
    matches: Vec<String>,
    /// Path in the project -> source under `~/.config/launch-cat/templates`.
    files: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Hooks {
    /// Run in the project directory when it gains focus, then every `interval` seconds.
    pub active: Vec<String>,
    /// Run in the project directory when it loses focus or the user goes idle.
    pub inactive: Vec<String>,
    pub interval: u64,
    pub idle: u64,
    /// Plain shells are skipped by default: a shell can track itself.
    pub shells: bool,
}

impl Default for Hooks {
    fn default() -> Self {
        Self {
            active: vec![],
            inactive: vec![],
            interval: 60,
            idle: 600,
            shells: false,
        }
    }
}

pub fn root() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("launch-cat"))
}

impl Config {
    pub fn load() -> Result<Self, String> {
        let Some(path) = root().map(|r| r.join("config.toml")) else {
            return Ok(Self::default());
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    fn parse(text: &str) -> Result<Self, String> {
        let config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if config.hooks.interval == 0 || config.hooks.idle == 0 {
            return Err("hooks: interval e idle devono essere maggiori di zero".into());
        }
        for template in &config.templates {
            for target in template.files.keys() {
                if target.is_empty()
                    || !Path::new(target)
                        .components()
                        .all(|c| matches!(c, Component::Normal(_)))
                {
                    return Err(format!(
                        "template {}: {target:?} deve restare dentro il progetto",
                        template.name
                    ));
                }
            }
        }
        Ok(config)
    }

    /// The first template matching the project.
    pub fn template(&self, dir: &Path) -> Option<&Template> {
        self.templates
            .iter()
            .find(|t| t.matches.is_empty() || t.matches.iter().any(|m| dir.join(m).exists()))
    }
}

impl Template {
    pub fn read(&self, target: &str) -> Option<Result<Vec<u8>, String>> {
        let source = self.files.get(target)?;
        let path = root()?.join("templates").join(source);
        Some(
            std::fs::read(&path)
                .map_err(|e| format!("template {}: {}: {e}", self.name, path.display())),
        )
    }

    /// Create every missing file except `last`, which the caller writes afterwards.
    pub fn write_missing(&self, dir: &Path, last: &str) -> Result<(), String> {
        let mut files = Vec::new();
        for target in self.files.keys().filter(|t| *t != last) {
            if let Some(bytes) = self.read(target) {
                files.push((target, bytes?));
            }
        }
        for (target, bytes) in files {
            create(dir, target, &bytes)?;
        }
        Ok(())
    }
}

/// Write a new file inside `dir`. Returns false, leaving it alone, if it exists.
/// Symlinked directories are refused: a repository could point them elsewhere.
pub fn create(dir: &Path, target: &str, bytes: &[u8]) -> Result<bool, String> {
    let mut path = dir.to_path_buf();
    let target = Path::new(target);
    for part in target.parent().into_iter().flat_map(Path::components) {
        path.push(part);
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Err(format!("{} non è una cartella", path.display())),
            Err(_) => std::fs::create_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        }
    }
    let path = dir.join(target);
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => file
            .write_all(bytes)
            .map(|()| true)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_is_valid_and_its_sources_exist() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let text = std::fs::read_to_string(examples.join("config.toml")).unwrap();
        let config = Config::parse(&text).unwrap();
        for source in config.templates.iter().flat_map(|t| t.files.values()) {
            assert!(
                examples.join("templates").join(source).is_file(),
                "{source}"
            );
        }
    }

    #[test]
    fn first_matching_template_wins() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let config = Config::parse(
            "[[template]]\nname='go'\nmatch=['go.mod']\nfiles={}\n\
             [[template]]\nname='rust'\nmatch=['Cargo.toml']\nfiles={}\n\
             [[template]]\nname='any'\nfiles={}\n",
        )
        .unwrap();
        assert_eq!(config.template(dir).unwrap().name, "rust");
        assert_eq!(config.template(&dir.join("src")).unwrap().name, "any");
    }

    #[test]
    fn targets_stay_inside_the_project() {
        for target in ["../x", "/etc/x", "a/../../x", ""] {
            let text = format!("[[template]]\nname='a'\nfiles={{ '{target}' = 'x' }}");
            assert!(Config::parse(&text).is_err(), "{target}");
        }
    }

    #[test]
    fn create_never_overwrites_nor_follows_links() {
        let dir = std::env::temp_dir().join(format!("launch-cat-create-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(create(&dir, "a/b", b"one").unwrap());
        assert!(!create(&dir, "a/b", b"two").unwrap());
        assert_eq!(std::fs::read(dir.join("a/b")).unwrap(), b"one");
        std::os::unix::fs::symlink("/tmp", dir.join("link")).unwrap();
        assert!(create(&dir, "link/x", b"x").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
