//! Presets and floor templates travel as ordinary editable .oh3d archives.
//! Bringing in a piece copies only the assets used by that piece.
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

impl Item {
    pub fn library_key(&self) -> &str {
        self.preset.as_deref().unwrap_or(&self.kind)
    }
    pub(crate) fn neutral(&self) -> Self {
        Self {
            id: 0,
            pos: Point::ZERO,
            angle: 0.,
            group: None,
            locked: false,
            hidden: false,
            preset: None,
            ..self.clone()
        }
    }
}
impl Project {
    /// Capture the finish, dimensions and model without a placement.
    pub fn remember(&mut self, item: &Item) -> Result<String> {
        let mut preset = item.neutral();
        let fingerprint = storage::digest(&serde_json::to_vec(&preset).map_err(storage::err)?);
        let key = format!("preset-{fingerprint}");
        preset.preset = Some(key.clone());
        if let Some(existing) = self.custom.iter().find(|i| i.neutral() == preset.neutral()) {
            return Ok(existing.library_key().to_string());
        }
        if self.custom.len() >= 5000 {
            return Err("The custom catalogue is full.".into());
        }
        self.custom.push(preset);
        Ok(key)
    }
    fn copy_assets<'a>(
        &mut self,
        source: &Project,
        keys: impl Iterator<Item = &'a String>,
    ) -> Result<()> {
        for key in keys.collect::<BTreeSet<_>>() {
            let asset = source.assets.get(key).ok_or("Missing source asset.")?;
            self.assets
                .entry(key.clone())
                .or_insert_with(|| asset.clone());
        }
        if self.assets.values().map(|a| a.bytes.len()).sum::<usize>() > storage::PROJECT_LIMIT {
            return Err("The combined assets exceed the project size limit.".into());
        }
        Ok(())
    }
    pub fn import_catalogue(&mut self, source: &Project) -> Result<usize> {
        source.validate()?;
        let initial = self.custom.len();
        let swatches = self.swatches.len();
        let candidates = source.custom.iter().chain(
            source
                .levels
                .iter()
                .flat_map(|l| l.items.iter().chain(l.fittings())),
        );
        let mut known: BTreeSet<_> = self
            .custom
            .iter()
            .map(|i| serde_json::to_string(&i.neutral()).unwrap())
            .collect();
        let mut keys = vec![];
        for item in candidates {
            let mut preset = item.neutral();
            let text = serde_json::to_string(&preset).map_err(storage::err)?;
            if !known.insert(text.clone()) {
                continue;
            }
            preset.preset = Some(format!("preset-{}", storage::digest(text.as_bytes())));
            keys.extend(item.asset_keys());
            if self.custom.len() >= 5000 {
                return Err("The catalogue exceeds 5,000 pieces.".into());
            }
            self.custom.push(preset);
        }
        for s in &source.swatches {
            if !self.swatches.contains(s) {
                if self.swatches.len() >= 4096 {
                    return Err("The material library is full.".into());
                }
                keys.extend(s.surface.asset_keys());
                self.swatches.push(s.clone());
            }
        }
        self.copy_assets(source, keys.into_iter())?;
        if self.custom.len() == initial && self.swatches.len() == swatches {
            return Err("No new furniture or materials in this catalogue.".into());
        }
        Ok(self.custom.len() - initial)
    }
    pub fn catalogue(&self) -> Result<Project> {
        if self.custom.is_empty() && self.swatches.is_empty() {
            return Err("Save a piece or finish to the custom library first.".into());
        }
        let mut library = Self::blank();
        library.name = format!("{} furniture", self.name);
        library.copy_assets(self, self.custom.iter().flat_map(|i| i.asset_keys()))?;
        library.custom = self.custom.clone();
        library.copy_assets(
            self,
            self.swatches.iter().flat_map(|s| s.surface.asset_keys()),
        )?;
        library.swatches.clone_from(&self.swatches);
        library.validate()?;
        Ok(library)
    }
    pub fn import_floor(&mut self, source: &Project, idx: usize, elevation: f64) -> Result<usize> {
        source.validate()?;
        let l = source.levels.get(idx).ok_or("No such template level.")?;
        self.copy_assets(source, l.asset_keys().into_iter())?;
        self.duplicate_floor(l.clone(), &l.name, elevation)
    }
    pub(crate) fn duplicate_floor(
        &mut self,
        mut l: Level,
        name: &str,
        elevation: f64,
    ) -> Result<usize> {
        self.remap_level(&mut l)?;
        l.id = self.id();
        l.elevation = elevation;
        l.name = name.into();
        self.levels.push(l);
        Ok(self.levels.len() - 1)
    }
    pub(crate) fn remap_level(&mut self, l: &mut Level) -> Result<()> {
        let mut mapping = BTreeMap::new();
        for id in l.ids().skip(1) {
            mapping.insert(id, self.id());
        }
        for w in &mut l.walls {
            w.id = mapping[&w.id];
            for o in &mut w.openings {
                o.id = mapping[&o.id]
            }
        }
        for r in &mut l.rooms {
            r.id = mapping[&r.id];
            for w in &mut r.boundary {
                *w = *mapping.get(w).ok_or("Dangling wall reference")?
            }
            r.boundary.sort_unstable();
            r.remap_finishes(&mapping);
            for layout in &mut r.layouts {
                for i in std::sync::Arc::make_mut(&mut layout.items) {
                    i.id = *mapping.entry(i.id).or_insert_with(|| self.id());
                    if let Some(group) = i.group {
                        i.group = Some(*mapping.entry(group).or_insert_with(|| self.id()));
                    }
                }
            }
        }
        for i in &mut l.items {
            i.id = mapping[&i.id];
            if let Some(group) = i.group {
                i.group = Some(*mapping.entry(group).or_insert_with(|| self.id()))
            }
        }
        for n in &mut l.notes {
            n.id = mapping[&n.id];
            if let Some(link) = &mut n.connection {
                link.from = link.from.and_then(|id| mapping.get(&id).copied());
                link.to = link.to.and_then(|id| mapping.get(&id).copied());
            }
        }
        Ok(())
    }
}
impl Project {
    /// Include references from hidden layers and unused presets. The user can
    /// remove a source only when no live part of the project needs its bytes.
    pub fn used_assets(&self) -> BTreeSet<&str> {
        let mut used = BTreeSet::new();
        used.extend(self.sun.horizon.asset());
        used.extend(
            self.swatches
                .iter()
                .flat_map(|s| s.surface.asset_keys().map(String::as_str)),
        );
        for l in &self.levels {
            used.extend(l.asset_keys().into_iter().map(String::as_str));
        }
        for item in &self.custom {
            used.extend(item.asset_keys().map(String::as_str))
        }
        used
    }
    pub fn remove_unused_assets(&mut self) -> usize {
        let stale: Vec<_> = {
            let used = self.used_assets();
            self.assets
                .keys()
                .filter(|key| !used.contains(key.as_str()))
                .cloned()
                .collect()
        };
        for key in &stale {
            self.assets.remove(key);
        }
        stale.len()
    }
}

impl Level {
    /// Include structural finishes, fittings and saved source photos. The same
    /// dependencies are used for floor templates, selection copies and cleanup.
    pub(crate) fn asset_keys(&self) -> BTreeSet<&String> {
        let mut keys = BTreeSet::new();
        for w in &self.walls {
            keys.extend(w.surfaces().flat_map(Surface::asset_keys));
        }
        for r in &self.rooms {
            keys.extend(r.surface.asset_keys());
            keys.extend(r.wall_finishes.values().flat_map(Surface::asset_keys));
            for layout in &r.layouts {
                keys.extend(layout.floor.asset_keys());
                keys.extend(layout.walls.values().flat_map(Surface::asset_keys));
                keys.extend(layout.ceiling.iter().flat_map(Surface::asset_keys));
                keys.extend(layout.items.iter().flat_map(Item::asset_keys));
            }
            if let Some(c) = &r.ceiling {
                keys.extend(c.asset_keys());
            }
        }
        for i in self.items.iter().chain(self.fittings()) {
            keys.extend(i.asset_keys());
        }
        if let Some(b) = &self.blueprint {
            keys.insert(&b.asset);
            keys.extend(b.original.iter());
            keys.extend(b.correction.iter().map(|c| &c.source));
        }
        keys
    }
    pub fn finish_at(&self, id: Id, side: Option<WallSide>) -> Option<&Surface> {
        if let Some(w) = self.wall(id) {
            return Some(side.map_or(&w.surface, |s| w.face(s)));
        }
        self.item(id)
            .map(|i| &i.surface)
            .or_else(|| self.room(id).map(|r| &r.surface))
            .or_else(|| self.opening(id).and_then(|(_, o)| o.finish.as_ref()))
    }
    pub fn apply_finish(&mut self, id: Id, side: Option<WallSide>, paint: Surface) -> Result<()> {
        self.editable(id)?;
        self.clear_room_finishes(id, side);
        if let Some(w) = self.walls.iter_mut().find(|w| w.id == id) {
            if let Some(face) = side {
                w.set_face(face, Some(paint));
            } else {
                w.surface = paint;
                w.left = None;
                w.right = None;
            }
        } else {
            *self
                .surface_mut(id)
                .ok_or("Select a wall, room or furnishing first")? = paint;
        }
        Ok(())
    }
}
