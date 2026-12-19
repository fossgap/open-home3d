use super::*;

fn leaf(m: &mut Piece, a: P, z: P, t: f32, width: f32, c: Paint) {
    let (a, z) = (m.p(a), m.p(z));
    let right = vec3(-t.sin(), 0., t.cos()) * width * m.size.x;
    let mid = a.lerp(z, 0.44);
    let crease = mid + vec3(t.cos(), 0.31, t.sin()) * (right.length() * 0.43);
    for side in SIDES {
        let edge = mid + right * side;
        for (u, v) in [(a, crease), (crease, z)] {
            m.b.tri(u, edge, v, c);
            m.b.tri(u, v, edge, c)
        }
    }
}
pub(super) fn draw(m: &mut Piece, k: &str) -> bool {
    let c = m.c;
    match k {
        "circle-rug" => {
            m.drum([0., 0.32, 0.], [1., 0.64, 1.], 1., c);
            for (j, p) in [LINEN, c, shade(c, 0.842), c].into_iter().enumerate() {
                let r = [0.937, 0.912, 0.857, 0.832][j];
                m.drum([0., 0.625 + j as f32 * 0.09, 0.], [r, 0.168, r], 1., p)
            }
        }
        "runner" => {
            m.rect([0., 0.372, 0.], [1., 0.744, 0.982], c);
            for x in SIDES {
                m.rect([x * 0.425, 0.783, 0.], [0.046, 0.23, 0.965], LINEN);
                m.rect(
                    [x * 0.364, 0.782, 0.],
                    [0.018, 0.23, 0.965],
                    shade(c, 0.592),
                );
            }
            for n in 0..14 {
                let z = along(n, 14) * 0.946;
                m.rect(
                    [0., 0.866, z],
                    [if n % 2 == 0 { 0.633 } else { 0.453 }, 0.272, 0.007],
                    shade(c, 1.268),
                )
            }
        }
        "curtain" => {
            m.rod([-0.491, 0.98, -0.128], [0.491, 0.98, -0.128], 16., BRASS);
            for sign in SIDES {
                for j in 0..8 {
                    let x = (0.115 + j as f32 * 0.049) * sign;
                    let z = if j % 2 == 0 { 0.111 } else { -0.12 };
                    m.drum(
                        [x, 0.479, z],
                        [0.071, 0.949, 0.691],
                        0.663,
                        shade(c, if j % 2 == 0 { 1. } else { 0.87 }),
                    );
                    m.rod([x, 0.934, z], [x, 0.991, -0.128], 11., BRASS)
                }
            }
        }
        "blind" => {
            m.rect([0., 0.966, 0.], [1., 0.068, 0.938], c);
            for x in [-0.392, 0.392] {
                m.rod([x, 0., 0.01], [x, 0.981, 0.01], 5., WOOD);
            }
            for j in 0..25 {
                m.tilt(
                    [0., 0.478 + along(j, 25) * 0.956, 0.],
                    [0.989, 0.011, 0.926],
                    [18., 0.],
                    c,
                )
            }
        }
        "screen-divider" => {
            for n in 0..3 {
                let sign = if n == 1 { -1. } else { 1. };
                let center = m.p([along(n, 3), 0.495, 0.]);
                let yaw = sign * (m.size.z * 0.837 / (m.size.x / 3.)).atan();
                m.b.center = center;
                m.b.rotation = Mat3::from_rotation_y(yaw);
                let width = (m.size.x / 3.) / yaw.cos();
                let h = m.size.y;
                m.b.block(Vec3::ZERO, vec3(width * 0.989, h * 0.871, 0.025), c);
                for x in SIDES {
                    m.b.block(vec3(x * width * 0.469, 0., 0.), vec3(0.034, h, 0.045), WOOD);
                    m.b.block(vec3(0., x * h * 0.437, 0.), vec3(width, 0.042, 0.044), WOOD)
                }
                m.b.center = Vec3::ZERO;
                m.b.rotation = Mat3::IDENTITY;
            }
        }
        "arched-mirror" => {
            for (y, r, d, z, p) in [
                (0.794, 1., 0.885, -0.057, c),
                (0.795, 0.929, 0.147, 0.419, GLASS),
            ] {
                // One closed arch profile keeps the glass and the surround
                // free from overlapping, coplanar faces at the shoulders.
                let steps = if m.b.distant { 8 } else { 24 };
                let floor = (1. - r) * 0.213;
                let front = z + d * 0.5;
                let pivot = m.p([0., y * 0.5, front]);
                let back = m.p([0., 0., -d]);
                let first = m.p([r * 0.5, floor, front]);
                let mut a = first;
                for i in 0..=steps + 2 {
                    let b = if i == steps + 2 {
                        first
                    } else if i == steps + 1 {
                        m.p([-r * 0.5, floor, front])
                    } else {
                        let (s, c) = (PI * i as f32 / steps as f32).sin_cos();
                        m.p([r * 0.5 * c, y + 0.206 * r * s, front])
                    };
                    m.b.tri(pivot, a, b, p);
                    m.b.tri(pivot + back, b + back, a + back, p);
                    m.b.quad([b, a, a + back, b + back], p);
                    a = b;
                }
            }
        }
        "round-mirror" => {
            m.disc([0., 0.5, -0.043], [1., 1., 0.914], c);
            m.disc([0., 0.5, 0.419], [0.926, 0.926, 0.162], GLASS)
        }
        "gallery" => {
            for (x, y, w, h, z, p) in [
                (-0.354, 0.56, 0.292, 0.59, 0.122, CLAY),
                (-0.035, 0.565, 0.299, 0.872, 0.0, BLUE),
                (0.286, 0.74, 0.311, 0.438, 0.181, GREEN),
                (0.312, 0.248, 0.379, 0.395, 0.06, WOOD),
            ] {
                m.rect([x, y, z], [w, h, 0.496], c);
                m.rect([x, y, z + 0.237], [w - 0.028, h - 0.05, 0.061], WHITE);
                m.rect([x, y, z + 0.264], [w * 0.751, h * 0.744, 0.063], LINEN);
                m.disc(
                    [x - w * 0.129, y + h * 0.102, z + 0.294],
                    [w * 0.296, h * 0.262, 0.04],
                    BRASS,
                );
                m.rect(
                    [x, y - h * 0.236, z + 0.316],
                    [w * 0.754, h * 0.279, 0.038],
                    p,
                );
            }
        }
        "clock" => {
            m.disc([0., 0.5, -0.131], [1., 1., 0.738], c);
            m.disc([0., 0.5, 0.209], [0.927, 0.927, 0.121], WHITE);
            for n in 0..12 {
                let t = TAU * n as f32 / 12.;
                m.rod(
                    [0.377 * t.sin(), 0.5 + 0.377 * t.cos(), 0.294],
                    [0.429 * t.sin(), 0.5 + 0.429 * t.cos(), 0.294],
                    4.,
                    c,
                );
            }
            m.line(
                &[
                    [-0.205, 0.599, 0.361],
                    [0., 0.5, 0.361],
                    [0.239, 0.718, 0.361],
                ],
                6.,
                c,
            );
            m.disc([0., 0.5, 0.381], [0.096, 0.096, 0.141], BRASS)
        }
        "vase" | "bouquet" => {
            let flowers = k == "bouquet";
            let w = if flowers { 0.503 } else { 1. };
            let h = if flowers { 0.396 } else { 1. };
            m.turn(
                [0., 0., 0.],
                [w, h, w],
                &[
                    [0., 0.],
                    [0., 0.593],
                    [0.131, 0.829],
                    [0.338, 1.],
                    [0.502, 0.854],
                    [0.695, 0.414],
                    [0.912, 0.359],
                    [1., 0.419],
                    [1., 0.317],
                    [0.741, 0.308],
                    [0.394, 0.637],
                    [0.136, 0.],
                ],
                c,
            );
            if flowers {
                for j in 0..12 {
                    let a = j as f32 * 2.39;
                    let (x, z) = (0.428 * a.cos(), 0.43 * a.sin());
                    let y = 0.642 + 0.102 * (j % 4) as f32;
                    m.rod([0., 0.273, 0.], [x, y, z], 2.65, WOOD);
                    m.ball(
                        [x, y, z],
                        [0.166, 0.152, 0.162],
                        [OAK, LINEN, CLAY, WHITE][j % 4],
                    );
                }
            }
        }
        "books" => m.shelf_books([0., 0., 0.], [1., 1., 1.]),
        "basket" => {
            m.turn(
                [0., 0., 0.],
                [1., 0.819, 1.],
                &[
                    [0., 0.],
                    [0., 0.847],
                    [1., 1.],
                    [1., 0.919],
                    [0.075, 0.792],
                    [0.075, 0.],
                ],
                c,
            );
            for x in SIDES {
                m.line(
                    &[
                        [x * 0.466, 0.789, -0.181],
                        [x * 0.45, 0.972, -0.143],
                        [x * 0.45, 0.972, 0.143],
                        [x * 0.466, 0.789, 0.181],
                    ],
                    13.,
                    WOOD,
                )
            }
        }
        "fig" | "snake-plant" | "cactus" | "hanging-plant" => {
            let hanging = k == "hanging-plant";
            let pot = if hanging { 0.46 } else { 0. };
            let tall = k == "fig";
            let h = if tall { 0.192 } else { 0.274 };
            let w = if tall { 0.512 } else { 0.751 };
            m.drum(
                [0., pot + h * 0.49, 0.],
                [w * 0.76, h * 0.98, w * 0.76],
                1.295,
                if hanging { LINEN } else { CLAY },
            );
            m.drum(
                [0., pot + h, 0.],
                [w * 0.891, 0.014, w * 0.891],
                1.,
                shade(WOOD, 0.455),
            );
            if k == "cactus" {
                for (x, y, z, w, h) in [
                    (0., 0.625, -0.025, 0.433, 0.733),
                    (0.284, 0.591, 0.093, 0.263, 0.351),
                    (-0.275, 0.486, 0.054, 0.225, 0.333),
                ] {
                    m.drum([x, y, z], [w, h * 0.778, w], 1., c);
                    m.ball([x, y + h * 0.36, z], [w, h * 0.285, w], c);
                    if x != 0. {
                        m.rod([0., y - h * 0.27, 0.], [x, y - h * 0.27, z], 47., c)
                    }
                }
                m.ball([0.073, 0.985, 0.068], [0.148, 0.084, 0.126], CLAY)
            } else if hanging {
                for j in 0..7 {
                    let a = TAU * j as f32 / 7.;
                    let (x, z) = (a.cos(), a.sin());
                    if j % 2 == 0 {
                        m.rod([0., 1., 0.], [x * 0.331, 0.658, z * 0.331], 4., OAK)
                    }
                    let mut last = [0., 0.716, 0.];
                    for n in 0..(4 + j % 3) {
                        let next = [x * 0.399, 0.716 - 0.134 * n as f32, z * 0.402];
                        m.rod(last, next, 3., GREEN);
                        let sign = if n % 2 == 0 { 1. } else { -1. };
                        leaf(
                            m,
                            next,
                            [
                                next[0] * 1.17 - sign * z * 0.121,
                                next[1] - 0.144,
                                next[2] * 1.17 + sign * x * 0.121,
                            ],
                            a,
                            0.141,
                            shade(c, 0.87 + 0.207 * (n % 2) as f32),
                        );
                        last = next
                    }
                }
            } else if tall {
                m.rod([0., h, 0.], [0.038, 0.929, -0.012], 19., WOOD);
                for n in 0..17 {
                    let a = n as f32 * 2.4;
                    let h = 0.417 + 0.033 * n as f32;
                    let r = 0.334 - (h - 0.611).abs() * 0.363;
                    let pos = [a.cos() * r, h, a.sin() * r];
                    m.rod([0.021, h - 0.089, 0.], pos, 8., GREEN);
                    m.ball(
                        pos,
                        [0.339, 0.116, 0.273],
                        shade(c, 0.812 + 0.133 * (n % 3) as f32),
                    )
                }
            } else {
                for j in 0..15 {
                    let a = j as f32 * 2.39;
                    let y = 0.391 + 0.081 * (j % 5) as f32;
                    let end = 0.95 - y;
                    leaf(
                        m,
                        [0.12 * a.cos(), h, 0.12 * a.sin()],
                        [end * a.cos(), h + y, end * a.sin()],
                        a,
                        0.101,
                        shade(c, 0.81 + 0.104 * (j % 4) as f32),
                    )
                }
            }
        }
        "aquarium" => {
            m.rect([0., 0.064, 0.], [1., 0.128, 1.], c);
            m.rect([0., 0.953, 0.], [1., 0.094, 1.], c);
            m.rect([0., 0.52, -0.433], [0.979, 0.84, 0.082], BLUE);
            for x in SIDES {
                for z in SIDES {
                    m.rect([x * 0.48, 0.521, z * 0.452], [0.026, 0.816, 0.06], c)
                }
            }
            for n in 0..9 {
                let x = along(n, 9);
                m.ball(
                    [x, 0.149, (n as f32).sin() * 0.182],
                    [0.115, 0.207, 0.29],
                    if n % 2 == 0 { WOOD } else { GREEN },
                );
                if n % 3 == 1 {
                    m.ball(
                        [x, 0.48 + (x * 18.).cos() * 0.203, 0.172],
                        [0.125, 0.131, 0.149],
                        CLAY,
                    )
                }
            }
        }
        _ => return false,
    }
    true
}
