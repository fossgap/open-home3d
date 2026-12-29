mod chat;
mod cli;
#[cfg(feature = "desktop")]
mod editor;
mod furniture_schema;
mod mcp;
mod product_schema;
mod public_http;
#[cfg(feature = "desktop")]
mod world;

use home_model::{Project, Result, exchange, storage};
use std::path::Path;
// A conversion is a new document even if the source needed no repairs.
// Both desktop entry points retain its notices for review.
struct Loaded {
    project: Project,
    conversion: Option<Vec<String>>,
}
fn read_home(path: &Path) -> Result<Loaded> {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "sh3d" | "sh3f" | "sh3t") {
        let migration = if ext == "sh3d" {
            exchange::import_sh3d(path)?
        } else {
            exchange::import_collection(path)?
        };
        Ok(Loaded {
            project: migration.project,
            conversion: Some(migration.warnings),
        })
    } else {
        Ok(Loaded {
            project: storage::load(path)?,
            conversion: None,
        })
    }
}
fn load_home(path: &Path) -> Result<Project> {
    let home = read_home(path)?;
    for warning in home.conversion.into_iter().flatten() {
        eprintln!("{warning}");
    }
    Ok(home.project)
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
    #[cfg(all(feature = "gles", target_os = "linux"))]
    if args == [world::offload::PROBE] {
        return world::offload::present();
    }
    if cli::dispatch(&args)? {
        return Ok(());
    }
    #[cfg(all(feature = "gles", target_os = "linux"))]
    // SAFETY: dispatch only falls through for desktop arguments, without
    // spawning threads. Configure EGL before loading a project or starting Bevy.
    let _egl_config = unsafe { world::offload::prepare() };
    let mut path = None;
    let mut imported = None;
    let project = match args.first().map(String::as_str) {
        Some("--blank") => Project::blank(),
        Some("--prototype") => Project::prototype(),
        Some("--duplex") => Project::duplex(),
        Some("--townhouse") => Project::townhouse(),
        Some("--stress" | "--benchmark") => Project::stress(cli::count(args.get(1))?),
        Some(file) => {
            let file = Path::new(file);
            let home = read_home(file)?;
            if let Some(notices) = home.conversion {
                imported = Some((file.to_owned(), notices));
            } else if file
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("oh3d"))
            {
                path = Some(file.to_owned())
            }
            home.project
        }
        None => Project::example(),
    };
    #[cfg(feature = "desktop")]
    {
        let mut editor = editor::Editor::new(project, path);
        if let Some((source, notices)) = imported {
            editor.imported(&source, notices)
        }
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
        if let Some(args) = world::launch(editor) {
            // Return from the event loop first so the renderer and project
            // lease are released before opening the same home again.
            let mut command =
                std::process::Command::new(std::env::current_exe().map_err(storage::err)?);
            command.args(args);
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                return Err(storage::err(command.exec()));
            }
            #[cfg(not(unix))]
            command.spawn().map_err(storage::err)?;
        }
        Ok(())
    }
    #[cfg(not(feature = "desktop"))]
    {
        let _ = (project, path, imported);
        Err("This build has no desktop feature. Run --help for headless commands.".into())
    }
}
