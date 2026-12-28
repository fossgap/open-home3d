//! Correct individual openings after checking a registered sheet. The
//! measurements of the existing wall and unrelated hardware are preserved.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refit {
    #[serde(default)]
    frame: Frame,
    #[serde(default)]
    openings: Vec<Change>,
    #[serde(default)]
    fronts: Vec<Front>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Front {
    a: Point,
    b: Point,
    width: Option<f64>,
    height: f64,
    thickness: Option<f64>,
    toward: Point,
    #[serde(default)]
    settings: Joinery,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    id: Id,
    at: Option<Point>,
    width: Option<f64>,
    height: Option<f64>,
    sill: Option<f64>,
    hinge: Option<Point>,
    toward: Option<Point>,
    #[serde(default)]
    settings: serde_json::Map<String, Value>,
}

impl Refit {
    pub fn commands(&self, p: &Project, level: usize) -> Result<Vec<Command>> {
        let floor = p.levels.get(level).ok_or("Unknown floor.")?;
        if !(1..=64).contains(&(self.openings.len() + self.fronts.len())) {
            return Err("Supply 1–64 existing openings or new fitted fronts.".into());
        }
        let mut result = Vec::new();
        let mut used = std::collections::BTreeSet::new();
        for change in &self.openings {
            let id = change.id;
            let (w, o) = floor
                .opening(id)
                .ok_or_else(|| format!("Unknown opening {id}."))?;
            if !used.insert(id)
                || o.original().is_some()
                || change.settings.contains_key("original")
            {
                return Err("Use each opening once. Keep imported frames unchanged.".into());
            }
            let mut data = serde_json::to_value(&o.joinery).map_err(storage::err)?;
            data.as_object_mut()
                .unwrap()
                .extend(change.settings.clone());
            let mut settings: Joinery = serde_json::from_value(data).map_err(storage::err)?;
            let mut flip = o.flip;
            let offset = if let Some(point) = change.at {
                let (projected, distance) = w.project(self.frame.map(point)?);
                if distance > w.thickness * 0.5 + 325. {
                    return Err(format!("Place opening {id} on its existing wall {}.", w.id));
                }
                projected
            } else {
                o.offset
            };
            let width = change.width.unwrap_or(o.width);
            let height = change.height.unwrap_or(o.height);
            let sill = change.sill.unwrap_or(o.sill);
            let at = w.point(offset);
            let dir = (w.point(offset + 1.) - w.point(offset - 1.)).normalize_or_zero();
            if let Some(toward) = change.toward {
                let side = dir.perp_dot(self.frame.map(toward)? - at);
                if side.abs() < 1. {
                    return Err(format!("Choose a point on one side of opening {id}."));
                }
                flip = side < 0.;
            }
            if let Some(hinge) = change.hinge {
                if o.kind == OpeningKind::Passage
                    || o.kind == OpeningKind::Window && settings.sash == WindowSash::Fixed
                {
                    return Err(format!("Opening {id} has no hinge."));
                }
                let delta = self.frame.map(hinge)? - at;
                let along = dir.dot(delta);
                if along.abs() < 1.
                    || (along.abs() - width * 0.5).abs() > 325.
                    || dir.perp_dot(delta).abs() > 325.
                {
                    return Err(format!("Place the pivot near one jamb of opening {id}."));
                }
                settings.right = along > 0.;
            }
            if o.kind == OpeningKind::Window && settings.sash == WindowSash::Fixed {
                settings.right = false;
            }
            if (offset - o.offset).abs() > 0.001
                || width != o.width
                || height != o.height
                || sill != o.sill
            {
                result.push(Command::SetOpening {
                    id,
                    offset,
                    width,
                    height,
                    sill,
                    settings,
                    flip,
                });
            } else if o.flip != flip || o.joinery != settings {
                result.push(Command::Fit { id, settings, flip });
            }
        }
        for (index, f) in self.fronts.iter().enumerate() {
            let a = self.frame.map(f.a)?;
            let b = self.frame.map(f.b)?;
            let side = (b - a)
                .normalize_or_zero()
                .perp_dot(self.frame.map(f.toward)? - a);
            let width = f.width.unwrap_or(a.distance(b));
            if side.abs() < 1. {
                return Err(format!(
                    "fronts[{index}]: choose a point on the opening side of the fitted front."
                ));
            }
            if width > a.distance(b) {
                return Err(format!(
                    "fronts[{index}]: the opening must fit within {:.1} mm. Omit width for the full front.",
                    a.distance(b)
                ));
            }
            result.push(Command::AddFront {
                a,
                b,
                width,
                height: f.height,
                thickness: f.thickness,
                flip: side < 0.,
                settings: f.settings.clone(),
            });
        }
        if result.is_empty() {
            return Err("Those openings already have the requested settings.".into());
        }
        Ok(result)
    }
}
