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
        let ellipse = matches!(
            self.kind.as_str(),
            "round" | "oval" | "tulip" | "bistro" | "side-table"
        );
        let depth = if self.kind == "picnic" {
            self.depth * 0.506
        } else {
            self.depth
        };
        let scale = pt(self.width, depth) * 0.5;
        let fits = |q: Point| {
            let p = self.local(q) / scale;
            if ellipse {
                p.length_squared() <= 1.00001
            } else {
                p.abs().max_element() <= 1.00001
            }
        };
        object.points().into_iter().all(fits)
    }
}
impl Room {
    pub(crate) fn ceiling_line(&self, level: &Level) -> impl Fn(Point) -> f64 + use<> {
        let (lo, hi) = bounds(self.points.iter().copied()).unwrap_or_default();
        let base = level
            .walls
            .iter()
            .filter(|w| self.boundary.contains(&w.id))
            .map(|w| w.height)
            .reduce(f64::max)
            .unwrap_or(HEIGHT);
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
            .find(|r| inside(p, &r.points))
            .map_or(HEIGHT, |r| r.ceiling_line(self)(p))
    }
    pub(crate) fn drop_height(&self, i: &Item) -> f64 {
        if i.overhead() {
            return (self.ceiling_at(i.pos) - i.height).max(0.);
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
