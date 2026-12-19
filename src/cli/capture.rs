use super::*;

/// A calibrated page and exactly the same reviewable commands as the
/// desktop. Writing a native project is opt-in and requires a valid preview.
pub(super) fn trace(path: &Path, width: &str, args: &[String]) -> Result<()> {
    let width = width.parse::<f64>().map_err(storage::err)?;
    let mut options = exchange::TraceOptions::default();
    let mut review = false;
    let (mut height, mut corners, mut sheet) = (None, None, None);
    let mut destination = None;
    let mut force = false;
    let mut flags = args.iter();
    while let Some(k) = flags.next() {
        let mut next = || flags.next().ok_or_else(|| format!("{k} needs a value"));
        match k.as_str() {
            "--page" if sheet.is_none() => {
                sheet = Some(next()?.parse::<u32>().map_err(storage::err)?)
            }
            "--height" if height.is_none() => {
                height = Some(next()?.parse::<f64>().map_err(storage::err)?)
            }
            "--corners" if corners.is_none() => {
                let raw = next()?
                    .split(',')
                    .map(|s| s.trim().parse::<f64>().map_err(storage::err))
                    .collect::<Result<Vec<_>>>()?;
                if raw.len() != 8 {
                    return Err("Give four x,y pairs as fractions of the source image.".into());
                }
                corners = Some(std::array::from_fn(|i| pt(raw[i * 2], raw[i * 2 + 1])));
            }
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
            "--strokes-only" => options.recognize = false,
            "--review" => review = true,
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
    if height.is_some() != corners.is_some() {
        return Err("Supply both --height MM and --corners x0,y0,x1,y1,x2,y2,x3,y3.".into());
    }
    exchange::set_blueprint_page(&mut p, 0, path, width, sheet.unwrap_or(1))?;
    if let (Some(height), Some(corners)) = (height, corners) {
        exchange::rectify_blueprint(&mut p, 0, corners, pt(width, height))?;
    }
    let candidates = exchange::trace_candidates(&p, 0, options)?;
    let commands = candidates
        .iter()
        .filter(|c| c.enabled)
        .map(|c| c.command.clone())
        .collect::<Vec<_>>();
    if let Some(dest) = out {
        let q = p.preview(0, &commands)?;
        storage::create_project(dest, &q, force)?;
    }
    println!(
        "{}",
        if review {
            serde_json::to_string_pretty(&candidates)
        } else {
            serde_json::to_string_pretty(&commands)
        }
        .map_err(storage::err)?
    );
    Ok(())
}

pub(super) fn photo(front: &Path, destination: &str, args: &[String]) -> Result<()> {
    let (mut width, mut depth, mut height) = (None, None, None);
    let mut extra = [None, None];
    let mut reversed = [false; 2];
    let mut masks = std::collections::BTreeMap::<String, PhotoMask>::new();
    let mut tolerance = None;
    let mut force = false;
    let mut flags = args.iter();
    while let Some(k) = flags.next() {
        let mut next = || flags.next().ok_or_else(|| format!("{k} needs a value"));
        match k.as_str() {
            "--width" | "--height" | "--depth" => {
                let value = next()?
                    .parse::<f64>()
                    .ok()
                    .filter(|x| (1.0..=100_000.).contains(x))
                    .ok_or("Use dimensions from 1 to 100000 mm.")?;
                match k.as_str() {
                    "--width" => width = Some(value),
                    "--height" => height = Some(value),
                    _ => depth = Some(value),
                }
            }
            "--side" => extra[0] = Some(next()?),
            "--top" => extra[1] = Some(next()?),
            "--reverse-side" => reversed[0] = true,
            "--reverse-top" => reversed[1] = true,
            "--tolerance" => {
                tolerance = Some(
                    next()?
                        .parse::<u16>()
                        .ok()
                        .filter(|t| *t <= 765)
                        .ok_or("Use a tolerance from 0 to 765.")?,
                )
            }
            "--masks" => {
                masks =
                    serde_json::from_slice(&storage::read_bytes(Path::new(next()?), 512 * 1024)?)
                        .map_err(storage::err)?
            }
            "--force" => force = true,
            _ => return Err(format!("Unknown photo option: {k}")),
        }
    }
    let out = output(destination, force, true)?;
    let width = width.ok_or("Specify --width in millimetres.")?;
    let mut p = Project::blank();
    let kind = exchange::import_photo(&mut p, front, width, depth.unwrap_or(600.), height)?;
    let mut item = p.custom.pop().ok_or("Missing catalogue piece")?;
    let mut mask = |name: &str| {
        masks.remove(name).unwrap_or_else(|| {
            let mut m = PhotoMask::default();
            if let Some(t) = tolerance {
                m.tolerance = t
            }
            m
        })
    };
    item.photo_mask = Some(mask("front"));
    let ratio = exchange::photo_ratio(&p, &item, PhotoView::Front)?;
    if height.is_none() {
        item.height = (width / ratio).round();
    }
    for (n, (view, name)) in [(PhotoView::Side, "side"), (PhotoView::Top, "top")]
        .into_iter()
        .enumerate()
    {
        if let Some(file) = extra[n] {
            let key = exchange::load_texture(&mut p, Path::new(file))?;
            item.set_photo_view(view, Some(key))?;
            let src = item.photo_views.as_mut().unwrap().source_mut(view).unwrap();
            src.mask = mask(name);
            src.reversed = reversed[n];
            if depth.is_none() {
                depth = Some(exchange::depth_from_photo(&p, &item, view)?.round());
            }
        } else if reversed[n] {
            return Err(format!("Provide --{name} before reversing that view."));
        }
    }
    if !masks.is_empty() {
        return Err("Supply masks only for the front, side and top photographs provided.".into());
    }
    item.depth = depth.ok_or("A front photo needs --depth, --side or --top.")?;
    exchange::bake_photos(&mut p, &mut item)?;
    p.name = item.name.clone();
    let measurements = serde_json::json!({"width":item.width,"height":item.height,"depth":item.depth,"views":1+extra.iter().flatten().count()});
    p.custom.push(item);
    p.add_item(0, &kind, Point::ZERO)?;
    storage::create_project(out, &p, force)?;
    println!("{measurements}");
    Ok(())
}
