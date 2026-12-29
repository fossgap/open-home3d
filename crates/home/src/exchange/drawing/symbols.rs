//! Orthographic symbols for permanent fittings. All paths are expressed
//! in the actual item's local footprint and work on diagonal walls too.
use super::*;

impl Drawing {
    pub(super) fn fitting(&mut self, i: &Item, l: &Level) -> bool {
        let kind = i.kind.as_str();
        if !matches!(
            kind,
            "soffit"
                | "drop-beam"
                | "shower"
                | "shower-stall"
                | "rain-shower"
                | "toilet"
                | "wall-toilet"
                | "basin"
                | "twin-basin"
                | "wall-basin"
                | "pedestal-basin"
                | "sink"
                | "cooktop"
                | "stove"
                | "dishwasher"
                | "fridge"
                | "washer"
                | "panel-cabinet"
                | "radiator"
                | "towel-rail"
                | "downpipe"
                | "drain"
        ) {
            return false;
        }
        if i.width.min(i.depth) < 0.8 * self.scale {
            return false;
        }
        let axis = Point::from_angle(i.angle.to_radians());
        let p = |x: f64, y: f64| i.pos + axis.rotate(pt(i.width * (x - 0.5), i.depth * (y - 0.5)));
        let rect = |x: f64, y: f64, w: f64, h: f64| {
            rectangle(p(x, y), pt(w * i.width, h * i.depth), i.angle.to_radians())
        };
        let oval = |x: f64, y: f64, w: f64, h: f64| {
            (0..=32)
                .map(|j| {
                    let t = std::f64::consts::TAU * j as f64 / 32.;
                    p(x + w * 0.5 * t.cos(), y + h * 0.5 * t.sin())
                })
                .collect::<Vec<_>>()
        };
        let light = Some([253, 253, 251]);
        let grey = Some(scene::tint(i.surface.color, [255; 3], 0.63));
        let body = rect(0.5, 0.5, 1., 1.);
        if !matches!(
            kind,
            "soffit" | "drop-beam" | "toilet" | "wall-toilet" | "rain-shower" | "downpipe"
        ) {
            self.path(&body, grey, DIM, 0.18);
        }
        match kind {
            "soffit" | "drop-beam" => {
                for (a, b) in edges(&body) {
                    for dash in dashes(a, b, self.scale * 1.6) {
                        self.path(&dash, None, DIM, 0.16);
                    }
                }
            }
            "shower" | "shower-stall" => {
                self.path(&rect(0.5, 0.5, 0.94, 0.92), light, DIM, 0.13);
                for side in [0.03, 0.97] {
                    self.path(&[p(side, 0.04), p(1. - side, 0.96)], None, DIM, 0.13);
                }
                self.path(
                    &oval(0.5, 0.5, 0.07, 0.07 * i.width / i.depth),
                    light,
                    DIM,
                    0.16,
                );
            }
            "rain-shower" => {
                self.path(&[p(0.5, 0.), p(0.5, 0.68)], None, DIM, 0.29);
                self.path(&oval(0.5, 0.68, 0.71, 0.45), light, DIM, 0.16);
            }
            "toilet" | "wall-toilet" => {
                self.path(&oval(0.5, 0.55, 0.98, 0.9), light, DIM, 0.21);
                self.path(&oval(0.5, 0.59, 0.72, 0.62), grey, DIM, 0.14);
                if kind == "toilet" {
                    self.path(&rect(0.5, 0.115, 1., 0.23), light, DIM, 0.16);
                    self.path(&oval(0.5, 0.12, 0.14, 0.085), grey, DIM, 0.13);
                }
            }
            "basin" | "twin-basin" | "wall-basin" | "pedestal-basin" => {
                let n = if kind == "twin-basin" { 2 } else { 1 };
                for j in 0..n {
                    let x = (j as f64 + 0.5) / n as f64;
                    let w = (0.8 / n as f64).min(0.85 * i.depth / i.width);
                    self.path(&oval(x, 0.55, w, 0.79), light, DIM, 0.2);
                    self.path(&oval(x, 0.55, w * 0.84, 0.66), grey, DIM, 0.15);
                    self.path(&rect(x, 0.17, w * 0.105, 0.19), light, DIM, 0.14);
                    self.path(&oval(x, 0.55, w * 0.08, 0.06), light, DIM, 0.13);
                }
            }
            "sink" => {
                self.path(&rect(0.5, 0.55, 0.83, 0.71), light, DIM, 0.18);
                self.path(&rect(0.5, 0.55, 0.74, 0.61), grey, DIM, 0.12);
                self.path(&rect(0.5, 0.2, 0.055, 0.25), light, DIM, 0.15);
                self.path(&oval(0.5, 0.58, 0.082, 0.082), light, DIM, 0.14);
            }
            "stove" | "cooktop" => {
                self.path(&rect(0.5, 0.5, 0.93, 0.94), light, DIM, 0.2);
                for x in [0.29, 0.71] {
                    for y in [0.28, 0.69] {
                        let w = if (x < 0.5) == (y < 0.5) { 0.28 } else { 0.33 };
                        self.path(&oval(x, y, w, w), grey, DIM, 0.19);
                    }
                }
            }
            "panel-cabinet" => {
                self.path(&rect(0.5, 0.5, 0.89, 0.8), light, DIM, 0.14);
                for x in [0.055, 0.945] {
                    self.path(&[p(x, 0.1), p(1. - x, 0.9)], None, DIM, 0.16);
                }
            }
            "radiator" | "towel-rail" | "drain" => {
                let count = (i.width / 75.).round().clamp(3., 64.) as i32;
                for n in 1..count {
                    let x = n as f64 / count as f64;
                    self.path(&[p(x, 0.13), p(x, 0.87)], None, DIM, 0.12);
                }
            }
            "downpipe" => {
                self.path(&oval(0.5, 0.5, 1., 1.), light, DIM, 0.26);
                self.path(&oval(0.5, 0.5, 0.65, 0.65), grey, DIM, 0.12);
            }
            "dishwasher" | "washer" | "fridge" => {
                for y in [0.86, 0.93] {
                    self.path(&[p(0., y), p(1., y)], None, DIM, 0.13);
                }
                let short = i.name.split_whitespace().next().filter(|name| {
                    name.chars().count() <= 4 && name.chars().all(char::is_uppercase)
                });
                // Use the sheet's own abbreviation when supplied. Do not
                // print another code on top of a matching reference tag.
                if !l.services_hidden
                    && !l.layers[2].hidden
                    && l.notes.iter().any(|n| {
                        n.code.is_some()
                            && (i.contains(n.pos)
                                || (n.code.as_deref() == short
                                    && n.pos.distance(i.pos) < i.width.max(i.depth)))
                    })
                {
                    return true;
                }
                let text = short.unwrap_or(match kind {
                    "dishwasher" => "DW",
                    "washer" => "WM",
                    _ => "F",
                });
                self.label(
                    self.point(p(0.5, 0.44)),
                    text.to_owned(),
                    (0.4 * i.width / self.scale).min(2.2),
                );
            }
            _ => unreachable!(),
        }
        true
    }
}

impl Drawing {
    fn vanity(&mut self, i: &Item, design: &furniture::Design, budget: &mut usize) -> bool {
        if let Some(deck) = design.basin_deck()
            && deck.rotate == [-90., 0., 0.]
            && deck.count == 1
            && let Some([width, thickness, depth]) = deck.size
            && let Ok(metrics) = design.metrics()
        {
            *budget = budget.saturating_sub(metrics.triangles.max(1));
            // The flat panel's local Y is plan depth after its -90° tilt.
            // Retain the actual opening contours, even on a resized vanity.
            let scale = pt(i.width / metrics.size[0], i.depth / metrics.size[1]);
            let axis = Point::from_angle(i.angle.to_radians());
            let project = |v: Point| i.pos + axis.rotate((v - metrics.center()) * scale);
            let origin = pt(
                deck.at[0] as f64,
                (deck.at[1] + (thickness - depth) * 0.5) as f64,
            );
            let size = pt(width as f64, depth as f64);
            let rect = |start: Point, span: Point| {
                [
                    start,
                    start + pt(span.x, 0.),
                    start + span,
                    start + pt(0., span.y),
                ]
                .map(project)
            };
            self.path(&rect(origin, size), Some([253, 253, 251]), DIM, 0.2);
            for hole in &deck.holes {
                let outline = hole
                    .iter()
                    .map(|&v| project(origin + v))
                    .collect::<Vec<_>>();
                self.path(&outline, Some([225, 231, 236]), DIM, 0.16);
            }
            for c in &design.parts {
                let Some([w, d, _]) = c.size else { continue };
                let start = pt(c.at[0] as f64, c.at[1] as f64);
                let span = pt(w as f64, d as f64);
                if c.name.starts_with("Spout ") {
                    self.path(&rect(start, span), Some([200, 211, 220]), DIM, 0.13);
                } else if c.name.starts_with("Drain ") {
                    let circle = (0..=16)
                        .map(|k| {
                            let v = Point::from_angle(f64::from(k) * std::f64::consts::TAU / 16.);
                            project(start + (v + Point::ONE) * 0.5 * span)
                        })
                        .collect::<Vec<_>>();
                    self.path(&circle, Some([253, 253, 251]), DIM, 0.12);
                }
            }
            return true;
        }
        false
    }
}

/// The stored width and depth of a custom piece are its editing bounds.
/// Project the actual triangles for print so notches and open centres
/// reveal the floor. Bound the work on rooms with many detailed meshes.
impl Drawing {
    pub(super) fn assembly_shape(&mut self, p: &Project, i: &Item, budget: &mut usize) -> bool {
        use i_overlay::{
            core::{fill_rule::FillRule, overlay_rule::OverlayRule},
            float::single::SingleFloatOverlay,
        };
        if *budget == 0 || !furniture::Design::is_assembly(i) {
            return false;
        }
        let design = furniture::Design::read(p, i).ok();
        if let Some(design) = &design
            && self.vanity(i, design, budget)
        {
            return true;
        }
        let (part, warning) = scene::furniture_mesh(i, p);
        let count = part.triangle_count();
        *budget = budget.saturating_sub(count.max(1));
        if warning.is_some() || count > 4096 {
            return false;
        }
        let mut faces = Vec::new();
        for tri in part.vertices.chunks_exact(3) {
            let at = |n: usize| (scene::on_plan(tri[n].position) * 10.).round() * 0.1;
            let (a, b, c) = (at(0), at(1), at(2));
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 0.01 {
                continue;
            }
            let ring = if area > 0. { [a, b, c] } else { [a, c, b] };
            faces.push(ring.map(|v| v.to_array()).to_vec());
        }
        if faces.is_empty() {
            return false;
        }
        let empty: Vec<Vec<[f64; 2]>> = vec![];
        let shapes = faces.overlay_as::<i64>(&empty, OverlayRule::Subject, FillRule::NonZero);
        if shapes.is_empty() || shapes.len() > 512 {
            return false;
        }
        let color = design
            .and_then(|d| d.materials.first().and_then(|m| m.color))
            .unwrap_or(i.surface.color);
        for shape in shapes {
            let mut rings = shape.into_iter().map(|vertices| {
                vertices
                    .into_iter()
                    .map(|v| self.point(Point::from_array(v)))
                    .collect::<Vec<_>>()
            });
            let Some(points) = rings.next() else {
                continue;
            };
            let voids = rings.collect();
            self.marks.push(Mark::Path {
                points,
                voids,
                fill: Some(scene::tint(color, [255; 3], 0.24)),
                stroke: DIM,
                weight: 0.18,
            });
        }
        true
    }
}
