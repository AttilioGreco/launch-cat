mod apps;
mod config;
mod hooks;
mod icons;
mod index;
mod projects;
mod session;
mod theme;
mod ui;
use std::path::Path;
type Result<T> = std::result::Result<T, String>;
pub struct Item {
    name: String,
    detail: String,
    pub icon: Option<String>,
    layout: Option<projects::Layout>,
    languages: Vec<String>,
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => println!("launch-cat {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h") => println!(
            "launch-cat apps | projects | list | allow [DIR] | open [DIR] | daemon | watch --json | --version"
        ),
        Some("apps") => {
            let apps = apps::discover();
            let items = apps
                .iter()
                .map(|a| Item {
                    name: a.name.clone(),
                    detail: a.detail.clone(),
                    icon: a.icon.clone(),
                    layout: None,
                    languages: vec![],
                })
                .collect();
            if let Some(i) = ui::choose(false, items)? {
                apps[i].launch()?;
            }
        }
        Some("projects") => {
            let projects = session::projects()?;
            let items = projects
                .iter()
                .map(|p| Item {
                    name: p.name.clone(),
                    detail: format!(
                        "{}{}",
                        if p.trusted { "" } else { "Da autorizzare · " },
                        p.dir.display()
                    ),
                    icon: None,
                    layout: Some(p.layout.clone()),
                    languages: p.languages.clone(),
                })
                .collect();
            if let Some(i) = ui::choose(true, items)? {
                session::open(&projects[i].dir)?;
            }
        }
        Some("list") => {
            for p in index::scan()? {
                println!(
                    "{}\t{}\t{}\t{}",
                    p.name,
                    p.dir.display(),
                    p.trusted(),
                    p.languages.join(",")
                )
            }
        }
        Some("allow") => projects::allow(Path::new(args.get(1).map_or(".", String::as_str)))?,
        Some("open") => session::open(Path::new(args.get(1).map_or(".", String::as_str)))?,
        Some("daemon") => session::daemon()?,
        Some("watch") => session::watch()?,
        _ => {
            return Err(
                "launch-cat apps | projects | list | allow [DIR] | open [DIR] | daemon | watch --json"
                    .into(),
            );
        }
    }
    Ok(())
}
fn main() {
    if let Err(err) = run() {
        eprintln!("launch-cat: {err}");
        if matches!(
            std::env::args().nth(1).as_deref(),
            Some("projects" | "apps")
        ) {
            let _ = std::process::Command::new("notify-send")
                .args(["launch-cat", &err])
                .status();
        }
        std::process::exit(1)
    }
}
