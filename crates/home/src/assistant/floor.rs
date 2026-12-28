//! Layout operations for a new level. The caller supplies measured geometry
//! or an apartment programme. Both compile to ordinary reviewable commands.
use super::*;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanRoom {
    pub name: String,
    pub a: Point,
    pub b: Point,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanOpening {
    pub kind: OpeningKind,
    pub at: Point,
    pub width: f64,
    /// An interior point on the desired swing side of a hinged door.
    pub toward: Option<Point>,
    /// A point at the desired jamb, independent of the wall's drawing order.
    pub hinge: Option<Point>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloorPlan {
    pub rooms: Vec<PlanRoom>,
    #[serde(default)]
    pub openings: Vec<PlanOpening>,
}

/// Resolve IDs by applying the same commands that the editor will review.
/// In particular, adding an adjacent room can change the boundary graph.
pub(super) struct Builder<'a> {
    pub(super) home: Project,
    pub(super) level: usize,
    pub(super) edits: Vec<Command>,
    pub(super) stop: &'a AtomicBool,
}

impl Builder<'_> {
    pub(super) fn push(&mut self, edit: Command) -> Result<Option<Id>> {
        if self.stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let id = edit.apply(&mut self.home, self.level)?;
        self.edits.push(edit);
        Ok(id)
    }

    fn opening(&mut self, cut: &PlanOpening) -> Result<()> {
        if !valid(cut.at)
            || cut.toward.is_some_and(|point| !valid(point))
            || cut.hinge.is_some_and(|point| !valid(point))
        {
            return Err("Invalid opening coordinates.".into());
        }
        let (wall, offset) = self.home.levels[self.level].walls.iter()
            .find_map(|wall| {
                let (offset, distance) = wall.project(cut.at);
                (distance <= 1. && offset >= cut.width / 2. && wall.length() - offset >= cut.width / 2.)
                    .then_some((wall, offset))
            })
            .ok_or_else(|| format!("No wall at [{:.0}, {:.0}] can take this opening. Use its centre on the wall axis.", cut.at.x, cut.at.y))?;
        let axis = (wall.b - wall.a).normalize();
        let center = wall.point(offset);
        let flip = cut
            .toward
            .is_some_and(|point| axis.perp_dot(point - center) < 0.);
        let mut settings = Joinery::default();
        if let Some(hinge) = cut.hinge {
            let along = axis.dot(hinge - center);
            if cut.kind != OpeningKind::Door || along.abs() < 1. {
                return Err("Specify hinge only for a door, at one end of the opening.".into());
            }
            settings.right = along > 0.;
        }
        let id = self
            .push(Command::Open {
                wall: wall.id,
                kind: cut.kind,
                offset,
                width: cut.width,
                height: None,
                sill: None,
            })?
            .ok_or("Could not place an opening.")?;
        if cut.kind == OpeningKind::Door && (flip || settings.right) {
            self.push(Command::Fit { id, flip, settings })?;
        }
        Ok(())
    }
}

impl FloorPlan {
    fn compile<'a>(&self, p: &Project, level: usize, stop: &'a AtomicBool) -> Result<Builder<'a>> {
        let l = p.levels.get(level).ok_or("Unknown level")?;
        if !l.walls.is_empty() || !l.rooms.is_empty() || !l.items.is_empty() {
            return Err("This floor already has a design. Edit it directly, or use replace to rebuild an unapproved draft on an empty floor.".into());
        }
        if !(1..=64).contains(&self.rooms.len()) || self.openings.len() > 128 {
            return Err("Provide 1 to 64 rooms and up to 128 openings.".into());
        }
        let mut builder = Builder {
            home: p.clone(),
            level,
            edits: vec![],
            stop,
        };
        for (index, r) in self.rooms.iter().enumerate() {
            if !valid(r.a) || !valid(r.b) || r.name.trim().is_empty() {
                return Err("Use valid room corners and a name.".into());
            }
            for other in &self.rooms[..index] {
                let overlap =
                    r.a.max(r.b).min(other.a.max(other.b)) - r.a.min(r.b).max(other.a.min(other.b));
                if overlap.min_element() > 0.01 {
                    return Err(format!(
                        "Rooms {} and {} overlap. Adjacent rooms share the same wall axis.",
                        r.name, other.name
                    ));
                }
            }
            builder.push(Command::AddRoom { a: r.a, b: r.b })?;
        }
        for r in &self.rooms {
            let room = builder.home.levels[level]
                .rooms
                .iter()
                .find(|room| room.contains((r.a + r.b) / 2.))
                .ok_or("A room did not close. Check shared wall coordinates.")?;
            builder.push(Command::Rename {
                id: room.id,
                name: r.name.trim().into(),
            })?;
        }
        for cut in &self.openings {
            builder.opening(cut)?;
        }
        Ok(builder)
    }

    pub fn commands(&self, p: &Project, level: usize, stop: &AtomicBool) -> Result<Vec<Command>> {
        Ok(self.compile(p, level, stop)?.edits)
    }
}

/// A double-loaded corridor links each private room directly to the entry
/// and an open living area. For odd bedroom counts the wet rooms split one bay.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Apartment {
    pub bedrooms: usize,
    pub area_m2: Option<f64>,
    pub furnished: Option<bool>,
    /// Living space, bedrooms, bathroom, WC, hall. User-facing names only.
    pub names: Option<Vec<String>>,
}

impl Apartment {
    pub fn commands(&self, p: &Project, level: usize, stop: &AtomicBool) -> Result<Vec<Command>> {
        if !(1..=4).contains(&self.bedrooms) {
            return Err("Choose one to four bedrooms.".into());
        }
        let n = self.bedrooms;
        let base = 40. + 12.5 * n as f64;
        let area = self.area_m2.unwrap_or(base);
        let s = (area / base).sqrt();
        if !(0.9..=1.35).contains(&s) {
            return Err(format!(
                "Use {:.1} to {:.1} m² for this bedroom count, or draw a custom plan.",
                (base * 0.81 * 10.).ceil() / 10.,
                (base * 1.8225 * 10.).floor() / 10.
            ));
        }
        let mut names = self.names.clone().unwrap_or_else(|| {
            let mut labels = vec!["Living & kitchen".to_string()];
            labels.extend((1..=n).map(|i| format!("Bedroom {i}")));
            labels.extend(["Bathroom".into(), "WC".into(), "Hall".into()]);
            labels
        });
        if names.len() != n + 4 {
            return Err(format!(
                "Supply {} names in order: living room, bedrooms, bathroom, WC, hall.",
                n + 4
            ));
        }
        let mut plan = FloorPlan::default();
        let bed = (3540. * s).round();
        let depth = (3060. * s).round();
        let hall = (1320. * s).round();
        let height = 2. * depth + hall;
        let span = (bed * (n + 1) as f64 / 2.).round();
        let t = THICKNESS;
        // Solve for the last clear width using the actual interior areas.
        let private = (2. * span - (n + 2) as f64 * t) * (depth - t) + (span - t) * (hall - t);
        let living = (t + (area * 1e6 - private) / (height - t)).round();
        let right = living + span;
        let origin = pt(living, depth);
        plan.rooms.push(PlanRoom {
            name: names.remove(0),
            a: Point::ZERO,
            b: pt(living, height),
        });
        plan.rooms.push(PlanRoom {
            name: names.pop().unwrap(),
            a: origin,
            b: pt(right, depth + hall),
        });
        let mut beds = vec![];
        for (i, label) in names.iter().take(n).enumerate() {
            let upper = i % 2 == 0;
            let x = living + (i / 2) as f64 * bed;
            let y = if upper { 0. } else { depth + hall };
            plan.rooms.push(PlanRoom {
                name: label.clone(),
                a: pt(x, y),
                b: pt(x + bed, y + depth),
            });
            beds.push((x, y, upper));
        }
        let wet_start = living + (n / 2) as f64 * bed;
        let split = n % 2 == 1;
        let divider = if split {
            wet_start + (1450. * s).round()
        } else {
            wet_start
        };
        let bath = pt(divider, if split { depth + hall } else { 0. });
        let wc = pt(wet_start, depth + hall);
        let wc_end = if split { divider } else { right };
        plan.rooms.push(PlanRoom {
            name: names[n].clone(),
            a: bath,
            b: pt(right, bath.y + depth),
        });
        plan.rooms.push(PlanRoom {
            name: names[n + 1].clone(),
            a: wc,
            b: pt(wc_end, height),
        });
        let mut cut = |kind, x, y, width: f64, toward| {
            plan.openings.push(PlanOpening {
                kind,
                at: pt(x, y),
                width: (width * s.min(1.)).round(),
                toward,
                hinge: None,
            });
        };
        use OpeningKind::*;
        cut(Door, right, height / 2., 930., Some(origin));
        cut(Passage, living, height / 2., 1080., None);
        for y in [0., height] {
            cut(Window, living / 2., y, 2220., None);
        }
        for &(x, y, upper) in &beds {
            cut(
                Window,
                x + bed * 0.54,
                if upper { 0. } else { height },
                1660.,
                None,
            );
            cut(
                Door,
                x + 710. * s,
                if upper { depth } else { depth + hall },
                860.,
                Some(pt(x + bed / 2., y + depth / 2.)),
            );
        }
        cut(
            Door,
            (bath.x + right) / 2.,
            if split { depth + hall } else { depth },
            820.,
            Some(bath + pt(0., depth / 2.)),
        );
        cut(
            Window,
            (bath.x + right) / 2.,
            if split { height } else { 0. },
            750.,
            None,
        );
        cut(
            Door,
            (wc.x + wc_end) / 2.,
            depth + hall,
            800.,
            Some(wc + pt(0., depth / 2.)),
        );
        cut(Window, (wc.x + wc_end) / 2., height, 700., None);
        let mut builder = plan.compile(p, level, stop)?;
        for point in [bath, wc] {
            let room = builder.home.levels[level]
                .rooms
                .iter()
                .find(|r| r.contains(point + pt(400., 400.)))
                .ok_or("Unable to identify wet room.")?;
            builder.push(Command::Finish {
                id: room.id,
                part: SurfacePart::Main,
                finish: Some(Finish::Tile),
                color: [188, 207, 206],
            })?;
        }
        if self.furnished.unwrap_or(true) {
            let mut place = |kind: &str, at: Point, angle: f64| -> Result<()> {
                let id = builder
                    .push(Command::Place {
                        elevation: None,
                        kind: kind.into(),
                        at,
                        angle,
                    })?
                    .ok_or("Missing furniture ID.")?;
                if s < 1. {
                    let i = builder.home.levels[level]
                        .item(id)
                        .ok_or("Missing furniture.")?;
                    builder.push(Command::Resize {
                        id,
                        width: i.width * s,
                        depth: i.depth * s,
                        height: i.height,
                    })?;
                }
                Ok(())
            };
            for (kind, x, y, angle) in [
                ("rug", 1630., 1720., 90.),
                ("sofa", 600., 1710., -90.),
                ("coffee", 1650., 1720., 90.),
                ("lamp", 310., 310., 0.),
                ("plant", 2750., 490., 0.),
            ] {
                place(kind, pt(x, y) * s, angle)?;
            }
            let media = pt(living - 315. * s, 1700. * s);
            place("console", media, 90.)?;
            place("tv", media, 90.)?;
            let dining = pt(living * 0.585, height - 1770. * s);
            place("round", dining, 0.)?;
            place("vase", dining, 0.)?;
            for angle in [0_f64, 90., 180., 270.] {
                place(
                    "dining",
                    dining - Point::from_angle(angle.to_radians()).perp() * 810. * s,
                    angle,
                )?;
            }
            let size = s.min(1.);
            let mut end = height - 120.;
            for (kind, width) in [
                ("fridge", 750.),
                ("counter", 900.),
                ("stove", 600.),
                ("sink", 900.),
            ] {
                place(kind, pt(460. * size, end - width * size / 2.), -90.)?;
                end -= width * size;
            }
            for (x, y, upper) in beds {
                let end = x + bed;
                let center = y + depth / 2.;
                place("bed", pt(end - 1150. * s, center), 90.)?;
                for side in [-1., 1.] {
                    let pos = pt(end - 335. * s, center + side * 1130. * s);
                    place("nightstand", pos, 0.)?;
                    place("light", pos, 0.)?;
                }
                place(
                    "wardrobe",
                    pt(
                        x + 420. * s,
                        center + if upper { -470. * s } else { 470. * s },
                    ),
                    -90.,
                )?;
            }
            let sign = if split { -1. } else { 1. };
            let outer = if split { height } else { 0. };
            place("shower", pt(bath.x + 565. * s, outer + sign * 565. * s), 0.)?;
            place(
                "washer",
                pt(right - 425. * s, outer + sign * 445. * s),
                if split { 180. } else { 0. },
            )?;
            place("basin", pt(right - 370. * s, outer + sign * 1510. * s), 90.)?;
            place("toilet", pt((wc.x + wc_end) / 2., height - 490. * s), 180.)?;
            place("basin", pt(wc.x + 365. * s, height - 1440. * s), -90.)?;
        }
        Ok(builder.edits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn furnished_apartments_are_replayable_and_fit() {
        let home = Project::blank();
        let stop = AtomicBool::new(false);
        for bedrooms in 1..=4 {
            for factor in [1., 0.81, 1.44, 1.8225] {
                let area = (40. + 12.5 * bedrooms as f64) * factor;
                let spec = Apartment {
                    bedrooms,
                    area_m2: Some(area),
                    names: None,
                    furnished: None,
                };
                let draft = spec
                    .commands(&home, 0, &stop)
                    .and_then(|edits| checked_preview(&home, 0, edits, &stop))
                    .unwrap_or_else(|e| panic!("{bedrooms} bedrooms, {area} m²: {e}"))
                    .draft;
                let l = &draft.levels[0];
                assert_eq!(l.rooms.len(), bedrooms + 4);
                assert!(
                    (l.area() - area).abs() < 0.02,
                    "actual {}, requested {area}",
                    l.area()
                );
                assert!(l.items.len() >= 22 + 6 * bedrooms);
                assert!(
                    l.items
                        .iter()
                        .all(|i| l.rooms.iter().any(|r| r.contains(i.pos)))
                );
                for (kind, count) in [
                    (OpeningKind::Door, bedrooms + 3),
                    (OpeningKind::Window, bedrooms + 4),
                    (OpeningKind::Passage, 1),
                ] {
                    assert_eq!(
                        l.walls
                            .iter()
                            .flat_map(|w| &w.openings)
                            .filter(|o| o.kind == kind)
                            .count(),
                        count
                    );
                }
            }
        }
        assert!(home.levels[0].walls.is_empty());
    }
    #[test]
    fn plan_uses_shared_wall_axes_and_refuses_ambiguous_edits() {
        let home = Project::blank();
        let stop = AtomicBool::new(false);
        let mut plan = FloorPlan {
            rooms: vec![
                PlanRoom {
                    name: "Séjour".into(),
                    a: Point::ZERO,
                    b: pt(4120., 3120.),
                },
                PlanRoom {
                    name: "Chambre".into(),
                    a: pt(7240., 3120.),
                    b: pt(4120., 0.),
                },
            ],
            openings: vec![PlanOpening {
                at: pt(4120., 1560.),
                width: 830.,
                kind: OpeningKind::Door,
                toward: Some(pt(4500., 1300.)),
                hinge: None,
            }],
        };
        let edits = plan.commands(&home, 0, &stop).unwrap();
        let preview = checked_preview(&home, 0, edits, &stop).unwrap();
        let l = &preview.draft.levels[0];
        assert_eq!(l.rooms.len(), 2);
        assert!(
            l.rooms
                .iter()
                .any(|r| r.name == "Séjour" && r.contains(pt(3000., 2000.)))
        );
        assert_eq!(l.walls.iter().flat_map(|w| &w.openings).count(), 1);
        assert!(plan.commands(&preview.draft, 0, &stop).is_err());
        assert!(plan.commands(&home, 0, &AtomicBool::new(true)).is_err());
        plan.openings[0].at.x = 5000.;
        assert!(
            plan.commands(&home, 0, &stop)
                .unwrap_err()
                .contains("No wall")
        );
        plan.rooms[1].b.x = 4000.;
        assert!(
            plan.commands(&home, 0, &stop)
                .unwrap_err()
                .contains("overlap")
        );
    }
}
