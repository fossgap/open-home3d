use crate::{
    Finish, Id, Item, Opening, OpeningKind, Paint, Point, Project, Surface, THICKNESS, pt,
};
use Finish::*;
mod duplex;
mod townhouse;
#[derive(Debug, Clone, Copy)]
pub struct Product {
    pub key: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub size: [u32; 3],
    pub color: Paint,
    pub finish: Finish,
    pub cost: u32,
}
macro_rules! stock {($(($key:literal,$name:literal,$cat:literal,$size:expr,$color:expr,$mat:ident,$cost:expr)),* $(,)?)=>{
    pub const CATALOG:&[Product]=&[$(Product{key:$key,name:$name,category:$cat,size:$size,color:$color,finish:$mat,cost:$cost}),*];
}}
stock![
    (
        "sofa",
        "Lounge sofa",
        "Living",
        [2200, 910, 820],
        [105, 144, 135],
        Linen,
        920
    ),
    (
        "chair",
        "Armchair",
        "Living",
        [820, 850, 870],
        [203, 137, 87],
        Linen,
        320
    ),
    (
        "coffee",
        "Coffee table",
        "Living",
        [1100, 570, 410],
        [164, 114, 74],
        Oak,
        180
    ),
    (
        "plant",
        "Potted palm",
        "Decor",
        [620, 620, 1480],
        [70, 126, 77],
        Matte,
        64
    ),
    (
        "rug",
        "Woven rug",
        "Decor",
        [2600, 1850, 15],
        [202, 163, 124],
        Linen,
        150
    ),
    (
        "lamp",
        "Floor lamp",
        "Lighting",
        [420, 420, 1630],
        [249, 228, 182],
        Linen,
        120
    ),
    (
        "bookcase",
        "Bookcase",
        "Storage",
        [1200, 330, 2050],
        [167, 117, 77],
        Oak,
        310
    ),
    (
        "console",
        "Media unit",
        "Living",
        [1750, 420, 540],
        [160, 113, 74],
        Oak,
        325
    ),
    (
        "tv",
        "Television",
        "Living",
        [1340, 220, 840],
        [38, 47, 51],
        Gloss,
        590
    ),
    (
        "stool",
        "Stool",
        "Living",
        [420, 420, 460],
        [193, 157, 110],
        Oak,
        62
    ),
    (
        "bench",
        "Bench",
        "Living",
        [1250, 440, 440],
        [187, 148, 101],
        Oak,
        135
    ),
    (
        "bed",
        "Double bed",
        "Bedroom",
        [1650, 2100, 1020],
        [132, 159, 181],
        Linen,
        830
    ),
    (
        "single",
        "Single bed",
        "Bedroom",
        [960, 2050, 920],
        [182, 132, 107],
        Linen,
        490
    ),
    (
        "nightstand",
        "Bedside table",
        "Bedroom",
        [460, 420, 490],
        [193, 148, 99],
        Oak,
        95
    ),
    (
        "wardrobe",
        "Wardrobe",
        "Storage",
        [1800, 620, 2300],
        [225, 219, 203],
        Matte,
        620
    ),
    (
        "dresser",
        "Chest of drawers",
        "Storage",
        [1100, 510, 960],
        [177, 132, 94],
        Oak,
        260
    ),
    (
        "desk",
        "Writing desk",
        "Office",
        [1400, 680, 760],
        [194, 151, 108],
        Oak,
        260
    ),
    (
        "office",
        "Desk chair",
        "Office",
        [610, 610, 980],
        [48, 79, 98],
        Linen,
        180
    ),
    (
        "screen",
        "Monitor",
        "Office",
        [590, 200, 430],
        [43, 51, 60],
        Metal,
        220
    ),
    (
        "table",
        "Dining table",
        "Dining",
        [1600, 880, 755],
        [189, 141, 96],
        Oak,
        440
    ),
    (
        "dining",
        "Dining chair",
        "Dining",
        [460, 490, 850],
        [105, 124, 96],
        Matte,
        84
    ),
    (
        "round",
        "Round table",
        "Dining",
        [1080, 1080, 750],
        [196, 158, 109],
        Oak,
        350
    ),
    (
        "counter",
        "Kitchen cabinet",
        "Kitchen",
        [900, 620, 915],
        [101, 126, 120],
        Matte,
        310
    ),
    (
        "island",
        "Kitchen island",
        "Kitchen",
        [1700, 920, 920],
        [109, 137, 125],
        Matte,
        690
    ),
    (
        "sink",
        "Kitchen sink",
        "Kitchen",
        [900, 620, 925],
        [113, 143, 134],
        Matte,
        350
    ),
    (
        "stove",
        "Oven & hob",
        "Kitchen",
        [600, 610, 915],
        [55, 69, 76],
        Metal,
        480
    ),
    (
        "fridge",
        "Refrigerator",
        "Kitchen",
        [750, 700, 1950],
        [171, 184, 185],
        Metal,
        680
    ),
    (
        "washer",
        "Washing machine",
        "Kitchen",
        [600, 610, 850],
        [226, 228, 224],
        Gloss,
        430
    ),
    (
        "bath",
        "Bathtub",
        "Bathroom",
        [1700, 750, 610],
        [238, 242, 242],
        Gloss,
        590
    ),
    (
        "shower",
        "Shower tray",
        "Bathroom",
        [900, 900, 100],
        [228, 231, 231],
        Gloss,
        310
    ),
    (
        "toilet",
        "Toilet",
        "Bathroom",
        [410, 670, 780],
        [238, 240, 236],
        Gloss,
        230
    ),
    (
        "basin",
        "Vanity basin",
        "Bathroom",
        [780, 510, 920],
        [202, 174, 145],
        Oak,
        340
    ),
    (
        "pot",
        "Planter",
        "Decor",
        [370, 370, 610],
        [95, 137, 77],
        Matte,
        45
    ),
    (
        "art",
        "Framed print",
        "Decor",
        [980, 55, 760],
        [190, 110, 76],
        Matte,
        90
    ),
    (
        "mirror",
        "Mirror",
        "Decor",
        [700, 55, 1000],
        [155, 187, 203],
        Gloss,
        95
    ),
    (
        "light",
        "Table lamp",
        "Lighting",
        [310, 310, 500],
        [240, 218, 156],
        Linen,
        65
    ),
    (
        "outlet",
        "Outlet",
        "Electrical",
        [125, 32, 85],
        [247, 246, 238],
        Matte,
        15
    ),
    (
        "switch",
        "Light switch",
        "Electrical",
        [85, 32, 85],
        [245, 245, 242],
        Matte,
        12
    ),
    (
        "stairs",
        "Straight stairs",
        "Structure",
        [1000, 3500, 2800],
        [175, 135, 94],
        Oak,
        1600
    ),
    (
        "roof",
        "Gable roof",
        "Structure",
        [5000, 4200, 1600],
        [156, 82, 61],
        Tile,
        1400
    ),
    (
        "balcony",
        "Balcony",
        "Structure",
        [2800, 1300, 1060],
        [160, 160, 154],
        Stone,
        1400
    ),
    (
        "block",
        "Custom block",
        "Structure",
        [800, 550, 850],
        [165, 158, 145],
        Matte,
        0
    ),
];
pub const PALETTE: &[(&str, Paint)] = &[
    ("Chalk", [242, 239, 229]),
    ("Sand", [214, 189, 151]),
    ("Oak", [176, 127, 81]),
    ("Walnut", [105, 66, 47]),
    ("Clay", [190, 100, 72]),
    ("Marigold", [225, 164, 68]),
    ("Rose", [192, 139, 145]),
    ("Sage", [146, 163, 129]),
    ("Teal", [64, 123, 118]),
    ("Forest", [53, 89, 72]),
    ("Sky", [145, 180, 201]),
    ("Blue", [64, 102, 155]),
    ("Navy", [39, 60, 87]),
    ("Grey", [147, 151, 149]),
    ("Slate", [78, 87, 92]),
    ("Black", [40, 43, 47]),
];
pub fn make(key: &str, id: Id, pos: Point) -> Option<Item> {
    CATALOG.iter().find(|p| p.key == key).map(|p| {
        let [width, depth, height] = p.size.map(f64::from);
        let elevation = match key {
            "art" | "mirror" => 1200.,
            "outlet" => 300.,
            "switch" => 1100.,
            "roof" => 2650.,
            _ => 0.,
        };
        Item {
            id,
            preset: None,
            photo_mask: None,
            lamp: None,
            kind: key.into(),
            name: p.name.into(),
            pos,
            width,
            depth,
            height,
            elevation,
            angle: 0.,
            surface: Surface::new(p.color, p.finish),
            price: p.cost as f64,
            locked: false,
            group: None,
            model: None,
            model_style: None,
            sections: 3,
            construction: None,
        }
    })
}
impl Project {
    /// Clear inside dimensions of 4 × 3 m and 3 × 3 m, excluding the threshold.
    pub fn prototype() -> Self {
        let mut p = Self::blank();
        p.name = "Adjoining rooms".into();
        let x = 4000. + THICKNESS;
        let end = x + 3000. + THICKNESS;
        let y = 3000. + THICKNESS;
        for (a, b) in [
            ((0., 0.), (x, 0.)),
            ((x, 0.), (end, 0.)),
            ((end, 0.), (end, y)),
            ((end, y), (x, y)),
            ((x, y), (0., y)),
            ((0., y), (0., 0.)),
            ((x, 0.), (x, y)),
        ] {
            p.add_wall(0, a.into(), b.into());
        }
        let id = p.id();
        p.levels[0].walls[6]
            .openings
            .push(Opening::new(id, OpeningKind::Door, y / 2.));
        p.detect_rooms(0).expect("fixture geometry");
        for r in &mut p.levels[0].rooms {
            r.name = if r.center().x < x {
                "Living room"
            } else {
                "Bedroom"
            }
            .into()
        }
        p
    }
    pub fn example() -> Self {
        let mut p = Self::blank();
        p.name = "Alder apartment".into();
        let a = 4800.;
        let b = 8600.;
        let c = 5900.;
        let d = 3500.;
        let corners = [
            pt(0., 0.),
            pt(a, 0.),
            pt(b, 0.),
            pt(b, d),
            pt(b, c),
            pt(a, c),
            pt(0., c),
        ];
        for (i, &v) in corners.iter().enumerate() {
            p.add_wall(0, v, corners[(i + 1) % corners.len()]);
        }
        p.add_wall(0, pt(a, 0.), pt(a, d));
        p.add_wall(0, pt(a, d), pt(a, c));
        p.add_wall(0, pt(a, d), pt(b, d));
        for (wall, offset, kind, width, flip) in [
            (0, 2420., OpeningKind::Window, 2580., false),
            (1, 2070., OpeningKind::Window, 1750., false),
            (3, 1160., OpeningKind::Window, 1120., false),
            (5, 905., OpeningKind::Door, 930., true),
            (6, 3810., OpeningKind::Window, 1550., false),
            (7, 2680., OpeningKind::Door, 900., true),
            (8, 976., OpeningKind::Door, 860., true),
        ] {
            let mut o = Opening::new(p.id(), kind, offset);
            o.width = width;
            o.flip = flip;
            p.levels[0].walls[wall].openings.push(o);
        }
        p.detect_rooms(0).expect("example geometry");
        for r in &mut p.levels[0].rooms {
            let c = r.center();
            if c.x < a {
                r.name = "Living & dining".into()
            } else if c.y < d {
                r.name = "Bedroom".into();
                r.surface.color = [199, 169, 138]
            } else {
                r.name = "Bathroom".into();
                r.surface = Surface::new([184, 203, 202], Tile)
            }
        }
        for (key, x, y, angle, elevation) in [
            ("rug", 1840, 1840, 90, 0),
            ("sofa", 655, 1850, -90, 17),
            ("coffee", 1820, 1810, 90, 16),
            ("chair", 2480, 740, 32, 16),
            ("lamp", 437, 439, 0, 0),
            ("plant", 3940, 490, 0, 0),
            ("console", 4505, 1120, 90, 0),
            ("tv", 4510, 1120, 90, 540),
            ("counter", 520, 5500, 180, 0),
            ("sink", 1420, 5500, 180, 0),
            ("stove", 2170, 5500, 180, 0),
            ("counter", 2920, 5500, 180, 0),
            ("round", 1740, 4080, 0, 0),
            ("dining", 950, 4080, -90, 0),
            ("dining", 2530, 4080, 90, 0),
            ("dining", 1740, 3270, 0, 0),
            ("pot", 1740, 4080, 0, 750),
            ("bed", 7400, 1660, 90, 0),
            ("nightstand", 8240, 510, 0, 0),
            ("nightstand", 8240, 2800, 0, 0),
            ("light", 8240, 510, 0, 490),
            ("light", 8240, 2800, 0, 490),
            ("wardrobe", 5210, 1050, -90, 0),
            ("pot", 5910, 420, 0, 0),
            ("bath", 7500, 5410, 0, 0),
            ("toilet", 8020, 3950, 0, 0),
            ("basin", 6830, 3860, 0, 0),
            ("mirror", 6830, 3600, 0, 1130),
            ("pot", 5230, 5540, 0, 0),
        ] {
            let id = p.add_item(0, key, pt(x as f64, y as f64)).unwrap();
            let item = p.levels[0].items.iter_mut().find(|i| i.id == id).unwrap();
            item.angle = angle as f64;
            item.elevation = elevation as f64;
        }
        p.floor_cost = 35.;
        p.paint_cost = 5.;
        p
    }
    pub fn stress(n: usize) -> Self {
        let mut p = Self::blank();
        p.name = format!("Gallery {n}");
        let cols = (n as f64).sqrt().ceil().max(1.) as usize;
        p.room_rect(
            0,
            Point::ZERO,
            pt(
                cols as f64 * 1900. + 2000.,
                n.div_ceil(cols) as f64 * 1800. + 2000.,
            ),
        )
        .unwrap();
        for i in 0..n {
            p.add_item(
                0,
                ["dining", "chair", "nightstand", "coffee", "stool", "desk"][i % 6],
                pt(
                    1000. + (i % cols) as f64 * 1900.,
                    1000. + (i / cols) as f64 * 1800.,
                ),
            )
            .unwrap();
        }
        p
    }
}
