//! A physical wall can also have a different finish in each adjacent
//! room. Read and edit exactly the same faces for colour and texture maps.
use super::*;

fn side(part: SurfacePart) -> Option<WallSide> {
    match part {
        SurfacePart::Left => Some(WallSide::Left),
        SurfacePart::Right => Some(WallSide::Right),
        _ => None,
    }
}

pub(super) fn wall_faces<'a>(
    wall: &'a Wall,
    rooms: &'a [Room],
    part: SurfacePart,
    out: &mut Vec<&'a Surface>,
) {
    let side = side(part);
    if let Some(side) = side {
        out.push(wall.face(side));
    } else {
        out.push(&wall.surface);
        out.extend(wall.left.iter().chain(&wall.right));
    }
    out.extend(rooms.iter().filter_map(|room| {
        let surface = room.wall_finishes.get(&wall.id)?;
        side.is_none_or(|s| s == wall.room_side(room))
            .then_some(surface)
    }));
}

pub(super) fn edit_wall(
    wall: &mut Wall,
    rooms: &mut [Room],
    part: SurfacePart,
    mut edit: impl FnMut(&mut Surface),
) {
    let side = side(part);
    if let Some(side) = side {
        let mut face = wall.face(side).clone();
        edit(&mut face);
        wall.set_face(side, Some(face));
    } else {
        edit(&mut wall.surface);
        for face in wall.left.iter_mut().chain(&mut wall.right) {
            edit(face);
        }
    }
    for room in rooms {
        if room.wall_finishes.contains_key(&wall.id)
            && side.is_none_or(|s| s == wall.room_side(room))
            && let Some(surface) = room.wall_finishes.get_mut(&wall.id)
        {
            edit(surface);
        }
    }
}
