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
    pub fn ceiling_at(&self, p: Point) -> f64 {
        self.rooms
            .iter()
            .find(|r| r.contains(p))
            .map_or(self.storey.ceiling.unwrap_or(HEIGHT), |r| {
                r.ceiling_line(self)(p)
            })
    }
    /// Underside of the actual ceiling or the lower soffit at the
    /// mounting point. An unroofed terrace has no mounting surface.
    pub(crate) fn overhead_plane(&self, item: &Item) -> Option<f64> {
        let room = self.rooms.iter().find(|r| r.contains(item.pos))?;
        room.ceiling.as_ref()?;
        let ceiling = room.ceiling_line(self)(item.pos);
        if item.kind == "soffit" {
            return Some(ceiling);
        }
        Some(
            self.items
                .iter()
                .filter(|other| {
                    other.kind == "soffit" && other.id != item.id && other.contains(item.pos)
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
