use crate::{storage::*, *};

use image::{ImageFormat, ImageReader, Limits, RgbaImage};
use std::io::Cursor;
use std::path::Path;
use std::process::Command as Process;

pub fn decode_image(bytes: &[u8]) -> Result<RgbaImage> {
    decode_raster(bytes, 2048)
}

fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(err)
}
pub fn image_dimensions(bytes: &[u8]) -> Result<(u32, u32)> {
    let (w, h) = reader(bytes)?.into_dimensions().map_err(err)?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 32_000_000 {
        return Err("Image must have 1 to 32 million pixels or fewer".into());
    }
    Ok((w, h))
}
pub(super) fn decode_raster(bytes: &[u8], limit: u32) -> Result<RgbaImage> {
    let (w, h) = image_dimensions(bytes)?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(200_000_000);
    let mut r = reader(bytes)?;
    r.limits(limits);
    let img = r.decode().map_err(err)?;
    Ok(if w.max(h) > limit {
        img.thumbnail(limit, limit).into_rgba8()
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
    Ok(convert_sheet(bytes, svg, 1)?.0)
}
// Use only the companion in this installation. Neither a document path nor
// a working directory controls which program receives an embedded plan.
fn packaged_reader(app: &Path) -> Option<std::path::PathBuf> {
    let bin = app.parent()?;
    if bin.file_name()? != "bin" {
        return None;
    }
    let path = bin.parent()?.join("libexec/open-home3d/oh3d-sheets");
    path.is_file().then_some(path)
}

fn plan_page(reply: Vec<u8>, page: u32) -> Result<(Vec<u8>, u32)> {
    let bad = "Unable to read PDF pages.";
    let count = u32::from_le_bytes(reply.get(..4).ok_or(bad)?.try_into().map_err(|_| bad)?);
    if count == 0 {
        return Err(bad.into());
    }
    if !(1..=count).contains(&page) {
        return Err(format!("Choose a page between 1 and {count}."));
    }
    let data = &reply[4..];
    if !data.starts_with(b"\x89PNG\r\n\x1a\n")
        || !matches!(image_dimensions(data), Ok((1..=2048, 1..=2048)))
    {
        return Err(bad.into());
    }
    Ok((data.to_vec(), count))
}

// A remote PDF may use only the resource-limited companion. No PATH
// fallback, document-controlled arguments, inherited credentials or cwd.
fn product_reader(app: &Path) -> Option<std::path::PathBuf> {
    packaged_reader(app).or_else(|| {
        // Cargo development layout produced by the page-reader build.
        let bin = app.parent()?;
        let target = bin.parent()?;
        if !matches!(bin.file_name()?.to_str()?, "debug" | "release")
            || target.file_name()? != "target"
        {
            return None;
        }
        let worker = target.join("pdf/release/oh3d-sheets");
        worker.is_file().then_some(worker)
    })
}

pub fn product_page(bytes: &[u8], page: u32) -> Result<(Vec<u8>, u32)> {
    if !bytes.starts_with(b"%PDF-") || bytes.len() > ASSET_LIMIT || !(1..=1000).contains(&page) {
        return Err("Supply a bounded PDF and a valid page.".into());
    }
    let worker = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(product_reader)
        .ok_or("Install the Open Home 3D page reader to sample a catalogue PDF.")?;
    let dir = tempfile::tempdir().map_err(err)?;
    let input = dir.path().join("input.pdf");
    std::fs::write(&input, bytes).map_err(err)?;
    run_reader(
        &worker,
        &input,
        dir.path(),
        page,
        "Unable to read PDF pages.",
    )
}

fn run_reader(
    reader: &Path,
    input: &Path,
    dir: &Path,
    page: u32,
    reason: &str,
) -> Result<(Vec<u8>, u32)> {
    use std::time::{Duration, Instant};
    let out = dir.join("page.png");
    let mut child = Process::new(reader)
        .env_clear()
        .arg("--page")
        .arg(page.to_string())
        .stdin(std::fs::File::open(input).map_err(err)?)
        .stdout(std::fs::File::create(&out).map_err(err)?)
        .stderr(std::process::Stdio::null())
        .current_dir(dir)
        .spawn()
        .map_err(|_| reason)?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(reason.into()),
            Ok(None) if start.elapsed() < Duration::from_secs(25) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(reason.into());
            }
        }
    }
    plan_page(read_bytes(&out, ASSET_LIMIT)?, page)
}

fn convert_sheet(bytes: &[u8], svg: bool, page: u32) -> Result<(Vec<u8>, u32)> {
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
    if let Some(reader) = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(packaged_reader)
    {
        let reason = if svg {
            "Unable to read this drawing page."
        } else {
            "Unable to read PDF pages."
        };
        return run_reader(&reader, &input, dir.path(), page, reason);
    }
    let pages = if svg {
        1
    } else {
        // Mutool clamps out-of-range numbers. Reject them before rendering
        // so the wrong floor never silently becomes a tracing layer.
        let count = Process::new("mutool")
            .arg("show")
            .arg(&input)
            .arg("trailer/Root/Pages/Count")
            .current_dir(dir.path())
            .output()
            .map_err(|_| "Install mupdf-tools to load PDF or SVG blueprints")?;
        if !count.status.success() {
            return Err("Unable to read PDF pages.".into());
        }
        std::str::from_utf8(&count.stdout)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .filter(|&n| n > 0)
            .ok_or("Unable to read PDF pages.")?
    };
    if page == 0 || page > pages {
        return Err(format!("Choose a page between 1 and {pages}."));
    }
    let run = Process::new("mutool")
        .args(["draw", "-q", "-c", if svg { "rgba" } else { "rgb" }])
        .args(["-w", "2048", "-h", "2048", "-o"])
        .arg(&out)
        .arg(&input)
        .arg(page.to_string())
        .current_dir(dir.path())
        .output()
        .map_err(|_| "Install mupdf-tools to load PDF or SVG blueprints")?;
    if !run.status.success() {
        return Err("Unable to read this drawing page.".into());
    }
    Ok((read_bytes(&out, ASSET_LIMIT)?, pages))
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
    set_blueprint_page(p, index, path, width, 1)
}

pub fn set_blueprint_page(
    p: &mut Project,
    index: usize,
    path: &Path,
    width: f64,
    page: u32,
) -> Result<()> {
    let source = read_bytes(path, ASSET_LIMIT)?;
    let svg = path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("svg"));
    let name = asset_name(path);
    let bp = import_plan(p, index, width, page, source, name, svg)?;
    p.levels[index].blueprint = Some(bp);
    Ok(())
}

pub fn switch_page(p: &mut Project, index: usize, page: u32) -> Result<()> {
    let bp = p
        .levels
        .get(index)
        .and_then(|l| l.blueprint.as_ref())
        .ok_or("Load a blueprint before tracing")?
        .clone();
    let source = bp
        .original
        .as_ref()
        .and_then(|k| p.assets.get(k))
        .filter(|a| a.media == "application/pdf")
        .ok_or("This blueprint has no PDF source.")?;
    let width = bp.correction.as_ref().map_or(bp.width, |c| c.width);
    let mut next = import_plan(
        p,
        index,
        width,
        page,
        source.bytes.as_ref().clone(),
        source.name.clone(),
        false,
    )?;
    next.origin = bp.origin;
    next.opacity = bp.opacity;
    p.levels[index].blueprint = Some(next);
    Ok(())
}

fn import_plan(
    p: &mut Project,
    index: usize,
    width: f64,
    page: u32,
    source: Vec<u8>,
    name: String,
    svg: bool,
) -> Result<Blueprint> {
    if !(10.0..=1e6).contains(&width) {
        return Err("Use a page width of 10 to 1000000 mm.".into());
    }
    if p.levels.get(index).ok_or("Unknown floor")?.layers[3].locked {
        return Err("Unlock the tracing layer first".into());
    }
    let pdf = source.starts_with(b"%PDF-");
    if page == 0 || !pdf && page != 1 {
        return Err("Choose a valid PDF page.".into());
    }
    let mut draft = p.clone();
    let (data, original, pdf) = if svg || pdf {
        let (raster, pages) = convert_sheet(&source, !pdf, page)?;
        let hash = draft.asset(
            source,
            name.clone(),
            if pdf {
                "application/pdf"
            } else {
                "image/svg+xml"
            },
            "Owner",
            "Private",
        )?;
        (raster, Some(hash), pdf.then_some(PdfSheet { page, pages }))
    } else {
        (source, None, None)
    };
    decode_image(&data)?;
    let label = if let Some(source) = &pdf {
        format!("{name} · {}.png", source.page)
    } else if svg {
        format!("{name}.png")
    } else {
        name
    };
    let format = media(&data);
    let asset = draft.asset(data, label, format, "Owner", "Private")?;
    p.assets = draft.assets;
    Ok(Blueprint {
        asset,
        original,
        origin: Point::ZERO,
        width,
        opacity: 0.54,
        pdf,
        correction: None,
    })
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
        texture: Some(key),
        ..Surface::new([255; 3], Finish::Matte)
    };
    if !item.valid() {
        return Err("Check the measured furniture dimensions".into());
    }
    let kind = item.kind.clone();
    p.custom.retain(|i| i.library_key() != kind);
    p.custom.push(item);
    Ok(kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reader_must_belong_to_this_installation() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let worker = base.join("libexec/open-home3d/oh3d-sheets");
        let binary = base.join("bin/open-home3d");
        assert_eq!(packaged_reader(&binary), None);
        std::fs::create_dir_all(worker.parent().unwrap()).unwrap();
        std::fs::write(&worker, []).unwrap();
        assert_eq!(packaged_reader(&base.join("plans/open-home3d")), None);
        assert_eq!(product_reader(&binary), Some(worker.clone()));
        assert_eq!(packaged_reader(&binary), Some(worker));
    }
    #[test]
    fn product_reader_only_recognizes_the_designated_cargo_layout() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let worker = base.join("target/pdf/release/oh3d-sheets");
        let binary = base.join("target/release/open-home3d");
        assert_eq!(product_reader(&binary), None);
        std::fs::create_dir_all(worker.parent().unwrap()).unwrap();
        std::fs::write(&worker, []).unwrap();
        assert_eq!(product_reader(&base.join("release/open-home3d")), None);
        assert_eq!(
            product_reader(&base.join("target/downloads/open-home3d")),
            None
        );
        assert_eq!(product_reader(&binary), Some(worker.clone()));
        assert_eq!(
            product_reader(&base.join("target/debug/open-home3d")),
            Some(worker)
        );
    }
    #[test]
    fn packaged_pdf_reader_requires_a_bounded_page_and_valid_index() {
        let mut reply = 9u32.to_le_bytes().to_vec();
        assert_eq!(
            plan_page(reply.clone(), 10).unwrap_err(),
            "Choose a page between 1 and 9."
        );
        for malformed in [vec![], vec![0; 4], reply.clone(), vec![1; 16]] {
            assert!(plan_page(malformed, 1).is_err());
        }
        let mut over = reply.clone();
        over.extend(png(&RgbaImage::new(2049, 2)).unwrap());
        assert!(plan_page(over, 1).is_err());
        let img = png(&RgbaImage::new(84, 36)).unwrap();
        reply.extend(&img);
        assert_eq!(plan_page(reply, 9).unwrap(), (img, 9));
    }
}
