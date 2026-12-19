use super::*;
use assistant::{PhotoPalette, Style};

pub(super) fn run(p: &Project, args: &[String]) -> Result<()> {
    let mut style = Style::Scandinavian;
    let mut level = 0;
    let mut room = None;
    let mut photo = None;
    let mut project = None;
    let mut colors = false;
    let mut force = false;
    let mut it = args.iter();
    while let Some(key) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("Missing value for {key}"));
        match key.as_str() {
            "--style" => style = Style::parse(value()?)?,
            "--room" => room = Some(value()?.parse::<Id>().map_err(storage::err)?),
            "--level" => {
                level = value()?
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .ok_or("Levels start at 1.")?
            }
            "--photo" => photo = Some(Path::new(value()?)),
            "--colours-only" | "--colors-only" => colors = true,
            "--project" => project = Some(value()?),
            "--force" => force = true,
            _ => return Err(format!("Unknown style option {key}")),
        }
    }
    let mut scheme = style.scheme();
    scheme.colors_only = colors;
    if let Some(path) = photo {
        PhotoPalette::from_path(path)?.apply(&mut scheme);
    }
    let changes = scheme.edits(p.levels.get(level).ok_or("Unknown floor")?, room)?;
    if changes.commands.is_empty() {
        return Err("No matching finishes to change.".into());
    }
    if let Some(dest) = project {
        let out = output(dest, force, true)?;
        storage::create_project(out, &changes.preview(p, level)?, force)?;
    } else {
        if changes.commands.len() > 512 {
            return Err("Choose a room or use --project to apply more than 512 finishes.".into());
        }
        p.preview(level, &changes.commands)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&changes.commands).map_err(storage::err)?
        );
    }
    Ok(())
}
