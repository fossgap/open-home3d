//! Permanent building fittings used by both the catalogue and traced plans.
use super::*;

pub(super) fn draw(m: &mut Piece, k: &str) -> bool {
    let c = m.c;
    match k {
        "guardrail" => {
            // Keep a plausible pitch when the section is stretched along a facade.
            let count = (m.size.x / 0.11).ceil().clamp(2., 400.) as usize;
            let post = (0.026 / m.size.x).min(0.1);
            for j in 0..=count {
                let x = (j as f32 / count as f32 - 0.5) * (1. - post);
                let wide = j % 10 == 0 || j == count;
                m.rect(
                    [x, 0.5, 0.],
                    [
                        if wide { post } else { post * 0.44 },
                        if wide { 1. } else { 0.87 },
                        if wide { 0.75 } else { 0.28 },
                    ],
                    shade(c, 0.84),
                );
            }
            m.rect([0., 0.07, 0.], [1., 0.033, 0.66], c);
            m.soft([0., 0.978, 0.], [1., 0.044, 1.], c);
        }
        "privacy-screen" => {
            for side in SIDES {
                m.rect([side * 0.489, 0.5, 0.], [0.022, 1., 1.], DARK);
                m.rect([0., 0.5 + side * 0.48, 0.], [0.96, 0.02, 0.92], DARK);
            }
            let panes = (m.size.x / 1.2).ceil().clamp(1., 24.) as usize;
            for j in 0..panes {
                let w = 0.96 / panes as f32;
                let x = 0.96 * along(j, panes);
                m.rect([x, 0.5, 0.], [w, 0.94, 0.24], c);
                if j > 0 {
                    m.rect([x - w * 0.5, 0.5, 0.], [0.013, 0.952, 0.9], DARK);
                }
            }
        }
        "curb" => {
            m.rect([0., 0.45, 0.], [0.998, 0.9, 0.95], c);
            m.rect([0., 0.95, 0.], [1., 0.1, 1.], shade(c, 0.94));
        }
        "drop-beam" => {
            // A small chamfer along the two exposed bottom edges catches
            // the light. Leave the top and both ends flush with the shell.
            let [length, h, depth] = m.size.to_array();
            let z = depth * 0.5;
            let e = 0.004_f32.min(z * 0.25).min(h * 0.25);
            let section = |x| {
                [(0., e - z), (0., z - e), (e, z), (h, z), (h, -z), (e, -z)]
                    .map(|(y, z)| vec3(x, y, z))
            };
            let (a, b) = (section(-length * 0.5), section(length * 0.5));
            for i in 0..6 {
                let j = (i + 1) % 6;
                m.b.quad([a[i], b[i], b[j], a[j]], c);
            }
            for [i, j, k, n] in [[0, 1, 2, 5], [5, 2, 3, 4]] {
                m.b.quad([a[i], a[j], a[k], a[n]], c);
                m.b.quad([b[n], b[k], b[j], b[i]], c);
            }
        }
        "soffit" => {
            m.rect([0., 0.55, 0.], [1., 0.9, 1.], c);
            m.rect([0., 0.05, 0.], [0.985, 0.1, 0.98], shade(c, 0.96));
        }
        "chase" => {
            m.rect([0., 0.5, -0.01], [1., 1., 0.98], c);
            m.rect([0., 0.21, 0.48], [0.79, 0.142, 0.024], shade(c, 0.73));
            m.rect([0., 0.21, 0.489], [0.765, 0.137, 0.022], c);
        }
        "downpipe" => {
            m.drum([0., 0.5, 0.], [0.87, 1., 0.87], 1., c);
            for y in [0.075, 0.84] {
                m.drum([0., y, 0.], [1., 0.026, 1.], 1., shade(c, 0.77));
                m.rect([0., y, -0.4], [0.28, 0.017, 0.38], STEEL);
            }
        }
        "drain" => {
            m.rect([0., 0.39, 0.], [1., 0.78, 1.], DARK);
            for side in SIDES {
                m.rect([0., 0.89, side * 0.45], [1., 0.22, 0.1], c);
            }
            let n = (m.size.x / 0.042).ceil().clamp(4., 240.) as usize;
            for j in 0..n {
                m.rect([along(j, n), 0.89, 0.], [0.68 / n as f32, 0.22, 0.8], c);
            }
        }
        "tap" => {
            m.disc([0., 0.5, -0.46], [0.99, 0.63, 0.08], c);
            m.disc([0., 0.5, 0.], [0.31, 0.2, 0.84], c);
            m.drum([0., 0.3, 0.36], [0.37, 0.48, 0.2], 1., c);
            m.drum([0., 0.08, 0.36], [0.48, 0.13, 0.28], 1., BRASS);
            m.drum([0., 0.74, 0.08], [0.25, 0.4, 0.16], 1., STEEL);
            m.soft([0., 0.94, 0.08], [1., 0.12, 0.17], BLUE);
        }
        "dcl" => {
            m.drum([0., 0.73, 0.], [1., 0.54, 1.], 1., c);
            m.drum([0., 0.4, 0.], [0.49, 0.31, 0.49], 1., shade(c, 0.86));
            m.rect([0., 0.14, 0.], [0.32, 0.28, 0.23], c);
            for x in [-0.08, 0.08] {
                m.rect([x, 0., 0.], [0.042, 0.03, 0.093], DARK);
            }
        }
        "data-outlet" => {
            m.soft([0., 0.5, -0.15], [1., 1., 0.7], c);
            m.rect([0., 0.5, 0.29], [0.61, 0.61, 0.18], shade(c, 0.89));
            m.rect([0., 0.5, 0.42], [0.27, 0.23, 0.13], DARK);
            m.rect([0., 0.37, 0.42], [0.12, 0.08, 0.14], DARK);
            for j in 0..8 {
                m.rect(
                    [along(j, 8) * 0.22, 0.58, 0.49],
                    [0.012, 0.052, 0.02],
                    BRASS,
                );
            }
        }
        "wall-light-point" => {
            m.disc([0., 0.5, -0.19], [1., 1., 0.62], c);
            m.disc([0., 0.5, 0.24], [0.59, 0.59, 0.25], shade(c, 0.88));
            m.rect([0., 0.5, 0.43], [0.37, 0.24, 0.14], c);
            for x in [-0.09, 0.09] {
                m.rect([x, 0.5, 0.495], [0.039, 0.1, 0.015], DARK);
            }
        }
        "hob-outlet" => {
            // A covered cable gland with clamping strip and twin screws.
            m.soft([0., 0.5, -0.225], [1., 1., 0.55], c);
            m.soft([0., 0.5, 0.195], [0.75, 0.72, 0.29], shade(c, 0.92));
            m.rect([0., 0.34, 0.414], [0.56, 0.2, 0.172], c);
            m.disc([0., 0.28, 0.452], [0.17, 0.16, 0.1], DARK);
            for x in [-0.2, 0.2] {
                m.disc([x, 0.375, 0.492], [0.043, 0.043, 0.021], STEEL);
            }
        }
        "shutter-feed" => {
            // Flush shutter connection plate with a lower cord exit.
            m.soft([0., 0.5, -0.17], [1., 1., 0.66], c);
            m.soft([0., 0.5, 0.296], [0.62, 0.62, 0.28], shade(c, 0.9));
            m.soft([0., 0.35, 0.453], [0.35, 0.18, 0.094], c);
            m.rect([0., 0.287, 0.489], [0.168, 0.052, 0.026], DARK);
        }
        "cable-outlet" => {
            m.soft([0., 0.5, -0.21], [1., 1., 0.58], c);
            m.disc([0., 0.5, 0.231], [0.6, 0.6, 0.31], shade(c, 0.91));
            m.disc([0., 0.5, 0.446], [0.23, 0.23, 0.114], DARK);
        }
        "panel-cabinet" => {
            m.rect([0., 0.5, -0.045], [1., 1., 0.91], c);
            m.rect([0., 0.5, 0.418], [0.92, 0.96, 0.026], shade(c, 0.64));
            for (y, h) in [(0.245, 0.444), (0.722, 0.509)] {
                m.rect([0., y, 0.45], [0.9, h, 0.04], c);
                m.soft([0.38, y, 0.485], [0.027, 0.036, 0.03], DARK);
            }
            for j in 0..5 {
                m.rect(
                    [0., 0.89 + j as f32 * 0.009, 0.473],
                    [0.72, 0.003, 0.01],
                    shade(c, 0.52),
                );
            }
        }
        _ => return false,
    }
    true
}
