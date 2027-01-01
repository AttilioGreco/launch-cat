use crate::{
    Result,
    config::Config,
    hooks,
    index::{Entry, Index},
    projects::{self, Layout},
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn socket() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR assente")?)
            .join("launch-cat.sock"),
    )
}
fn request(v: Value) -> Result<Value> {
    let mut stream =
        UnixStream::connect(socket()?).map_err(|e| format!("launch-cat daemon: {e}"))?;
    writeln!(stream, "{v}").map_err(err)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(err)?;
    let response: Value = serde_json::from_str(&line).map_err(err)?;
    if let Some(e) = response["error"].as_str() {
        return Err(e.into());
    }
    Ok(response)
}
pub fn open(dir: &Path) -> Result<()> {
    let path = dir.canonicalize().map_err(err)?;
    request(json!({"open":path.to_str().ok_or("Percorso non UTF-8")?}))?;
    Ok(())
}
fn get(key: &str) -> Result<Value> {
    let o = Command::new("mmsg")
        .args(["get", key])
        .output()
        .map_err(err)?;
    if !o.status.success() {
        return Err(err(String::from_utf8_lossy(&o.stderr)));
    }
    serde_json::from_slice(&o.stdout).map_err(err)
}
fn dispatch(cmd: &str) -> Result<()> {
    let o = Command::new("mmsg")
        .args(["dispatch", cmd])
        .output()
        .map_err(err)?;
    if !o.status.success() {
        return Err(format!("MangoWM: {cmd} fallito"));
    }
    Ok(())
}
/// Projects known by the daemon, or a scan when it is not available.
pub fn projects() -> Result<Vec<Entry>> {
    request(json!({"projects":true}))
        .and_then(|mut v| serde_json::from_value(v["projects"].take()).map_err(err))
        .or_else(|_| Ok(crate::index::scan()?.iter().map(Entry::from).collect()))
}
struct Session {
    dir: PathBuf,
    name: String,
    monitor: String,
    tag: u64,
    windows: Vec<Opened>,
}
struct Opened {
    pid: u32,
    /// Set when the window belongs to another process, see `Window::app_id`.
    client: Option<u64>,
    /// A terminal without a command.
    shell: bool,
}
impl Opened {
    fn owns(&self, client: &Value) -> bool {
        client["pid"] == self.pid || self.client.is_some_and(|id| client["id"] == id)
    }
}
/// The window just launched: that of the child, or a new one with the given app_id.
fn launched<'a>(
    clients: &'a [Value],
    pid: u32,
    app_id: Option<&str>,
    before: &[u64],
) -> Option<&'a Value> {
    clients.iter().find(|c| c["pid"] == pid).or_else(|| {
        clients.iter().find(|c| {
            app_id.is_some_and(|app_id| c["appid"] == app_id)
                && c["id"].as_u64().is_some_and(|id| !before.contains(&id))
        })
    })
}
fn free_tag(
    tags: &Value,
    monitor: &str,
    sessions: &[Session],
    preferred: Option<u64>,
) -> Result<u64> {
    let free: Vec<u64> = tags["all_tags"]
        .as_array()
        .and_then(|a| a.iter().find(|o| o["monitor"] == monitor))
        .and_then(|o| o["tags"].as_array())
        .ok_or("Monitor assente")?
        .iter()
        .filter(|t| t["client_count"] == 0)
        .filter_map(|t| t["index"].as_u64())
        .filter(|i| {
            (1..=5).contains(i) && !sessions.iter().any(|s| s.monitor == monitor && s.tag == *i)
        })
        .collect();
    preferred
        .filter(|tag| free.contains(tag))
        .or_else(|| free.first().copied())
        .ok_or("Nessun tag libero fra 1 e 5".into())
}
fn launch(l: &Layout, p: &projects::Project, s: &mut Session) -> Result<()> {
    match l {
        Layout::Leaf(id) => {
            let w = &p.windows[id];
            let mut c = if w.terminal {
                let mut c = Command::new("alacritty");
                if !w.argv.is_empty() {
                    c.arg("-e").args(&w.argv);
                }
                c
            } else {
                let mut c = Command::new(&w.argv[0]);
                c.args(&w.argv[1..]);
                c
            };
            let app_id = w.app_id.as_deref();
            let before: Vec<u64> = match app_id {
                Some(_) => get("all-clients")?["clients"]
                    .as_array()
                    .ok_or("IPC clients")?
                    .iter()
                    .filter_map(|c| c["id"].as_u64())
                    .collect(),
                None => vec![],
            };
            let mut child = c
                .current_dir(&p.dir)
                .stdin(Stdio::null())
                .spawn()
                .map_err(|e| format!("{id}: {e}"))?;
            let pid = child.id();
            s.windows.push(Opened {
                pid,
                client: None,
                shell: w.terminal && w.argv.is_empty(),
            });
            thread::spawn(move || {
                let _ = child.wait();
            });
            // These applications are also slower to start than a terminal.
            let seconds = if app_id.is_some() { 15 } else { 3 };
            let deadline = Instant::now() + Duration::from_secs(seconds);
            while Instant::now() < deadline {
                if let Some(client) = get("all-clients")?["clients"]
                    .as_array()
                    .and_then(|a| launched(a, pid, app_id, &before))
                {
                    if client["pid"] != pid {
                        let id = client["id"].as_u64();
                        s.windows.last_mut().expect("just added").client = id;
                    }
                    if client["monitor"] != s.monitor
                        || !client["tags"]
                            .as_array()
                            .is_some_and(|a| a.contains(&json!(s.tag)))
                    {
                        let id = client["id"].as_u64().ok_or("ID finestra mancante")?;
                        let status = Command::new("mmsg")
                            .args([
                                "dispatch",
                                &format!("tagcrossmon,{},{}", s.tag, s.monitor),
                                &format!("client,{id}"),
                            ])
                            .status()
                            .map_err(err)?;
                        if !status.success() {
                            return Err("Spostamento fallito".into());
                        }
                    }
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(60));
            }
            Err(format!("{id}: finestra non rilevata entro {seconds} s"))
        }
        Layout::Split {
            axis,
            first,
            second,
            ..
        } => {
            launch(first, p, s)?;
            dispatch(if axis == "x" {
                "dwindle_split_horizontal"
            } else {
                "dwindle_split_vertical"
            })?;
            launch(second, p, s)
        }
    }
}
fn handle(v: Value, sessions: &mut Vec<Session>) -> Result<Value> {
    let clients = get("all-clients")?;
    let cs = clients["clients"].as_array().ok_or("IPC clients")?;
    sessions.retain(|s| cs.iter().any(|c| s.windows.iter().any(|w| w.owns(c))));
    if let Some(dir) = v["open"].as_str() {
        let settings = Config::load()?;
        projects::generate(Path::new(dir), &settings)?;
        let p = projects::parse(Path::new(dir), &settings)?;
        if !p.trusted() {
            return Err(format!(
                "Verifica .workspace.toml ed esegui launch-cat allow in {}",
                p.dir.display()
            ));
        }
        if let Some(s) = sessions.iter().find(|s| s.dir == p.dir) {
            dispatch(&format!("viewcrossmon,{},{}", s.tag, s.monitor))?;
        } else {
            let tags = get("all-tags")?;
            let monitor = tags["all_tags"]
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .find(|o| o["monitor"] == "HDMI-A-1")
                        .or_else(|| a.first())
                })
                .and_then(|o| o["monitor"].as_str())
                .ok_or("Monitor assente")?
                .to_owned();
            let tag = free_tag(&tags, &monitor, sessions, p.tag)?;
            dispatch(&format!("viewcrossmon,{tag},{monitor}"))?;
            let mut s = Session {
                dir: p.dir.clone(),
                name: p.name.clone(),
                monitor,
                tag,
                windows: vec![],
            };
            let result = launch(&p.layout, &p, &mut s);
            sessions.push(s);
            result?;
        }
        return Ok(json!({"ok":true}));
    }
    let focused = cs.iter().find(|c| c["is_focused"] == true);
    let active = focused.and_then(|c| {
        sessions.iter().find_map(|s| {
            let window = s.windows.iter().find(|w| w.owns(c))?;
            Some(json!({"name":s.name,"dir":s.dir,"monitor":s.monitor,"tag":s.tag,"shell":window.shell}))
        })
    });
    Ok(json!({"version":1,"active":active}))
}
pub fn daemon() -> Result<()> {
    let hooks = Config::load()?.hooks;
    let path = socket()?;
    let lock = std::fs::File::create(path.with_extension("lock")).map_err(err)?;
    lock.try_lock().map_err(err)?;
    if path.exists() {
        std::fs::remove_file(&path).map_err(err)?;
    }
    let listener = UnixListener::bind(path).map_err(err)?;
    let index = Arc::new(Index::default());
    index.refresh();
    // Hooks ask for the status like any other client.
    hooks::start(hooks, || request(json!({"status":true})).ok());
    let sessions = Arc::new(Mutex::new(vec![]));
    for stream in listener.incoming().flatten() {
        let (index, sessions) = (index.clone(), sessions.clone());
        thread::spawn(move || serve(stream, &index, &sessions));
    }
    Ok(())
}
fn serve(mut stream: UnixStream, index: &Arc<Index>, sessions: &Mutex<Vec<Session>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    if BufReader::new(&stream).read_line(&mut line).is_err() {
        return;
    }
    let response = serde_json::from_str(&line)
        .map_err(err)
        .and_then(|v: Value| {
            // The list does not wait for a project that is still opening.
            if v["projects"] == true {
                let entries = index.entries()?;
                index.refresh();
                return Ok(json!({"projects":entries}));
            }
            // Held for the whole request: two openings never overlap.
            let mut sessions = sessions.lock().unwrap_or_else(PoisonError::into_inner);
            let opening = v["open"].is_string();
            let response = handle(v, &mut sessions);
            if opening {
                index.refresh();
            }
            response
        });
    let response = response.unwrap_or_else(|e| json!({"error":e}));
    let _ = writeln!(stream, "{response}");
}
pub fn watch() -> Result<()> {
    let mut last = Value::Null;
    loop {
        let v =
            request(json!({"status":true})).unwrap_or_else(|_| json!({"version":1,"active":null}));
        if last != v {
            println!("{v}");
            last = v;
        }
        thread::sleep(Duration::from_secs(1));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_a_window_of_another_process_only_if_new() {
        let clients = [
            json!({"id":1,"pid":10,"appid":"code"}),
            json!({"id":2,"pid":10,"appid":"code"}),
            json!({"id":3,"pid":11,"appid":"other"}),
        ];
        let id = |pid, app_id, before: &[u64]| {
            launched(&clients, pid, app_id, before).map(|c| c["id"].as_u64().unwrap())
        };
        assert_eq!(id(99, Some("code"), &[1]), Some(2));
        assert_eq!(id(99, Some("code"), &[1, 2]), None);
        assert_eq!(id(99, None, &[]), None);
        assert_eq!(id(11, Some("code"), &[1]), Some(3));
    }
    #[test]
    fn skips_occupied_and_reserved() {
        let tags = json!({"all_tags":[{"monitor":"test","tags":[{"index":1,"client_count":1},{"index":2,"client_count":0},{"index":3,"client_count":0},{"index":6,"client_count":0}]}]});
        assert_eq!(free_tag(&tags, "test", &[], None).unwrap(), 2);
        assert_eq!(free_tag(&tags, "test", &[], Some(3)).unwrap(), 3);
        assert_eq!(free_tag(&tags, "test", &[], Some(1)).unwrap(), 2);
        let s = Session {
            dir: ".".into(),
            name: "a".into(),
            monitor: "test".into(),
            tag: 2,
            windows: vec![],
        };
        assert_eq!(free_tag(&tags, "test", &[s], Some(2)).unwrap(), 3);
    }
}
