use super::*;

const GLASS: Paint = [167, 205, 220];
const BRONZE: Paint = [95, 76, 51];

pub(super) fn opening(scene: &mut Scene, w: &Wall, o: &Opening, role: Role) {
    // A floor-to-ceiling passage across an entire run divides floor
    // finishes and room labels without placing a lintel across open space.
    if o.kind == OpeningKind::Passage
        && o.width >= w.length() - 0.001
        && o.height >= w.height.max(w.end_height) - 0.001
    {
        return;
    }
    if let Some(item) = o.fitted_piece(w) {
        match scene.models.get(&item) {
            Some(Ok(vertices)) => {
                let sign = |flip: bool| if flip { -1. } else { 1. };
                let signs = vec3(sign(o.joinery.right), 1., sign(o.flip));
                let data = articulated(o, &item, vertices);
                scene
                    .parts
                    .extend(imports::parts(&item, &data, role, signs));
                return;
            }
            Some(Err(message)) => scene.warnings.push(format!("{} · {message}", item.name)),
            None => scene
                .warnings
                .push(format!("{} · Missing opening model", item.name)),
        }
        let mut fallback = o.clone();
        fallback.joinery = Joinery::default();
        opening(scene, w, &fallback, role);
        return;
    }
    let finish = o.finish.clone().unwrap_or_else(|| o.default_surface());
    let trim = finish.color;
    let mut frame = Part::new(o.id, &finish);
    frame.role = role;
    let mut glass = Part::new(o.id, &Surface::new(GLASS, Finish::Gloss));
    glass.role = Role::Glass(role.exterior());
    let mut hardware = Part::new(o.id, &Surface::new(BRONZE, Finish::Brass));
    hardware.role = role;
    let (left, right) = o.range();
    let a = w.point(left);
    let b = w.point(right);
    let angle = (b - a).to_angle() as f32;
    let center = xyz((a + b) * 0.5, o.sill);
    let mut f = Builder::new(&mut frame, center, angle);
    let width = (a.distance(b) * 0.001) as f32;
    let h = (o.height * 0.001) as f32;
    let depth = w.thickness as f32 * 0.001;
    let edge = 0.042_f32.min(width * 0.1).min(h * 0.1);
    for sign in [-1., 1.] {
        f.block(
            vec3(sign * (width - edge) / 2., h / 2., 0.),
            vec3(edge, h, depth + 0.018),
            trim,
        )
    }
    f.block(
        vec3(0., h - edge / 2., 0.),
        vec3(width - 2. * edge, edge, depth + 0.018),
        trim,
    );
    if o.joinery.shutter != Shutter::None {
        // The blind is rolled up. Its cassette and two guides remain visible.
        let side = if o.flip { 1. } else { -1. };
        let z = side * (0.5 * depth + 0.04);
        let head = 0.15_f32.min(h * 0.2);
        f.block(vec3(0., h - head * 0.5, z), vec3(width, head, 0.11), trim);
        for sign in [-1., 1.] {
            f.block(
                vec3(sign * (width - edge) * 0.5, h * 0.5, z),
                vec3(edge * 0.72, h, 0.035),
                trim,
            );
        }
    }
    if o.kind == OpeningKind::Window {
        let mut g = Builder::new(&mut glass, center, angle);
        f.block(
            vec3(0., edge / 2., 0.),
            vec3(width + 0.07, edge, depth + 0.12),
            if o.finish.is_some() {
                trim
            } else {
                [227, 216, 198]
            },
        );
        glazing(
            &mut f,
            &mut g,
            o,
            width - 2. * edge,
            h - 2. * edge,
            h / 2.,
            edge,
        );
        let fixed = o.joinery.fixed_lower as f32 * 0.001;
        if fixed > 0. {
            f.block(vec3(0., fixed, 0.), vec3(width, edge, 0.05), trim);
        }
        if o.joinery.sash != WindowSash::Fixed && width > 0.18 && h - fixed > 0.28 {
            let face = if o.flip { -1.0 } else { 1.0 };
            let jamb = if o.joinery.right { -1.0 } else { 1.0 };
            let x = jamb * (width * 0.5 - 0.058);
            let mut handle = Builder::new(&mut hardware, center, angle);
            let y = (fixed + h) * 0.5;
            handle.block(vec3(x, y, face * 0.04), vec3(0.026, 0.026, 0.068), BRONZE);
            handle.block(
                vec3(x, y - 0.05, face * 0.077),
                vec3(0.019, 0.122, 0.018),
                BRONZE,
            );
        }
    } else {
        f.block(
            Vec3::Y * 0.002,
            vec3(width, 0.006_f32.min(h * 0.05), depth + 0.02),
            trim,
        );
        if o.kind == OpeningKind::Door {
            if o.joinery.style == DoorStyle::Sliding {
                let sign = if o.flip { -1. } else { 1. };
                let offset = if o.joinery.right { 0.5 } else { -0.5 };
                let mut rail = Builder::new(&mut hardware, center, angle);
                rail.block(
                    vec3(offset * width, h + 0.024, sign * (depth / 2. + 0.035)),
                    vec3(width * 2., 0.04, 0.042),
                    BRONZE,
                );
            }
            for (idx, leaf) in o.leaves(w).iter().enumerate() {
                let [from, to] = leaf.panel();
                let yaw = (to - from).to_angle() as f32;
                let origin = xyz((from + to) * 0.5, o.sill);
                let mut f = Builder::new(&mut frame, origin, yaw);
                let mut g = Builder::new(&mut glass, origin, yaw);
                let mut handle = Builder::new(&mut hardware, origin, yaw);
                let width = from.distance(to) as f32 * 0.001;
                let pane_h = h - edge;
                let mid = (pane_h + edge * 0.22) * 0.5;
                let pane_h = pane_h - edge * 0.22;
                let thick = 0.038_f32.min(width * 0.17);
                if o.joinery.glazed {
                    let trim_width = 0.092_f32.min(width * 0.16).min(pane_h * 0.16);
                    for side in [-1., 1.] {
                        f.block(
                            vec3(side * (width - trim_width) / 2., mid, 0.),
                            vec3(trim_width, pane_h, thick),
                            trim,
                        );
                        f.block(
                            vec3(0., mid + side * (pane_h - trim_width) / 2., 0.),
                            vec3(width - 2. * trim_width, trim_width, thick),
                            trim,
                        );
                    }
                    glazing(
                        &mut f,
                        &mut g,
                        o,
                        width - 2. * trim_width,
                        pane_h - 2. * trim_width,
                        mid,
                        trim_width * 0.36,
                    );
                } else {
                    f.block(vec3(0., mid, 0.), vec3(width, pane_h, thick), trim);
                    if width > 0.3 && h > 1.3 {
                        for fraction in [-0.24, 0.24] {
                            f.block(
                                vec3(0., mid + fraction * pane_h, 0.),
                                vec3(width * 0.76, pane_h * 0.39, thick + 0.006),
                                trim,
                            );
                        }
                    }
                }
                if width > 0.16 && h > 0.45 && (idx == 1 || o.joinery.style != DoorStyle::Folding) {
                    let x = 0.5 * width - 0.052;
                    let y = (h * 0.48).min(1.05);
                    handle.block(vec3(x, y, 0.), vec3(0.026, 0.026, thick + 0.094), BRONZE);
                    for side in [-1., 1.] {
                        let z = side * (thick / 2. + 0.043);
                        handle.block(vec3(x - 0.042, y, z), vec3(0.112, 0.023, 0.023), BRONZE);
                    }
                }
            }
        }
    }
    scene.parts.extend(
        [frame, hardware, glass]
            .into_iter()
            .filter(|p| !p.vertices.is_empty()),
    );
}

fn glazing(
    f: &mut Builder,
    g: &mut Builder,
    o: &Opening,
    width: f32,
    height: f32,
    mid: f32,
    edge: f32,
) {
    let trim = f.part.surface.color;
    let columns = o.columns();
    let rows = o.joinery.rows as usize;
    let bar = edge
        .min(width / columns as f32 * 0.2)
        .min(height / rows as f32 * 0.2);
    for k in 1..columns {
        let x = width * (k as f32 / columns as f32 - 0.5);
        f.block(vec3(x, mid, 0.), vec3(bar, height, 0.034), trim);
    }
    for k in 1..rows {
        let y = mid + height * (k as f32 / rows as f32 - 0.5);
        f.block(vec3(0., y, 0.), vec3(width, bar, 0.033), trim);
    }
    g.block(vec3(0., mid, 0.), vec3(width, height, 0.008), GLASS);
}

/// Undo the imported rest angle before rescaling the frame and leaf, then
/// rotate the panel, pane and handle about the same vertical hinge. Fixed
/// hardware and trim retain their source coordinates.
fn articulated<'a>(
    o: &Opening,
    item: &Item,
    vertices: &'a [exchange::ModelVertex],
) -> std::borrow::Cow<'a, [exchange::ModelVertex]> {
    let Some(m) = o.original() else {
        return vertices.into();
    };
    let Some(rest) = m.rest else {
        return vertices.into();
    };
    let source = o.source.as_ref().unwrap();
    let original = pt(source.width, source.depth);
    let target = pt(item.width, item.depth);
    if rest == o.joinery.open && ((target / original).x - (target / original).y).abs() < 0.0001 {
        return vertices.into();
    }
    let hinges: Vec<_> = m
        .sashes
        .iter()
        .map(|s| {
            let sign = if m.mirrored { -1. } else { 1. };
            let center = pt((s.x - 0.5) * sign, s.y - 0.5);
            let turn = sign * (s.start - s.end) / 100.;
            let undo = Point::from_angle(-turn * rest as f64);
            let pose = Point::from_angle(turn * o.joinery.open as f64);
            (center, undo, pose)
        })
        .collect();
    let mut data = vertices.to_vec();
    for v in &mut data {
        let Some(index) = v.hinge.checked_sub(1) else {
            continue;
        };
        let Some(&(center, undo, pose)) = hinges.get(index as usize) else {
            continue;
        };
        let offset = pt(v.point.x as f64, v.point.z as f64) - center;
        let size = undo.rotate(offset * original) / original * target;
        let q = center + pose.rotate(size) / target;
        v.point.x = q.x as f32;
        v.point.z = q.y as f32;
        // Normals turn with the panel. Scaling acts reciprocally on
        // directions perpendicular to its surface.
        let n = pt(v.normal.x as f64, v.normal.z as f64);
        let unposed = undo.rotate(n / original) * original;
        let turned = pose.rotate(unposed / target) * target;
        v.normal = vec3(turned.x as f32, v.normal.y, turned.y as f32).normalize_or_zero();
    }
    data.into()
}
