use crate::{
    scene::{CameraPose, Shot},
    *,
};

/// Two connected storeys. The door faces a straight flight so the route from
/// the entrance to the landing also works with a single forward input.
impl Project {
    pub fn duplex() -> Self {
        let mut p = Self::blank();
        p.name = "Willow house".into();
        p.sun.horizon.turn = -90;
        p.add_level("Upstairs", 2800., None).unwrap();
        for level in 0..2 {
            let corners = [pt(0., 0.), pt(7300., 0.), pt(7300., 6500.), pt(0., 6500.)];
            for (i, &v) in corners.iter().enumerate() {
                p.add_wall(level, v, corners[(i + 1) % 4]);
            }
        }
        for (a, b) in [
            (pt(2750., 0.), pt(2750., 6500.)),
            (pt(4600., 0.), pt(4600., 2350.)),
            (pt(4600., 2350.), pt(7300., 2350.)),
        ] {
            p.add_wall(1, a, b);
        }
        use OpeningKind::{Door, Window};
        for (floor, wall, offset, kind, width, flip) in [
            (0, 0, 1680, Window, 2160, false),
            (0, 0, 5510, Window, 1480, false),
            (0, 1, 3960, Window, 2320, false),
            (0, 2, 3650, Door, 980, false),
            (0, 2, 1490, Window, 1730, false),
            (0, 3, 3780, Window, 2020, false),
            (1, 0, 1340, Window, 1470, false),
            (1, 0, 3660, Window, 1120, false),
            (1, 1, 1230, Window, 810, false),
            (1, 1, 4360, Window, 1730, false),
            (1, 2, 1600, Window, 1950, false),
            (1, 3, 3030, Window, 1650, false),
            (1, 4, 788, Door, 880, false),
            (1, 6, 736, Door, 860, true),
        ] {
            let mut opening = Opening::new(p.id(), kind, offset as f64);
            opening.width = width as f64;
            opening.flip = flip;
            p.levels[floor].walls[wall].openings.push(opening);
        }
        p.detect_rooms(0).expect("living area");
        p.detect_rooms(1).expect("studio and bedrooms");
        p.levels[0].rooms[0].name = "Living & dining".into();
        for room in &mut p.levels[1].rooms {
            let center = room.center();
            if center.x < 2750. {
                room.name = "Bedroom".into();
                room.surface.color = [199, 169, 138];
            } else if center.y < 2350. {
                room.name = "Bathroom".into();
                room.surface = Surface::new([173, 199, 196], Finish::Tile);
            } else {
                room.name = "Studio".into();
            }
        }
        for (level, key, x, y, angle, elevation) in [
            (0, "stairs", 3650, 3250, 0, 0),
            (0, "sofa", 624, 2900, -90, 17),
            (0, "coffee", 1780, 2890, 90, 16),
            (0, "rug", 1530, 2870, 90, 0),
            (0, "lamp", 420, 1310, 0, 0),
            (0, "plant", 2690, 450, 0, 0),
            (0, "chair", 1930, 1285, 32, 16),
            (0, "bookcase", 317, 5270, -90, 0),
            (0, "bench", 1820, 6130, 180, 0),
            (0, "art", 1820, 6390, 180, 1250),
            (0, "counter", 4610, 408, 0, 0),
            (0, "sink", 5510, 408, 0, 0),
            (0, "stove", 6260, 408, 0, 0),
            (0, "fridge", 6845, 1140, 90, 0),
            (0, "island", 5540, 2140, 0, 0),
            (0, "round", 5720, 4310, 0, 0),
            (0, "pot", 5720, 4310, 0, 750),
            (0, "dining", 5720, 3500, 0, 0),
            (0, "dining", 5720, 5120, 180, 0),
            (0, "dining", 6520, 4310, 90, 0),
            (0, "dining", 4920, 4310, -90, 0),
            (0, "plant", 6760, 5990, 0, 0),
            (1, "bed", 1390, 5290, 180, 0),
            (1, "nightstand", 321, 6090, 180, 0),
            (1, "light", 321, 6090, 0, 490),
            (1, "wardrobe", 2290, 2600, 90, 0),
            (1, "art", 105, 1850, -90, 1160),
            (1, "plant", 575, 505, 0, 0),
            (1, "shower", 5180, 566, 0, 0),
            (1, "toilet", 6070, 452, 0, 0),
            (1, "basin", 6830, 1960, 180, 0),
            (1, "mirror", 6830, 2230, 180, 1130),
            (1, "desk", 5830, 6050, 180, 0),
            (1, "office", 5830, 5330, 180, 0),
            (1, "screen", 5880, 6110, 180, 760),
            (1, "bookcase", 6410, 2630, 0, 0),
            (1, "chair", 6550, 3610, 55, 0),
            (1, "lamp", 6840, 4360, 0, 0),
            (1, "plant", 4680, 5950, 0, 0),
        ] {
            let mut item = make(key, p.id(), pt(x as f64, y as f64)).unwrap();
            item.angle = angle as f64;
            item.elevation = elevation as f64;
            p.levels[level].items.push(item);
        }
        for (floor, x, z, yaw) in [
            (0, 2730, 5100, -0.52),
            (0, 4560, 5700, 0.33),
            (1, 4490, 2890, 2.60),
            (1, 1090, 1200, 3.04),
        ] {
            let pose =
                CameraPose::walk(pt(x as f64, z as f64), yaw, -0.21, false, &p.levels[floor]);
            p.levels[floor].shots.push(Shot {
                pose,
                cutaway: false,
            });
        }
        p.floor_cost = 35.;
        p.paint_cost = 5.;
        p
    }
}
