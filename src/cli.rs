mod capture;
mod style;
use crate::load_home;
use home_model::{
    exchange::{Output, Paper, SheetView},
    *,
};
use std::path::Path;
const HELP:&str="Open Home 3D
  open-home3d [PROJECT.oh3d | PROJECT.sh3d | --blank | --prototype | --duplex | --townhouse | --stress COUNT]
  open-home3d --benchmark COUNT [FRAMES]
  open-home3d example OUT.oh3d [--blank | --prototype | --duplex | --townhouse | --stress COUNT]
  open-home3d convert IN.sh3d OUT.oh3d   (also older .oh3d, .sh3f or .sh3t libraries)
  open-home3d trace PLAN WIDTH_MM [--project OUT.oh3d] [--openings] [--threshold N] [--min MM]
                       [--page N] [--corners x0,y0,x1,y1,x2,y2,x3,y3 --height MM]
                       [--ink auto|dark|light] [--shadows] [--orthogonal] [--keep-noise] [--fixed-thickness] [--strokes-only] [--review]
  open-home3d model MODEL OUT.oh3d [--unit m|cm|mm|in|ft | --size WIDTH,DEPTH,HEIGHT] [--up y|z|x] [--force]
  open-home3d photo FRONT OUT.oh3d --width MM [--height MM] [--depth MM] [--side FILE]
                       [--top FILE] [--reverse-side] [--reverse-top] [--tolerance N] [--masks JSON]
                       [--stereo RIGHT [--disparity NEAR_PX,FAR_PX[,Y_PX]]] [--depth-map FRONT]
                       [--back-map FILE] [--side-map FILE] [--opposite-map FILE] [--top-map FILE]
                       [--bottom-map FILE] [--invert-maps] [--smooth]
  open-home3d check PROJECT [--walk]
  open-home3d export PROJECT OUT [options]
  open-home3d render-devices
  open-home3d models
  open-home3d chat PROJECT \"message\" [--level N] [--image PLAN.png] [--image DETAILS.png ...] [--web-search] [--progress]
  open-home3d render PROJECT OUT.png|OUT.mp4 [--device auto|cpu|gpu] [--panorama] [--walk | --shot N] [--width N] [--samples N] [--seconds N] [--fps N] [--resume] [--level N] [--all]
                       [--sky hills|meadow|IMAGE] [--sky-angle DEGREES] [--sky-ev STOPS]
  open-home3d consult PROJECT \"design question\" [--level N] [--image PLAN.png] [--image DETAILS.png ...] [--web-search] [--progress]
  open-home3d interpret PROJECT \"design request\" [--level N] [--image PLAN.png] [--image DETAILS.png ...] [--web-search] [--progress]
  open-home3d mcp PROJECT.oh3d
  open-home3d mcp --live SOCKET
  open-home3d plugin PROJECT PLUGIN.json|SCRIPT.rhai [--level N] [--selected ID] [key=value ...]
  open-home3d style PROJECT [--style NAME] [--room ID] [--level N] [--photo IMAGE] [--colours-only]
                        [--project OUT.oh3d] [--force]
  open-home3d suggest PROJECT \"request\" [--level N] [--variant 1..5]
  open-home3d apply PROJECT COMMANDS.json OUT.oh3d [--level N]

Export by extension
  .html   Offline tour with saved viewpoints
  .pdf .png .svg   Paper drawing
  .obj .glb .gltf  3D model
  .zip             Wavefront OBJ, MTL and textures
  .dae .3ds         Standalone COLLADA or 3D Studio with material colours
  .dae.zip .3ds.zip Model and PNG textures
  .kmz              Textured map model at 0°, 0°. Add --location to share Sun coordinates
  .csv    Shopping list and estimates
  .json   Editable design data without binary assets

Options
  --level N   One-based floor number (default 1)
  --all       Include all levels in a drawing, 3D model, render or HTML tour
  --services | --no-services   Show or hide service routes and device callouts on PDF, PNG and SVG drawings
  --web-search  Allow the Assistant to search the web with the configured provider
  --progress  Write Assistant tool names and validation errors to stderr
  --scale N   Paper scale denominator (default 50), or --fit for all sheets
  --paper a4|a3|a2|a1|a0|letter|legal|tabloid   --portrait
  --view plan|south|east|north|west|section|set   (sets require PDF)
  --angle DEGREES  --section 0..1  --section-b 0..1
  --width N   Long side for a plan image (default 2400 pixels)
  --resume    Save and reuse completed frames beside an MP4 until it is published
  --force     Replace an existing output file";
pub fn count(n: Option<&String>) -> Result<usize> {
    n.and_then(|s| s.parse().ok())
        .filter(|n| (1..=10000).contains(n))
        .ok_or_else(|| "Choose a count from 1 to 10000".into())
}
struct Options {
    images: Vec<std::path::PathBuf>,
    progress: bool,
    web_search: bool,
    services: Option<bool>,
    variant: usize,
    level: usize,
    paper: Paper,
    fit: bool,
    width: u32,
    all: bool,
    location: bool,
    force: bool,
}
impl Options {
    fn parse(args: &[String], allow_image: bool) -> Result<Self> {
        let mut o = Self {
            images: vec![],
            progress: false,
            web_search: false,
            services: None,
            variant: 0,
            level: 0,
            paper: Paper::default(),
            fit: false,
            width: 2400,
            all: false,
            location: false,
            force: false,
        };
        let mut it = args.iter();
        while let Some(k) = it.next() {
            let mut value = || {
                it.next()
                    .map(|s| s.as_str())
                    .ok_or_else(|| format!("{k} needs a value"))
            };
            match k.as_str() {
                "--services" | "--no-services" if !allow_image => {
                    if o.services.replace(k == "--services").is_some() {
                        return Err("Choose --services or --no-services once per drawing.".into());
                    }
                }
                "--progress" if allow_image => o.progress = true,
                "--web-search" if allow_image => o.web_search = true,
                "--image" if allow_image => {
                    if o.images.len() >= crate::chat::MAX_IMAGES {
                        return Err("Attach up to four images per message.".into());
                    }
                    o.images.push(value()?.into());
                }
                "--variant" => {
                    o.variant = value()?
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (1..=5).contains(n))
                        .ok_or("Use variants 1 to 5")?
                        - 1
                }
                "--level" => {
                    o.level = value()?
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| i.checked_sub(1))
                        .ok_or("Levels start at 1")?
                }
                "--location" => o.location = true,
                "--fit" => o.fit = true,
                "--scale" => o.paper.scale = value()?.parse().map_err(storage::err)?,
                "--angle" => {
                    o.paper.angle = value()?.parse().map_err(storage::err)?;
                    if !(-360.0..=360.0).contains(&o.paper.angle) {
                        return Err("Use a cut angle between -360 and 360 degrees".into());
                    }
                }
                "--section" | "--section-b" => {
                    let pos = value()?.parse().map_err(storage::err)?;
                    if k == "--section" {
                        o.paper.section = pos;
                    } else {
                        o.paper.section_b = pos;
                    }
                    if !(0.0..=1.).contains(&pos) {
                        return Err("Use a section position from 0 to 1".into());
                    }
                }
                "--paper" => {
                    o.paper.size = match value()?.to_lowercase().as_str() {
                        "a4" => [210., 297.],
                        "a3" => [297., 420.],
                        "a2" => [420., 594.],
                        "a1" => [594., 841.],
                        "a0" => [841., 1189.],
                        "legal" => [215.9, 355.6],
                        "tabloid" => [279.4, 431.8],
                        "letter" => [215.9, 279.4],
                        _ => return Err("Use A4 to A0, letter, legal or tabloid".into()),
                    }
                }
                "--view" => {
                    o.paper.view = match value()? {
                        "plan" => SheetView::Plan,
                        "south" => SheetView::South,
                        "east" => SheetView::East,
                        "north" => SheetView::North,
                        "west" => SheetView::West,
                        "set" => SheetView::Set,
                        "section" => SheetView::Section,
                        _ => {
                            return Err("Use plan, south, east, north, west, section or set".into());
                        }
                    }
                }
                "--width" => {
                    o.width = value()?.parse().map_err(storage::err)?;
                    if !(200..=4096).contains(&o.width) {
                        return Err("Use 200 to 4096 pixels".into());
                    }
                }
                "--portrait" => o.paper.landscape = false,
                "--all" => o.all = true,
                "--force" => o.force = true,
                _ => return Err(format!("Unknown option {k}")),
            }
        }
        Ok(o)
    }
}
fn extension(path: &Path) -> &str {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
}
fn output(path: &str, force: bool, native: bool) -> Result<&Path> {
    let out = Path::new(path);
    if native && !extension(out).eq_ignore_ascii_case("oh3d") {
        return Err("Project files must end in .oh3d".into());
    }
    if !storage::parent(out).is_dir() {
        return Err(format!(
            "Folder unavailable. Choose an existing folder. {}",
            storage::parent(out).display()
        ));
    }
    if out.exists() && !force {
        return Err(format!(
            "{} already exists. Choose a new name or pass --force.",
            out.display()
        ));
    }
    Ok(out)
}
pub fn dispatch(args: &[String]) -> Result<bool> {
    let Some(command) = args.first() else {
        return Ok(false);
    };
    let arg = |i: usize| {
        args.get(i)
            .map(String::as_str)
            .ok_or("Missing argument. See --help")
    };
    match command.as_str() {
        "--version" | "-V" => println!("Open Home 3D {}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "help" => println!("{HELP}"),
        "example" => {
            let force = args.iter().any(|a| a == "--force");
            let out = output(arg(1)?, force, true)?;
            let opts: Vec<_> = args[2..]
                .iter()
                .filter(|s| *s != "--force")
                .map(String::as_str)
                .collect();
            let p = match opts.as_slice() {
                [] => Project::example(),
                ["--prototype"] => Project::prototype(),
                ["--duplex"] => Project::duplex(),
                ["--townhouse"] => Project::townhouse(),
                ["--blank"] => Project::blank(),
                ["--stress", n] => Project::stress(count(Some(&n.to_string()))?),
                _ => return Err("See --help for supported examples".into()),
            };
            storage::create_project(out, &p, force)?;
        }
        "model" => {
            use exchange::ModelSize;
            let source = Path::new(arg(1)?);
            let dest = arg(2)?;
            let mut size = None;
            let mut up = None;
            let mut force = false;
            let mut args = args[3..].iter();
            while let Some(key) = args.next() {
                match key.as_str() {
                    "--force" => force = true,
                    "--up" if up.is_none() => {
                        up = Some(
                            match args.next().map(|s| s.to_ascii_lowercase()).as_deref() {
                                Some("x") => exchange::ModelUp::X,
                                Some("y") => exchange::ModelUp::Y,
                                Some("z") => exchange::ModelUp::Z,
                                _ => return Err("Use --up x, y or z.".into()),
                            },
                        )
                    }
                    "--unit" if size.is_none() => {
                        let unit = match args.next().map(String::as_str) {
                            Some("m") => 1000.,
                            Some("cm") => 10.,
                            Some("mm") => 1.,
                            Some("in") => 25.4,
                            Some("ft") => 304.8,
                            _ => return Err("Use --unit m, cm, mm, in or ft.".into()),
                        };
                        size = Some(ModelSize::MillimetresPerUnit(unit));
                    }
                    "--size" if size.is_none() => {
                        let values = args
                            .next()
                            .ok_or("Give width, depth and height in millimetres.")?
                            .split(',')
                            .map(|s| s.trim().parse::<f64>().map_err(storage::err))
                            .collect::<Result<Vec<_>>>()?;
                        size =
                            Some(ModelSize::Exact(values.try_into().map_err(
                                |_| "Give width, depth and height in millimetres.",
                            )?));
                    }
                    _ => return Err("Use --unit or --size once, with optional --force.".into()),
                }
            }
            let out = output(dest, force, true)?;
            let mut project = Project::blank();
            let kind = exchange::ModelImport::read(source)?.insert(
                &mut project,
                size.unwrap_or(ModelSize::MillimetresPerUnit(1000.)),
                up.unwrap_or_default(),
            )?;
            let id = project.add_item(0, &kind, Point::ZERO)?;
            let item = project.levels[0]
                .item(id)
                .ok_or("Missing catalogue piece")?;
            let dims = [item.width, item.depth, item.height];
            project.name = item.name.clone();
            storage::create_project(out, &project, force)?;
            println!(
                "{}",
                serde_json::json!({"id":id,"size_mm":dims,"assets":project.assets.len()})
            );
        }
        "local-ai" => {
            return Err("The embedded model has been retired. Choose a provider in Assistant, including Ollama for local models.".into());
        }
        "models" => {
            use crate::chat::config::{Profile, Providers};
            let profile = Profile::from_cli_for_models(Providers::load()?);
            let stop = std::sync::atomic::AtomicBool::new(false);
            let names = crate::chat::models(&profile, None, &stop)?;
            println!("{}", serde_json::to_string(&names).map_err(storage::err)?)
        }
        "render-devices" => println!(
            "{}",
            serde_json::to_string_pretty(&render::devices()).map_err(storage::err)?
        ),
        "render" => {
            let p = load_home(Path::new(arg(1)?))?;
            render_file(p, arg(2)?, &args[3..])?
        }
        "mcp" if args.len() == 3 && arg(1)? == "--live" => {
            crate::mcp::serve_live(Path::new(arg(2)?))?
        }
        "mcp" => {
            if args.len() != 2 {
                return Err("Provide exactly one project.".into());
            }
            crate::mcp::serve(Path::new(arg(1)?))?
        }
        "plugin" => {
            let p = load_home(Path::new(arg(1)?))?;
            let spec = plugin::Plugin::load(Path::new(arg(2)?))?;
            let mut selected = None;
            let mut level = 0;
            let mut values = plugin::Arguments::new();
            let mut it = args[3..].iter();
            while let Some(next) = it.next() {
                match next.as_str() {
                    "--selected" => {
                        selected = Some(
                            it.next()
                                .ok_or("Missing selected ID")?
                                .parse()
                                .map_err(storage::err)?,
                        )
                    }
                    "--level" => {
                        level = it
                            .next()
                            .and_then(|n| n.parse::<usize>().ok())
                            .and_then(|n| n.checked_sub(1))
                            .ok_or("Levels start at 1")?
                    }
                    other => {
                        let (key, value) = other.split_once('=').ok_or("Use parameter=value")?;
                        values.insert(key.to_string(), value.parse().map_err(storage::err)?);
                    }
                }
            }
            let edits = spec.run(&p, level, &values, selected)?;
            let result = p.preview(level, &edits)?;
            for w in assistant::warnings(&p, &result, level) {
                eprintln!("{w}")
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&edits).map_err(storage::err)?
            )
        }
        "style" => style::run(&load_home(Path::new(arg(1)?))?, &args[2..])?,
        "suggest" | "consult" | "interpret" | "chat" => {
            let p = load_home(Path::new(arg(1)?))?;
            let text = arg(2)?;
            let o = Options::parse(&args[3..], command != "suggest")?;
            if o.location {
                return Err("Use --location only when exporting a KMZ.".into());
            }
            if o.services.is_some() {
                return Err(
                    "Use --services or --no-services only when exporting a drawing.".into(),
                );
            }
            let (edits, warnings) = if command == "suggest" {
                let ready = assistant::prepare(
                    &p,
                    o.level,
                    text,
                    o.variant,
                    None,
                    &std::sync::atomic::AtomicBool::new(false),
                )?;
                (ready.commands, ready.warnings)
            } else {
                use crate::chat::{self, Progress};
                let profile = chat::config::Profile::from_cli()?;
                let stop = std::sync::atomic::AtomicBool::new(false);
                let mut activity = Vec::new();
                let images = o
                    .images
                    .iter()
                    .map(|path| chat::Attachment::load(path))
                    .collect::<Result<Vec<_>>>()?;
                let request = chat::Request {
                    profile: &profile,
                    key: None,
                    project: &p,
                    level: o.level,
                    selection: &[],
                    web_search: o.web_search,
                    history: &[],
                    question: text,
                    images: &images,
                    live_preview: false,
                    pending: &[],
                    read_only: command == "consult",
                    language: "",
                };
                let reply = chat::ask(request, &stop, |event| match event {
                    Progress::BeginReply | Progress::Preview(_) | Progress::Searching => (),
                    Progress::Text(_text) => (),
                    Progress::Tool { name, error } => {
                        if o.progress {
                            eprintln!(
                                "{} · {} · {}",
                                activity.len() + 1,
                                name.chars()
                                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                                    .take(50)
                                    .collect::<String>(),
                                error
                                    .as_deref()
                                    .unwrap_or("OK")
                                    .chars()
                                    .filter(|c| !c.is_control())
                                    .take(640)
                                    .collect::<String>()
                            );
                        }
                        activity.push(serde_json::json!({"name": name, "ok": error.is_none()}))
                    }
                })?;
                let (commands, layout, warnings) = match reply.draft {
                    Some(draft) => (Some(draft.ready.commands), draft.plan, draft.ready.warnings),
                    None => (None, None, vec![]),
                };
                if command == "consult" {
                    println!(
                        "{}",
                        chat::search::with_sources(&reply.text, &reply.sources)
                    );
                    return Ok(true);
                }
                if command == "chat" {
                    let result = serde_json::json!({
                        "text": reply.text, "commands": commands, "layout": layout,
                        "warnings": warnings, "applied": false, "tools": activity,
                        "calls": reply.calls, "tokens": reply.tokens, "incomplete":reply.incomplete,
                        "sources":reply.sources
                    });
                    println!("{result}");
                    return Ok(true);
                }
                for (i, source) in reply.sources.iter().enumerate() {
                    eprintln!("[{}] {} {}", i + 1, source.title, source.url);
                }
                if reply.incomplete {
                    return Err(format!(
                        "{} Use chat to inspect the partial proposal.",
                        reply.text
                    ));
                }
                let commands = commands
                    .ok_or("The provider returned no proposed edits. Use chat for advice.")?;
                (commands, warnings)
            };
            for w in warnings {
                eprintln!("{w}")
            }
            let output = serde_json::to_string_pretty(&edits).map_err(storage::err)?;
            // A dense mesh can fit the apply limit only in its compact form.
            if output.len() >= 1024 * 1024 {
                println!("{}", serde_json::to_string(&edits).map_err(storage::err)?)
            } else {
                println!("{output}")
            }
        }
        "trace" => capture::trace(Path::new(arg(1)?), arg(2)?, &args[3..])?,
        "photo" => capture::photo(Path::new(arg(1)?), arg(2)?, &args[3..])?,
        "check" => {
            let p = load_home(Path::new(arg(1)?))?;
            p.validate()?;
            let mut result = serde_json::json!({"project":p.name,"revision":storage::fingerprint(&p)?,
                "assets":p.assets.len(),"levels":p.levels.iter().map(|l|serde_json::json!({
                    "id":l.id,"name":l.name,"rooms":l.rooms.iter().filter(|r| !r.outdoor && !r.floor_hidden).count(),"area_m2":l.area(),"outdoor_m2":l.outdoor_area(),"walls":l.walls.len(),
                    "openings":l.walls.iter().map(|w|w.openings.len()).sum::<usize>(),"items":l.items.len()
                })).collect::<Vec<_>>()});
            match &args[2..] {
                [] => (),
                [walk] if walk == "--walk" => {
                    result["stair_access"] = serde_json::json!(p.stair_access())
                }
                _ => return Err("Use check PROJECT [--walk]".into()),
            }
            println!("{result}");
        }
        "convert" | "apply" | "export" => {
            let p = load_home(Path::new(arg(1)?))?;
            let n = if command == "apply" { 3 } else { 2 };
            let dest = arg(n)?;
            let o = Options::parse(&args[n + 1..], false)?;
            if o.location && command != "export" {
                return Err("Use --location only when exporting a KMZ.".into());
            }
            if o.services.is_some() && command != "export" {
                return Err(
                    "Use --services or --no-services only when exporting a drawing.".into(),
                );
            }
            let out = output(dest, o.force, command != "export")?;
            if o.level >= p.levels.len() {
                return Err("Unknown floor".into());
            }
            match command.as_str() {
                "convert" => storage::create_project(out, &p, o.force)?,
                "apply" => {
                    let bytes = storage::read_bytes(Path::new(arg(2)?), 1024 * 1024)?;
                    let commands: Vec<Command> =
                        serde_json::from_slice(&bytes).map_err(storage::err)?;
                    let q = p.preview(o.level, &commands)?;
                    storage::create_project(out, &q, o.force)?;
                }
                _ => {
                    let mut kind = Output::from_path(out)?;
                    if o.location {
                        if kind != Output::Kmz {
                            return Err("Use --location only when exporting a KMZ.".into());
                        }
                        kind = Output::KmzLocated;
                    }
                    let mut p = p;
                    if let Some(shown) = o.services {
                        if !matches!(kind, Output::Pdf | Output::Svg | Output::Png) {
                            return Err(
                                "Service visibility applies to PDF, PNG and SVG drawings.".into()
                            );
                        }
                        for l in &mut p.levels {
                            l.services_hidden = !shown;
                        }
                    }
                    let mut paper = o.paper;
                    if o.fit {
                        paper.scale = paper.fit_scale(&p, o.level, o.all)?;
                    }
                    let bytes = kind.bytes(&p, o.level, paper, o.width, o.all)?;
                    storage::write_output(out, &bytes, o.force)?
                }
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn render_file(mut project: Project, name: &str, args: &[String]) -> Result<()> {
    use home_model::render::{Media, Settings};
    let mut cfg = Settings::default();
    let mut idx = 0;
    let mut viewpoint = None;
    let (mut walk, mut force) = (false, false);
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let mut number = || {
            it.next()
                .and_then(|v| v.parse::<u32>().ok())
                .ok_or_else(|| format!("Give a positive number after {k}"))
        };
        match k.as_str() {
            "--level" => idx = number()?.checked_sub(1).ok_or("Levels start at 1")? as usize,
            "--shot" => {
                viewpoint = Some(number()?.checked_sub(1).ok_or("Views start at 1")? as usize)
            }
            "--panorama" => cfg.media = Media::Panorama,
            "--sky" => match it.next().map(String::as_str) {
                Some("hills") => project.sun.horizon.source = Landscape::Hills,
                Some("meadow") => project.sun.horizon.source = Landscape::Meadow,
                Some(path) => scene::load_panorama(&mut project, Path::new(path))?,
                None => return Err("Use --sky with hills, meadow or a 2:1 panorama file.".into()),
            },
            "--sky-angle" => {
                project.sun.horizon.turn = it
                    .next()
                    .and_then(|s| s.parse::<i16>().ok())
                    .filter(|d| (-180..=180).contains(d))
                    .ok_or("Choose a sky angle from -180 to 180 degrees.")?
            }
            "--sky-ev" => {
                let exposure = it
                    .next()
                    .and_then(|s| s.parse::<f32>().ok())
                    .filter(|v| (-3.0..=3.0).contains(v))
                    .ok_or("Choose an exposure between -3 and 3 EV.")?;
                project.sun.horizon.exposure = (exposure * 10.).round() as i8;
            }
            "--all" => cfg.all_levels = true,
            "--walk" => walk = true,
            "--force" => force = true,
            "--width" => cfg.width = number()?,
            "--seconds" => cfg.seconds = number()?,
            "--samples" => cfg.samples = number()?,
            "--device" => {
                cfg.device = match it.next().map(String::as_str) {
                    Some("auto") => render::RenderDevice::Auto,
                    Some("cpu") => render::RenderDevice::Cpu,
                    Some("gpu") => render::RenderDevice::Gpu,
                    _ => return Err("Choose --device auto, cpu or gpu.".into()),
                }
            }
            "--fps" => cfg.fps = number()?,
            "--resume" => cfg.resume = true,
            _ => return Err(format!("Unknown render option {k}")),
        }
    }
    let p = &project;
    if walk && viewpoint.is_some() {
        return Err("Choose --walk or --shot for the camera position.".into());
    }
    let level = p.levels.get(idx).ok_or("Unknown level")?;
    let path = output(name, force, false)?;
    match extension(path).to_lowercase().as_str() {
        "png" => {}
        "mp4" if cfg.media != Media::Panorama && viewpoint.is_none() && !walk => {
            cfg.media = Media::Movie
        }
        _ => {
            return Err(
                "Use .png for a still or panorama. Movie paths use .mp4 and the saved viewpoints."
                    .into(),
            );
        }
    }
    if cfg.resume && cfg.media != Media::Movie {
        return Err("Use --resume only with MP4 video exports.".into());
    }
    cfg.height = if cfg.media == Media::Panorama {
        cfg.width / 2
    } else {
        (cfg.width.saturating_mul(9) / 16) & !1
    };
    cfg.validate()?;
    let mut shot = if let Some(i) = viewpoint {
        *level.shots.get(i).ok_or("No such saved viewpoint.")?
    } else {
        cfg.default_shot(p, level)
    };
    if walk {
        shot = scene::Shot {
            pose: cfg.entrance(p, level),
            cutaway: false,
        }
    }
    if cfg.media == Media::Panorama {
        shot.cutaway = false
    }
    let progress = render::Progress::default();
    render::capture_checked(p, idx, shot, cfg, path, &progress, force)?;
    if cfg.resume {
        eprintln!(
            "Reused {} of {} frames.",
            progress.reused_frames(),
            cfg.seconds * cfg.fps
        );
    }
    eprintln!("Rendered with {}", progress.backend());
    Ok(())
}
