//! Non-destructive walk-through check for both imported and drawn stairs.
//! Simulate the visitor instead of inferring access from bounding boxes.
use super::*;
use serde::{Serialize, Serializer};

// The model uses zero-based level indices. The command line numbers floors from 1.
fn level_number<S: Serializer>(index: &usize, s: S) -> std::result::Result<S::Ok, S::Error> {
    (index + 1).serialize(s)
}

#[derive(Clone, Debug, Serialize)]
pub struct StairAccess {
    pub item: Id,
    #[serde(serialize_with = "level_number")]
    pub lower: usize,
    #[serde(serialize_with = "level_number")]
    pub upper: usize,
    pub measured: bool,
    pub blocked: Option<WalkStop>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WalkStop {
    #[serde(serialize_with = "level_number")]
    pub level: usize,
    pub position_mm: Point,
    pub elevation_mm: f64,
    pub descending: bool,
}

impl Project {
    /// Follow the centreline of each visible link in both directions. This
    /// does not alter any furniture or open doors along the way.
    pub fn stair_access(&self) -> Vec<StairAccess> {
        let links = self.stairways();
        if links.is_empty() {
            return vec![];
        }
        let cuts = self.walking_cuts();
        links
            .iter()
            .map(|s| StairAccess {
                item: s.item,
                lower: s.lower,
                upper: s.upper,
                measured: s.measured(),
                blocked: s.first_stop(self, &links, &cuts),
            })
            .collect()
    }
}

impl Stairway {
    fn stations(&self) -> Vec<(Point, f64)> {
        if self.measured() {
            return self.walk_path().collect();
        }
        if let Some(s) = self.path.spiral() {
            return (0..=135)
                .map(|k| {
                    let t = k as f64 / 135.;
                    (self.world(s.at(t, 0.5)), t)
                })
                .collect();
        }
        let mut out = vec![];
        for (index, r) in self.path.runs.iter().enumerate() {
            let at = r.first as f64 / self.path.steps as f64;
            if index > 0
                && let Some((mid, _)) = self.path.landing
            {
                let prev = self.path.runs[index - 1];
                let half = self.path.width * 0.5;
                // The visitor turns on a level platform, not on the
                // inside edge of a step that belongs to the lower run.
                for corner in [prev.end + prev.dir() * half, mid, r.start - r.dir() * half] {
                    out.push((self.world(corner), at));
                }
            }
            out.push((self.world(r.start), at));
            out.push((
                self.world(r.end),
                (r.first + r.count) as f64 / self.path.steps as f64,
            ));
        }
        out
    }

    fn first_stop(&self, p: &Project, links: &[Self], cuts: &ThroughCuts) -> Option<WalkStop> {
        let mut stations = self.stations();
        let delta = if self.measured() { 45. } else { 180. };
        let gate = |level| {
            let (at, inward) = self.end(level);
            at - inward * delta
        };
        let start = gate(self.lower);
        stations.push((gate(self.upper), 1.));
        let base = p.levels[self.lower].elevation;
        let rise = p.levels[self.upper].elevation - base;
        let (mut level, mut pos, mut feet) = (self.lower, start, base);
        let returning = stations.iter().rev().skip(1).copied().chain([(start, 0.)]);
        for (i, (goal, t)) in stations.iter().copied().chain(returning).enumerate() {
            (level, pos, feet) =
                p.walk_at_height(links, (level, pos, Some(feet)), goal - pos, cuts);
            if pos.distance(goal) > 1. || (base + rise * t - feet).abs() > 1. {
                return Some(WalkStop {
                    level,
                    position_mm: pos,
                    elevation_mm: feet,
                    descending: i >= stations.len(),
                });
            }
        }
        None
    }
}
