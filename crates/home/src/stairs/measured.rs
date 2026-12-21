//! Imported stairs use the measured centres of the author's treads. Linking
//! is independent of the authored slab cut. A model may stop at an exterior
//! landing, meet a split level or share a well with a second flight.
use super::*;

impl Stairway {
    pub fn measured(&self) -> bool {
        !self.route.is_empty()
    }
    pub fn walk_path(&self) -> impl Iterator<Item = (Point, f64)> + '_ {
        self.route
            .iter()
            .map(|&[x, z, h]| (self.world(pt(x, z) * 1000.), h))
    }
    pub(crate) fn trace(&self) -> step::Trace<'_> {
        step::Trace {
            points: &self.route,
            width: self.path.width * 0.001,
        }
    }
    pub(crate) fn gate(
        &self,
        from: [f64; 2],
        to: [f64; 2],
        upstairs: bool,
        overhead: f64,
    ) -> Landing {
        if self.measured() {
            self.trace().landing(from, to, upstairs)
        } else {
            self.path
                .profile
                .landing(from, to, upstairs, self.has_clearance(overhead))
        }
    }

    fn from_mesh(p: &Project, lower: usize, item: &Item, visible_only: bool) -> Option<Self> {
        let shaft = item.shaft.as_ref()?;
        let treads = shaft.treads.as_ref()?;
        if !treads.enabled || item.elevation > 35. {
            return None;
        }
        let width = treads.width * item.width.min(item.depth);
        if width < 365. || !treads.valid() {
            return None;
        }
        let samples = &treads.samples;
        let l = &p.levels[lower];
        let last = samples.last()?[2] * item.height;
        let average_rise = (last - samples[0][2] * item.height) / (samples.len() - 1) as f64;
        if !(70.0..=320.).contains(&average_rise) {
            return None;
        }
        let expected = l.elevation + item.elevation + last;
        let (upper, landing) = p
            .levels
            .iter()
            .enumerate()
            .filter(|(_, level)| level.elevation > l.elevation + 150.)
            .min_by(|(_, a), (_, b)| {
                (a.elevation - expected)
                    .abs()
                    .total_cmp(&(b.elevation - expected).abs())
                    .then_with(|| {
                        b.rooms
                            .iter()
                            .any(|r| r.contains(item.pos))
                            .cmp(&a.rooms.iter().any(|r| r.contains(item.pos)))
                    })
            })?;
        if (landing.elevation - expected).abs() > (average_rise * 1.25).clamp(100., 300.)
            || (visible_only && landing.layers[0].hidden)
            || landing.elevation - landing.storey.slab > l.elevation + item.elevation + item.height
        {
            return None;
        }
        let angle = item.angle.to_radians();
        let world = |q| item.pos + rotate(q, angle);
        let outline = item.tread_outline()?;
        // A second instance may sit inside a pre-existing, manually drawn
        // well. Never let a route pass through an uncut upper floor.
        if !shaft.enabled
            && samples.iter().skip(samples.len() / 2).any(|&[x, z, _]| {
                let at = world(pt(x * item.width, z * item.depth));
                landing
                    .rooms
                    .iter()
                    .any(|r| !r.floor_hidden && r.contains(at))
            })
        {
            return None;
        }
        let local: Vec<_> = samples
            .iter()
            .map(|&[x, z, h]| (pt(x * item.width, z * item.depth), h * item.height))
            .collect();
        let n = local.len();
        if local.windows(2).any(|s| s[0].0.distance(s[1].0) < 60.) {
            return None;
        }
        let rise = landing.elevation - l.elevation;
        // A wide, flat half landing joins the two runs with two corners.
        // Follow the incoming and outgoing centrelines across that plateau.
        let mut line = vec![];
        for (k, &(at, h)) in local.iter().enumerate() {
            let frac = ((h + item.elevation) / rise).clamp(0., 1.);
            if k > 1 && k + 2 < n {
                let left = local[k - 1].0;
                let right = local[k + 1].0;
                let incoming = (left - local[k - 2].0).normalize_or_zero();
                let outgoing = (local[k + 2].0 - right).normalize_or_zero();
                let a = left + incoming * (at - left).dot(incoming);
                let b = right + outgoing * (at - right).dot(outgoing);
                if incoming.dot(outgoing) < -0.9
                    && a.distance(b) > width * 0.8
                    && a.distance(left) > width * 0.4
                    && b.distance(right) > width * 0.4
                {
                    line.push((a, frac));
                    line.push((b, frac));
                    continue;
                }
            }
            line.push((at, frac));
        }
        let portal = |at: Point, adjacent: Point, base: bool| {
            let dir = (at - adjacent).normalize_or_zero();
            // The centre of a visitor must clear the shaft before ordinary
            // floor collision takes over. Follow the end tread direction.
            (0..=60)
                .map(|k| at + dir * (100. + k as f64 * 20.))
                .find(|&q| {
                    let point = world(q);
                    let footprint = item.points();
                    let ring = if base {
                        footprint.as_slice()
                    } else {
                        outline.as_slice()
                    };
                    !inside(point, ring)
                        && edges(ring).all(|(a, b)| segment_projection(point, a, b).1 > 185.)
                })
        };
        let start = portal(local[0].0, local[1].0, true)?;
        let end = portal(local[n - 1].0, local[n - 2].0, false)?;
        line.insert(0, (start, 0.));
        line.push((end, 1.));
        let (bottom_room, top_room) = [(l, start), (landing, end)]
            .map(|(level, gate)| {
                level
                    .rooms
                    .iter()
                    .find(|r| !r.floor_hidden && r.contains(world(gate)))
                    .or_else(|| {
                        level
                            .rooms
                            .iter()
                            .find(|r| !r.floor_hidden && r.contains(item.pos))
                    })
                    .map_or(0, |r| r.id)
            })
            .into();
        let runs: Vec<_> = line
            .windows(2)
            .enumerate()
            .map(|(k, segment)| path::Run {
                start: segment[0].0,
                end: segment[1].0,
                first: k,
                count: 1,
            })
            .collect();
        let path = StairPath {
            steps: runs.len(),
            runs,
            width,
            landing: None,
            outline: outline
                .iter()
                .map(|&v| rotate(v - item.pos, -angle))
                .collect(),
            guards: vec![],
            profile: step::Profile {
                w: item.width * 0.0005,
                d: item.depth * 0.0005,
                turn: 4,
                width: width * 0.001,
                rest: 0.,
            },
        };
        let route = line
            .iter()
            .map(|(q, h)| [q.x * 0.001, q.y * 0.001, *h])
            .collect();
        Some(Self {
            item: item.id,
            lower,
            upper,
            bottom_room,
            top_room,
            center: item.pos,
            angle,
            corners: item.points(),
            outline,
            parts: path.rectangles(item.pos, angle),
            underside: item.underside(),
            path,
            route,
        })
    }
}

impl Project {
    pub(super) fn measured_stairs(&self, visible_only: bool) -> Vec<Stairway> {
        let mut out = vec![];
        for (index, l) in self.levels.iter().enumerate() {
            if visible_only && (l.layers[0].hidden || l.layers[1].hidden) {
                continue;
            }
            for item in &l.items {
                if let Some(link) = Stairway::from_mesh(self, index, item, visible_only)
                    && !out
                        .iter()
                        .any(|s: &Stairway| s.lower == index && s.center.distance(item.pos) < 1.)
                {
                    out.push(link);
                }
            }
        }
        out
    }
}
