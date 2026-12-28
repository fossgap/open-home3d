//! Named room alternatives live in the room. A saved item keeps its project
//! ID, so a change of layout cannot quietly move it back from another room.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomLayout {
    pub name: String,
    pub floor: Surface,
    pub ceiling: Option<Surface>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub walls: BTreeMap<Id, Surface>,
    /// Coordinates at capture. Translate with the room without stretching
    /// purchased furniture on a resize. A whole-room rotation turns it too.
    pub anchor: Point,
    pub turn: f64,
    pub items: Arc<Vec<Item>>,
}

fn furniture(i: &Item) -> bool {
    !matches!(
        i.kind.as_str(),
        "stairs"
            | "roof"
            | "balcony"
            | "pillar"
            | "post"
            | "beam"
            | "stair-rail"
            | "cornice"
            | "guardrail"
            | "privacy-screen"
            | "soffit"
            | "drop-beam"
            | "curb"
            | "chase"
            | "downpipe"
            | "drain"
            | "tap"
            | "dcl"
            | "wall-light-point"
            | "hob-outlet"
            | "shutter-feed"
            | "data-outlet"
            | "cable-outlet"
            | "panel-cabinet"
    )
}

fn label(name: &str) -> Result<&str> {
    let s = name.trim();
    if s.is_empty() || s.chars().count() > 80 || s.chars().any(char::is_control) {
        return Err("Use a layout name with 1 to 80 characters.".into());
    }
    Ok(s)
}

impl RoomLayout {
    pub fn capture(l: &Level, id: Id, name: &str) -> Result<Self> {
        let r = l.room(id).ok_or("Select a room first.")?;
        let items = l
            .items
            .iter()
            .filter(|i| furniture(i) && r.contains(i.pos))
            .cloned()
            .collect::<Vec<_>>();
        let groups = items.iter().filter_map(|i| i.group).collect::<HashSet<_>>();
        if !groups.is_empty()
            && l.items.iter().any(|i| {
                i.group.is_some_and(|g| groups.contains(&g))
                    && (!furniture(i) || !r.contains(i.pos))
            })
        {
            return Err("Keep a group in one room or ungroup it first.".into());
        }
        Ok(Self {
            name: label(name)?.to_owned(),
            floor: r.surface.clone(),
            ceiling: r.ceiling.clone(),
            walls: r
                .boundary
                .iter()
                .filter_map(|&id| {
                    let w = l.wall(id)?;
                    Some((id, r.wall_finish(w).clone()))
                })
                .collect(),
            anchor: r.center(),
            turn: 0.,
            items: Arc::new(items),
        })
    }
    pub fn placed(&self, r: &Room) -> Vec<Item> {
        let center = r.center();
        let delta = center - self.anchor;
        self.items
            .iter()
            .map(|original| {
                let mut item = original.clone();
                if self.turn == 0. {
                    item.pos += delta;
                } else {
                    item.pos = center + rotate(item.pos - self.anchor, self.turn.to_radians());
                    item.angle = (item.angle + self.turn).rem_euclid(360.);
                }
                item
            })
            .collect()
    }
    pub fn cost(&self) -> f64 {
        self.items.iter().map(|i| i.price).sum()
    }
    pub fn same_contents(&self, other: &Self, r: &Room) -> bool {
        self.floor == other.floor
            && self.ceiling == other.ceiling
            && self.walls == other.walls
            && self.items.len() == other.items.len()
            && {
                let mut a = self.placed(r);
                let mut b = other.placed(r);
                a.sort_by_key(|i| i.id);
                b.sort_by_key(|i| i.id);
                a == b
            }
    }
}

impl Room {
    pub const MAX_LAYOUTS: usize = 32;
    pub(crate) fn layouts_valid(&self, next: Id, surface: &impl Fn(&Surface) -> bool) -> bool {
        if self.layouts.is_empty() {
            return true;
        }
        let mut names = HashSet::new();
        self.layouts.len() <= Self::MAX_LAYOUTS
            && self.layouts.iter().all(|layout| {
                let mut ids = HashSet::new();
                label(&layout.name) == Ok(&layout.name)
                    && names.insert(layout.name.to_lowercase())
                    && valid(layout.anchor)
                    && (0.0..360.).contains(&layout.turn)
                    && surface(&layout.floor)
                    && layout
                        .walls
                        .iter()
                        .all(|(id, s)| self.boundary.contains(id) && surface(s))
                    && layout.ceiling.as_ref().is_none_or(surface)
                    && layout.items.len() <= 20_000
                    && layout
                        .items
                        .iter()
                        .all(|i| furniture(i) && (1..next).contains(&i.id) && ids.insert(i.id))
                    && layout
                        .items
                        .iter()
                        .filter_map(|i| i.group)
                        .all(|g| (1..next).contains(&g) && !ids.contains(&g))
            })
    }

    pub fn free_layout_name(&self, base: &str) -> String {
        let mut s = base.to_owned();
        let mut n = 2;
        while self
            .layouts
            .iter()
            .any(|a| a.name.to_lowercase() == s.to_lowercase())
        {
            s = format!("{base} ({n})");
            n += 1;
        }
        s
    }
    pub fn rename_layout(&mut self, old: &str, new: &str) -> Result<()> {
        let new = label(new)?;
        if self
            .layouts
            .iter()
            .any(|a| a.name != old && a.name.to_lowercase() == new.to_lowercase())
        {
            return Err("This room already has a layout with that name.".into());
        }
        self.layouts
            .iter_mut()
            .find(|a| a.name == old)
            .ok_or("Layout not found.")?
            .name = new.into();
        Ok(())
    }
}

impl Project {
    pub fn save_layout(&mut self, level: usize, id: Id, name: &str) -> Result<()> {
        let floor = self.levels.get(level).ok_or("Unknown level")?;
        let layout = RoomLayout::capture(floor, id, name)?;
        self.store_layout(level, id, layout)
    }

    /// The assistant may have allocated additional IDs in another proposal
    /// based on this exact revision. Reserve those IDs even if the user
    /// chooses the variant containing fewer pieces.
    pub fn store_layout(&mut self, level: usize, id: Id, layout: RoomLayout) -> Result<()> {
        let l = self.levels.get_mut(level).ok_or("Unknown level")?;
        l.editable(id)?;
        if l.layers[1].hidden {
            return Err("Show the furniture layer first.".into());
        }
        let r = l
            .rooms
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or("Select a room first.")?;
        if r.layouts.len() >= Room::MAX_LAYOUTS {
            return Err("A room can hold up to 32 layouts.".into());
        }
        label(&layout.name)?;
        if r.layouts
            .iter()
            .any(|a| a.name.to_lowercase() == layout.name.to_lowercase())
        {
            return Err("This room already has a layout with that name.".into());
        }
        let max = layout
            .items
            .iter()
            .flat_map(|i| std::iter::once(i.id).chain(i.group))
            .max()
            .unwrap_or(0);
        r.layouts.push(layout);
        let previous = self.next_id;
        self.next_id = self.next_id.max(max.saturating_add(1));
        if let Err(message) = self.validate().and_then(|_| storage::check_space(self)) {
            self.next_id = previous;
            self.levels[level]
                .rooms
                .iter_mut()
                .find(|r| r.id == id)
                .unwrap()
                .layouts
                .pop();
            return Err(message);
        }
        Ok(())
    }

    pub fn with_layout(&self, level: usize, id: Id, name: &str, finishes: bool) -> Result<Self> {
        let l = self.levels.get(level).ok_or("Unknown level")?;
        let r = l.room(id).ok_or("Select a room first.")?;
        if l.layers[1].hidden
            || l.layers[1].locked
            || l.layers[0].hidden
            || (finishes && l.layers[0].locked)
        {
            return Err("Show and unlock the destination layer first".into());
        }
        let layout = r
            .layouts
            .iter()
            .find(|a| a.name == name)
            .ok_or("Layout not found.")?;
        let current = RoomLayout::capture(l, id, "Current")?;
        let mut replacements = layout
            .placed(r)
            .into_iter()
            .map(|i| (i.id, i))
            .collect::<BTreeMap<_, _>>();
        if replacements.values().any(|i| !r.contains(i.pos)) {
            return Err("The room has changed shape. Some saved pieces no longer fit.".into());
        }
        let affected = current.items.iter().map(|i| i.id).collect::<HashSet<_>>();
        let protected = current
            .items
            .iter()
            .filter(|i| i.locked)
            .filter_map(|i| i.group)
            .collect::<HashSet<_>>();
        let groups = replacements
            .values()
            .filter_map(|i| i.group)
            .collect::<HashSet<_>>();
        let mut items = Vec::with_capacity(l.items.len());
        for i in &l.items {
            if !affected.contains(&i.id) {
                if replacements.contains_key(&i.id) || i.group.is_some_and(|g| groups.contains(&g))
                {
                    return Err("A saved piece or group is now in another room.".into());
                }
                items.push(i.clone());
                continue;
            }
            let mut replacement = replacements.remove(&i.id);
            if let Some(new) = &mut replacement {
                new.locked = i.locked;
            }
            if i.locked || i.group.is_some_and(|g| protected.contains(&g)) {
                // Keep locked additions as well as matching members of old layouts.
                if replacement.as_ref().is_some_and(|new| new != i) {
                    return Err(
                        "Unlock the changed piece or group before restoring this layout.".into(),
                    );
                }
                items.push(i.clone());
            } else if let Some(item) = replacement {
                items.push(item);
            }
        }
        for item in layout.items.iter() {
            if let Some(item) = replacements.remove(&item.id) {
                items.push(item);
            }
        }
        let mut draft = self.clone();
        let dst = &mut draft.levels[level];
        dst.items = items;
        if finishes {
            let target = dst.rooms.iter_mut().find(|r| r.id == id).unwrap();
            target.surface.clone_from(&layout.floor);
            target.ceiling.clone_from(&layout.ceiling);
            for (&wall, value) in &layout.walls {
                if current.walls.get(&wall) != Some(value) {
                    dst.finish_in_room(wall, id, value.clone())?;
                }
            }
        }
        draft.validate()?;
        Ok(draft)
    }
}
