//! Routes are drawing annotations. Pins follow moved devices. They do
//! not imply a verified physical circuit or plumbing design.
use super::*;

#[derive(Deserialize)]
#[serde(untagged)]
enum Pin {
    Item(Id),
    At(Point),
}
impl Pin {
    fn resolve(&self, l: &Level, frame: &Frame) -> Result<(Point, Option<Id>)> {
        match self {
            Pin::Item(id) => l
                .item(*id)
                .map(|i| (i.pos, Some(*id)))
                .ok_or_else(|| format!("Expected an installed fixture ID, got {id}.")),
            Pin::At(p) => Ok((frame.map(*p)?, None)),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    name: String,
    system: Service,
    color: Option<Paint>,
    from: Pin,
    to: Pin,
    #[serde(default)]
    via: Vec<Point>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reroute {
    id: Id,
    via: Vec<Point>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Keynote {
    at: Point,
    code: String,
    text: String,
    color: Option<Paint>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connections {
    #[serde(default)]
    frame: Frame,
    #[serde(default)]
    routes: Vec<Route>,
    #[serde(default)]
    reroute: Vec<Reroute>,
    #[serde(default)]
    keynotes: Vec<Keynote>,
}
impl Connections {
    pub fn commands(&self, p: &Project, level: usize, stop: &AtomicBool) -> Result<Vec<Command>> {
        let l = p.levels.get(level).ok_or("Unknown level")?;
        if !(1..=64).contains(&(self.routes.len() + self.reroute.len() + self.keynotes.len())) {
            return Err("Use 1–64 service routes, revisions or keynotes.".into());
        }
        let mut edits = vec![];
        for (i, update) in self.reroute.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            if self.reroute[..i].iter().any(|prior| prior.id == update.id) {
                return Err("Revise each service line only once per batch.".into());
            }
            if update.via.len() > 32 {
                return Err(format!("Use up to 32 bends in reroute[{i}]."));
            }
            edits.push(Command::Reroute {
                id: update.id,
                via: update
                    .via
                    .iter()
                    .map(|&v| self.frame.map(v))
                    .collect::<Result<_>>()?,
            });
        }
        for (i, r) in self.routes.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            let (a, from) = r
                .from
                .resolve(l, &self.frame)
                .map_err(|why| format!("routes[{i}].from: {why}"))?;
            let (b, to) =
                r.to.resolve(l, &self.frame)
                    .map_err(|why| format!("routes[{i}].to: {why}"))?;
            if r.via.len() > 32 {
                return Err(format!("Use up to 32 bends in routes[{i}]."));
            }
            let mut points = vec![a];
            for v in &r.via {
                points.push(self.frame.map(*v)?);
            }
            points.push(b);
            points.dedup_by(|a, b| a.distance(*b) < 0.01);
            if points.len() < 2 {
                return Err(format!("Use two different endpoints for routes[{i}]."));
            }
            edits.push(Command::Connect {
                name: r.name.clone(),
                system: r.system,
                color: r.color,
                points,
                from,
                to,
            });
        }
        for key in &self.keynotes {
            edits.push(Command::Keynote {
                at: self.frame.map(key.at)?,
                code: key.code.clone(),
                text: key.text.clone(),
                color: key.color,
            });
        }
        Ok(edits)
    }
}
