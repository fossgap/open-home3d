//! 3D Studio little-endian chunk stream. Coordinates in the object mesh
//! are in world space with Z up. Keyframe animation is not evaluated.
use super::*;

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (first, rest) = self.0.split_at_checked(n).ok_or("Truncated 3DS data.")?;
        self.0 = rest;
        Ok(first)
    }
    fn word(&mut self) -> Result<usize> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as usize)
    }
    fn float(&mut self) -> Result<f32> {
        let v = f32::from_le_bytes(self.take(4)?.try_into().unwrap());
        v.is_finite()
            .then_some(v)
            .ok_or_else(|| "Invalid 3DS coordinate.".into())
    }
    fn name(&mut self) -> Result<String> {
        let size = self
            .0
            .iter()
            .take(1025)
            .position(|b| *b == 0)
            .ok_or("Unterminated 3DS name.")?;
        Ok(String::from_utf8_lossy(&self.take(size + 1)?[..size]).into_owned())
    }
    fn chunks(mut self) -> Result<Vec<(usize, Self)>> {
        let mut entries = vec![];
        while !self.0.is_empty() {
            if entries.len() >= 65536 {
                return Err("Too many 3DS chunks.".into());
            }
            let tag = self.word()?;
            let n = u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize;
            entries.push((
                tag,
                Self(self.take(n.checked_sub(6).ok_or("Invalid 3DS chunk size.")?)?),
            ));
        }
        Ok(entries)
    }
}
fn editor(bytes: &[u8]) -> Result<Vec<(usize, Bytes<'_>)>> {
    let mut root = Bytes(bytes).chunks()?;
    if root.len() != 1 || root[0].0 != 0x4d4d {
        return Err("Invalid 3DS file.".into());
    }
    let mut chunks = Vec::new();
    for (id, chunk) in root.remove(0).1.chunks()? {
        if id == 0x3d3d {
            chunks.extend(chunk.chunks()?);
        }
        if chunks.len() > 65536 {
            return Err("Too many 3DS objects.".into());
        }
    }
    Ok(chunks)
}
fn material(data: Bytes) -> Result<(String, Material, Option<String>)> {
    let mut name = String::new();
    let mut mat = Material::default();
    let mut link = None;
    for (id, mut field) in data.chunks()? {
        match id {
            0xa000 => name = field.name()?,
            0xa020 => {
                for (tag, mut color) in field.chunks()? {
                    if matches!(tag, 0x0011 | 0x0012) {
                        mat.color = color.take(3)?.try_into().unwrap();
                    } else if matches!(tag, 0x0010 | 0x0013) {
                        mat.color = [color.float()?, color.float()?, color.float()?]
                            .map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
                    }
                }
            }
            0xa040 | 0xa050 => {
                for (tag, mut amount) in field.chunks()? {
                    let v = match tag {
                        0x0030 => amount.word()? as f32 * 0.01,
                        0x0031 => amount.float()?,
                        _ => continue,
                    };
                    if id == 0xa040 {
                        mat.optics = Some(Optics::polish(v))
                    } else {
                        mat.glass = v > 0.01;
                        mat.hidden = v >= 1.;
                    }
                }
            }
            0xa200 => {
                for (tag, mut value) in field.chunks()? {
                    if tag == 0xa300 {
                        link = Some(value.name()?);
                    }
                }
            }
            _ => {}
        }
    }
    Ok((name, mat, link))
}
pub(super) fn maps(bytes: &[u8]) -> Result<Vec<String>> {
    let mut result = vec![];
    for (tag, chunk) in editor(bytes)? {
        if tag == 0xafff
            && let Some(link) = material(chunk)?.2
        {
            result.push(link);
        }
    }
    Ok(result)
}
pub(super) fn read(scene: &mut SceneData, bytes: &[u8], transform: Mat4) -> Result<()> {
    let mut materials = BTreeMap::new();
    let mut meshes = Vec::new();
    for (tag, mut chunk) in editor(bytes)? {
        match tag {
            0xafff => {
                let (name, mut mat, map) = material(chunk)?;
                if let Some(link) = map {
                    mat.image = scene.image(&link)?;
                }
                materials.insert(name, mat);
            }
            0x4000 => {
                chunk.name()?;
                for (id, data) in chunk.chunks()? {
                    if id == 0x4100 {
                        meshes.push(data);
                    }
                    if meshes.len() > 32768 {
                        return Err("Too many 3DS meshes.".into());
                    }
                }
            }
            _ => {}
        }
    }
    Material::merge(&mut materials, &scene.overrides);
    for mesh in meshes {
        let mut points = vec![];
        let mut coords = vec![];
        let mut faces = Vec::new();
        for (tag, mut data) in mesh.chunks()? {
            match tag {
                0x4110 => {
                    for _ in 0..data.word()? {
                        let (x, y, z) = (data.float()?, data.float()?, data.float()?);
                        points.push(Vec3::new(x, z, -y));
                    }
                }
                0x4140 => {
                    for _ in 0..data.word()? {
                        coords.push(Vec2::new(data.float()?, 1. - data.float()?));
                    }
                }
                0x4120 => {
                    let first = faces.len();
                    for _ in 0..data.word()? {
                        let indices = [data.word()?, data.word()?, data.word()?];
                        data.word()?;
                        faces.push((indices, Material::default(), 0_u32));
                    }
                    for (id, mut group) in data.chunks()? {
                        if id == 0x4150 {
                            for face in &mut faces[first..] {
                                face.2 = u32::from_le_bytes(group.take(4)?.try_into().unwrap());
                            }
                            continue;
                        }
                        if id != 0x4130 {
                            continue;
                        }
                        let name = group.name()?;
                        let mat = materials
                            .get(&name)
                            .copied()
                            .unwrap_or_else(|| Material::named(&name));
                        for _ in 0..group.word()? {
                            faces
                                .get_mut(first + group.word()?)
                                .ok_or("Invalid 3DS face material index.")?
                                .1 = mat;
                        }
                    }
                }
                _ => {}
            }
            if points.len() > MAX_VERTICES
                || coords.len() > MAX_VERTICES
                || faces.len() > MAX_VERTICES / 3
            {
                return Err("3DS mesh is too large.".into());
            }
        }
        let groups = normal_groups(&points, &faces)?;
        for ([a, b, c], mat, mask) in faces {
            let at = |i: usize| -> Result<ModelVertex> {
                Ok(ModelVertex {
                    point: *points.get(i).ok_or("Invalid 3DS face index.")?,
                    normal: groups.get(&i).map_or(Vec3::ZERO, |normals| {
                        normals
                            .iter()
                            .filter(|(group, _)| mask & group != 0)
                            .map(|&(_, n)| n)
                            .sum::<Vec3>()
                            .normalize_or_zero()
                    }),
                    emission: Vec3::ZERO,
                    color: [255; 3],
                    glass: false,
                    hinge: 0,
                    hidden: false,
                    diffuser: false,
                    optics: None,
                    uv: coords.get(i).copied(),
                })
            };
            scene.triangle([at(a)?, at(b)?, at(c)?], mat, transform)?;
        }
    }
    Ok(())
}

/// Faces sharing at least one of the 32 group bits share their lighting.
/// Sum each adjacent normal once even when two masks have many bits in
/// common. Cap the fan at a single point for pathological inputs.
type Groups = BTreeMap<usize, Vec<(u32, Vec3)>>;
fn normal_groups(points: &[Vec3], faces: &[([usize; 3], Material, u32)]) -> Result<Groups> {
    let mut groups = Groups::new();
    for &([a, b, c], _, mask) in faces {
        if mask == 0 {
            continue;
        }
        if a.max(b).max(c) >= points.len() {
            return Err("Invalid 3DS face index.".into());
        }
        let n = (points[b] - points[a]).cross(points[c] - points[a]);
        for i in [a, b, c] {
            let at = groups.entry(i).or_default();
            if let Some((_, sum)) = at.iter_mut().find(|(m, _)| *m == mask) {
                *sum += n;
            } else if at.len() < 64 {
                at.push((mask, n));
            }
        }
    }
    Ok(groups)
}
