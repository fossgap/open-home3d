//! A wall can extend past a junction and bound several rooms on either side.
//! Keep paint attached to the room so moving a partition moves the paint line.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfacePart {
    #[default]
    Main,
    Left,
    Right,
    LeftTrim,
    RightTrim,
    Ceiling,
    Room(Id),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallRun {
    pub room: Option<Id>,
    pub side: WallSide,
    pub from: f64,
    pub to: f64,
}

impl Room {
    pub fn wall_finish<'a>(&'a self, w: &'a Wall) -> &'a Surface {
        self.wall_finishes
            .get(&w.id)
            .unwrap_or_else(|| w.face(w.room_side(self)))
    }

    fn finish_maps(&mut self) -> impl Iterator<Item = &mut BTreeMap<Id, Surface>> {
        std::iter::once(&mut self.wall_finishes)
            .chain(self.layouts.iter_mut().map(|l| &mut l.walls))
    }

    pub(crate) fn keep_boundary_finishes(&mut self) {
        let boundary = &self.boundary;
        self.wall_finishes.retain(|id, _| boundary.contains(id));
        for layout in &mut self.layouts {
            layout.walls.retain(|id, _| boundary.contains(id));
        }
    }

    pub(crate) fn remap_finishes(&mut self, mapping: &BTreeMap<Id, Id>) {
        for values in self.finish_maps() {
            *values = std::mem::take(values)
                .into_iter()
                .filter_map(|(id, s)| Some((*mapping.get(&id)?, s)))
                .collect();
        }
    }

    pub(crate) fn copy_wall_finishes(&mut self, from: Id, to: Id) {
        for values in self.finish_maps() {
            if let Some(value) = values.get(&from) {
                values.insert(to, value.clone());
            }
        }
    }
}

impl Level {
    /// Centreline intervals on both sides, including the exterior gaps. Runs
    /// follow the positive winding of the inset floor polygon on the plan.
    pub fn wall_runs(&self) -> BTreeMap<Id, Vec<WallRun>> {
        let edges = self.room_spans(&self.rooms).unwrap_or_default();
        let mut result = BTreeMap::new();
        for w in &self.walls {
            let length = w.length();
            let mut pieces = vec![];
            for edge in edges.get(&w.id).into_iter().flatten() {
                let a = w.project(edge.a).0;
                let b = w.project(edge.b).0;
                if (b - a).abs() < 0.0001 {
                    continue;
                }
                pieces.push(WallRun {
                    from: a.min(b),
                    to: a.max(b),
                    room: Some(edge.room),
                    side: if b > a {
                        WallSide::Right
                    } else {
                        WallSide::Left
                    },
                });
            }
            // Imported projects can carry room outlines without a matching
            // planar face. Retain the former full-side assignment in that case.
            if pieces.is_empty() {
                for r in self.rooms.iter().filter(|r| r.boundary.contains(&w.id)) {
                    pieces.push(WallRun {
                        from: 0.,
                        to: length,
                        room: Some(r.id),
                        side: w.room_side(r),
                    });
                }
            }
            pieces.sort_by(|a, b| a.from.total_cmp(&b.from));
            let mut runs: Vec<WallRun> = vec![];
            for side in [WallSide::Left, WallSide::Right] {
                let mut at = 0.;
                for mut piece in pieces.iter().filter(|p| p.side == side).copied() {
                    if piece.to <= at + 0.0001 {
                        continue;
                    }
                    if piece.from > at + JOIN {
                        runs.push(WallRun {
                            from: at,
                            to: piece.from,
                            room: None,
                            side,
                        });
                        at = piece.from;
                    }
                    piece.from = at;
                    if length - piece.to <= JOIN {
                        piece.to = length;
                    }
                    at = piece.to;
                    if let Some(prev) = runs.last_mut()
                        && prev.side == side
                        && prev.room == piece.room
                    {
                        prev.to = piece.to;
                    } else {
                        runs.push(piece);
                    }
                }
                if length > at {
                    runs.push(WallRun {
                        from: at,
                        to: length,
                        room: None,
                        side,
                    });
                }
            }
            result.insert(w.id, runs);
        }
        result
    }

    pub fn finish_in_room(&mut self, wall: Id, room: Id, value: Surface) -> Result<()> {
        self.editable(wall)?;
        self.editable(room)?;
        let w = self
            .walls
            .iter()
            .find(|w| w.id == wall)
            .ok_or("Select a wall first.")?;
        let r = self
            .rooms
            .iter_mut()
            .find(|r| r.id == room && r.boundary.contains(&wall))
            .ok_or("This wall does not bound the room.")?;
        if &value == w.face(w.room_side(r)) {
            r.wall_finishes.remove(&wall);
        } else {
            r.wall_finishes.insert(wall, value);
        }
        Ok(())
    }

    pub fn clear_room_finishes(&mut self, id: Id, side: Option<WallSide>) {
        if let Some(w) = self.walls.iter().find(|w| w.id == id) {
            for r in &mut self.rooms {
                if r.wall_finishes.contains_key(&id) && side.is_none_or(|s| s == w.room_side(r)) {
                    r.wall_finishes.remove(&id);
                }
            }
        }
    }

    pub fn surface_part(&self, id: Id, part: SurfacePart) -> Option<&Surface> {
        match part {
            SurfacePart::Main => self.finish_at(id, None),
            SurfacePart::Left => Some(self.wall(id)?.face(WallSide::Left)),
            SurfacePart::Right => Some(self.wall(id)?.face(WallSide::Right)),
            SurfacePart::LeftTrim | SurfacePart::RightTrim => {
                let w = self.wall(id)?;
                let side = if part == SurfacePart::LeftTrim {
                    WallSide::Left
                } else {
                    WallSide::Right
                };
                Some(
                    w.baseboards
                        .side(side)?
                        .surface
                        .as_ref()
                        .unwrap_or_else(|| w.face(side)),
                )
            }
            SurfacePart::Ceiling => self.room(id)?.ceiling.as_ref(),
            SurfacePart::Room(room) => {
                let r = self.room(room)?;
                let w = self.wall(id)?;
                r.boundary.contains(&id).then(|| r.wall_finish(w))
            }
        }
    }

    pub fn set_surface_part(&mut self, id: Id, part: SurfacePart, value: Surface) -> Result<()> {
        self.editable(id)?;
        match part {
            SurfacePart::Room(room) => self.finish_in_room(id, room, value),
            SurfacePart::LeftTrim | SurfacePart::RightTrim => {
                let w = self
                    .walls
                    .iter_mut()
                    .find(|w| w.id == id)
                    .ok_or("Select a wall first.")?;
                let board = if part == SurfacePart::LeftTrim {
                    &mut w.baseboards.left
                } else {
                    &mut w.baseboards.right
                };
                board
                    .as_mut()
                    .ok_or("Enable this baseboard first.")?
                    .surface = Some(value);
                Ok(())
            }
            SurfacePart::Ceiling => {
                *self
                    .rooms
                    .iter_mut()
                    .find(|r| r.id == id)
                    .and_then(|r| r.ceiling.as_mut())
                    .ok_or("Enable a ceiling in this room first.")? = value;
                Ok(())
            }
            SurfacePart::Main => self.apply_finish(id, None, value),
            SurfacePart::Left | SurfacePart::Right => {
                let side = if part == SurfacePart::Left {
                    WallSide::Left
                } else {
                    WallSide::Right
                };
                if self.wall(id).is_none() {
                    return Err("Select a wall first.".into());
                }
                self.apply_finish(id, Some(side), value)
            }
        }
    }
}
