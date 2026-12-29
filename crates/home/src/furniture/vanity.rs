//! Fit an existing washstand from cabinet and ceramic-top dimensions.
//! Compile to a normal editable furniture recipe. The plan anchor is the
//! centre of the back edge, independent of the handles and taps.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vanity {
    pub product: ProductRef,
    pub color: Paint,
    pub finish: Finish,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swatch: Option<Swatch>,
    /// Width, depth and body height. Excludes feet and ceramic.
    pub cabinet_mm: [f32; 3],
    /// Overall width, depth and slab thickness.
    pub top_mm: [f32; 3],
    pub feet_mm: f32,
    pub basins: u8,
    pub drawer_rows: u8,
    #[serde(default = "one")]
    pub drawer_columns: usize,
    #[serde(default)]
    pub panel_mm: Option<f32>,
    #[serde(default)]
    pub service_gap_mm: Option<f32>,
    /// Front-to-back length of the drawer box, before the front panel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawer_depth_mm: Option<f32>,
    /// Height of each visible overlay front, separate from the drawer box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawer_front_mm: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot_width_mm: Option<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rear_lip: bool,
    /// Width and front-to-back depth of each inset bowl.
    #[serde(default)]
    pub bowl_mm: Option<[f32; 2]>,
}

impl Vanity {
    /// Actual dimensions used by the recipe, including any inferred values.
    pub fn detail_sizes(&self) -> [f32; 4] {
        let panel = self.panel_mm.unwrap_or(16.);
        let gap = self.service_gap_mm.unwrap_or(60.);
        let drawer = self
            .drawer_depth_mm
            .unwrap_or(self.cabinet_mm[1] - gap - 2. * panel - 2.);
        [panel, gap, drawer, self.foot_width_mm.unwrap_or(24.)]
    }

    pub fn bowl_opening(&self) -> [f32; 2] {
        let [width, depth, _] = self.top_mm;
        let step = width / self.basins.max(1) as f32;
        self.bowl_mm
            .unwrap_or([(step * 0.8).min(580.), depth * 0.6])
    }

    pub fn front_height(&self) -> f32 {
        self.drawer_front_mm.unwrap_or_else(|| {
            (self.cabinet_mm[2] - self.detail_sizes()[0]) / self.drawer_rows.max(1) as f32 - 4.
        })
    }

    pub fn design(&self) -> Result<Design> {
        let [w, d, h] = self.cabinet_mm;
        let [width, depth, slab] = self.top_mm;
        let feet = self.feet_mm;
        let [panel, gap, drawer_depth, foot_width] = self.detail_sizes();
        self.product.check_swatch(
            self.color,
            self.swatch.as_ref().map(Swatch::average).transpose()?,
        )?;
        if !self.product.valid()
            || self.product.name.len() > 120
            || !(1..=2).contains(&self.basins)
            || !(1..=4).contains(&self.drawer_rows)
            || !(1..=3).contains(&self.drawer_columns)
            || !(320.0..=3400.).contains(&w)
            || !(250.0..=950.).contains(&d)
            || !(200.0..=1050.).contains(&h)
            || !(0.0..=650.).contains(&feet)
            || !(w..=w + 200.).contains(&width)
            || !(d..=d + 150.).contains(&depth)
            || !(6.0..=120.).contains(&slab)
            || !(8.0..=30.).contains(&panel)
            || !(0.0..=d - 160.).contains(&gap)
            || !(10.0..=80.).contains(&foot_width)
        {
            return Err("Check the cabinet, feet and top dimensions in mm. The top must cover the cabinet. Use 1–2 basins, 1–4 drawer rows, 1–3 columns and a short product name.".into());
        }
        if !(80.0..=d - gap - 2. * panel).contains(&drawer_depth) {
            return Err("The drawer box must fit between the service space, back and front panels. Shorten drawer_depth_mm or omit it to fit.".into());
        }
        let row_h = (h - panel) / self.drawer_rows as f32;
        let col_w = (w - 2. * panel) / self.drawer_columns as f32;
        let step = width / self.basins as f32;
        let [bw, bd] = self.bowl_opening();
        let overlay = self.drawer_front_mm.is_some();
        let front_h = self.front_height();
        let pitch = h / self.drawer_rows as f32;
        if overlay && !(pitch * 0.65..=pitch - 0.5).contains(&front_h) {
            return Err(
                "Supply the height of one drawer front in mm, leaving a gap between rows.".into(),
            );
        }
        if row_h < 100.
            || col_w < 150.
            || !(140.0..=step - 40.).contains(&bw)
            || !(120.0..=depth - 100.).contains(&bd)
        {
            return Err("Leave room beside each basin, behind it for the tap, and at least 150 × 100 mm per drawer. Omit bowl_mm to fit automatically.".into());
        }
        let white = "White ceramic";
        let metal = "Chrome";
        let wood = "Cabinet";
        let mut parts = vec![];
        let materials = vec![
            Material {
                name: wood.into(),
                finish: self.finish,
                color: Some(self.color),
                swatch: self.swatch.clone(),
                ..Default::default()
            },
            Material {
                name: white.into(),
                finish: Finish::Gloss,
                color: Some([247, 247, 245]),
                roughness: Some(0.17),
                ..Default::default()
            },
            Material {
                name: metal.into(),
                finish: Finish::Metal,
                color: Some([191, 195, 198]),
                metallic: Some(0.92),
                roughness: Some(0.19),
                ..Default::default()
            },
        ];
        let bottom = feet;
        let vanity_top = bottom + h;
        let rim = vanity_top + slab;
        let left = (width - w) * 0.5;
        let carcass = if overlay { d - panel } else { d };
        let mut side = block("Sides", wood, [left, 0., bottom], [panel, carcass, h]);
        side.count = 2;
        side.step = [w - panel, 0., 0.];
        parts.push(side);
        parts.push(block(
            "Base",
            wood,
            [left + panel, gap, bottom],
            [w - 2. * panel, carcass - gap, panel],
        ));
        parts.push(block(
            "Back",
            wood,
            [left + panel, gap, bottom + panel],
            [w - 2. * panel, panel, h - panel],
        ));
        if feet > 0. {
            for (name, y) in [("Rear feet", 36.), ("Front feet", d - 28. - foot_width)] {
                let mut legs = block(
                    name,
                    metal,
                    [left + 26., y, 0.],
                    [foot_width, foot_width, feet],
                );
                legs.count = 2;
                legs.step = [w - 52. - foot_width, 0., 0.];
                parts.push(legs);
            }
        }
        for row in 0..self.drawer_rows {
            for col in 0..self.drawer_columns {
                let n = 1 + row as usize * self.drawer_columns + col;
                let x = left + panel + col as f32 * col_w + 2.;
                let z = bottom + panel + row as f32 * row_h + 2.;
                let body_h = (front_h * 0.52).max(2. * panel);
                let (front_x, front_z, front_w) = if overlay {
                    // The taller face covers the edge of the base panel. Keep
                    // the hollow drawer box clear of that panel and the bowls.
                    let span = w / self.drawer_columns as f32;
                    let face_x = left + span * col as f32 + 2.;
                    let face_z = bottom + pitch * row as f32 + (pitch - front_h) * 0.5;
                    parts.push(block(
                        &format!("Drawer front {n}"),
                        wood,
                        [face_x, d - panel, face_z],
                        [span - 4., panel, front_h],
                    ));
                    (face_x, face_z, span - 4.)
                } else {
                    (x, z, col_w - 4.)
                };
                let start = d - panel - drawer_depth;
                let mut drawer = block(
                    &format!("Drawer {n}"),
                    wood,
                    [x, start, z],
                    [
                        col_w - 4.,
                        carcass - start,
                        if overlay { body_h } else { front_h },
                    ],
                );
                drawer.shape = Shape::Drawer;
                drawer.thickness = Some(panel);
                drawer.body_height = Some(body_h);
                drawer.extension = Some(0.);
                parts.push(drawer);
                let length = (front_w * 0.38).min(500.);
                let pull = front_x + (front_w - length) * 0.5;
                let up = front_z + front_h * 0.81;
                let mut mounts = block(
                    &format!("Handle supports {n}"),
                    metal,
                    [pull + 8., d, up],
                    [8., 16., 8.],
                );
                mounts.count = 2;
                mounts.step = [length - 24., 0., 0.];
                parts.push(mounts);
                let mut bar = block(
                    &format!("Handle {n}"),
                    metal,
                    [pull, d + 16., up - 1.],
                    [length, 9., 10.],
                );
                bar.radius = Some(3.);
                parts.push(bar);
            }
        }
        // A panel's holes are drawn in [right,up]. Lay it flat, keeping the
        // origin at the back edge of the worktop and its upper face at rim.
        let mut top = block(
            "Basin deck",
            white,
            [0., (depth - slab) * 0.5, rim - (depth + slab) * 0.5],
            [width, slab, depth],
        );
        top.shape = Shape::Panel;
        top.rotate = [-90., 0., 0.];
        if self.rear_lip {
            let mut lip = block("Rear drip edge", white, [0., 0., rim], [width, 12., 6.]);
            lip.radius = Some(2.);
            parts.push(lip);
        }
        let cy = depth * 0.5 + 22.;
        for i in 0..self.basins {
            let n = i + 1;
            let cx = (i as f32 + 0.5) * step;
            let edge = rounded_rectangle(bw, bd);
            top.holes.push(
                edge.iter()
                    .map(|[a, b]| pt((cx + a) as f64, (cy + b) as f64))
                    .collect(),
            );
            let mut bowl = block(&format!("Basin {n}"), white, [cx, cy, rim], [0.; 3]);
            bowl.size = None;
            bowl.shape = Shape::Mesh;
            let drop = (row_h * 0.41).min(125.);
            let len = edge.len();
            for (factor, depth) in [
                (1., 0.),
                (0.98, 0.18),
                (0.85, 0.82),
                (0.76, 0.94),
                (0.17, 1.),
            ] {
                let start = bowl.vertices.len();
                for (j, &[a, b]) in edge.iter().enumerate() {
                    bowl.vertices.push([factor * a, factor * b, -depth * drop]);
                    if start > 0 {
                        let j0 = start + j;
                        let j1 = start + (j + 1) % len;
                        bowl.triangles
                            .extend([[j0 - len, j1 - len, j1], [j0 - len, j1, j0]]);
                    }
                }
            }
            let center = bowl.vertices.len();
            bowl.vertices.push([0., 0., -drop]);
            for i in 0..len {
                bowl.triangles
                    .push([center, center - len + i, center - len + (i + 1) % len]);
            }
            parts.push(bowl);
            let mut drain = block(
                &format!("Drain {n}"),
                metal,
                [cx - 16., cy - 16., rim - drop],
                [32., 32., 2.],
            );
            drain.shape = Shape::Cylinder;
            parts.push(drain);
            let tap_y = (cy - bd * 0.5) * 0.5;
            let mut tap = block(
                &format!("Mixer {n}"),
                metal,
                [cx - 17., tap_y - 17., rim],
                [34., 34., 130.],
            );
            tap.shape = Shape::Cylinder;
            parts.push(tap);
            parts.push(block(
                &format!("Spout {n}"),
                metal,
                [cx - 12., tap_y, rim + 90.],
                [24., tap_y + 75., 18.],
            ));
            parts.push(block(
                &format!("Lever {n}"),
                metal,
                [cx - 12., tap_y - 10., rim + 130.],
                [24., 72., 9.],
            ));
        }
        parts.push(top);
        Ok(Design {
            name: self.product.name.clone(),
            materials,
            parts,
        })
    }

    pub(crate) fn apply(&self, project: &mut Project, level: usize, id: Id) -> Result<()> {
        let old = project.levels[level]
            .item(id)
            .ok_or("Use the ID of an existing washbasin.")?;
        let vanity = matches!(
            old.kind.as_str(),
            "basin" | "twin-basin" | "wall-basin" | "pedestal-basin"
        ) && old.model.is_none();
        let revised =
            Design::is_assembly(old) && Design::read(project, old)?.basin_deck().is_some();
        if !vanity && !revised {
            return Err(
                "Only an existing bathroom basin or a fitted vanity can be refitted.".into(),
            );
        }
        let design = self.design()?;
        let (mut item, assets) = design.compile()?;
        item.id = id;
        item.pos = old.pos
            + rotate(
                pt(0., (item.depth - old.depth) * 0.5),
                old.angle.to_radians(),
            );
        item.angle = old.angle;
        item.elevation = old.elevation;
        item.price = old.price;
        item.group = old.group;
        item.hidden = old.hidden;
        item.surface.product = Some(Box::new(self.product.clone()));
        let mut staged = project.clone();
        for (hash, asset) in assets {
            staged.assets.entry(hash).or_insert(asset);
        }
        *staged.levels[level]
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .unwrap() = item;
        if revised {
            retire_unused(&mut staged, old);
        }
        staged.validate()?;
        storage::check_space(&staged)?;
        *project = staged;
        Ok(())
    }
}

fn block(name: &str, mat: &str, at: [f32; 3], size: [f32; 3]) -> Component {
    Component {
        name: name.into(),
        shape: Shape::Box,
        material: mat.into(),
        at,
        size: Some(size),
        end: None,
        rotate: [0.; 3],
        count: 1,
        step: [0.; 3],
        radius: None,
        thickness: None,
        rail_height: None,
        extension: None,
        body_height: None,
        notch: None,
        top_scale: None,
        outline: vec![],
        holes: vec![],
        vertices: vec![],
        triangles: vec![],
        uv: vec![],
        vertical_grain: false,
    }
}

fn rounded_rectangle(width: f32, depth: f32) -> Vec<[f32; 2]> {
    let (a, b) = (width * 0.5, depth * 0.5);
    let r = (b * 0.27).min(a * 0.28);
    let mut path = vec![];
    for (i, (x, y)) in [
        (a - r, r - b),
        (a - r, b - r),
        (r - a, b - r),
        (r - a, r - b),
    ]
    .into_iter()
    .enumerate()
    {
        for j in 0..=6 {
            let theta = (i as f32 - 1. + j as f32 / 6.) * std::f32::consts::FRAC_PI_2;
            path.push([x + r * theta.cos(), y + r * theta.sin()]);
        }
    }
    path
}

impl Design {
    /// Recognise the real panel and bowls in an editable assembly. The user
    /// can change the name of the item without losing its plumbing symbol.
    pub(crate) fn basin_deck(&self) -> Option<&Component> {
        self.parts.iter().find(|c| {
            c.name == "Basin deck"
                && c.shape == Shape::Panel
                && (1..=2).contains(&c.holes.len())
                && c.holes.iter().enumerate().all(|(index, _)| {
                    let name = format!("Basin {}", index + 1);
                    self.parts
                        .iter()
                        .any(|bowl| bowl.name == name && bowl.shape == Shape::Mesh)
                })
        })
    }
}
