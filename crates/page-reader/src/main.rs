//! Private companion to the Linux editor. No project paths cross this boundary.
//! Read one PDF or SVG from stdin. Write a little-endian u32 page count followed
//! by the requested page as a PNG, or only the count for a missing page.
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use resvg::{tiny_skia, usvg};
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use std::io::{self, Read, Write};
use std::process::ExitCode;

const MIB: u64 = 1024 * 1024;
const MAX_INPUT: u64 = 48 * MIB;

fn restrict() -> io::Result<()> {
    for (resource, cap) in [
        (Resource::Core, 0),
        (Resource::As, 1536 * MIB),
        (Resource::Fsize, MAX_INPUT),
        (Resource::Cpu, 20),
    ] {
        // Preserve stricter limits inherited from the launcher or sandbox.
        let prior = getrlimit(resource);
        let limit = prior.current.unwrap_or(cap).min(cap);
        setrlimit(
            resource,
            Rlimit {
                current: Some(limit),
                maximum: Some(limit),
            },
        )?;
    }
    Ok(())
}

fn scale(width: f32, height: f32) -> Option<f32> {
    if ![width, height]
        .iter()
        .all(|n| (0.01..=1_000_000.).contains(n))
    {
        return None;
    }
    let factor = 2048. / width.max(height);
    (width.min(height) * factor >= 1.).then_some(factor)
}

fn svg(data: &[u8]) -> Option<Vec<u8>> {
    let font = usvg::FontdbResolver::new(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_font_data(include_bytes!("../../../assets/fonts/Lato-Regular.ttf").to_vec());
        db.load_font_data(include_bytes!("../../../assets/fonts/Lato-Bold.ttf").to_vec());
        db.set_sans_serif_family("Lato");
        db.set_serif_family("Lato");
        db.set_monospace_family("Lato");
        db
    });
    let options = usvg::Options {
        font_family: "Lato".into(),
        ..Default::default()
    };
    // Only the two embedded fonts and vector paths can reach the renderer.
    let resolvers = usvg::Resolvers {
        font: &font,
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree = usvg::Tree::from_data(data, &options, &resolvers).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let factor = scale(w, h)?;
    let mut image =
        tiny_skia::Pixmap::new((w * factor).round() as u32, (h * factor).round() as u32)?;
    // Keep a transparent SVG canvas. The editor needs the original line
    // colour to distinguish white CAD strokes from an empty page.
    let transform = tiny_skia::Transform::from_scale(factor, factor);
    resvg::render(&tree, transform, &mut image.as_mut());
    image.encode_png().ok()
}

fn page(number: u32) -> Option<()> {
    restrict().ok()?;
    let mut bytes = Vec::new();
    io::stdin()
        .take(MAX_INPUT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_INPUT {
        return None;
    }
    let mut output = io::stdout().lock();
    if !bytes.starts_with(b"%PDF-") {
        let image = svg(&bytes)?;
        output.write_all(&1u32.to_le_bytes()).ok()?;
        if number == 1 {
            output.write_all(&image).ok()?;
        }
        return output.flush().ok();
    }
    let doc = Pdf::new(bytes).ok()?;
    let pages = doc.pages();
    let count = u32::try_from(pages.len()).ok().filter(|n| *n > 0)?;
    output.write_all(&count.to_le_bytes()).ok()?;
    if (1..=count).contains(&number) {
        let sheet = pages.get((number - 1) as usize)?;
        let (w, h) = sheet.render_dimensions();
        let factor = scale(w, h)?;
        let pixmap = render(
            sheet,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: factor,
                y_scale: factor,
                bg_color: WHITE,
            },
        );
        output.write_all(&pixmap.into_png().ok()?).ok()?;
    }
    output.flush().ok()
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--version" => {
            println!("Open Home 3D Sheets {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [flag, n] if flag == "--page" && n.parse().ok().and_then(page).is_some() => {
            ExitCode::SUCCESS
        }
        _ => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_pixel_grid() {
        assert_eq!(scale(1024., 512.), Some(2.));
        assert_eq!(scale(2500., 4096.), Some(0.5));
        for bad in [0., f32::NAN, f32::INFINITY, -1., 1e9, 0.1] {
            assert!(scale(bad, 1000.).is_none());
            assert!(scale(1000., bad).is_none());
        }
    }
}
