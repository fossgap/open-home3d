//! Multi-object edits are computed from the original geometry. A joint,
//! grouped item or fitted opening must never move twice during one gesture.
use crate::*;
use std::collections::BTreeSet;

impl Level {
    fn editable_set(&self, ids: &[Id]) -> Result<BTreeSet<Id>> {
        let mut selected = ids.iter().copied().collect::<BTreeSet<_>>();
        let groups = self
            .items
            .iter()
            .filter(|i| selected.contains(&i.id))
            .filter_map(|i| i.group)
            .collect::<BTreeSet<_>>();
        selected.extend(
            self.items
                .iter()
                .filter(|i| i.group.is_some_and(|g| groups.contains(&g)))
                .map(|i| i.id),
        );
        self.check_editable(selected.len(), |id| selected.contains(&id))?;
        Ok(selected)
    }

    fn deletion_set(&self, ids: &[Id]) -> Result<BTreeSet<Id>> {
        let ids = self.editable_set(ids)?;
        if self.rooms.iter().any(|r| {
            ids.contains(&r.id)
                && !r.boundary.is_empty()
                && !r.boundary.iter().any(|id| ids.contains(id))
        }) {
            return Err("Remove a boundary wall to open this room".into());
        }
        Ok(ids)
    }

    /// Keep inspector actions consistent with group, layer and boundary checks.
    pub fn can_delete_selection(&self, ids: &[Id]) -> bool {
        !ids.is_empty() && self.deletion_set(ids).is_ok()
    }

    /// Check the same constraints as a drag without cloning or moving the home.
    pub fn can_move_selection(&self, ids: &[Id]) -> bool {
        self.moving_set(ids).is_ok()
    }

    fn moving_set(&self, ids: &[Id]) -> Result<(BTreeSet<Id>, Vec<&Wall>)> {
        let ids = self.editable_set(ids)?;
        if self
            .rooms
            .iter()
            .any(|r| ids.contains(&r.id) && r.boundary.iter().any(|id| !ids.contains(id)))
        {
            return Err("Move a boundary wall to resize this room".into());
        }
        let moving: Vec<_> = self.walls.iter().filter(|w| ids.contains(&w.id)).collect();
        if self.walls.iter().any(|w| {
            w.locked
                && moving
                    .iter()
                    .any(|other| other.moves_joint(w.a, None) || other.moves_joint(w.b, None))
        }) {
            return Err("A joined wall is locked".into());
        }
        Ok((ids, moving))
    }
}

impl Project {
    pub fn move_selection(&mut self, level: usize, ids: &[Id], delta: Point) -> Result<()> {
        self.transform_selection(level, ids, delta, 0.)
    }

    pub fn rotate_selection(&mut self, level: usize, ids: &[Id], degrees: f64) -> Result<()> {
        self.transform_selection(level, ids, Point::ZERO, degrees)
    }

    fn transform_selection(
        &mut self,
        level: usize,
        ids: &[Id],
        delta: Point,
        degrees: f64,
    ) -> Result<()> {
        let l = self.levels.get(level).ok_or("Unknown level")?;
        let (ids, moving) = l.moving_set(ids)?;
        let center = if degrees != 0. {
            let footprint = l
                .rooms
                .iter()
                .filter(|r| ids.contains(&r.id))
                .flat_map(|r| r.points.iter().copied())
                .chain(
                    l.walls
                        .iter()
                        .filter(|w| ids.contains(&w.id))
                        .flat_map(|w| w.spans().flat_map(|(a, b)| [a, b])),
                )
                .chain(
                    l.notes
                        .iter()
                        .filter(|n| ids.contains(&n.id))
                        .flat_map(|n| n.vertices()),
                )
                .chain(
                    l.items
                        .iter()
                        .filter(|i| ids.contains(&i.id))
                        .flat_map(Item::points),
                );
            let (lo, hi) = bounds(footprint).ok_or("Select a wall to rotate its openings.")?;
            (lo + hi) / 2.
        } else {
            Point::ZERO
        };
        let transform = |p: Point| {
            if degrees == 0. {
                p + delta
            } else {
                center + rotate(p - center, degrees.to_radians())
            }
        };
        let mut draft = self.clone();
        let dst = &mut draft.levels[level];
        for r in &mut dst.rooms {
            if ids.contains(&r.id) {
                for layout in &mut r.layouts {
                    layout.turn = (layout.turn + degrees).rem_euclid(360.);
                }
                for p in r.vertices_mut() {
                    *p = transform(*p);
                }
            }
        }
        for (original, w) in l.walls.iter().zip(&mut dst.walls) {
            let joined =
                |p| ids.contains(&w.id) || moving.iter().any(|other| other.moves_joint(p, None));
            let (a, b) = (joined(w.a), joined(w.b));
            if a {
                w.a = transform(w.a);
            }
            if b {
                w.b = transform(w.b);
            }
            if !ids.contains(&w.id) {
                for o in &mut w.openings {
                    if ids.contains(&o.id) {
                        if degrees != 0. {
                            return Err("Select a wall to rotate its openings.".into());
                        }
                        let len = original.length();
                        let x = original.project(original.point(o.offset) + delta).0;
                        o.offset = x.clamp(o.width / 2., len - o.width / 2.);
                    }
                }
            }
        }
        for n in &mut dst.notes {
            if ids.contains(&n.id) {
                if let Some(link) = &mut n.connection {
                    if link.from.is_some_and(|id| !ids.contains(&id)) {
                        link.from = None;
                    }
                    if link.to.is_some_and(|id| !ids.contains(&id)) {
                        link.to = None;
                    }
                    for p in &mut link.via {
                        *p = transform(n.pos + *p) - transform(n.pos);
                    }
                }
                n.pos = transform(n.pos);
                if let Some(end) = &mut n.end {
                    *end = transform(*end);
                } else if degrees != 0. {
                    n.style.angle = (n.style.angle + degrees).rem_euclid(360.);
                }
            }
        }
        let mut supported = vec![];
        for (k, i) in dst.items.iter_mut().enumerate() {
            if ids.contains(&i.id) {
                if i.group.is_none()
                    && (i.tabletop() || i.overhead())
                    && (l.drop_height(i) - i.elevation).abs() < 0.01
                {
                    supported.push(k);
                }
                i.pos = transform(i.pos);
                if degrees != 0. {
                    i.angle = (i.angle + degrees).rem_euclid(360.);
                }
            }
        }
        if !moving.is_empty() {
            draft.detect_rooms(level)?;
        }
        let dst = &mut draft.levels[level];
        for k in supported {
            dst.items[k].elevation = dst.drop_height(&dst.items[k]);
        }
        draft.validate()?;
        *self = draft;
        Ok(())
    }

    pub fn delete_selection(&mut self, level: usize, ids: &[Id]) -> Result<()> {
        let l = self.levels.get(level).ok_or("Unknown level")?;
        let ids = l.deletion_set(ids)?;
        let mut draft = self.clone();
        let dst = &mut draft.levels[level];
        dst.items.retain(|i| !ids.contains(&i.id));
        dst.walls.retain(|w| !ids.contains(&w.id));
        dst.notes.retain(|n| !ids.contains(&n.id));
        dst.rooms.retain(|r| !ids.contains(&r.id));
        for w in &mut dst.walls {
            w.openings.retain(|o| !ids.contains(&o.id));
        }
        if dst.walls.len() != l.walls.len() {
            draft.detect_rooms(level)?;
        }
        draft.validate()?;
        *self = draft;
        Ok(())
    }
}
