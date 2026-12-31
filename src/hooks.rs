//! Runs the user's commands while a project has the focus, for example to
//! track time. All hooks are children of the daemon and run one at a time, so
//! a tracker sees a single source that moves between projects.
use crate::config::Hooks;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq)]
enum Event {
    Active(PathBuf),
    Inactive(PathBuf),
}

#[derive(Default)]
struct Tracker {
    current: Option<(PathBuf, Instant)>,
}

impl Tracker {
    fn step(&mut self, target: Option<PathBuf>, now: Instant, interval: Duration) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some((dir, last)) = &self.current {
            if target.as_ref() == Some(dir) {
                if now.duration_since(*last) < interval {
                    return events;
                }
            } else {
                events.push(Event::Inactive(dir.clone()));
            }
        }
        if let Some(dir) = &target {
            events.push(Event::Active(dir.clone()));
        }
        self.current = target.map(|dir| (dir, now));
        events
    }
}

/// The project to track, given the daemon status.
fn target(status: &Value, idle: bool, shells: bool) -> Option<PathBuf> {
    let active = &status["active"];
    if idle || (active["shell"] == true && !shells) {
        return None;
    }
    active["dir"].as_str().map(PathBuf::from)
}

fn run(argv: &[String], dir: &Path) {
    let Some((program, args)) = argv.split_first() else {
        return;
    };
    // A project moved or deleted while open must still be closed.
    let cwd = if dir.is_dir() { dir } else { Path::new("/") };
    let mut child = match Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env("LAUNCH_CAT_DIR", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => return eprintln!("launch-cat: hook {program}: {e}"),
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return,
            Ok(Some(status)) => return eprintln!("launch-cat: hook {program}: {status}"),
            Ok(None) if start.elapsed() < TIMEOUT => thread::sleep(Duration::from_millis(50)),
            _ => {
                eprintln!("launch-cat: hook {program}: interrotto dopo 30 s");
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
        }
    }
}

/// Follow user inactivity through swayidle. If it stops, the user counts as
/// idle: losing some time is better than tracking a whole night.
fn watch_idle(seconds: u64) -> Result<Arc<AtomicBool>, String> {
    let mut child = Command::new("swayidle")
        // Without -C it would also run the commands of the user's own config.
        .args(["-C", "/dev/null", "-w", "timeout"])
        .arg(seconds.to_string())
        .args(["echo idle", "resume", "echo active"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("swayidle: {e}"))?;
    let output = child.stdout.take().ok_or("swayidle: output assente")?;
    let idle = Arc::new(AtomicBool::new(false));
    let flag = idle.clone();
    thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            flag.store(line == "idle", Ordering::Relaxed);
        }
        flag.store(true, Ordering::Relaxed);
        let _ = child.wait();
        eprintln!("launch-cat: swayidle terminato, hook sospesi");
    });
    Ok(idle)
}

pub fn start(hooks: Hooks, status: impl Fn() -> Option<Value> + Send + 'static) {
    if hooks.active.is_empty() && hooks.inactive.is_empty() {
        return;
    }
    let idle = match watch_idle(hooks.idle) {
        Ok(idle) => idle,
        Err(e) => return eprintln!("launch-cat: hook disattivati: {e}"),
    };
    thread::spawn(move || {
        let mut tracker = Tracker::default();
        let interval = Duration::from_secs(hooks.interval);
        loop {
            let target = status()
                .and_then(|status| target(&status, idle.load(Ordering::Relaxed), hooks.shells));
            for event in tracker.step(target, Instant::now(), interval) {
                match event {
                    Event::Active(dir) => run(&hooks.active, &dir),
                    Event::Inactive(dir) => run(&hooks.inactive, &dir),
                }
            }
            thread::sleep(POLL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn switching_closes_the_previous_project_first() {
        let (a, b) = (PathBuf::from("/a"), PathBuf::from("/b"));
        let minute = Duration::from_secs(60);
        let start = Instant::now();
        let mut t = Tracker::default();
        assert_eq!(t.step(None, start, minute), []);
        assert_eq!(
            t.step(Some(a.clone()), start, minute),
            [Event::Active(a.clone())]
        );
        assert_eq!(t.step(Some(a.clone()), start + minute / 2, minute), []);
        assert_eq!(
            t.step(Some(a.clone()), start + minute, minute),
            [Event::Active(a.clone())]
        );
        assert_eq!(
            t.step(Some(b.clone()), start + minute, minute),
            [Event::Inactive(a), Event::Active(b.clone())]
        );
        assert_eq!(t.step(None, start + minute, minute), [Event::Inactive(b)]);
        assert_eq!(t.step(None, start + minute * 9, minute), []);
    }

    #[test]
    fn runs_even_if_the_project_is_gone() {
        let out = std::env::temp_dir().join(format!("launch-cat-hook-{}", std::process::id()));
        let script = format!("pwd > '{}'", out.display());
        run(
            &["sh".into(), "-c".into(), script],
            Path::new("/missing/project"),
        );
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "/\n");
        let _ = std::fs::remove_file(out);
    }

    #[test]
    fn idle_and_shells_are_not_tracked() {
        let editor = json!({"active":{"dir":"/a","shell":false}});
        let shell = json!({"active":{"dir":"/a","shell":true}});
        assert_eq!(target(&editor, false, false), Some("/a".into()));
        assert_eq!(target(&editor, true, false), None);
        assert_eq!(target(&shell, false, false), None);
        assert_eq!(target(&shell, false, true), Some("/a".into()));
        assert_eq!(target(&json!({"active":null}), false, true), None);
    }
}
