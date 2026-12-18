mod cli;
#[cfg(feature = "desktop")]
mod editor;
mod mcp;
#[cfg(feature = "desktop")]
mod world;

use home_model::{Project, Result, exchange, storage};
use std::path::Path;
fn load_home(path: &Path) -> Result<Project> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sh3d"))
    {
        let migration = exchange::import_sh3d(path)?;
        for w in migration.warnings {
            eprintln!("{w}")
        }
        Ok(migration.project)
    } else {
        storage::load(path)
    }
}
fn main() {
    if let Err(message) = run() {
        eprintln!("Open Home 3D · {message}");
        std::process::exit(1)
    }
}
fn run() -> Result<()> {
    #[cfg(feature = "desktop")]
    let started = std::time::Instant::now();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if cli::dispatch(&args)? {
        return Ok(());
    }
    let mut path = None;
    let project = match args.first().map(String::as_str) {
        Some("--blank") => Project::blank(),
        Some("--prototype") => Project::prototype(),
        Some("--duplex") => Project::duplex(),
        Some("--stress" | "--benchmark") => Project::stress(cli::count(args.get(1))?),
        Some(file) => {
            let file = Path::new(file);
            let project = load_home(file)?;
            if file
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("oh3d"))
            {
                path = Some(file.to_owned())
            }
            project
        }
        None => Project::example(),
    };
    #[cfg(feature = "desktop")]
    {
        let mut editor = editor::Editor::new(project, path);
        if args.first().is_some_and(|s| s == "--benchmark") {
            let frames: usize = args
                .get(2)
                .map(|s| s.parse())
                .transpose()
                .map_err(storage::err)?
                .unwrap_or(120);
            if !(10..=5000).contains(&frames) {
                return Err("Use 10 to 5000 benchmark frames.".into());
            }
            editor = editor.benchmark(started, frames);
        }
        world::launch(editor);
        Ok(())
    }
    #[cfg(not(feature = "desktop"))]
    {
        let _ = (project, path);
        Err("This build has no desktop feature. Run --help for headless commands.".into())
    }
}
