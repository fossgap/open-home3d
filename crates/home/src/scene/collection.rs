//! Models use proportions of the requested envelope, viewed from the front (+Z).
//! The pivot is at ground level, centred in plan. Fine hardware uses millimetres.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
mod bathroom;
mod bedroom;
mod decor;
mod dining;
mod kitchen;
mod lighting;
mod office;
mod outdoor;
mod seating;
mod services;
mod storage;
mod structure;
mod utility;

const WOOD: Paint = [151, 108, 72];
const OAK: Paint = [202, 164, 116];
const DARK: Paint = [51, 54, 55];
const BRASS: Paint = [190, 151, 87];
const STEEL: Paint = [163, 173, 179];
const WHITE: Paint = [237, 235, 224];
const BLUE: Paint = [99, 139, 145];
const GLASS: Paint = [169, 193, 201];
const LINEN: Paint = [223, 210, 182];
const GREEN: Paint = [95, 132, 88];
const CLAY: Paint = [177, 98, 68];
const SIDES: [f32; 2] = [-1., 1.];
type P = [f32; 3];
fn along(n: usize, count: usize) -> f32 {
    (n as f32 + 0.5) / count as f32 - 0.5
}
pub(super) fn bulb(i: &Item) -> Vec3 {
    let [height, forward] = match i.kind.as_str() {
        "pendant" => [0.13, 0.],
        "globe" => [0.24, 0.],
        "chandelier" => [0.28, 0.],
        "track" | "flush" => [0.1, 0.],
        "sconce" => [0.68, 0.16],
        "task-lamp" => [0.69, 0.2],
        "arc-lamp" => [0.76, 0.34],
        "lantern" => [0.49, 0.],
        _ => [0.84, 0.],
    };
    xyz(
        i.pos + rotate(pt(0., forward * i.depth), i.angle.to_radians()),
        i.elevation + i.height * height,
    )
}
pub(super) fn build(b: &mut Builder, item: &Item) -> bool {
    let size = vec3(item.width as f32, item.height as f32, item.depth as f32) * 0.001;
    let (center, rotation) = (b.center, b.rotation);
    let start = b.part.vertices.len();
    b.center = Vec3::ZERO;
    b.rotation = Mat3::IDENTITY;
    let k = item.kind.as_str();
    let mut m = Piece {
        b,
        size,
        c: item.surface.color,
    };
    let drawn = seating::draw(&mut m, k)
        || bedroom::draw(&mut m, k)
        || storage::draw(&mut m, k)
        || office::draw(&mut m, k)
        || dining::draw(&mut m, k)
        || kitchen::draw(&mut m, k)
        || bathroom::draw(&mut m, k)
        || lighting::draw(&mut m, k)
        || decor::draw(&mut m, k)
        || outdoor::draw(&mut m, k)
        || utility::draw(&mut m, k)
        || structure::draw(&mut m, k)
        || services::draw(&mut m, k);
    b.center = center;
    b.rotation = rotation;
    if !drawn {
        return false;
    }
    // Align extremities of turned and tilted components with the exact
    // inspector dimensions, including at the reduced level of detail.
    let vertices = &mut b.part.vertices[start..];
    let (lo, hi) = vertices.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), v| (lo.min(v.position), hi.max(v.position)),
    );
    let origin = vec3((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
    let scale = size / (hi - lo).max(Vec3::splat(1e-8));
    for v in vertices {
        v.position = center + rotation * ((v.position - origin) * scale);
        v.normal = rotation * (v.normal / scale).normalize_or_zero();
    }
    true
}
struct Piece<'a, 'b> {
    b: &'a mut Builder<'b>,
    size: Vec3,
    c: Paint,
}
impl Piece<'_, '_> {
    fn p(&self, x: P) -> Vec3 {
        Vec3::from(x) * self.size
    }
    fn rect(&mut self, at: P, size: P, c: Paint) {
        self.b.block(self.p(at), self.p(size), c)
    }
    fn soft(&mut self, at: P, size: P, c: Paint) {
        let s = self.p(size);
        self.b.soft(self.p(at), s, s.min_element() * 0.225, c)
    }
    fn pad(&mut self, kind: Pad, at: P, size: P, angles: [f32; 2], c: Paint) {
        self.b.pad(
            kind,
            self.p(at),
            self.p(size),
            c,
            angles.map(f32::to_radians),
        )
    }
    fn tilt(&mut self, at: P, size: P, angles: [f32; 2], c: Paint) {
        let s = self.p(size);
        self.b.cushion(
            self.p(at),
            s,
            s.min_element() * 0.105,
            c,
            angles[0].to_radians(),
            angles[1].to_radians(),
        )
    }
    fn rod(&mut self, a: P, z: P, r: f32, c: Paint) {
        self.b.rod(
            self.p(a),
            self.p(z),
            (r * 0.001).min(self.size.min_element() * 0.21),
            c,
        );
    }
    fn line(&mut self, points: &[P], r: f32, c: Paint) {
        for pair in points.windows(2) {
            self.rod(pair[0], pair[1], r, c)
        }
    }
    fn drum(&mut self, at: P, size: P, top: f32, c: Paint) {
        let s = self.p(size);
        self.b.drum(self.p(at), vec2(s.x, s.z), s.y, top, 24, c)
    }
    /// Circular detail on a vertical face. Diameter along X and Y, depth along Z.
    fn disc(&mut self, at: P, size: P, c: Paint) {
        let s = self.p(size);
        self.b.rotation = Mat3::from_rotation_x(FRAC_PI_2);
        self.b.center = self.p(at);
        self.b.drum(Vec3::ZERO, vec2(s.x, s.y), s.z, 1., 28, c);
        self.b.rotation = Mat3::IDENTITY;
        self.b.center = Vec3::ZERO;
    }
    /// Turn a profile around the vertical axis. Each pair is height and
    /// radius. Returning along a second contour allows genuinely open bowls.
    fn turn(&mut self, at: P, size: P, profile: &[[f32; 2]], c: Paint) {
        let count = if self.b.distant { 8 } else { 24 };
        let center = self.p(at);
        let half = self.p(size) * vec3(0.5, 1., 0.5);
        let pos = |n, [y, r]: [f32; 2]| {
            let angle = n as f32 * TAU / count as f32;
            center + half * vec3(angle.cos() * r, y, angle.sin() * r)
        };
        for pts in profile.windows(2) {
            for n in 0..count {
                self.b.quad(
                    [
                        pos(n, pts[0]),
                        pos(n, pts[1]),
                        pos(n + 1, pts[1]),
                        pos(n + 1, pts[0]),
                    ],
                    c,
                );
            }
        }
    }
    fn ball(&mut self, at: P, size: P, c: Paint) {
        if self.b.distant {
            self.turn(
                at,
                size,
                &[[-0.5, 0.], [-0.28, 0.82], [0., 1.], [0.28, 0.82], [0.5, 0.]],
                c,
            );
        } else {
            self.turn(
                at,
                size,
                &[
                    [-0.5, 0.],
                    [-0.43, 0.5],
                    [-0.25, 0.866],
                    [0., 1.],
                    [0.25, 0.866],
                    [0.43, 0.5],
                    [0.5, 0.],
                ],
                c,
            );
        }
    }
    fn legs(&mut self, x: f32, z: f32, y: f32, r: f32, splay: f32, c: Paint) {
        for a in SIDES {
            for d in SIDES {
                self.rod(
                    [a * x, 0., d * z],
                    [a * (x - splay), y, d * (z - splay)],
                    r,
                    c,
                )
            }
        }
    }
    fn pulls(&mut self, x: f32, y: f32, z: f32, w: f32, c: Paint) {
        self.line(
            &[
                [x - w * 0.5, y, z - 0.045],
                [x - w * 0.5, y, z],
                [x + w * 0.5, y, z],
                [x + w * 0.5, y, z - 0.045],
            ],
            6.,
            c,
        )
    }
    fn shelf_books(&mut self, at: P, size: P) {
        let [x, y, z] = at;
        let [w, h, d] = size;
        for (i, color) in [DARK, CLAY, WHITE, BLUE, LINEN, GREEN, WOOD]
            .iter()
            .enumerate()
        {
            let hh = h * [0.82, 1., 0.92, 0.88, 0.79, 0.96, 0.93][i];
            let u = x + along(i, 7) * w;
            self.rect([u, y + hh * 0.5, z], [w * 0.139, hh, d], *color);
            if !self.b.distant {
                self.rect(
                    [u, y + hh * 0.78, z + d * 0.501],
                    [w * 0.09, hh * 0.055, d * 0.012],
                    BRASS,
                );
            }
        }
    }
}
