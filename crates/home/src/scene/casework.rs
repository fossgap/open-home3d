use super::*;
const BRASS: Paint = [189, 144, 74];
const STEEL: Paint = [157, 163, 162];

fn handle(
    b: &mut Builder,
    kind: Pull,
    at: Vec3,
    width: f32,
    height: f32,
    depth: f32,
    drawer: bool,
) {
    if kind == Pull::None || b.distant {
        return;
    }
    let h = height.min(width);
    let dot = Vec3::Z * depth;
    let r = (h * 0.055).min(depth * 0.33);
    let finish = if kind == Pull::Recess {
        Finish::Matte
    } else {
        Finish::Brass
    };
    b.detail(finish, |b| match kind {
        Pull::Bar => {
            let length = if drawer { width * 0.29 } else { height * 0.22 }.min(0.32);
            let dir = if drawer { Vec3::X } else { Vec3::Y };
            let delta = dir * length * 0.5;
            for x in [-0.75, 0.75] {
                let p = at + delta * x;
                b.rod(p, p + dot, r * 0.76, BRASS);
            }
            b.rod(at + dot - delta, at + dot + delta, r, BRASS);
        }
        Pull::Knob => {
            b.rod(at, at + dot, r, BRASS);
            b.soft(at + dot, Vec3::splat(r * 2.7), r, BRASS);
        }
        Pull::Recess => b.block(
            at,
            vec3(width * 0.42, (height * 0.13).min(0.021), depth * 0.09),
            [52, 48, 42],
        ),
        Pull::None => {}
    });
}

pub(super) fn build(b: &mut Builder, i: &Item, c: &Cabinet) {
    let paint = i.surface.color;
    let inside = shade(paint, 0.82);
    let [w, d, h] = [i.width, i.depth, i.height].map(|n| n as f32 * 0.001);
    let z = (c.plinth as f32 * 0.001).min(h * 0.32);
    let t = c.board_size(i) as f32 * 0.001;
    // Only protruding hardware needs clearance. Keep the cap at full
    // depth so the specified outside dimension survives both LODs.
    let hardware = c
        .bays
        .iter()
        .any(|b| b.drawers > 0 || (c.show_doors && b.front != Front::Open));
    let pull = if hardware {
        match c.pull {
            Pull::Bar | Pull::Knob => (d * 0.05).min(0.025),
            Pull::Recess => d * 0.001,
            Pull::None => 0.,
        }
    } else {
        0.
    };
    let face = d * 0.5 - pull;
    let depth = d - t - pull;
    let average = (face - t - d * 0.5) * 0.5;
    let floor = z + t;
    let head = h - t;
    let available = head - floor;
    // Carcass, recessed plinth, top and bottom rails, and a fitted back.
    if z > 0. {
        b.block(
            vec3(0., z * 0.5, -d * 0.04),
            vec3(w * 0.96, z, d * 0.82),
            shade(paint, 0.67),
        );
    }
    b.block(
        vec3(0., z + t * 0.5, -pull * 0.5),
        vec3(w, t, d - pull),
        paint,
    );
    b.block(vec3(0., h - t * 0.5, 0.), vec3(w, t, d), paint);
    b.block(
        vec3(0., floor + available * 0.5, -d * 0.5 + t * 0.22),
        vec3(w, available, t * 0.44),
        inside,
    );
    let mut x = -w * 0.5;
    let upright = |b: &mut Builder, x: f32| {
        b.block(
            vec3(x + t * 0.5, floor + available * 0.5, average),
            vec3(t, available, depth),
            paint,
        )
    };
    upright(b, x);
    for bay in &c.bays {
        x += t;
        let width = (c.clear_width(i, bay) * 0.001) as f32;
        let cx = x + width * 0.5;
        let drawer_height = if bay.drawers == 0 {
            0.
        } else if bay.shelves > 0 || bay.rail || bay.front != Front::Open {
            (0.23 * bay.drawers as f32).min(available * 0.55)
        } else {
            available
        };
        let lower = floor + drawer_height;
        let inside_h = head - lower;
        let show = c.show_doors && bay.front != Front::Open;
        let dh = drawer_height / bay.drawers.max(1) as f32;
        for n in 0..bay.drawers {
            let y = floor + (n as f32 + 0.5) * dh;
            let block = vec3(cx, y, face - t * 0.5);
            b.block(block, vec3(width * 0.99, dh * 0.97, t), paint);
            handle(b, c.pull, vec3(cx, y, face), width, dh, pull * 0.7, true);
            if !b.distant {
                b.block(
                    vec3(cx, y, average),
                    vec3(width * 0.92, dh * 0.86, depth * 0.93),
                    inside,
                );
            }
        }
        let shelf_height = inside_h / (bay.shelves as f32 + 1.);
        for n in 1..=bay.shelves {
            let rank = if bay.rail { n as f32 * 0.38 } else { n as f32 };
            let y = head - shelf_height * rank;
            b.block(
                vec3(cx, y, average),
                vec3(width, t.min(shelf_height * 0.28), depth * 0.99),
                paint,
            );
        }
        if bay.rail {
            let rail_y =
                head - shelf_height * bay.shelves as f32 * 0.38 - (inside_h * 0.09).min(0.12);
            b.rod(
                vec3(x, rail_y, average),
                vec3(x + width, rail_y, average),
                t * 0.72,
                STEEL,
            );
        }
        if show && inside_h > 0. {
            let count = if bay.front == Front::Double { 2 } else { 1 };
            let leaf = width / count as f32;
            for k in 0..count {
                let center = x + leaf * (k as f32 + 0.5);
                let cy = (head + lower) * 0.5;
                let origin = vec3(center, cy, face - t * 0.5);
                let outer = vec3(leaf * 0.985, inside_h * 0.995, t);
                match bay.front {
                    Front::Slatted if !b.distant => {
                        b.block(origin - Vec3::Z * t * 0.35, outer, shade(paint, 0.65));
                        let n = (leaf / 0.04).round().clamp(4., 24.) as usize;
                        for l in 0..n {
                            let x = center + leaf * ((l as f32 + 0.5) / n as f32 - 0.5);
                            b.block(
                                vec3(x, cy, face - t * 0.25),
                                vec3(leaf * 0.68 / n as f32, outer.y, t * 0.5),
                                paint,
                            );
                        }
                    }
                    Front::Framed => {
                        b.block(origin - Vec3::Z * t * 0.17, outer, shade(paint, 0.84));
                        let trim = 0.052_f32.min(outer.x.min(outer.y) * 0.13);
                        for s in [-1., 1.] {
                            b.block(
                                origin + Vec3::X * (outer.x - trim) * 0.5 * s,
                                vec3(trim, outer.y, t),
                                paint,
                            );
                            b.block(
                                origin + Vec3::Y * (outer.y - trim) * 0.5 * s,
                                vec3(outer.x - trim * 2., trim, t),
                                paint,
                            );
                        }
                    }
                    _ => b.block(origin, outer, paint),
                }
                let off = match c.pull {
                    Pull::Recess => 0.,
                    _ if k == 0 => 0.39,
                    _ => -0.39,
                };
                handle(
                    b,
                    c.pull,
                    vec3(center + off * leaf, cy, face),
                    leaf,
                    inside_h,
                    pull * 0.7,
                    false,
                );
            }
        }
        x += width;
        upright(b, x);
    }
}
