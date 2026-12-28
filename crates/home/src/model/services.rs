//! Technical overlays have real plan geometry, independent of dimension
//! strings and of the 3D meshes of the fixtures that they connect.
use super::*;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    Lighting,
    Power,
    Data,
    Water,
    Drainage,
    Heating,
    /// Unclassified strokes transcribed from a source drawing.
    Reference,
}
impl Service {
    pub const ALL: [Self; 7] = [
        Self::Lighting,
        Self::Power,
        Self::Data,
        Self::Water,
        Self::Drainage,
        Self::Heating,
        Self::Reference,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lighting => "Lighting",
            Self::Power => "Electricity",
            Self::Data => "Data",
            Self::Water => "Water",
            Self::Drainage => "Drainage",
            Self::Heating => "Heating",
            Self::Reference => "Unclassified line",
        }
    }

    pub fn color(self) -> Paint {
        match self {
            Self::Lighting => [68, 89, 145],
            Self::Power => [180, 72, 48],
            Self::Data => [126, 78, 157],
            Self::Water => [7, 136, 188],
            Self::Drainage => [63, 124, 110],
            Self::Heating => [186, 75, 37],
            Self::Reference => [94, 103, 113],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub system: Service,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Paint>,
    /// Relative to the start, so copy, paste and translation retain bends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<Point>,
    /// Optional device pins. A missing or hidden device uses the original
    /// drawing endpoint. This keeps the technical plan usable on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Id>,
}

impl Connection {
    pub fn ink(&self) -> Paint {
        self.color.unwrap_or_else(|| self.system.color())
    }
    pub fn strokes(&self, a: Point, b: Point, pitch: f64) -> impl Iterator<Item = [Point; 2]> {
        let reference = self.system == Service::Reference;
        reference.then_some([a, b]).into_iter().chain(
            (!reference)
                .then(|| dashes(a, b, pitch))
                .into_iter()
                .flatten(),
        )
    }
}

impl Note {
    pub fn technical(&self) -> bool {
        self.connection.is_some() || self.code.is_some()
    }
    pub fn vertices(&self) -> impl Iterator<Item = Point> + '_ {
        std::iter::once(self.pos)
            .chain(
                self.connection
                    .iter()
                    .flat_map(|r| r.via.iter().map(|p| self.pos + *p)),
            )
            .chain(self.end)
    }

    pub fn path(&self, l: &Level) -> Vec<Point> {
        let mut path = self.vertices().collect::<Vec<_>>();
        let Some(link) = &self.connection else {
            return path;
        };
        let end = path.len() - 1;
        // A rigid movement of both devices carries the bends with them.
        // On a single pin change keep an orthogonal first or last segment.
        let shift = |id: Option<Id>, at: Point| {
            id.and_then(|id| l.item(id))
                .map(|i| i.pos - at)
                .unwrap_or_default()
        };
        let delta = shift(link.from, path[0]);
        let other = shift(link.to, path[end]);
        if delta.distance(other) < 0.001 {
            for p in &mut path {
                *p += delta;
            }
        } else {
            for (i, j, d) in [(0, 1, delta), (end, end.saturating_sub(1), other)] {
                if end > 1 {
                    if (path[i].x - path[j].x).abs() < 0.01 {
                        path[j].x += d.x;
                    }
                    if (path[i].y - path[j].y).abs() < 0.01 {
                        path[j].y += d.y;
                    }
                }
                path[i] += d;
            }
        }
        path
    }

    pub fn connection_valid(&self) -> bool {
        self.connection.as_ref().is_none_or(|r| {
            self.end.is_some() && r.via.len() <= 32 && r.via.iter().all(|v| valid(*v + self.pos))
        })
    }
}

impl Item {
    pub(crate) fn faceplate(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "outlet"
                | "switch"
                | "outlet-strip"
                | "data-outlet"
                | "cable-outlet"
                | "hob-outlet"
                | "shutter-feed"
                | "wall-light-point"
        ) && self.width <= 320.
            && self.height <= 160.
            && self.depth <= 35.
            && self.model.is_none()
    }
    /// The centre of a recessed device sits in the wall. Its accessible
    /// face determines which room the device belongs to.
    pub fn room_point(&self) -> Point {
        if self.faceplate() {
            self.pos + rotate(pt(0., self.depth * 0.5 + 1.), self.angle.to_radians())
        } else {
            self.pos
        }
    }

    pub(crate) fn recessed_in(&self, w: &Wall) -> bool {
        if !self.faceplate()
            || w.arc.abs() > 0.001
            || self.depth > w.thickness * 0.5
            || self.elevation + self.height > w.height.min(w.end_height)
        {
            return false;
        }
        let (s, _) = w.project(self.pos);
        let half = self.width * 0.5;
        let front = rotate(Point::Y, self.angle.to_radians());
        if s < half || s + half > w.length() || front.dot((w.b - w.a).normalize()).abs() > 0.00001 {
            return false;
        }
        let distance = (self.pos - w.point(s)).dot(front);
        // Only a flush plate with an unbroken supporting face may be inset.
        (distance + self.depth * 0.5 - w.thickness * 0.5).abs() < 0.01
            && !w.openings.iter().any(|o| {
                let (a, b) = o.range();
                s + half > a
                    && s - half < b
                    && self.elevation < o.sill + o.height
                    && self.elevation + self.height > o.sill
            })
    }

    /// Small electrical fittings use the overlay instead of an unlabelled
    /// footprint on the architectural sheet. Their 3D geometry is unchanged.
    pub fn service_device(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "dcl"
                | "wall-light-point"
                | "outlet"
                | "outlet-strip"
                | "hob-outlet"
                | "data-outlet"
                | "cable-outlet"
                | "shutter-feed"
                | "switch"
                | "thermostat"
                | "doorbell"
                | "smoke-alarm"
        )
    }

    pub fn service(&self) -> Option<(Service, &'static str)> {
        use Service::*;
        Some(match self.kind.as_str() {
            "dcl" | "wall-light-point" => (Lighting, "DCL"),
            "hob-outlet" => (Power, "32A"),
            "shutter-feed" => (Power, "VR"),
            "switch" => (Lighting, "S"),
            "outlet" => (Power, "PC"),
            "outlet-strip" => (Power, "3PC"),
            "cable-outlet" => (Power, "AC"),
            "data-outlet" => (Data, "RJ"),
            "doorbell" => (Data, "INT"),
            "thermostat" => (Heating, "TH"),
            "smoke-alarm" => (Power, "DA"),
            "panel-cabinet" | "breaker" => (Power, "ET"),
            "radiator" | "towel-rail" => (Heating, "H"),
            "tap" => (Water, "RP"),
            "downpipe" => (Drainage, "EP"),
            "drain" => (Drainage, ""),
            _ => return None,
        })
    }
}

/// World-space segments shared by the plan renderer and print/export.
pub fn dashes(a: Point, b: Point, pitch: f64) -> impl Iterator<Item = [Point; 2]> {
    let distance = a.distance(b);
    let count = (distance / pitch.max(1.)).ceil().clamp(1., 256.) as u32;
    (0..count).map(move |i| {
        let p = i as f64 / count as f64;
        [a.lerp(b, p), a.lerp(b, p + 0.56 / count as f64)]
    })
}

#[derive(Default)]
pub struct ServiceLayout {
    pub marks: Vec<ServiceMark>,
    pub tags: BTreeMap<Id, Point>,
}

fn available(occupied: &[(Point, Point)], center: Point, half: Point) -> bool {
    occupied
        .iter()
        .all(|(p, r)| ((center - *p).abs() - half - *r).max_element() >= 0.)
}

pub struct ServiceMark {
    pub id: Id,
    pub at: Point,
    pub color: Paint,
    pub label: Option<(Point, String)>,
    pub light: bool,
    pub square: bool,
}
impl Level {
    pub fn has_services(&self) -> bool {
        self.notes.iter().any(Note::technical)
            || self
                .items
                .iter()
                .any(|i| i.service_device() || i.kind == "panel-cabinet")
    }

    pub fn service_marks(&self, scale: f64, imperial: bool) -> Vec<ServiceMark> {
        self.service_layout(scale, imperial, Vec::new()).marks
    }

    /// Position service codes and heights around device centres, room labels
    /// and dimensions. Each obstacle is its centre and half-size in model mm.
    pub fn service_layout(
        &self,
        scale: f64,
        imperial: bool,
        mut occupied: Vec<(Point, Point)>,
    ) -> ServiceLayout {
        if self.services_hidden || self.layers[2].hidden || !self.has_services() {
            return ServiceLayout::default();
        }
        let devices = self
            .items
            .iter()
            .filter(|i| !i.hidden && !self.layers[1].hidden)
            .filter_map(|i| i.service().map(|(s, label)| (i, s, label)))
            .take(1024)
            .collect::<Vec<_>>();
        occupied.extend(
            devices
                .iter()
                .map(|(i, _, _)| (i.pos, Point::splat(1.05 * scale))),
        );
        let mut tags = BTreeMap::new();
        for n in self
            .notes
            .iter()
            .filter(|n| !n.hidden && n.code.is_some())
            .take(512)
        {
            let code = n.code.as_deref().unwrap_or_default();
            let size = f64::from(n.style.size) * 25.4 / 72.;
            let half = pt(code.chars().count() as f64 * 0.39 + 0.42, 0.8) * size * scale;
            let position = if available(&occupied, n.pos, half) {
                n.pos
            } else {
                (1..=6)
                    .flat_map(|lane| (0..8).map(move |d| (lane, d)))
                    .map(|(lane, d)| {
                        n.pos
                            + Point::from_angle(d as f64 * std::f64::consts::FRAC_PI_4)
                                * scale
                                * (lane as f64 * 2.4)
                    })
                    .find(|&at| available(&occupied, at, half))
                    .unwrap_or(n.pos)
            };
            occupied.push((position, half));
            tags.insert(n.id, position);
        }
        let mut marks = vec![];
        for (i, s, code) in devices {
            let height = i.elevation + i.height * 0.5;
            let position = match i.kind.as_str() {
                "dcl" | "smoke-alarm" | "radiator" | "towel-rail" | "panel-cabinet" | "breaker"
                | "drain" => None,
                "downpipe" => Some(code.into()),
                _ => Some(format!(
                    "{code} {}",
                    if imperial {
                        length_text(height, true)
                    } else {
                        format!("{:.2}", height / 1000.)
                    }
                )),
            };
            let label = position.and_then(|label| {
                let half = pt(label.chars().count() as f64 * 0.54 + 0.65, 1.35) * scale;
                let axis = rotate(Point::X, i.angle.to_radians());
                for side in [1., -1.] {
                    for lane in 0..6 {
                        for offset in [0., 1., -1., 2., -2.] {
                            let center = i.pos
                                + axis.perp() * side * scale * (3.25 + lane as f64 * 2.9)
                                + axis * offset * (half.x + 1.5 * scale);
                            if !available(&occupied, center, half) {
                                continue;
                            }
                            occupied.push((center, half));
                            return Some((center, label));
                        }
                    }
                }
                None
            });
            marks.push(ServiceMark {
                id: i.id,
                at: i.pos,
                color: s.color(),
                label,
                light: matches!(i.kind.as_str(), "dcl" | "wall-light-point"),
                square: matches!(s, Service::Power | Service::Data),
            });
        }
        ServiceLayout { marks, tags }
    }
}
