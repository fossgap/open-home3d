use crate::{storage::*, *};

use image::{DynamicImage, ImageFormat, ImageReader, Limits, RgbaImage};
use std::io::Cursor;
use std::path::Path;
use std::process::Command as Process;

pub fn decode_image(bytes: &[u8]) -> Result<RgbaImage> {
    let reader = || {
        ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(err)
    };
    let (w, h) = reader()?.into_dimensions().map_err(err)?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 32_000_000 {
        return Err("Image must have 1 to 32 million pixels or fewer".into());
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(200_000_000);
    let mut r = reader()?;
    r.limits(limits);
    let img = r.decode().map_err(err)?;
    Ok(if w.max(h) > 2048 {
        img.thumbnail(2048, 2048).into_rgba8()
    } else {
        img.into_rgba8()
    })
}
pub fn png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).map_err(err)?;
    Ok(out.into_inner())
}
fn convert_page(bytes: &[u8], svg: bool) -> Result<Vec<u8>> {
    if svg {
        let text = std::str::from_utf8(bytes).map_err(err)?;
        let doc = roxmltree::Document::parse(text).map_err(err)?;
        if !doc.root_element().has_tag_name("svg")
            || doc.descendants().any(|node| {
                matches!(
                    node.tag_name().name(),
                    "image" | "foreignObject" | "script" | "style" | "feImage"
                ) || node.attributes().any(|a| {
                    a.name() == "href" && !a.value().starts_with('#')
                        || a.value()
                            .to_lowercase()
                            .split("url(")
                            .skip(1)
                            .any(|s| !s.trim_start().starts_with('#'))
                })
            })
        {
            return Err("Use a self-contained SVG plan with vector shapes, inline formatting and no external files.".into());
        }
    }
    let dir = tempfile::tempdir().map_err(err)?;
    let input = dir.path().join(if svg { "input.svg" } else { "input.pdf" });
    let out = dir.path().join("page.png");
    std::fs::write(&input, bytes).map_err(err)?;
    let run = Process::new("mutool")
        .args(["draw", "-q", "-w", "2048", "-h", "2048", "-o"])
        .arg(&out)
        .arg(&input)
        .arg("1")
        .current_dir(dir.path())
        .output()
        .map_err(|_| "Install mupdf-tools to load PDF or SVG blueprints")?;
    if !run.status.success() {
        return Err("Unable to rasterise the first page".into());
    }
    read_bytes(&out, ASSET_LIMIT)
}
pub fn image_bytes(path: &Path) -> Result<Vec<u8>> {
    let bytes = read_bytes(path, ASSET_LIMIT)?;
    if bytes.starts_with(b"%PDF-") {
        convert_page(&bytes, false)
    } else if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("svg"))
    {
        convert_page(&bytes, true)
    } else {
        Ok(bytes)
    }
}
pub fn asset_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn media(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"RIFF") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}
pub fn load_texture(p: &mut Project, path: &Path) -> Result<String> {
    let data = image_bytes(path)?;
    decode_image(&data)?;
    let mime = media(&data);
    p.asset(data, asset_name(path), mime, "Owner", "Private")
}
pub fn set_blueprint(p: &mut Project, index: usize, path: &Path, width: f64) -> Result<()> {
    if p.levels[index].layers[3].locked {
        return Err("Unlock the tracing layer first".into());
    }
    let mut data = read_bytes(path, ASSET_LIMIT)?;
    let svg = path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("svg"));
    let original = if svg || data.starts_with(b"%PDF-") {
        let raster = convert_page(&data, svg)?;
        let hash = p.asset(
            data,
            asset_name(path),
            if svg {
                "image/svg+xml"
            } else {
                "application/pdf"
            },
            "Owner",
            "Private",
        )?;
        data = raster;
        Some(hash)
    } else {
        None
    };
    decode_image(&data)?;
    let mime = media(&data);
    let asset = p.asset(data, asset_name(path), mime, "Owner", "Private")?;
    p.levels[index].blueprint = Some(Blueprint {
        asset,
        original,
        origin: Point::ZERO,
        width,
        opacity: 0.54,
    });
    Ok(())
}
pub fn calibrate(image_span: f64, reference_span: f64, reference_mm: f64) -> Result<f64> {
    if ![image_span, reference_span, reference_mm]
        .iter()
        .all(|v| v.is_finite() && *v > 0.)
    {
        return Err("Use a positive measured span and reference length".into());
    }
    let width = image_span * reference_mm / reference_span;
    if !(10.0..=1e6).contains(&width) {
        return Err("Reference would put the image outside the supported range".into());
    }
    Ok(width)
}
/// Recover long horizontal and vertical dark runs. Accumulate parallel pixel rows
/// into a stroke before extending corners to the crossing of their centrelines.
pub fn trace_blueprint(
    p: &Project,
    level: usize,
    threshold: u8,
    min_mm: f64,
) -> Result<Vec<crate::Command>> {
    let b = p.levels[level]
        .blueprint
        .as_ref()
        .ok_or("Load a blueprint before tracing")?;
    let mut image = decode_image(&p.assets.get(&b.asset).ok_or("Missing blueprint")?.bytes)?;
    // Transparent SVG/PNG backgrounds should be traced as white paper.
    for pixel in image.pixels_mut() {
        let alpha = pixel.0[3] as u16;
        for value in &mut pixel.0[..3] {
            *value = (((*value as u16) * alpha + 255 * (255 - alpha)) / 255) as u8
        }
    }
    let gray = DynamicImage::ImageRgba8(image).to_luma8();
    let scale = b.width / gray.width() as f64;
    let min = (min_mm / scale).ceil().max(5.) as u32;
    let mut lines: Vec<(Point, Point)> = vec![];
    for swap in [false, true] {
        let (w, h) = if swap {
            (gray.height(), gray.width())
        } else {
            gray.dimensions()
        };
        let mut strokes: Vec<[u32; 4]> = vec![];
        for j in 0..h {
            let mut start = 0;
            for x in 0..=w {
                if x < w
                    && if swap {
                        gray[(j, x)][0]
                    } else {
                        gray[(x, j)][0]
                    } < threshold
                {
                    continue;
                }
                if x - start >= min {
                    if let Some(s) = strokes.iter_mut().rev().take(100).find(|s| {
                        s[3] + 1 == j && s[0].abs_diff(start) <= 4 && s[1].abs_diff(x) <= 4
                    }) {
                        s[3] = j
                    } else if strokes.len() < 4096 {
                        strokes.push([start, x, j, j])
                    }
                }
                start = x + 1;
            }
        }
        for [a, z, y0, y1] in strokes {
            if (y1 - y0 + 1) as f64 * scale > 700. {
                continue;
            }
            let y = (y0 + y1 + 1) as f64 / 2.;
            let pos = |x: u32| {
                b.origin
                    + scale
                        * if swap {
                            pt(y, x as f64)
                        } else {
                            pt(x as f64, y)
                        }
            };
            lines.push((pos(a), pos(z)));
            if lines.len() > 256 {
                return Err(
                    "Too many lines. Increase the minimum wall length or reduce contrast.".into(),
                );
            }
        }
    }
    let raw = lines.clone();
    for (a, z) in &mut lines {
        for (c, d) in &raw {
            if (*z - *a).perp_dot(*d - *c).abs() < 0.1 {
                continue;
            }
            let cross = if (z.x - a.x).abs() < 1. {
                pt(a.x, c.y)
            } else {
                pt(c.x, a.y)
            };
            if segment_projection(cross, *c, *d).1 < 160. {
                if a.distance(cross) < 160. {
                    *a = cross
                }
                if z.distance(cross) < 160. {
                    *z = cross
                }
            }
        }
    }
    let commands: Vec<_> = lines
        .into_iter()
        .filter(|(a, b)| a.distance(*b) > 100.)
        .map(|(a, b)| crate::Command::AddWall { a, b })
        .collect();
    if commands.is_empty() {
        Err("No long, dark wall strokes found".into())
    } else {
        Ok(commands)
    }
}

pub fn import_photo(
    p: &mut Project,
    path: &Path,
    width: f64,
    depth: f64,
    height: Option<f64>,
) -> Result<String> {
    let key = load_texture(p, path)?;
    let image = decode_image(&p.assets[&key].bytes)?;
    let mut item = make("block", 0, Point::ZERO).unwrap();
    item.kind = format!("photo-{key}");
    item.name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into();
    item.width = width;
    item.depth = depth;
    item.height = height.unwrap_or(width * image.height() as f64 / image.width() as f64);
    item.surface = Surface {
        color: [255; 3],
        finish: Finish::Matte,
        texture: Some(key),
        repeat: None,
    };
    if !item.valid() {
        return Err("Check the measured furniture dimensions".into());
    }
    let kind = item.kind.clone();
    p.custom.retain(|i| i.library_key() != kind);
    p.custom.push(item);
    Ok(kind)
}
pub fn import_mesh(p: &mut Project, path: &Path, size: [f64; 3]) -> Result<String> {
    let bytes = read_bytes(path, ASSET_LIMIT)?;
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "obj" => "model/obj",
        "zip" => super::mesh::wavefront::BUNDLE,
        "gltf" => "model/gltf+json",
        "glb" => "model/gltf-binary",
        _ => return Err("Choose OBJ, ZIP with OBJ, GLB or embedded glTF".into()),
    };
    let data = super::mesh::read_model(mime, &bytes)?;
    let mut item = make("block", 0, Point::ZERO).unwrap();
    [item.width, item.depth, item.height] = size;
    item.name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();

    if !item.valid() {
        return Err("Invalid model dimensions".into());
    }
    let texture = data.texture.map(|img| png(&img)).transpose()?;
    let hash = p.asset(bytes, asset_name(path), mime, "Owner", "Private")?;
    item.kind = format!("model-{hash}");
    item.model = Some(hash);
    let colored = texture.is_some() || data.vertices.iter().any(|v| v.color != [255; 3]);
    item.surface = Surface::new(if colored { [255; 3] } else { [210; 3] }, Finish::Matte);
    if let Some(texture) = texture {
        let name = format!("{} · embedded colour map", asset_name(path));
        item.surface.texture = Some(p.asset(texture, name, "image/png", "Owner", "Private")?);
    }
    let key = item.kind.clone();
    p.custom.retain(|i| i.library_key() != key);
    p.custom.push(item);
    Ok(key)
}
