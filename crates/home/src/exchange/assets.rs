use crate::{storage::*, *};
use glam::Vec3;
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
    };
    if !item.valid() {
        return Err("Check the measured furniture dimensions".into());
    }
    let kind = item.kind.clone();
    p.custom.retain(|i| i.library_key() != kind);
    p.custom.push(item);
    Ok(kind)
}
const MAX_VERTICES: usize = 600_000;
pub fn model_triangles(asset: &Asset) -> Result<Vec<Vec3>> {
    let mut positions = match asset.media.as_str() {
        "model/obj" => obj_triangles(&asset.bytes)?,
        "model/gltf-binary" | "model/gltf+json" => gltf_triangles(&asset.bytes)?,
        _ => return Err("Unsupported mesh".into()),
    };
    if positions.is_empty()
        || positions
            .iter()
            .any(|v| !v.is_finite() || v.abs().max_element() > 1e9)
    {
        return Err("Model contains no usable triangles".into());
    }
    let min = positions.iter().copied().reduce(Vec3::min).unwrap();
    let max = positions.iter().copied().reduce(Vec3::max).unwrap();
    let size = (max - min).max(Vec3::splat(1e-8));
    for v in &mut positions {
        *v = (*v - min) / size - Vec3::new(0.5, 0., 0.5)
    }
    Ok(positions)
}
fn obj_triangles(data: &[u8]) -> Result<Vec<Vec3>> {
    let text = String::from_utf8_lossy(data);
    let mut points = vec![];
    let mut out = vec![];
    for line in text.lines() {
        let mut tokens = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_ascii_whitespace();
        match tokens.next() {
            Some("v") => {
                let mut num = || {
                    tokens
                        .next()
                        .ok_or("Missing OBJ coordinate")?
                        .parse::<f32>()
                        .map_err(err)
                };
                points.push(Vec3::new(num()?, num()?, num()?));
                if points.len() > MAX_VERTICES {
                    return Err("Too many OBJ vertices".into());
                }
            }
            Some("f") => {
                let mut face = vec![];
                for word in tokens {
                    let n = word
                        .split('/')
                        .next()
                        .unwrap_or("")
                        .parse::<i64>()
                        .map_err(err)?;
                    let index = if n < 0 {
                        points.len() as i64 + n
                    } else {
                        n - 1
                    };
                    face.push(*points.get(index as usize).ok_or("Bad OBJ index")?);
                    if face.len() > 8192 {
                        return Err("Oversized OBJ polygon".into());
                    }
                }
                for j in 2..face.len() {
                    out.extend([face[0], face[j - 1], face[j]]);
                    if out.len() > MAX_VERTICES {
                        return Err("Use a mesh with at most 200,000 triangles".into());
                    }
                }
            }
            _ => (),
        }
    }
    Ok(out)
}
fn gltf_triangles(data: &[u8]) -> Result<Vec<Vec3>> {
    use base64::Engine;
    let doc = gltf::Gltf::from_slice(data).map_err(err)?;
    let mut buffers = vec![];
    let mut total = 0;
    for buf in doc.buffers() {
        let data = match buf.source() {
            gltf::buffer::Source::Bin => {
                doc.blob.as_ref().ok_or("Missing GLB binary chunk")?.clone()
            }
            gltf::buffer::Source::Uri(uri) => {
                if !uri.starts_with("data:") {
                    return Err("Choose GLB or glTF with embedded buffers".into());
                }
                base64::engine::general_purpose::STANDARD
                    .decode(
                        uri.split_once(";base64,")
                            .ok_or("Expected base64 glTF buffer")?
                            .1,
                    )
                    .map_err(err)?
            }
        };
        total += data.len();
        if data.len() < buf.length() || total > ASSET_LIMIT {
            return Err("Invalid glTF buffer length".into());
        }
        buffers.push(data);
    }
    for view in doc.views() {
        if view.offset().saturating_add(view.length()) > buffers[view.buffer().index()].len() {
            return Err("Out-of-range glTF view".into());
        }
    }
    for acc in doc.accessors() {
        if acc.count() > MAX_VERTICES || acc.sparse().is_some() {
            return Err("Oversized or sparse glTF accessor".into());
        }
        if let Some(view) = acc.view() {
            let stride = view.stride().unwrap_or(acc.size());
            if acc.count() == 0
                || stride < acc.size()
                || acc
                    .offset()
                    .saturating_add((acc.count() - 1).saturating_mul(stride))
                    .saturating_add(acc.size())
                    > view.length()
            {
                return Err("Invalid glTF accessor".into());
            }
        }
    }
    let scene = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .ok_or("Missing glTF scene")?;
    let mut stack: Vec<_> = scene.nodes().map(|n| (n, glam::Mat4::IDENTITY)).collect();
    let mut visited = std::collections::HashSet::new();
    let mut out = vec![];
    while let Some((node, world)) = stack.pop() {
        if !visited.insert(node.index()) {
            return Err("Repeated or cyclic glTF node".into());
        }
        let world = world * glam::Mat4::from_cols_array_2d(&node.transform().matrix());
        stack.extend(node.children().map(|n| (n, world)));
        if let Some(mesh) = node.mesh() {
            for primitive in mesh.primitives() {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let reader = primitive.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
                let vertices: Vec<_> = reader
                    .read_positions()
                    .ok_or("Missing glTF positions")?
                    .map(|v| world.transform_point3(Vec3::from(v)))
                    .collect();
                let start = out.len();
                if let Some(indices) = reader.read_indices() {
                    for idx in indices.into_u32() {
                        out.push(*vertices.get(idx as usize).ok_or("Bad glTF index")?);
                        if out.len() > MAX_VERTICES {
                            return Err("Too many triangles".into());
                        }
                    }
                } else {
                    out.extend(vertices)
                }
                if out.len() > MAX_VERTICES || (out.len() - start) % 3 != 0 {
                    return Err("Invalid triangle count".into());
                }
            }
        }
    }
    Ok(out)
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
        "gltf" => "model/gltf+json",
        "glb" => "model/gltf-binary",
        _ => return Err("Choose OBJ, GLB or embedded glTF".into()),
    };
    let hash = p.asset(bytes, asset_name(path), mime, "Owner", "Private")?;
    model_triangles(&p.assets[&hash])?;
    let mut item = make("block", 0, Point::ZERO).unwrap();
    [item.width, item.depth, item.height] = size;
    item.name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    item.kind = format!("model-{hash}");
    item.model = Some(hash);
    if !item.valid() {
        return Err("Invalid model dimensions".into());
    }
    let key = item.kind.clone();
    p.custom.retain(|i| i.library_key() != key);
    p.custom.push(item);
    Ok(key)
}
