//! Object visibility is independent of layer visibility. Keep flags on
//! the objects so renumbering, duplicating a storey and undo all carry them.
use super::*;
use std::borrow::Cow;

impl Level {
    // Keep host locks and visibility together. Pointer feedback for a large
    // selection should not need a full scan for each individual ID.
    fn visibility(&self) -> impl Iterator<Item = (Id, usize, bool, bool)> + '_ {
        self.walls
            .iter()
            .flat_map(|w| {
                std::iter::once((w.id, 0, w.hidden, w.locked)).chain(
                    w.openings
                        .iter()
                        .map(|o| (o.id, 0, w.hidden || o.hidden, w.locked)),
                )
            })
            .chain(self.rooms.iter().map(|r| (r.id, 0, r.hidden, false)))
            .chain(self.items.iter().map(|i| (i.id, 1, i.hidden, i.locked)))
            .chain(self.notes.iter().map(|n| (n.id, 2, n.hidden, false)))
    }

    pub fn editable(&self, id: Id) -> Result<()> {
        self.check_editable(1, |key| key == id)
    }

    pub(crate) fn check_editable(
        &self,
        mut remaining: usize,
        selected: impl Fn(Id) -> bool,
    ) -> Result<()> {
        for (id, layer, hidden, locked) in self.visibility() {
            if !selected(id) {
                continue;
            }
            if hidden || locked || self.layers[layer].hidden || self.layers[layer].locked {
                return Err("Unlock and show this object and layer first".into());
            }
            remaining -= 1;
            if remaining == 0 {
                return Ok(());
            }
        }
        if remaining != 0 {
            return Err("Unknown object".into());
        }
        Ok(())
    }

    /// Does not include the level ID or the tracing image.
    pub fn visible_ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.visibility().filter_map(|(id, layer, hidden, _)| {
            (!hidden
                && !self.layers[layer].hidden
                && !(layer == 2
                    && self.services_hidden
                    && self.notes.iter().any(|n| n.id == id && n.technical())))
            .then_some(id)
        })
    }

    /// Includes openings concealed by their host wall, ignores layer switches.
    pub fn hidden_ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.visibility()
            .filter_map(|(id, _, hidden, _)| hidden.then_some(id))
    }

    pub fn object_hidden(&self, id: Id) -> bool {
        self.hidden_ids().any(|key| key == id)
    }

    /// Visibility never unlocks geometry or changes the layer switches.
    /// Furniture groups travel together, like selection and movement. A wall
    /// hides its fittings implicitly. Restoring it respects their own switches.
    pub fn set_hidden(&mut self, ids: &[Id], hidden: bool) -> Result<()> {
        let ids: BTreeSet<_> = ids.iter().copied().collect();
        if self
            .visibility()
            .filter(|(id, _, _, _)| ids.contains(id))
            .count()
            != ids.len()
        {
            return Err("Unknown object".into());
        }
        let groups: BTreeSet<_> = self
            .items
            .iter()
            .filter(|i| ids.contains(&i.id))
            .filter_map(|i| i.group)
            .collect();
        for item in &mut self.items {
            if ids.contains(&item.id) || item.group.is_some_and(|g| groups.contains(&g)) {
                item.hidden = hidden;
            }
        }
        for wall in &mut self.walls {
            if ids.contains(&wall.id) {
                wall.hidden = hidden;
            }
            for opening in &mut wall.openings {
                if ids.contains(&opening.id) {
                    opening.hidden = hidden;
                    if !hidden {
                        wall.hidden = false;
                    }
                }
            }
        }
        for room in &mut self.rooms {
            if ids.contains(&room.id) {
                room.hidden = hidden;
            }
        }
        for note in &mut self.notes {
            if ids.contains(&note.id) {
                note.hidden = hidden;
            }
        }
        Ok(())
    }

    fn remove_hidden(&mut self) {
        self.items.retain(|i| !i.hidden);
        self.rooms.retain(|r| !r.hidden);
        self.notes
            .retain(|n| !n.hidden && !(self.services_hidden && n.technical()));
        self.walls.retain(|w| !w.hidden);
        for w in &mut self.walls {
            w.openings.retain(|o| !o.hidden);
        }
    }
}

impl Project {
    /// A read-only view for drawing, picking, visiting and visual exports.
    /// Preserve the underlying construction for editing, validation, cost
    /// estimates and file saves. The common all-visible case borrows in place.
    pub fn for_display(&self) -> Cow<'_, Self> {
        if !self
            .levels
            .iter()
            .any(|l| l.hidden_ids().next().is_some() || l.services_hidden && l.has_services())
        {
            return Cow::Borrowed(self);
        }
        let mut view = self.clone();
        for level in &mut view.levels {
            level.remove_hidden();
        }
        Cow::Owned(view)
    }
}
