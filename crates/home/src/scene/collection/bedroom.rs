use super::*;
fn bed(m: &mut Piece, base: f32, h: f32, pair: bool, c: Paint) {
    m.soft([0., base - h * 0.29, 0.], [0.998, h * 0.58, 0.99], c);
    m.soft([0., base + h * 0.465, 0.], [0.931, h * 0.931, 0.903], WHITE);
    m.soft(
        [0., base + h * 1.011, 0.108],
        [0.932, h * 0.251, 0.691],
        LINEN,
    );
    m.soft(
        [0., base + h * 1.136, 0.323],
        [0.942, h * 0.124, 0.184],
        BLUE,
    );
    let count = if pair { 2 } else { 1 };
    for j in 0..count {
        m.soft(
            [along(j, count) * 0.859, base + h * 1.238, -0.31],
            [0.803 / count as f32, h * 0.583, 0.191],
            WHITE,
        )
    }
}
pub(super) fn draw(m: &mut Piece, k: &str) -> bool {
    let c = m.c;
    match k {
        "king-bed" | "platform-bed" | "canopy" | "bunk" | "loft-bed" | "daybed" => {
            let tall = k == "canopy";
            let loft = k == "loft-bed";
            let double = k == "bunk";
            let platform = k == "platform-bed";
            let day = k == "daybed";
            let high = tall || loft || double;
            let base = if high {
                0.155
            } else if platform {
                0.421
            } else {
                0.282
            };
            let mattress = if high {
                0.101
            } else if platform {
                0.389
            } else {
                0.225
            };
            let upper = if tall { 0.88 } else { 0.807 };
            if high {
                for x in SIDES {
                    for z in SIDES {
                        m.rect([x * 0.468, 0.5, z * 0.48], [0.061, 1., 0.04], c)
                    }
                    if tall {
                        m.rect([x * 0.468, 0.977, 0.], [0.05, 0.046, 0.948], c);
                        m.rect([0., 0.977, x * 0.481], [0.922, 0.046, 0.033], c);
                    } else {
                        for h in [0.872, 0.964] {
                            m.rect([0., h, x * 0.48], [0.94, 0.04, 0.021], c);
                        }
                    }
                }
                if !tall {
                    let mat = 0.087;
                    bed(m, upper - 0.106, mat, false, c);
                    for h in [0.856, 0.953] {
                        m.rect([-0.47, h, 0.], [0.034, 0.036, 0.951], c);
                        m.rect([0.47, h, -0.117], [0.034, 0.036, 0.718], c)
                    }
                    for z in [0.242, 0.455] {
                        m.rod([0.52, 0., z], [0.473, 0.98, z], 22., c);
                    }
                    for n in 1..=6 {
                        let y = n as f32 * 0.132;
                        m.rod(
                            [0.52 - 0.047 * y, y, 0.247],
                            [0.52 - 0.047 * y, y, 0.456],
                            18.,
                            c,
                        )
                    }
                }
            } else if platform {
                m.rect([0., 0.163, 0.], [0.817, 0.326, 0.816], shade(c, 0.76))
            } else {
                m.legs(0.437, 0.424, 0.234, 29., 0.015, WOOD);
            }
            if loft {
                m.rect([-0.014, 0.406, -0.304], [0.91, 0.033, 0.357], c);
                m.rect([0., 0.269, -0.456], [0.896, 0.238, 0.023], shade(c, 0.849));
                m.shelf_books([-0.179, 0.424, -0.406], [0.491, 0.145, 0.096]);
                m.rect([-0.457, 0.362, 0.12], [0.033, 0.648, 0.63], c);
            } else {
                bed(m, base, mattress, !double && !day, c);
                if k == "king-bed" {
                    m.soft([0., 0.61, -0.459], [1., 0.78, 0.084], shade(c, 0.82));
                    for n in 0..8 {
                        m.soft(
                            [along(n, 8) * 0.974, 0.67, -0.423],
                            [0.117, 0.653, 0.062],
                            c,
                        )
                    }
                }
                if day {
                    m.soft([0., 0.614, -0.439], [1., 0.75, 0.114], c);
                    for x in SIDES {
                        m.soft([x * 0.472, 0.503, 0.], [0.057, 0.592, 0.919], c);
                        m.tilt(
                            [x * 0.284, 0.732, -0.21],
                            [0.294, 0.405, 0.198],
                            [-12., x * 4.],
                            BLUE,
                        )
                    }
                }
                if tall {
                    m.rect([0., 0.277, -0.462], [0.945, 0.365, 0.033], c);
                }
            }
        }
        "bed-bench" => {
            m.legs(0.422, 0.367, 0.563, 23., 0.035, WOOD);
            m.rect([0., 0.569, 0.], [0.967, 0.149, 0.877], WOOD);
            m.soft([0., 0.769, 0.], [0.978, 0.332, 0.959], c);
            for x in [-0.455, 0.455] {
                m.soft([x, 0.882, 0.], [0.093, 0.25, 1.], shade(c, 1.117))
            }
        }
        "cot" => {
            for x in SIDES {
                m.rect([0., 0.494, x * 0.48], [1., 0.988, 0.041], c);
                for y in [0.315, 0.956] {
                    m.rect([x * 0.467, y, 0.], [0.059, 0.063, 0.952], c)
                }
                for j in 0..15 {
                    let z = along(j, 15) * 0.945;
                    m.rod([0.468 * x, 0.315, z], [0.468 * x, 0.937, z], 11., c);
                }
            }
            m.soft([0., 0.375, 0.], [0.909, 0.162, 0.917], WHITE);
            m.soft([0., 0.462, 0.103], [0.84, 0.054, 0.562], BLUE);
        }
        "dressing" => {
            m.legs(0.428, 0.397, 0.419, 19., 0.01, WOOD);
            m.rect([0., 0.426, 0.], [0.97, 0.108, 0.97], c);
            for a in SIDES {
                m.rect(
                    [a * 0.243, 0.426, 0.47],
                    [0.477, 0.1, 0.049],
                    shade(c, 1.08),
                );
                m.disc([a * 0.236, 0.424, 0.497], [0.026, 0.018, 0.052], BRASS)
            }
            m.rect([0., 0.487, 0.], [1., 0.033, 1.], c);
            m.rod([0., 0.49, -0.349], [0., 0.781, -0.349], 19., BRASS);
            m.disc([0., 0.771, -0.332], [0.685, 0.451, 0.099], BRASS);
            m.disc([0., 0.771, -0.299], [0.65, 0.43, 0.048], GLASS)
        }
        "valet" => {
            for x in SIDES {
                m.rect([x * 0.327, 0.029, 0.], [0.138, 0.058, 1.], c);
                m.rod(
                    [x * 0.327, 0.049, -0.224],
                    [x * 0.327, 0.664, -0.224],
                    14.,
                    c,
                );
            }
            m.rect([0., 0.684, -0.187], [0.886, 0.059, 0.522], c);
            m.rod([0., 0.677, -0.283], [0., 0.984, -0.283], 16., c);
            m.line(
                &[
                    [-0.482, 0.892, -0.283],
                    [0., 0.975, -0.283],
                    [0.482, 0.892, -0.283],
                ],
                18.,
                c,
            );
            m.line(
                &[
                    [-0.337, 0.664, -0.224],
                    [-0.387, 0.759, 0.359],
                    [0.387, 0.759, 0.359],
                    [0.337, 0.664, -0.224],
                ],
                10.,
                BRASS,
            )
        }
        _ => return false,
    }
    true
}
