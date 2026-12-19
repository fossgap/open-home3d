use crate::{
    scene::{CameraPose, Shot},
    *,
};

/// Rowan links a right-angle flight, a return stair, a balcony with an
/// open back and a hipped roof. The front door faces the first flight.
impl Project {
    pub fn townhouse() -> Self {
        use OpeningKind::{Door, Window};
        let mut p = Self::blank();
        p.name = "Rowan townhouse".into();
        p.add_level("Studio", 2800., None).unwrap();
        p.add_level("Top floor", 5600., None).unwrap();
        for level in 0..3 {
            let points = [Point::ZERO, pt(9000., 0.), pt(9000., 7000.), pt(0., 7000.)];
            for (a, b) in edges(&points) {
                p.add_wall(level, a, b);
            }
        }
        // The bedroom and shower room share the top landing.
        p.add_wall(2, pt(4300., 0.), pt(4300., 7000.));
        p.add_wall(2, pt(0., 1850.), pt(4300., 1850.));
        for floor in 0..3 {
            for (wall, offset, kind, width) in [
                (0, 1600, Window, 1930),
                (0, 6350, Window, 2430),
                (1, 3300, Window, 2040),
                (
                    2,
                    if floor == 1 {
                        2650
                    } else if floor == 0 {
                        4500
                    } else {
                        1930
                    },
                    if floor == 2 { Window } else { Door },
                    1460,
                ),
                (2, 7200, Window, 1640),
                (3, 3500, Window, 1490),
            ] {
                opening(&mut p, floor, wall, offset, kind, width);
            }
        }
        opening(&mut p, 0, 2, 1720, Window, 1650);
        opening(&mut p, 2, 4, 4750, Door, 940);
        opening(&mut p, 2, 5, 3160, Door, 900);
        for n in 0..3 {
            p.detect_rooms(n).unwrap();
            for r in &mut p.levels[n].rooms {
                r.name = match n {
                    0 => "Kitchen & lounge",
                    1 => "Studio",
                    _ if r.center().x > 4300. => "Bedroom",
                    _ if r.center().y < 1850. => {
                        r.surface = Surface::new([173, 199, 196], Finish::Tile);
                        "Bathroom"
                    }
                    _ => "Landing",
                }
                .into();
            }
        }
        for (index, layout, x, z, w) in [
            (0, StairLayout::QuarterRight, 5550, 3900, 3000),
            (1, StairLayout::ReturnLeft, 2000, 3700, 1800),
        ] {
            let mut stair = make("stairs", p.id(), pt(x as f64, z as f64)).unwrap();
            stair.name = if index == 0 {
                "Hall stairs"
            } else {
                "Studio stairs"
            }
            .into();
            stair.width = w as f64;
            stair.depth = 3000.;
            stair.construction = Some(Box::new(Construction::Stairs(StairOptions {
                layout,
                risers: 16,
                flight_width: 900.,
                open_risers: index == 0,
                railing: if index == 0 {
                    Railing::Spindles
                } else {
                    Railing::Horizontal
                },
            })));
            p.levels[index].items.push(stair);
        }
        let mut roof = make("roof", p.id(), pt(4500., 3500.)).unwrap();
        roof.name = "Hipped roof".into();
        roof.width = 9700.;
        roof.depth = 7700.;
        roof.height = 1920.;
        roof.surface.color = [94, 104, 111];
        roof.construction = Some(Box::new(Construction::Roof(RoofOptions {
            shape: RoofShape::Hip,
            ..Default::default()
        })));
        p.levels[2].items.push(roof);
        let mut balcony = make("balcony", p.id(), pt(6350., 7810.)).unwrap();
        balcony.width = 4150.;
        balcony.depth = 1500.;
        balcony.construction = Some(Box::new(Construction::Balcony(BalconyOptions {
            railing: Railing::Horizontal,
            ..Default::default()
        })));
        p.levels[1].items.push(balcony);
        for (level, key, x, z, angle, y) in [
            (0, "sofa", 635, 4090, -90, 17),
            (0, "rug", 1500, 4100, 90, 0),
            (0, "coffee", 1860, 4100, 90, 17),
            (0, "plant", 500, 6250, 0, 0),
            (0, "lamp", 530, 2450, 0, 0),
            (0, "chair", 2280, 5550, -132, 0),
            (0, "fridge", 520, 460, 0, 0),
            (0, "counter", 1350, 410, 0, 0),
            (0, "sink", 2250, 410, 0, 0),
            (0, "stove", 3000, 410, 0, 0),
            (0, "counter", 3750, 410, 0, 0),
            (0, "island", 2750, 1670, 0, 0),
            (0, "table", 7580, 5200, 90, 0),
            (0, "dining", 6850, 4850, 90, 0),
            (0, "dining", 6850, 5600, 90, 0),
            (0, "dining", 8300, 4850, -90, 0),
            (0, "dining", 8300, 5600, -90, 0),
            (0, "plant", 8330, 660, 0, 0),
            (1, "bookcase", 314, 2710, -90, 0),
            (1, "bookcase", 314, 3960, -90, 0),
            (1, "plant", 730, 6010, 0, 0),
            (1, "desk", 6450, 470, 0, 0),
            (1, "screen", 6460, 385, 0, 760),
            (1, "office", 6450, 1180, 0, 0),
            (1, "desk", 4180, 470, 0, 0),
            (1, "office", 4180, 1190, 0, 0),
            (1, "lamp", 5430, 570, 0, 0),
            (1, "sofa", 8370, 5090, 90, 0),
            (1, "coffee", 7200, 4630, 90, 0),
            (1, "plant", 4780, 6490, 0, 0),
            (2, "shower", 575, 580, 0, 0),
            (2, "basin", 1850, 350, 0, 0),
            (2, "toilet", 3810, 505, 0, 0),
            (2, "bed", 6610, 1330, 0, 0),
            (2, "nightstand", 5380, 412, 0, 0),
            (2, "nightstand", 7850, 412, 0, 0),
            (2, "wardrobe", 8540, 4900, 90, 0),
            (2, "bench", 6600, 2700, 0, 0),
            (2, "plant", 5000, 6210, 0, 0),
            (2, "chair", 3370, 5980, 136, 0),
            (2, "lamp", 2350, 6490, 0, 0),
        ] {
            let mut i = make(key, p.id(), pt(x as f64, z as f64)).unwrap();
            i.angle = angle as f64;
            i.elevation = y as f64;
            p.levels[level].items.push(i);
        }
        for (n, x, z, yaw) in [
            (0, 3300, 6220, -0.22),
            (0, 1170, 1150, 1.9),
            (1, 3390, 6310, -0.28),
            (1, 6330, 7620, -0.31),
            (2, 3600, 5210, -0.49),
            (2, 5480, 5020, 0.31),
        ] {
            let pose = CameraPose::walk(pt(x as f64, z as f64), yaw, -0.16, false, &p.levels[n]);
            p.levels[n].shots.push(Shot {
                pose,
                cutaway: false,
            });
        }
        p.floor_cost = 35.;
        p.paint_cost = 5.;
        p
    }
}
fn opening(p: &mut Project, level: usize, wall: usize, offset: i32, kind: OpeningKind, width: i32) {
    let mut op = Opening::new(p.id(), kind, offset as f64);
    op.width = width as f64;
    p.levels[level].walls[wall].openings.push(op);
}
