use super::*;

/// A calibrated page and exactly the same reviewable commands as the
/// desktop. Writing a native project is opt-in and requires a valid preview.
pub(super) fn trace(path: &Path, width: &str, args: &[String]) -> Result<()> {
    let width = width.parse::<f64>().map_err(storage::err)?;
    let mut options = exchange::TraceOptions::default();
    let mut destination = None;
    let mut force = false;
    let mut flags = args.iter();
    while let Some(k) = flags.next() {
        let mut next = || flags.next().ok_or_else(|| format!("{k} needs a value"));
        match k.as_str() {
            "--threshold" => {
                options.threshold = next()?
                    .parse::<u8>()
                    .ok()
                    .filter(|v| *v > 0)
                    .ok_or("Use a threshold from 1 to 255.")?
            }
            "--min" => options.min_mm = next()?.parse().map_err(storage::err)?,
            "--fixed-thickness" => options.thickness = false,
            "--openings" => options.openings = true,
            "--shadows" => options.shadows = true,
            "--orthogonal" => options.angles = false,
            "--keep-noise" => options.clean = false,
            "--project" if destination.is_none() => destination = Some(next()?),
            "--force" => force = true,
            _ => return Err(format!("Unknown or repeated trace option: {k}")),
        }
    }
    let out = destination.map(|s| output(s, force, true)).transpose()?;
    let mut p = Project::blank();
    if let Some(name) = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
    {
        p.name = name.to_owned();
    }
    exchange::set_blueprint(&mut p, 0, path, width)?;
    let commands = exchange::trace_plan(&p, 0, options)?;
    if let Some(dest) = out {
        let q = p.preview(0, &commands)?;
        storage::create_project(dest, &q, force)?;
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&commands).map_err(storage::err)?
    );
    Ok(())
}
