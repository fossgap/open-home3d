//! Library selection lives with the placement tool. Retain the actual keys
//! across searches so a range in a new category never targets a stale row.
use super::*;

#[derive(Clone, PartialEq)]
pub(super) struct LibraryPick {
    pub keys: Vec<String>,
    anchor: String,
}

impl From<String> for LibraryPick {
    fn from(key: String) -> Self {
        Self {
            anchor: key.clone(),
            keys: vec![key],
        }
    }
}

impl LibraryPick {
    pub fn contains(&self, key: &str) -> bool {
        self.keys.iter().any(|k| k == key)
    }

    pub fn choose(
        current: Option<&Self>,
        visible: &[Item],
        index: usize,
        toggle: bool,
        range: bool,
    ) -> Tool {
        let key = visible[index].library_key();
        let single = || Tool::Place(Self::from(key.to_string()));
        let Some(old) = current else { return single() };
        if range && let Some(start) = visible.iter().position(|i| i.library_key() == old.anchor) {
            let mut keys = if toggle { old.keys.clone() } else { Vec::new() };
            for item in &visible[start.min(index)..=start.max(index)] {
                if !toggle || !old.contains(item.library_key()) {
                    keys.push(item.library_key().into());
                }
            }
            return Tool::Place(Self {
                keys,
                anchor: old.anchor.clone(),
            });
        }
        if toggle {
            let mut keys = old.keys.clone();
            if old.contains(key) {
                keys.retain(|k| k != key);
                let Some(anchor) = keys.last().cloned() else {
                    return Tool::Select;
                };
                return Tool::Place(Self { keys, anchor });
            }
            keys.push(key.to_string());
            return Tool::Place(Self {
                keys,
                anchor: key.to_string(),
            });
        }
        if old.keys.len() == 1 && old.contains(key) && !range {
            Tool::Select
        } else {
            single()
        }
    }

    pub fn fitting(&self, p: &Project) -> bool {
        self.keys.iter().any(|key| p.fitting(key).is_some())
    }

    /// The plan preview and the transaction use the same positions. Aim at
    /// the centre of the set, leaving a 10 cm gap between adjacent pieces.
    pub fn layout(&self, p: &Project, floor: &Level, at: Point) -> Result<Vec<Item>> {
        let mut pieces = self
            .keys
            .iter()
            .map(|key| {
                let mut piece = make(key, 0, at)
                    .or_else(|| p.custom.iter().find(|i| i.library_key() == key).cloned())
                    .ok_or("Select furniture first.")?;
                piece.pos = at;
                piece.angle = 0.;
                Ok(piece)
            })
            .collect::<Result<Vec<_>>>()?;
        if pieces.len() <= 1 {
            return Ok(pieces);
        }
        let (mut frames, mut loose): (Vec<_>, Vec<_>) =
            pieces.iter_mut().partition(|i| i.mount.is_some());
        let mut centre = at;
        const GAP: f64 = 100.;
        // Presets such as imported doors need separate cuts on the same
        // host, including when the wall is vertical or curved.
        if !frames.is_empty() {
            let (wall, offset, distance) = floor
                .nearest_wall(at)
                .ok_or("Place the opening on a wall")?;
            if distance > wall.thickness * 0.5 + 350. {
                return Err("Place the opening on a wall".into());
            }
            let width = frames.iter().map(|i| i.width + GAP).sum::<f64>() - GAP;
            if wall.length() < width {
                return Err("This wall is shorter than the opening".into());
            }
            let mut x = (offset - width * 0.5).clamp(0., wall.length() - width);
            for item in &mut frames {
                item.pos = wall.point(x + item.width * 0.5);
                x += item.width + GAP;
            }
            let normal = (wall.point(offset + 1.) - wall.point(offset - 1.))
                .normalize_or_zero()
                .perp();
            let sign = if (at - wall.point(offset)).dot(normal) < 0. {
                -1.
            } else {
                1.
            };
            let span = loose
                .iter()
                .map(|i| i.width.max(i.depth) + GAP)
                .sum::<f64>();
            centre = wall.point(offset) + sign * normal * (wall.thickness + span + GAP) * 0.5;
        }
        if !loose.is_empty() {
            let columns = (loose.len() as f64).sqrt().ceil() as usize;
            let depth = |row: &[&mut Item]| row.iter().map(|i| i.depth).fold(0., f64::max);
            let height = loose
                .chunks(columns)
                .map(|row| depth(row) + GAP)
                .sum::<f64>()
                - GAP;
            let mut y = centre.y - height * 0.5;
            for row in loose.chunks_mut(columns) {
                let width = row.iter().map(|i| i.width + GAP).sum::<f64>() - GAP;
                let mut x = centre.x - width * 0.5;
                let d = depth(row);
                for i in row {
                    i.pos = pt(x + i.width * 0.5, y + d * 0.5);
                    x += i.width + GAP;
                }
                y += d + GAP;
            }
        }
        Ok(pieces)
    }
}

impl Tool {
    pub(super) fn pick(&self) -> Option<&LibraryPick> {
        if let Self::Place(pick) = self {
            Some(pick)
        } else {
            None
        }
    }
}

impl Editor {
    pub(super) fn placement(&self) -> Option<&LibraryPick> {
        self.library_drag.as_ref().or_else(|| self.tool.pick())
    }

    pub(super) fn drop_point(&self, at: Point) -> Point {
        if self.snapping {
            (at / self.grid).round() * self.grid
        } else {
            at
        }
    }

    pub(super) fn drop_items(&mut self, pick: LibraryPick, at: Point) {
        let level = self.level;
        let at = self.drop_point(at);
        let Some(ids) = self.change("Add furniture", |p| {
            let items = pick.layout(p, &p.levels[level], at)?;
            items
                .into_iter()
                .map(|item| {
                    Command::Place {
                        elevation: None,
                        kind: item.library_key().into(),
                        at: item.pos,
                        angle: 0.,
                    }
                    .apply(p, level)?
                    .ok_or_else(|| "Select furniture first.".into())
                })
                .collect::<Result<Vec<_>>>()
        }) else {
            return;
        };
        self.set_tool(Tool::Select);
        self.selection = ids;
        self.tools.finish_part = SurfacePart::Main;
        if self.side != Side::Assistant {
            self.sidebar = true;
            self.side = Side::Inspect;
        }
        for index in 0..self.selection.len() {
            self.check_clearance(self.selection[index]);
            if !self.status.is_empty() {
                break;
            }
        }
    }

    pub(super) fn insert_pick(&mut self) {
        if let Some(pick) = self.tool.pick() {
            let centre = if self.layout == Layout::Model {
                scene::on_plan(self.pose().target)
            } else {
                self.plan.centre
            };
            self.drop_items(pick.clone(), centre);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(keys: &[&str]) -> LibraryPick {
        LibraryPick {
            keys: keys.iter().map(|s| s.to_string()).collect(),
            anchor: keys.last().unwrap().to_string(),
        }
    }

    #[test]
    fn toggle_range_and_filter_keep_selection_by_key() {
        let entries =
            ["plant", "chair", "coffee", "sofa"].map(|k| make(k, 0, Point::ZERO).unwrap());
        let a = LibraryPick::choose(None, &entries, 1, false, false);
        let b = LibraryPick::choose(a.pick(), &entries, 3, false, true);
        assert_eq!(b.pick().unwrap().keys, ["chair", "coffee", "sofa"]);
        let shorter = LibraryPick::choose(b.pick(), &entries, 0, false, true);
        assert_eq!(shorter.pick().unwrap().keys, ["plant", "chair"]);
        let toggled = LibraryPick::choose(shorter.pick(), &entries[1..], 0, true, false);
        assert_eq!(toggled.pick().unwrap().keys, ["plant"]);
        let range = LibraryPick::choose(toggled.pick(), &entries, 2, true, true);
        assert_eq!(range.pick().unwrap().keys, ["plant", "chair", "coffee"]);
        let hidden = LibraryPick::choose(range.pick(), &entries[2..], 1, true, false);
        assert_eq!(
            hidden.pick().unwrap().keys,
            ["plant", "chair", "coffee", "sofa"]
        );
        assert!(LibraryPick::choose(toggled.pick(), &entries, 0, true, false) == Tool::Select);
    }

    #[test]
    fn batch_layout_matches_custom_dimensions_and_undo_redo_is_atomic() {
        let mut p = Project::blank();
        let mut custom = make("chair", 0, Point::ZERO).unwrap();
        custom.width = 1234.;
        custom.name = "Wide chair".into();
        let key = p.remember(&custom).unwrap();
        let mut e = Editor::from_project(p, None);
        let pick = pick(&["sofa", &key, "lamp", "coffee", "plant"]);
        let origin = pt(3012., 1932.);
        let preview = pick
            .layout(e.project(), e.floor(), e.drop_point(origin))
            .unwrap();
        e.drop_items(pick, origin);
        assert_eq!(e.selection.len(), 5);
        let result = e.floor().items.clone();
        assert_eq!(result[1].name, "Wide chair");
        for (index, item) in result.iter().enumerate() {
            assert_eq!(item.pos, preview[index].pos);
            assert_eq!(item.width, preview[index].width);
            assert_eq!(item.id, e.selection[index]);
            for other in &result[..index] {
                let d = (item.pos - other.pos).abs();
                assert!(
                    d.x >= (item.width + other.width) * 0.5 + 100.
                        || d.y >= (item.depth + other.depth) * 0.5 + 100.
                );
            }
        }
        e.travel(false);
        assert!(e.floor().items.is_empty() && e.selection.is_empty());
        e.travel(true);
        assert_eq!(e.floor().items, result);
    }

    #[test]
    fn wall_presets_follow_the_host_and_a_failed_second_placement_rolls_back() {
        let mut p = Project::blank();
        p.add_wall(0, Point::ZERO, pt(0., 5000.));
        let mut frame = make("block", 0, Point::ZERO).unwrap();
        frame.width = 920.;
        frame.height = 2100.;
        frame.mount = Some(Box::new(WallMount::new(OpeningKind::Door)));
        let door = p.remember(&frame).unwrap();
        frame.mount = Some(Box::new(WallMount::new(OpeningKind::Window)));
        frame.width = 1100.;
        let window = p.remember(&frame).unwrap();
        let mut e = Editor::from_project(p, None);
        let at = pt(0., 2500.);
        e.drop_items(pick(&[&door, &window]), at);
        assert_eq!(e.floor().walls[0].openings.len(), 2, "{}", e.status);
        let before = e.project().clone();
        e.drop_items(pick(&["lamp", &door]), at);
        assert!(e.error);
        assert_eq!(*e.project(), before);
        e.travel(false);
        assert!(e.floor().walls[0].openings.is_empty());
    }
}
