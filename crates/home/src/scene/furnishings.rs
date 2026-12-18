use super::*;
const WOOD: Paint = [144, 101, 67];
const DARK: Paint = [48, 53, 53];
const LINEN: Paint = [242, 236, 217];
const BRASS: Paint = [179, 138, 76];

/// All built-ins are drawn about a bottom-centre pivot and are independently resizable.
pub fn furniture_mesh(i: &Item, p: &Project) -> (Part, Option<String>) {
    let model = i
        .model
        .as_ref()
        .map(|key| imports::load(p, key, imports::MAX_DETAIL));
    build(i, p, model.as_ref(), false)
}
/// Reduced-detail shape for a distant built-in. Keep the same dimensions,
/// pivot and individual components, eliminating small bevels and extra sides.
pub fn distant_furniture(i: &Item, p: &Project) -> Option<Part> {
    if i.model.is_some() || i.kind.starts_with("photo-") {
        return None;
    }
    Some(build(i, p, None, true).0)
}
pub(super) fn build(
    i: &Item,
    p: &Project,
    loaded: Option<&Result<Vec<crate::exchange::ModelVertex>>>,
    distant: bool,
) -> (Part, Option<String>) {
    let mut part = Part::new(i.id, &i.surface);
    if i.kind == "roof" {
        part.role = Role::Ceiling
    }
    let mut b = Builder::new(
        &mut part,
        xyz(i.pos, i.elevation),
        i.angle.to_radians() as f32,
    );
    b.distant = distant;
    let [w, d, h] = [i.width, i.depth, i.height].map(|v| v as f32 * 0.001);
    let c = i.surface.color;
    let mut warning = None;
    if let Some(loaded) = loaded {
        match loaded {
            Ok(data) => {
                b.part.vertices.reserve(data.len());
                for tri in data.chunks_exact(3) {
                    let size = vec3(w, h, d);
                    let first = b.part.vertices.len();
                    b.tri(
                        tri[0].point * size,
                        tri[1].point * size,
                        tri[2].point * size,
                        c,
                    );
                    for (dst, src) in b.part.vertices[first..].iter_mut().zip(tri) {
                        dst.color = std::array::from_fn(|ch| {
                            ((src.color[ch] as u16 * c[ch] as u16) / 255) as u8
                        });
                        if let Some(uv) = src.uv {
                            dst.uv = uv
                        }
                    }
                }
                return (part, None);
            }
            Err(e) => warning = Some(format!("{} · {e}", i.name)),
        }
    }
    let at = |x: f32, y: f32, z: f32| vec3(w * x, h * y, d * z);
    if i.kind.starts_with("photo-") {
        if let Some(image) = image_for(p, &i.surface) {
            let mut strips =
                crate::exchange::photo_strips(&image, &i.photo_mask.clone().unwrap_or_default());
            if strips.is_empty() {
                strips.push([0., 1., 0., 1.])
            }
            let [left, right, top, bottom] = crate::exchange::strip_bounds(&strips).unwrap();
            for [u, v, t, q] in strips {
                let x0 = (u - left) / (right - left) - 0.5;
                let x1 = (v - left) / (right - left) - 0.5;
                let high = 1. - (t - top) / (bottom - top);
                let low = 1. - (q - top) / (bottom - top);
                let front = [
                    at(x0, low, 0.5),
                    at(x1, low, 0.5),
                    at(x1, high, 0.5),
                    at(x0, high, 0.5),
                ];
                let back = front.map(|p| p - Vec3::Z * d);
                let tex = [vec2(u, q), vec2(v, q), vec2(v, t), vec2(u, t)];
                for idx in [[0, 1, 2], [0, 2, 3]] {
                    b.tri_uv(idx.map(|k| front[k]), Vec3::Z, c, idx.map(|k| tex[k]));
                    let reverse = [idx[2], idx[1], idx[0]];
                    b.tri_uv(
                        reverse.map(|k| back[k]),
                        -Vec3::Z,
                        c,
                        reverse.map(|k| tex[k]),
                    );
                }
                for (j, normal) in [-Vec3::Y, Vec3::X, Vec3::Y, -Vec3::X]
                    .into_iter()
                    .enumerate()
                {
                    let k = (j + 1) % 4;
                    let pick = |idx: usize| tex[idx].lerp(vec2((u + v) / 2., (t + q) / 2.), 0.09);
                    b.tri_uv(
                        [front[j], back[j], back[k]],
                        normal,
                        c,
                        [pick(j), pick(j), pick(k)],
                    );
                    b.tri_uv(
                        [front[j], back[k], front[k]],
                        normal,
                        c,
                        [pick(j), pick(k), pick(k)],
                    );
                }
            }
            return (part, None);
        }
    }
    let legs = |b: &mut Builder, height: f32, r: f32, splay: f32, color: Paint| {
        for x in [-1., 1.] {
            for z in [-1., 1.] {
                b.rod(
                    at(x * (0.39 + splay), 0., z * (0.36 + splay)),
                    at(x * 0.39, height, z * 0.36),
                    r.min(w.min(d) * 0.08),
                    color,
                )
            }
        }
    };
    let cabinet = |b: &mut Builder, top: f32, columns: u8, rows: u8| {
        b.block(
            at(0., top * 0.5, -0.025),
            at(0.98, top, 0.94),
            shade(c, 0.83),
        );
        let width = 1. / columns as f32;
        let height = (top - 0.065) / rows as f32;
        for k in 0..columns {
            for j in 0..rows {
                let x = (k as f32 + 0.5) * width - 0.5;
                let y = 0.055 + (j as f32 + 0.5) * height;
                b.block(at(x, y, 0.466), at(width * 0.975, height * 0.965, 0.05), c);
                if rows > 1 || h < 1.6 {
                    b.block(
                        at(x, y + height * 0.21, 0.508),
                        vec3((width * w * 0.28).min(0.2), 0.015, 0.024),
                        BRASS,
                    )
                } else {
                    b.block(
                        at(
                            x + if k % 2 == 0 { 0.32 } else { -0.32 } * width,
                            0.48,
                            0.508,
                        ),
                        vec3(0.018, 0.32, 0.032),
                        DARK,
                    )
                }
            }
        }
    };
    match i.kind.as_str() {
        "sofa" | "chair" => {
            let n = if i.kind == "sofa" {
                (w / 0.85).round().clamp(2., 6.) as u8
            } else {
                1
            };
            legs(&mut b, 0.2, 0.043, 0.02, WOOD);
            b.soft(at(0., 0.27, 0.), at(1., 0.25, 1.), 0.05, shade(c, 0.88));
            b.soft(
                at(0., 0.66, -0.401),
                at(0.99, 0.65, 0.18),
                0.065,
                shade(c, 0.92),
            );
            let side = (0.16 / w).clamp(0.055, 0.19);
            for s in [-1., 1.] {
                b.soft(
                    at(s * (0.5 - side / 2.), 0.48, 0.),
                    at(side, 0.51, 0.99),
                    0.062,
                    c,
                )
            }
            let step = (1. - side * 2.) / n as f32;
            for k in 0..n {
                let x = (k as f32 + 0.5 - n as f32 / 2.) * step;
                b.soft(
                    at(x, 0.44, 0.085),
                    at(step * 0.991, 0.233, 0.81),
                    0.058,
                    tint(c, LINEN, 0.08),
                );
                b.cushion(
                    at(x, 0.737, -0.215),
                    at(step * 0.995, 0.49, 0.22),
                    0.088,
                    tint(c, LINEN, 0.07),
                    -0.145,
                    0.,
                )
            }
            if n > 1 {
                for s in [-1., 1.] {
                    b.cushion(
                        at(s * (0.5 - side - 0.10), 0.738, 0.033),
                        vec3(0.362_f32.min(w * 0.21), 0.435 * h, 0.184 * d),
                        0.073,
                        if s < 0. { [198, 123, 72] } else { LINEN },
                        -0.22,
                        -s * 0.154,
                    )
                }
            }
        }
        "dining" | "office" => {
            legs(&mut b, 0.5, 0.028, 0.035, WOOD);
            b.soft(at(0., 0.495, 0.03), at(1., 0.115, 0.94), 0.035, c);
            for x in [-0.415, 0.415] {
                b.rod(at(x, 0.48, -0.38), at(x, 0.965, -0.45), 0.022, WOOD)
            }
            b.soft(at(0., 0.83, -0.405), at(0.98, 0.33, 0.16), 0.04, c)
        }
        "bed" | "single" => {
            let n = if i.kind == "single" { 1 } else { 2 };
            legs(&mut b, 0.19, 0.058, 0., WOOD);
            b.soft(
                at(0., 0.242, 0.01),
                at(1., 0.28, 0.98),
                0.036,
                shade(c, 0.69),
            );
            b.soft(
                at(0., 0.545, -0.468),
                at(1., 0.91, 0.064),
                0.044,
                shade(c, 0.79),
            );
            b.soft(at(0., 0.43, 0.026), at(0.974, 0.21, 0.932), 0.061, LINEN);
            b.soft(
                at(0., 0.54, 0.156),
                at(0.994, 0.135, 0.67),
                0.059,
                tint(c, LINEN, 0.26),
            );
            b.soft(at(0., 0.602, -0.117), at(0.994, 0.064, 0.116), 0.03, LINEN);
            b.soft(
                at(0., 0.607, 0.312),
                at(0.998, 0.047, 0.21),
                0.017,
                shade(c, 0.83),
            );
            for k in 0..n {
                let x = (k as f32 + 0.5) / n as f32 - 0.5;
                b.soft(
                    at(x, 0.592, -0.313),
                    at(0.88 / n as f32, 0.167, 0.207),
                    0.073,
                    [248, 244, 235],
                );
                b.soft(
                    at(x, 0.682, -0.255),
                    at(0.51 / n as f32, 0.14, 0.102),
                    0.042,
                    c,
                )
            }
        }
        "stool" | "round" => {
            if i.kind == "round" {
                b.drum(
                    at(0., 0.036, 0.),
                    vec2(w * 0.52, d * 0.52),
                    h * 0.072,
                    0.94,
                    24,
                    shade(c, 0.79),
                );
                b.drum(
                    at(0., 0.48, 0.),
                    vec2(w * 0.22, d * 0.22),
                    h * 0.84,
                    0.73,
                    18,
                    c,
                )
            } else {
                legs(&mut b, 0.89, 0.03, 0., shade(c, 0.8))
            }
            b.drum(at(0., 0.945, 0.), vec2(w, d), h * 0.11, 1., 32, c)
        }
        "desk" | "table" | "coffee" | "bench" => {
            legs(&mut b, 0.93, 0.041, 0.045, shade(c, 0.78));
            b.soft(at(0., 0.946, 0.), at(1., 0.108, 1.), 0.019, c);
            if i.kind == "coffee" {
                b.block(at(0., 0.315, 0.), at(0.8, 0.066, 0.73), shade(c, 0.85));
                b.block(at(-0.2, 1.027, 0.), at(0.25, 0.054, 0.33), [238, 226, 196]);
                b.block(
                    at(-0.23, 1.08, -0.018),
                    at(0.225, 0.045, 0.315),
                    [66, 85, 91],
                )
            }
            if i.kind == "desk" {
                b.block(
                    at(-0.255, 0.795, -0.02),
                    at(0.34, 0.20, 0.85),
                    shade(c, 0.91),
                )
            }
        }
        "plant" | "pot" => {
            let scale = w.min(d);
            b.drum(
                at(0., 0.151, 0.),
                vec2(w * 0.51, d * 0.51),
                h * 0.30,
                1.21,
                16,
                [195, 132, 88],
            );
            b.drum(
                at(0., 0.28, 0.),
                vec2(w * 0.64, d * 0.64),
                h * 0.055,
                1.,
                16,
                [218, 158, 103],
            );
            b.drum(
                at(0., 0.308, 0.),
                vec2(w * 0.56, d * 0.56),
                h * 0.005,
                1.,
                16,
                [73, 60, 44],
            );
            // Fronds follow a golden-angle spiral. Each blade has a raised
            // midrib, a curved tip and a slight colour change toward the light.
            let leaves = if distant { 9 } else { 23 };
            let segments = if distant { 2 } else { 7 };
            for k in 0..leaves {
                let t = k as f32 / (leaves - 1) as f32;
                let angle = 2.399963 * k as f32;
                let out = vec3(angle.sin() * w, 0., angle.cos() * d);
                let tangent = vec3(angle.cos() * w, 0., -angle.sin() * d);
                let top = 0.40 + 0.36 * t;
                let stem = Vec3::Y * h * top + out * (0.215 - 0.135 * t);
                let leaf = tint(
                    shade(c, 0.78 + (k % 4) as f32 * 0.104),
                    [147, 167, 73],
                    t * 0.22,
                );
                let base = at(0., 0.298, 0.);
                b.rod(base, stem, 0.005_f32.min(scale * 0.012), shade(c, 0.82));
                let blade = |u: f32| {
                    let bend = (std::f32::consts::PI * u).sin().max(0.);
                    let mid = stem
                        + out * u * (0.279 - 0.174 * t)
                        + Vec3::Y * h * ((0.136 - 0.081 * t) * bend + (0.245 * t - 0.014) * u)
                        + tangent * bend * 0.032 * angle.cos();
                    let width = bend.powf(0.75) * (0.106 - 0.05 * t);
                    let edge = mid - Vec3::Y * scale * width * 0.48;
                    [edge - tangent * width, mid, edge + tangent * width]
                };
                for j in 0..segments {
                    let u = j as f32 / segments as f32;
                    let a = blade(u);
                    let bnd = blade((j + 1) as f32 / segments as f32);
                    for i in [0, 1] {
                        let paint = shade(leaf, 0.87 + 0.20 * u + 0.065 * i as f32);
                        b.quad([a[i], a[i + 1], bnd[i + 1], bnd[i]], paint);
                    }
                }
            }
        }
        "rug" => {
            b.block(at(0., 0.4, 0.), at(1., 0.8, 1.), c);
            for s in [-1., 1.] {
                for (offset, width) in [(0.452, 0.018), (0.420, 0.006)] {
                    b.block(
                        at(s * offset, 0.9, 0.),
                        at(width, 0.15, 0.916),
                        tint(c, LINEN, 0.56),
                    );
                    b.block(
                        at(0., 0.91, s * offset),
                        at(0.915, 0.15, width),
                        tint(c, LINEN, 0.56),
                    )
                }
            }
        }
        "lamp" | "light" => {
            b.drum(
                at(0., 0.021, 0.),
                vec2(w * 0.65, d * 0.65),
                h * 0.042,
                0.9,
                20,
                DARK,
            );
            b.rod(at(0., 0., 0.), at(0., 0.87, 0.), w * 0.045, BRASS);
            b.drum(at(0., 0.865, 0.), vec2(w, d), h * 0.27, 0.7, 22, c)
        }
        "bookcase" => {
            b.block(at(0., 0.5, -0.46), at(1., 1., 0.08), shade(c, 0.67));
            for s in [-1., 1.] {
                b.block(at(s * 0.479, 0.5, 0.), at(0.042, 1., 1.), c)
            }
            let count = i.sections as usize + 1;
            for k in 0..=count {
                let y = 0.015 + 0.97 * k as f32 / count as f32;
                b.block(at(0., y, 0.), at(0.934, 0.028, 1.), c);
                if k == count {
                    break;
                }
                for j in 0..7 {
                    let s = (j + k * 3) % 5;
                    let height = (0.48 + 0.055 * s as f32) / count as f32;
                    let x = (j as f32 - 3.) * 0.081 + if k % 2 == 0 { 0.165 } else { -0.165 };
                    b.block(
                        at(x, y + 0.014 + height / 2., 0.),
                        at(0.075, height, 0.72),
                        [
                            LINEN,
                            [158, 83, 56],
                            [84, 112, 106],
                            [201, 158, 83],
                            [71, 82, 92],
                        ][s],
                    )
                }
            }
        }
        "console" | "dresser" | "wardrobe" | "nightstand" => {
            let (cols, rows) = match i.kind.as_str() {
                "wardrobe" => (i.sections, 1),
                "dresser" => (2, i.sections),
                "console" => (i.sections, 1),
                _ => (1, 2),
            };
            cabinet(&mut b, 0.965, cols, rows);
            b.block(at(0., 0.982, 0.), at(1., 0.036, 1.), c)
        }
        "tv" | "screen" => {
            b.block(at(0., 0.029, 0.), at(0.36, 0.058, 0.91), DARK);
            b.block(at(0., 0.14, 0.), at(0.091, 0.23, 0.35), DARK);
            b.block(at(0., 0.575, 0.), at(1., 0.85, 0.26), DARK);
            b.block(at(0., 0.575, 0.138), at(0.969, 0.78, 0.016), c)
        }
        "fridge" | "washer" | "stove" => {
            b.soft(at(0., 0.5, 0.), at(1., 1., 1.), 0.019, c);
            if i.kind == "fridge" {
                b.block(at(0., 0.324, 0.5), at(0.99, 0.009, 0.013), DARK);
                b.block(at(-0.39, 0.55, 0.514), at(0.044, 0.26, 0.055), DARK)
            } else if i.kind == "stove" {
                b.block(at(0., 0.46, 0.504), at(0.864, 0.64, 0.02), [23, 29, 34]);
                for x in [-0.234, 0.234] {
                    for z in [-0.23, 0.23] {
                        b.drum(
                            at(x, 1.005, z),
                            vec2(w * 0.328, d * 0.328),
                            0.009,
                            1.,
                            18,
                            [21, 24, 24],
                        )
                    }
                }
            } else {
                let saved = b.rotation;
                b.center += saved * at(0., 0.474, 0.496);
                b.rotation *= Mat3::from_rotation_x(std::f32::consts::FRAC_PI_2);
                b.drum(Vec3::ZERO, vec2(w, w) * 0.68, 0.042, 1., 24, DARK);
            }
        }
        "counter" | "sink" | "basin" | "island" => {
            cabinet(&mut b, 0.939, if w > 1. { 3 } else { 2 }, 1);
            b.block(at(0., 0.966, 0.), at(1., 0.068, 1.), [238, 235, 222]);
            if matches!(i.kind.as_str(), "sink" | "basin") {
                b.soft(
                    at(0., 1.01, 0.06),
                    at(0.695, 0.048, 0.61),
                    0.016,
                    [177, 184, 182],
                );
                b.rod(at(0., 1., -0.34), at(0., 1.22, -0.34), 0.018, DARK);
                b.rod(at(0., 1.21, -0.34), at(0., 1.21, 0.), 0.018, DARK)
            }
        }
        "bath" | "shower" => {
            b.soft(at(0., 0.38, 0.), at(1., 0.76, 1.), 0.042, c);
            for s in [-1., 1.] {
                b.block(at(0., 0.876, s * 0.443), at(1., 0.248, 0.114), c);
                b.block(at(s * 0.454, 0.876, 0.), at(0.092, 0.248, 0.78), c);
            }
            b.drum(at(0.32, 0.775, 0.), vec2(0.058, 0.058), 0.008, 1., 10, DARK)
        }
        "toilet" => {
            b.drum(
                at(0., 0.265, 0.065),
                vec2(w * 0.61, d * 0.55),
                h * 0.53,
                1.53,
                20,
                c,
            );
            b.drum(
                at(0., 0.55, 0.101),
                vec2(w * 0.96, d * 0.746),
                h * 0.056,
                1.,
                24,
                shade(c, 0.94),
            );
            b.soft(at(0., 0.7, -0.355), at(0.98, 0.6, 0.29), 0.05, c)
        }
        "art" | "mirror" | "outlet" | "switch" => {
            b.block(
                at(0., 0.5, 0.),
                at(1., 1., 0.9),
                if i.kind == "art" { WOOD } else { c },
            );
            b.block(
                at(0., 0.5, 0.461),
                at(0.89, 0.89, 0.078),
                if i.kind == "outlet" {
                    DARK
                } else {
                    shade(c, 0.92)
                },
            );
        }
        "stairs" => {
            let count = (h / 0.18).round().clamp(3., 32.) as usize;
            let step = h / count as f32;
            let run = d / count as f32;
            let rail = 0.87_f32.min(h * 0.37);
            let cap = 0.032_f32.min(step * 0.18);
            let r = 0.025_f32.min(w * 0.038);
            for k in 0..count {
                let rise = step * (k + 1) as f32;
                let z = d * 0.5 - (k as f32 + 0.5) * run;
                b.block(
                    vec3(0., (rise - cap) * 0.5, z),
                    vec3(w, rise - cap, run),
                    shade(c, 0.82),
                );
                b.block(
                    vec3(0., rise - cap * 0.5, z),
                    vec3(w, cap, run * 1.04),
                    shade(c, 1.08),
                );
                if !distant || k == 0 || k == count - 1 {
                    for side in [-1., 1.] {
                        let pos = vec3(side * (w * 0.5 - r), rise, z);
                        b.rod(
                            pos,
                            pos + Vec3::Y * rail,
                            r * if k == 0 || k == count - 1 { 0.72 } else { 0.39 },
                            DARK,
                        );
                    }
                }
            }
            for side in [-1., 1.] {
                let x = side * (w * 0.5 - r);
                let z = (d - run) * 0.5;
                let start = vec3(x, step + rail, z);
                let end = vec3(x, h + rail, -z);
                b.rod(start, end, r, shade(c, 0.78));
                for at in [start, end] {
                    b.drum(at, Vec2::splat(2. * r), r * 1.62, 1., 8, shade(c, 0.78));
                }
            }
        }
        "balcony" => {
            b.block(at(0., 0.04, 0.), at(1., 0.08, 1.), c);
            for x in 0..=15 {
                b.block(
                    at(x as f32 / 15. - 0.5, 0.5, 0.48),
                    vec3(0.024, h, 0.024),
                    DARK,
                )
            }
            b.block(at(0., 0.97, 0.48), vec3(w, 0.057, 0.07), DARK);
            for s in [-1., 1.] {
                b.block(at(0.496 * s, 0.97, 0.), vec3(0.045, 0.057, d), DARK)
            }
        }
        "roof" => {
            for s in [-1., 1.] {
                b.quad(
                    [
                        at(-0.5, 0., 0.5 * s),
                        at(-0.5 * s.abs(), 1., 0.),
                        at(0.5, 1., 0.),
                        at(0.5, 0., 0.5 * s),
                    ],
                    c,
                );
                b.tri(
                    at(s * 0.5, 0., -0.5),
                    at(s * 0.5, 1., 0.),
                    at(s * 0.5, 0., 0.5),
                    PLASTER,
                );
            }
        }
        _ => {
            b.block(at(0., 0.5, -0.005), at(1., 1., 0.99), shade(c, 0.86));
            b.panel(
                [
                    at(-0.5, 0., 0.5),
                    at(0.5, 0., 0.5),
                    at(0.5, 1., 0.5),
                    at(-0.5, 1., 0.5),
                ],
                c,
            )
        }
    }
    (part, warning)
}
