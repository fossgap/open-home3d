use super::*;

/// A row of spots shares a single inspector switch. The source colours
/// remain intact until the owner sets a different tint for the fixture.
pub(super) fn append(lights: &mut Vec<Light>, i: &Item, parts: &[Part]) {
    let Some(settings) = i.lighting().filter(|s| s.power > 0) else {
        return;
    };
    if let Some(first) = i.bulbs.first() {
        for source in &i.bulbs {
            let [x, y, z] = source.offset.map(f64::from);
            let point = i.pos + rotate(pt(x * i.width, y * i.depth), i.angle.to_radians());
            let position = xyz(point, i.elevation + z * i.height);
            let color = if settings.color == first.color {
                source.color
            } else {
                settings.color
            };
            let radius = source
                .diameter
                .map_or(0.0325, |d| d * i.width as f32 * 0.0005);
            lights.push(Light {
                id: i.id,
                position,
                radius,
                settings: LampSettings { color, ..settings },
            });
        }
        return;
    }
    // A material source may be inset in an imported housing. Use its
    // fitted bounding box, after all transformations, as the source.
    let mut position = collection::bulb(i);
    let mut radius = (i.width.min(i.depth).min(i.height) * 0.00022).clamp(0.005, 0.3) as f32;
    if i.model.is_some()
        && let Some((lo, hi)) = parts
            .iter()
            .filter(|p| p.diffuser())
            .map(Part::bounds)
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    {
        position = (lo + hi) * 0.5;
        radius = ((hi - lo).max_element() * 0.5).clamp(0.002, 2.);
    }
    lights.push(Light {
        id: i.id,
        position,
        radius,
        settings,
    });
}

/// Preorder list. A bounds record protects the following block of emitters.
/// Its end index is the first record outside the block, so a failed point
/// query can skip an entire wing or storey without any stack allocation.
#[derive(Clone, Copy, Debug)]
pub(crate) enum LampRecord {
    Bounds { lo: Vec3, hi: Vec3, end: usize },
    Source(Light),
}

pub struct LightTree {
    pub(crate) records: Vec<LampRecord>,
}

impl LightTree {
    pub fn new(lamps: &[Light]) -> Self {
        let mut records = Vec::with_capacity(lamps.len());
        // Keep small scenes in source order so their noise sequence and
        // previously saved high-quality renders stay reproducible.
        if lamps.len() <= 24 {
            records.extend(lamps.iter().copied().map(LampRecord::Source));
        } else {
            Self::build(&mut lamps.to_vec(), &mut records);
        }
        Self { records }
    }

    fn build(lamps: &mut [Light], out: &mut Vec<LampRecord>) {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for lamp in lamps.iter() {
            // The offline renderer samples the finite surface, not just
            // the centre. Never prune a possible contribution from its rim.
            let extent = Vec3::splat(5. + lamp.radius);
            lo = lo.min(lamp.position - extent);
            hi = hi.max(lamp.position + extent);
        }
        let first = out.len();
        out.push(LampRecord::Bounds { lo, hi, end: 0 });
        if lamps.len() <= 6 {
            out.extend(lamps.iter().copied().map(LampRecord::Source));
        } else {
            let axis = (hi - lo).max_position();
            let mid = lamps.len() / 2;
            lamps.sort_by(|a, b| a.position[axis].total_cmp(&b.position[axis]));
            let (left, right) = lamps.split_at_mut(mid);
            Self::build(left, out);
            Self::build(right, out);
        }
        out[first] = LampRecord::Bounds {
            lo,
            hi,
            end: out.len(),
        };
    }

    /// Candidate lights for a surface point, in the same order used by
    /// the device renderer. The caller evaluates the exact light falloff.
    pub fn near(&self, point: Vec3) -> impl Iterator<Item = Light> + '_ {
        let mut index = 0;
        std::iter::from_fn(move || {
            loop {
                let record = *self.records.get(index)?;
                index += 1;
                match record {
                    LampRecord::Source(lamp) => return Some(lamp),
                    LampRecord::Bounds { lo, hi, end } => {
                        if point.cmplt(lo).any() || point.cmpgt(hi).any() {
                            index = end;
                        }
                    }
                }
            }
        })
    }

    /// Packed as two float texels per entry in the browser. A negative
    /// radius is a jump target, exact for every permitted floor size.
    pub(crate) fn browser(&self) -> Vec<[f32; 8]> {
        self.records
            .iter()
            .map(|record| {
                let (a, w, b) = match *record {
                    LampRecord::Source(lamp) => (lamp.position, lamp.radius, lamp.radiance()),
                    LampRecord::Bounds { lo, hi, end } => (lo, -(end as f32), hi),
                };
                [a.x, a.y, a.z, w, b.x, b.y, b.z, 0.]
            })
            .collect()
    }
}
