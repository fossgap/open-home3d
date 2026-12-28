//! Placement heights use the same local floor coordinates as drawing and
//! clearance checks. Once placed the elevation remains independently editable.
use crate::*;

impl Item {
    /// This describes catalogue placement defaults. A saved custom preset
    /// keeps the height the author chose when it was made.
    pub fn tabletop(&self) -> bool {
        self.preset.is_none()
            && self.model.is_none()
            && matches!(
                self.kind.as_str(),
                "vinyl"
                    | "tv"
                    | "screen"
                    | "laptop"
                    | "printer"
                    | "cooktop"
                    | "microwave"
                    | "espresso"
                    | "kettle"
                    | "toaster"
                    | "board"
                    | "task-lamp"
                    | "light"
                    | "vase"
                    | "bouquet"
                    | "books"
                    | "aquarium"
            )
    }
    pub fn ceiling_drop(&self) -> bool {
        matches!(self.kind.as_str(), "soffit" | "drop-beam") && self.model.is_none()
    }
    pub fn overhead(&self) -> bool {
        self.preset.is_none()
            && self.model.is_none()
            && matches!(
                self.kind.as_str(),
                "pendant"
                    | "globe"
                    | "chandelier"
                    | "track"
                    | "flush"
                    | "dcl"
                    | "soffit"
                    | "drop-beam"
                    | "ceiling-fan"
                    | "smoke-alarm"
                    | "hanging-plant"
            )
    }
    pub fn has_work_surface(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "coffee"
                | "table"
                | "round"
                | "desk"
                | "corner-desk"
                | "corner-unit"
                | "counter"
                | "island"
                | "console"
                | "nightstand"
                | "dresser"
                | "sideboard"
                | "drawers-unit"
                | "worktop"
                | "standing"
                | "oval"
                | "tulip"
                | "trestle"
                | "bistro"
                | "bar-table"
                | "side-table"
                | "picnic"
                | "file-unit"
                | "block"
        )
    }
    pub fn supports(&self, object: &Item) -> bool {
        if self.id == object.id || !self.has_work_surface() || !self.contains(object.pos) {
            return false;
        }
        self.within_worktop(object)
    }
}
impl Room {
    pub(crate) fn ceiling_line(&self, level: &Level) -> impl Fn(Point) -> f64 + use<> {
        let (lo, hi) = bounds(self.points.iter().copied()).unwrap_or_default();
        let base = level.storey.ceiling.unwrap_or_else(|| {
            level
                .walls
                .iter()
                .filter(|w| self.boundary.contains(&w.id))
                .map(|w| w.height.max(w.end_height))
                .reduce(f64::max)
                .unwrap_or(HEIGHT)
        });
        let rise = self.slope / (hi.x - lo.x).max(1.);
        move |p: Point| base + rise * (p.x - lo.x)
    }
}
impl Level {
    pub fn support_at(&self, i: &Item) -> Option<&Item> {
        self.items
            .iter()
            .filter(|other| other.supports(i))
            .max_by(|a, b| (a.height + a.elevation).total_cmp(&(b.height + b.elevation)))
    }
    /// Stage a new ceiling on a copy so a locked light, tall door or
    /// impossible clearance cannot leave the level half adjusted.
    pub(crate) fn with_ceiling_height(&self, height: f64, align_walls: bool) -> Result<Self> {
        if !(10.0..=50_000.).contains(&height) {
            return Err("Supply a ceiling height between 10 and 50000 mm.".into());
        }
        let mut next = self.clone();
        next.storey.ceiling = Some(height);
        let old = self.storey.ceiling.unwrap_or(HEIGHT);
        if align_walls {
            for w in &mut next.walls {
                if w.fitted_front
                    || w.height == height
                    || w.end_height != w.height
                    || (w.height != old && w.height != HEIGHT)
                {
                    continue;
                }
                self.editable(w.id)?;
                if w.divider() {
                    for o in &mut w.openings {
                        self.editable(o.id)?;
                        o.height = height;
                    }
                }
                w.height = height;
                w.end_height = height;
                w.validate()?;
            }
            // Only a full-height architectural chase follows a change
            // in storey height. Preserve lower and free-standing boxing.
            for item in &mut next.items {
                if item.kind == "chase"
                    && item.model.is_none()
                    && item.preset.is_none()
                    && item.elevation == 0.
                    && item.height != height
                    && (item.height - self.ceiling_at(item.pos)).abs() < 0.01
                    && self
                        .rooms
                        .iter()
                        .any(|r| r.contains(item.pos) && !r.outdoor && r.slope == 0.)
                {
                    self.editable(item.id)?;
                    item.height = height;
                }
            }
        }
        // Move beams and soffits before anything suspended from their underside.
        // Leave deliberately lowered items and fixtures outdoors alone.
        for structural in [true, false] {
            for (index, item) in self.items.iter().enumerate() {
                if !item.overhead() || item.ceiling_drop() != structural {
                    continue;
                }
                let Some(plane) = self.overhead_plane(item) else {
                    continue;
                };
                if (item.elevation + item.height - plane).abs() > 0.01 {
                    continue;
                }
                let target = next
                    .overhead_plane(item)
                    .ok_or("Missing support for a ceiling fixture.")?;
                let elevation = target - item.height;
                if (elevation - item.elevation).abs() < 0.01 {
                    continue;
                }
                self.editable(item.id)?;
                if item.group.is_some() || elevation < 0. {
                    return Err(format!(
                        "Check the clearance and group of ceiling fixture {}.",
                        item.id
                    ));
                }
                next.items[index].elevation = elevation;
            }
        }
        // An unchanged tall item can still become obstructed by a newly
        // lowered ceiling. Report the first new conflict, excluding outdoors.
        let low = height + self.rooms.iter().map(|r| r.slope).fold(0., f64::min);
        for (prior, item) in self.items.iter().zip(&next.items) {
            if item.elevation + item.height <= low {
                continue;
            }
            if let Some(room) = self.rooms.iter().find(|r| r.contains(item.room_point()))
                && !room.outdoor
                && room.ceiling.is_some()
                && prior.elevation + prior.height <= room.ceiling_line(self)(item.pos) + 0.01
                && item.elevation + item.height > room.ceiling_line(&next)(item.pos) + 0.01
            {
                return Err(format!(
                    "Lower or resize {} (id {}) before changing the ceiling.",
                    item.name, item.id
                ));
            }
        }
        Ok(next)
    }
    pub fn ceiling_at(&self, p: Point) -> f64 {
        self.rooms
            .iter()
            .find(|r| r.contains(p))
            .map_or(self.storey.ceiling.unwrap_or(HEIGHT), |r| {
                r.ceiling_line(self)(p)
            })
    }
    /// Underside of the actual ceiling or the lowest downstand at the
    /// mounting point. An unroofed terrace has no mounting surface.
    pub(crate) fn overhead_plane(&self, item: &Item) -> Option<f64> {
        let room = self.rooms.iter().find(|r| r.contains(item.pos))?;
        room.ceiling.as_ref()?;
        let ceiling = room.ceiling_line(self)(item.pos);
        if item.ceiling_drop() {
            return Some(ceiling);
        }
        Some(
            self.items
                .iter()
                .filter(|other| {
                    other.ceiling_drop() && other.id != item.id && other.contains(item.pos)
                })
                .map(|i| i.elevation)
                .fold(ceiling, f64::min),
        )
    }
    pub(crate) fn drop_height(&self, i: &Item) -> f64 {
        if i.overhead() {
            let plane = self
                .overhead_plane(i)
                .unwrap_or_else(|| self.ceiling_at(i.pos));
            return (plane - i.height).max(0.);
        }
        if i.tabletop() {
            return self.support_at(i).map_or(0., |s| s.elevation + s.height);
        }
        i.elevation
    }
    pub(crate) fn moved_height(&self, i: &Item, delta: Point) -> f64 {
        if i.group.is_none()
            && (i.tabletop() || i.overhead())
            && (i.elevation - self.drop_height(i)).abs() < 0.01
        {
            let mut probe = i.clone();
            probe.pos += delta;
            return self.drop_height(&probe);
        }
        i.elevation
    }
}
