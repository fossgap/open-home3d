//! Recover walls and openings in calibrated plan coordinates. Every result
//! is an editable proposal. Inferred gaps are opt-in because a blank span can
//! be a doorway, a missing part of the drawing, or two unrelated walls.
use super::assets::decode_raster;
use crate::*;
use image::{DynamicImage, GrayImage};
mod angled;
mod features;
mod paper;
pub use paper::{TraceInk, blueprint_image};
mod recognition;
mod rectify;
pub use rectify::*;
mod repair;
mod weights;
pub use recognition::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceOptions {
    /// Line colour on the source, before alpha compositing or shadow correction.
    pub ink: TraceInk,
    pub threshold: u8,
    pub min_mm: f64,
    pub thickness: bool,
    pub openings: bool,
    /// Fit oblique centre lines in the calibrated page coordinates.
    pub angles: bool,
    /// Remove isolated ink and fill holes in solid walls.
    pub clean: bool,
    /// Compensate for uneven illumination on photographed paper.
    pub shadows: bool,
    /// Rank likely boundaries and read opening symbols, entirely on the device.
    pub recognize: bool,
}

impl Default for TraceOptions {
    fn default() -> Self {
        Self {
            ink: TraceInk::Auto,
            threshold: 100,
            min_mm: 700.,
            thickness: true,
            openings: false,
            angles: true,
            clean: true,
            shadows: false,
            recognize: true,
        }
    }
}

struct Scan {
    gray: GrayImage,
    scale: f64,
    options: TraceOptions,
}

#[derive(Clone, Debug)]
struct Run {
    vertical: bool,
    // Millimetres from the upper left of the raster.
    start: f64,
    end: f64,
    axis: f64,
    weight: f64,
    // The centre of each gap stays absolute until both corners have snapped.
    cuts: Vec<WallCut>,
}

impl Run {
    fn point(&self, t: f64) -> Point {
        if self.vertical {
            pt(self.axis, t)
        } else {
            pt(t, self.axis)
        }
    }
    fn distance(&self, t: f64) -> f64 {
        (self.start - t).max(t - self.end).max(0.)
    }
    fn connects_at(&self, t: f64, other: &Run) -> bool {
        self.vertical != other.vertical
            && (t - other.axis).abs() <= (other.weight * 0.5 + 30.).max(95.)
            && other.distance(self.axis) <= (self.weight * 0.5 + 30.).max(95.)
    }
    fn command(mut self, origin: Point, thickness: bool) -> Command {
        for cut in &mut self.cuts {
            cut.offset -= self.start;
        }
        Command::AddWall {
            a: origin + self.point(self.start),
            b: origin + self.point(self.end),
            thickness: (thickness && (45.0..=700.).contains(&self.weight))
                .then(|| self.weight.round()),
            openings: self.cuts,
        }
    }
}

const TOO_MANY: &str = "Too many lines. Increase the minimum wall length or reduce contrast.";

impl Scan {
    fn ink(&self, vertical: bool, along: u32, across: u32) -> bool {
        let (x, y) = if vertical {
            (across, along)
        } else {
            (along, across)
        };
        self.gray[(x, y)][0] < self.options.threshold
    }

    /// Ignore thin lines through window symbols and door swings while looking
    /// for the adjacent filled walls. Always keep the original ink for deciding
    /// whether a gap contains a window rail.
    fn mask(&self, vertical: bool, w: u32, h: u32, min_weight: u32) -> Vec<bool> {
        let mut dark = vec![false; (w * h) as usize];
        for x in 0..w {
            let mut start = 0;
            for y in 0..=h {
                if y < h && self.ink(vertical, x, y) {
                    continue;
                }
                if y - start >= min_weight {
                    for row in start..y {
                        dark[(row * w + x) as usize] = true
                    }
                }
                start = y + 1;
            }
        }
        dark
    }
    fn strokes(&self, vertical: bool, min_weight: u32) -> Result<Vec<Run>> {
        let (w, h) = self.gray.dimensions();
        let (w, h) = if vertical { (h, w) } else { (w, h) };
        let mask = self.mask(vertical, w, h, min_weight);
        let min = if self.options.openings {
            self.options.min_mm.min(250.)
        } else {
            self.options.min_mm
        };
        let pixels = (min / self.scale).ceil().max(5.) as u32;
        // A missing scan column or a small speck on paper should not split a wall.
        let noise = (25. / self.scale).floor().min(3.) as u32;
        let mut strokes: Vec<[u32; 4]> = vec![];
        for j in 0..h {
            let row = &mask[(j * w) as usize..((j + 1) * w) as usize];
            let mut x = 0;
            while x < w {
                if !row[x as usize] {
                    x += 1;
                    continue;
                }
                let a = x;
                let mut b = x;
                while x < w && x - b <= noise {
                    if row[x as usize] {
                        b = x + 1;
                    }
                    x += 1;
                }
                if b - a < pixels {
                    continue;
                }
                let tail = if self.options.angles {
                    ((350. / self.scale) as u32).min((b - a) / 4).max(4)
                } else {
                    4
                };
                if let Some(s) =
                    strokes.iter_mut().rev().take(256).find(|s| {
                        s[3] + 1 == j && s[0].abs_diff(a) <= tail && s[1].abs_diff(b) <= tail
                    })
                {
                    s[3] = j;
                } else {
                    if strokes.len() >= 4096 {
                        return Err(TOO_MANY.into());
                    }
                    strokes.push([a, b, j, j]);
                }
            }
        }
        Ok(strokes
            .into_iter()
            .filter_map(|[a, b, y, z]| {
                let weight = (z + 1 - y) as f64 * self.scale;
                let len = (b - a) as f64 * self.scale;
                (weight <= 700. && len >= weight * 1.5).then(|| Run {
                    vertical,
                    start: a as f64 * self.scale,
                    end: b as f64 * self.scale,
                    axis: (z + 1 + y) as f64 * self.scale / 2.,
                    weight,
                    cuts: vec![],
                })
            })
            .collect())
    }

    fn gap_kind(&self, run: &Run, end: f64) -> OpeningKind {
        let span = end - run.end;
        // Look for a stroke spanning the middle 80% of the gap. A door leaf
        // or a swing arc crosses only a few of these sample columns.
        let ink = (0..32)
            .filter(|i| {
                let t = run.end + span * (0.1 + 0.8 * (*i as f64 + 0.5) / 32.);
                let px = (t / self.scale).floor() as u32;
                let extent = if run.vertical {
                    self.gray.width()
                } else {
                    self.gray.height()
                };
                let a = ((run.axis - run.weight * 0.5) / self.scale).floor() as u32;
                let b = ((run.axis + run.weight * 0.5) / self.scale).ceil() as u32;
                (a..b.min(extent)).any(|y| self.ink(run.vertical, px, y))
            })
            .count();
        if ink >= 30 {
            OpeningKind::Window
        } else if span <= 1150. {
            OpeningKind::Door
        } else {
            OpeningKind::Passage
        }
    }

    fn collect(&self, weight: u32) -> Result<Vec<Run>> {
        let mut lines = self.strokes(false, weight)?;
        lines.extend(self.strokes(true, weight)?);
        if lines.len() > 1024 {
            return Err(TOO_MANY.into());
        }
        // Join matching thin outline pairs only when they describe the same
        // interval. Keep the centreline and thickness of their outer faces.
        lines.sort_by(|a, b| a.vertical.cmp(&b.vertical).then(a.axis.total_cmp(&b.axis)));
        let mut result: Vec<Run> = vec![];
        for line in lines {
            if self.options.thickness
                && line.weight < 45.
                && let Some(partner) = result.iter_mut().rev().find(|r| {
                    let span = line.axis - r.axis;
                    r.vertical == line.vertical
                        && r.weight < 45.
                        && (55.0..=350.).contains(&span)
                        && (r.start - line.start).abs() <= span + 15.
                        && (r.end - line.end).abs() <= span + 15.
                })
            {
                let outer = partner.axis - partner.weight * 0.5;
                partner.weight = line.axis + line.weight * 0.5 - outer;
                partner.axis = outer + partner.weight * 0.5;
                partner.start = partner.start.min(line.start);
                partner.end = partner.end.max(line.end);
            } else {
                result.push(line)
            }
        }
        Ok(result)
    }
    fn link(&self, mut lines: Vec<Run>) -> Vec<Run> {
        // Sorting by the start coordinate makes each gap belong to its two
        // immediate neighbours, even with multiple windows in one wall.
        lines.sort_by(|a, b| a.start.total_cmp(&b.start));
        let raw = lines.clone();
        let mut merged: Vec<Run> = vec![];
        for line in lines {
            let previous = merged
                .iter_mut()
                .filter(|r| {
                    r.vertical == line.vertical
                        && (r.axis - line.axis).abs() <= (self.scale + 5.).min(35.)
                        && (r.weight - line.weight).abs() <= (r.weight * 0.25).max(self.scale * 1.5)
                })
                .max_by(|a, b| a.end.total_cmp(&b.end));
            if let Some(run) = previous {
                let gap = line.start - run.end;
                if gap <= 40. {
                    run.end = run.end.max(line.end);
                    continue;
                }
                if self.options.openings
                    && (550.0..=3200.).contains(&gap)
                    && !raw.iter().any(|other| {
                        other.vertical != line.vertical
                            && other.distance(line.axis) <= (line.weight * 0.5 + 30.).max(95.)
                            && (run.end - 95. ..=line.start + 95.).contains(&other.axis)
                    })
                {
                    run.cuts.push(WallCut {
                        height: None,
                        sill: None,
                        swing: None,
                        kind: self.gap_kind(run, line.start),
                        offset: (run.end + line.start) * 0.5,
                        width: gap,
                    });
                    run.end = line.end;
                    continue;
                }
            }
            merged.push(line)
        }
        merged.retain(|line| line.end - line.start >= self.options.min_mm);
        let raw = merged.clone();
        for r in &mut merged {
            let snap = |t: f64| {
                raw.iter()
                    .filter(|other| r.connects_at(t, other))
                    .map(|other| other.axis)
                    .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
                    .unwrap_or(t)
            };
            let (mut a, mut b) = (snap(r.start), snap(r.end));
            if r.cuts.first().is_some_and(|c| a > c.offset - c.width / 2.) {
                a = r.start
            }
            if r.cuts.last().is_some_and(|c| b < c.offset + c.width / 2.) {
                b = r.end
            }
            (r.start, r.end) = (a, b);
        }
        merged
    }
}

pub fn trace_blueprint(
    p: &Project,
    level: usize,
    threshold: u8,
    min_mm: f64,
) -> Result<Vec<Command>> {
    trace_plan(
        p,
        level,
        TraceOptions {
            threshold,
            min_mm,
            ..Default::default()
        },
    )
}

pub fn trace_plan(p: &Project, level: usize, options: TraceOptions) -> Result<Vec<Command>> {
    Ok(trace_candidates(p, level, options)?
        .into_iter()
        .filter(|c| c.enabled)
        .map(|c| c.command)
        .collect())
}

pub fn trace_candidates(
    p: &Project,
    level: usize,
    mut options: TraceOptions,
) -> Result<Vec<TraceCandidate>> {
    let b = p
        .levels
        .get(level)
        .and_then(|l| l.blueprint.as_ref())
        .ok_or("Load a blueprint before tracing")?;
    if !(1.0..=1e6).contains(&options.min_mm) || !(10.0..=1e6).contains(&b.width) {
        return Err("Check the measured scale and minimum wall length.".into());
    }
    // Do the measurements on the source, not a viewport thumbnail. A
    // one-pixel step in a diagonal can split a long run after downsampling.
    let mut image = decode_raster(
        &p.assets.get(&b.asset).ok_or("Missing blueprint")?.bytes,
        8192,
    )?;
    paper::dark_lines(&mut image, options.ink);
    for pixel in image.pixels_mut() {
        let alpha = pixel.0[3] as u16;
        for value in &mut pixel.0[..3] {
            *value = ((*value as u16 * alpha + 255 * (255 - alpha)) / 255) as u8
        }
    }
    let mut gray = DynamicImage::ImageRgba8(image).to_luma8();
    paper::prepare(&mut gray, &mut options);
    let scale = b.width / gray.width() as f64;
    let scan = Scan {
        gray,
        scale,
        options,
    };
    let min_weight = if options.openings {
        (45. / scale).ceil().max(1.) as u32
    } else {
        1
    };
    let mut lines = scan.collect(min_weight)?;
    if min_weight > 1 && !lines.iter().any(|l| l.end - l.start >= options.min_mm) {
        // A line plan may contain no filled walls.
        lines = scan.collect(1)?;
    }
    let commands = scan.walls(lines, b.origin)?;
    if commands.len() > 256 {
        return Err(TOO_MANY.into());
    }
    if commands.is_empty() {
        Err("No long wall strokes found. Check the line colour, threshold and scale.".into())
    } else {
        Ok(scan.recognize(commands, b.origin))
    }
}
