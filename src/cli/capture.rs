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
            "--ink" => {
                options.ink = match next()?.as_str() {
                    "auto" => exchange::TraceInk::Auto,
                    "dark" => exchange::TraceInk::Dark,
                    "light" => exchange::TraceInk::Light,
                    _ => return Err("Choose --ink auto, dark or light.".into()),
                }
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
    if !options.openings && exchange::has_opening_gaps(&candidates) {
        eprintln!("Aligned gaps were left open. Use --openings to look for doors and windows.");
    }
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
    let mut smooth = false;
    let (mut pair, mut disparity, mut invert) = (None, None, false);
    let mut maps = vec![];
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
            "--stereo" if pair.is_none() => pair = Some(next()?),
            "--disparity" if disparity.is_none() => disparity = Some(next()?),
            "--invert-maps" => invert = true,
            "--smooth" => smooth = true,
            "--depth-map" | "--back-map" | "--side-map" | "--opposite-map" | "--top-map"
            | "--bottom-map" => {
                let (view, opposite) = match k.as_str() {
                    "--depth-map" => (PhotoView::Front, false),
                    "--back-map" => (PhotoView::Front, true),
                    "--side-map" => (PhotoView::Side, false),
                    "--opposite-map" => (PhotoView::Side, true),
                    "--top-map" => (PhotoView::Top, false),
                    _ => (PhotoView::Top, true),
                };
                maps.push((view, opposite, next()?));
            }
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
    if let Some(path) = pair {
        let key = item
            .photo_key(PhotoView::Front)
            .ok_or("Missing front photo")?;
        let size = exchange::image_dimensions(&p.assets[key].bytes)?;
        let image = exchange::load_texture(&mut p, Path::new(path))?;
        let mut layer = DepthLayer::new(PhotoView::Front, false);
        let (near, far, vertical) = match disparity {
            Some(data) => measured_shift(data, size)?,
            None => (0, 0, 0),
        };
        layer.source = Some(DepthSource::Stereo {
            image,
            near,
            far,
            vertical,
        });
        item.set_depth_layer(layer)?;
    } else if disparity.is_some() {
        return Err("Supply a second photograph with --stereo.".into());
    }
    if maps.is_empty() && invert {
        return Err("Specify a depth map to invert.".into());
    }
    for (view, opposite, path) in maps {
        if item.depth_layer(view, opposite).is_some() {
            return Err("Supply one depth source per face.".into());
        }
        let image = exchange::load_texture(&mut p, Path::new(path))?;
        let mut layer = DepthLayer::new(view, opposite);
        layer.source = Some(DepthSource::Map { image, invert });
        item.set_depth_layer(layer)?;
    }
    if smooth {
        item.set_photo_smoothing(true)?;
    }
    exchange::bake_photos(&mut p, &mut item)?;
    p.name = item.name.clone();
    let measurements = serde_json::json!({"width":item.width,"height":item.height,"depth":item.depth,"views":1+extra.iter().flatten().count()+usize::from(pair.is_some()),"depth_layers":item.photo_views.as_ref().map_or(0, |v| v.depths.len())});
    p.custom.push(item);
    p.add_item(0, &kind, Point::ZERO)?;
    storage::create_project(out, &p, force)?;
    println!("{measurements}");
    Ok(())
}

fn measured_shift(data: &str, (w, h): (u32, u32)) -> Result<(u16, u16, i16)> {
    let values = data
        .split(',')
        .map(|s| s.trim().parse::<f64>().map_err(storage::err))
        .collect::<Result<Vec<_>>>()?;
    let error =
        "Give near and far disparities in pixels, optionally followed by the vertical shift.";
    if !(2..=3).contains(&values.len()) || values.iter().any(|v| !v.is_finite()) {
        return Err(error.into());
    }
    let convert = |d: f64| (10_000. * d / w as f64).round() as u16;
    let (near, far) = (convert(values[0]), convert(values[1]));
    if far == 0 || near <= far {
        return Err(error.into());
    }
    let vertical = (10_000. * values.get(2).unwrap_or(&0.) / h as f64).round() as i16;
    Ok((near, far, vertical))
}
