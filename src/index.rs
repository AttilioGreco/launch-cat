//! Project list kept by the daemon. Requests get the last known list at once
//! and start a refresh for the next one. Approval is always read again.
use crate::config::Config;
use crate::projects::{self, Layout, Project};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

#[derive(Debug, Deserialize, Serialize)]
pub struct Entry {
    pub name: String,
    pub dir: PathBuf,
    pub trusted: bool,
    pub languages: Vec<String>,
    pub layout: Layout,
}

impl From<&Project> for Entry {
    fn from(p: &Project) -> Self {
        Self {
            name: p.name.clone(),
            dir: p.dir.clone(),
            trusted: projects::approved(&p.dir),
            languages: p.languages.clone(),
            layout: p.layout.clone(),
        }
    }
}

pub fn scan() -> Result<Vec<Project>, String> {
    Ok(projects::discover(&Config::load()?))
}

#[derive(Default)]
pub struct Index {
    projects: Mutex<Option<Vec<Project>>>,
    /// A refresh is wanted, and one is running.
    dirty: AtomicBool,
    running: AtomicBool,
}

impl Index {
    /// The known projects; only the very first call may wait for a scan.
    pub fn entries(&self) -> Result<Vec<Entry>, String> {
        let mut projects = self.projects.lock().unwrap_or_else(PoisonError::into_inner);
        if projects.is_none() {
            *projects = Some(scan()?);
        }
        Ok(projects
            .iter()
            .flatten()
            // JSON cannot carry other paths, and the daemon could not open them.
            .filter(|p| p.dir.to_str().is_some())
            .map(Entry::from)
            .collect())
    }

    /// Scan again in the background. Requests during a scan cause one more.
    pub fn refresh(self: &Arc<Self>) {
        self.dirty.store(true, Ordering::SeqCst);
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let index = self.clone();
        thread::spawn(move || {
            loop {
                while index.dirty.swap(false, Ordering::SeqCst) {
                    match scan() {
                        Ok(found) => {
                            *index
                                .projects
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner) = Some(found);
                        }
                        Err(e) => eprintln!("launch-cat: {e}"),
                    }
                }
                index.running.store(false, Ordering::SeqCst);
                // A request may have arrived just before `running` was cleared.
                if !index.dirty.load(Ordering::SeqCst) || index.running.swap(true, Ordering::SeqCst)
                {
                    return;
                }
            }
        });
    }
}
