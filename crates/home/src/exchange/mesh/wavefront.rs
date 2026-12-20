//! Wavefront material libraries are only resolved inside the supplied ZIP.
//! Neither OBJ nor MTL paths are opened on the file system.
use super::*;
use std::io::{Cursor, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub(in crate::exchange) const BUNDLE: &str = "model/vnd.openhome3d.obj+zip";
const MTL_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) struct Material {
    pub color: Paint,
    pub emission: Vec3,
    pub image: Option<usize>,
    pub glass: bool,
    pub hidden: bool,
    pub diffuser: bool,
    pub optics: Option<Optics>,
    pub mapping: Option<TextureMapping>,
    pub inherit: bool,
}
impl Default for Material {
    fn default() -> Self {
        Self {
            color: [255; 3],
            emission: Vec3::ZERO,
            image: None,
            glass: false,
            hidden: false,
            diffuser: false,
            optics: None,
            mapping: None,
            inherit: false,
        }
    }
}
impl Material {
    pub fn styled(self, base: Self) -> Self {
        if self.inherit {
            Self {
                optics: self.optics.or(base.optics),
                hidden: self.hidden || base.hidden,
                diffuser: self.diffuser || base.diffuser,
                ..base
            }
        } else {
            Self {
                optics: self.optics.or(base.optics),
                glass: self.glass || base.glass,
                ..self
            }
        }
    }
    pub fn merge(library: &mut BTreeMap<String, Self>, paints: &BTreeMap<String, Self>) {
        for (name, paint) in paints {
            let base = library
                .get(name)
                .copied()
                .unwrap_or_else(|| Self::named(name));
            library.insert(name.clone(), paint.styled(base));
        }
    }
    pub fn shade(self, v: &mut ModelVertex) {
        v.optics = self.optics;
        v.glass = self.glass;
        v.hidden = self.hidden;
        v.diffuser = self.diffuser;
        v.emission = self.emission;
        if let (Some(uv), Some(map)) = (v.uv, self.mapping) {
            v.uv = Some(map.authored(uv));
        }
        v.color = std::array::from_fn(|i| (v.color[i] as u16 * self.color[i] as u16 / 255) as u8);
    }
    pub fn named(name: &str) -> Self {
        let short = name.split('.').next().unwrap_or(name);
        let color = match short.to_ascii_lowercase().as_str() {
            "white" | "flwhite" | "flwhite1" => [242, 240, 234],
            "black" => [38, 40, 43],
            "gray" | "grey" | "flgrey" => [153, 156, 159],
            "silver" | "chrome" | "flltgrey" => [195, 201, 204],
            "dkgrey" | "fldkgrey" => [77, 81, 86],
            "dkdkgrey" => [46, 50, 53],
            "glass" | "glasstransparent" => [189, 215, 222],
            "blue" | "blue_pure" => [52, 103, 166],
            "brown" | "flbrown" => [122, 83, 56],
            "flltbrown" | "tan" => [193, 150, 106],
            "green" => [68, 129, 80],
            "red" => [194, 75, 60],
            "yellow" | "flyellow" | "yellowbrt" => [238, 201, 81],
            "lime" | "yellow_green" => [170, 199, 66],
            "violet" | "iris" => [133, 101, 182],
            "amber" | "yelloworng" | "amber_trans" => [218, 150, 49],
            _ => [255; 3],
        };
        let glass = matches!(
            short.to_ascii_lowercase().as_str(),
            "glass" | "glasstransparent" | "windowpane" | "glass_transparent"
        );
        Self {
            color,
            glass,
            ..Default::default()
        }
    }
}
fn local(origin: &str, link: &str) -> Option<String> {
    let link = link.trim().trim_matches('"');
    if link.is_empty()
        || link.len() > 1024
        || link.starts_with('/')
        || link.contains([':', char::from(0)])
    {
        return None;
    }
    let path = link.replace('\\', "/");
    if path.split('/').any(|p| p == ".." || p.is_empty()) {
        return None;
    }
    let parent = origin.rsplit_once('/').map_or("", |(dir, _)| dir);
    let path = path
        .split('/')
        .filter(|s| *s != ".")
        .collect::<Vec<_>>()
        .join("/");
    Some(if parent.is_empty() {
        path
    } else {
        format!("{parent}/{path}")
    })
}
fn fields(line: &str) -> (&str, &str) {
    let line = line.split('#').next().unwrap_or("").trim();
    let (key, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    (key, value.trim())
}
fn libraries(name: &str, bytes: &[u8]) -> Vec<String> {
    let mut keys = vec![];
    for line in String::from_utf8_lossy(bytes).lines() {
        let ("mtllib", reference) = fields(line) else {
            continue;
        };
        if let Some(key) = local(name, reference)
            && !keys.contains(&key)
        {
            keys.push(key);
            if keys.len() == 16 {
                break;
            }
        }
    }
    keys
}

/// Gather only the model and its material dependencies inside a .sh3d.
/// The original file bytes are preserved, including texture maps.
pub(in crate::exchange) fn bundle(
    name: &str,
    data: Vec<u8>,
    mut read: impl FnMut(&str, usize) -> Result<Vec<u8>>,
) -> Result<(&'static str, Vec<u8>)> {
    let refs = libraries(name, &data);
    if refs.is_empty() || !name.to_ascii_lowercase().ends_with(".obj") {
        return Ok(("model/obj", data));
    }
    let mut members = BTreeMap::new();
    let mut remaining = ASSET_LIMIT - data.len();
    for key in refs {
        let Ok(lib) = read(&key, remaining.min(MTL_LIMIT)) else {
            continue;
        };
        remaining -= lib.len();
        for line in String::from_utf8_lossy(&lib).lines() {
            let ("map_Kd", value) = fields(line) else {
                continue;
            };
            if members.len() >= 80 {
                break;
            }
            if let Some(path) = local(&key, value)
                && !members.contains_key(&path)
                && let Ok(image) = read(&path, remaining)
                && decode_image(&image).is_ok()
            {
                remaining -= image.len();
                members.insert(path, image);
            }
        }
        members.insert(key, lib);
    }
    if members.is_empty() {
        return Ok(("model/obj", data));
    }
    members.insert(name.to_owned(), data);
    let mut out = ZipWriter::new(Cursor::new(vec![]));
    for (key, data) in members {
        out.start_file(
            key,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(err)?;
        out.write_all(&data).map_err(err)?;
    }
    Ok((BUNDLE, out.finish().map_err(err)?.into_inner()))
}

pub(super) fn read(
    bytes: &[u8],
    decor: Decor,
    poses: &pose::Poses,
    layout: Layout,
) -> Result<Imported> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
    if archive.len() > 1024 {
        return Err("Use a ZIP with one OBJ and at most 1,024 entries.".into());
    }
    let models: Vec<_> = archive
        .file_names()
        .filter(|n| n.to_ascii_lowercase().ends_with(".obj"))
        .filter(|n| !n.starts_with("__MACOSX/"))
        .map(str::to_owned)
        .collect();
    let [name] = models.as_slice() else {
        return Err("Include exactly one .obj model in the ZIP.".into());
    };
    let obj = storage::member(&mut archive, name, ASSET_LIMIT)?;
    let mut remaining = ASSET_LIMIT - obj.len();
    let mut materials: BTreeMap<String, Material> = BTreeMap::new();
    let mut map_ids: BTreeMap<String, usize> = BTreeMap::new();
    let mut images = decor.images;
    let mut pixels = decor.pixels * 4;
    for key in libraries(name, &obj) {
        let Ok(data) = storage::member(&mut archive, &key, remaining.min(MTL_LIMIT)) else {
            continue;
        };
        remaining -= data.len();
        let mut current = None;
        for line in String::from_utf8_lossy(&data).lines() {
            let (field, value) = fields(line);
            if field == "newmtl" {
                if value.is_empty() || value.len() > 512 || materials.len() >= 4096 {
                    return Err("Invalid or oversized material library.".into());
                }
                current = Some(value.to_owned());
                materials.insert(value.to_owned(), Material::named(value));
                continue;
            }
            let Some(mat) = current.as_ref().and_then(|k| materials.get_mut(k)) else {
                continue;
            };
            match field {
                "Kd" | "Ke" => {
                    let components: Vec<_> = value
                        .split_whitespace()
                        .take(3)
                        .filter_map(|s| s.parse::<f32>().ok())
                        .collect();
                    if let [r, g, b] = components.as_slice()
                        && components.iter().all(|n| n.is_finite())
                    {
                        if field == "Ke" {
                            mat.emission =
                                Vec3::new(*r, *g, *b).clamp(Vec3::ZERO, Vec3::splat(1e4));
                        } else {
                            mat.color = [*r, *g, *b].map(srgb);
                        }
                    }
                }
                "Ns" | "Pr" | "Pm" => {
                    if let Ok(v) = value.parse::<f32>()
                        && v.is_finite()
                    {
                        let optics = mat.optics.unwrap_or(Optics::new(0.68, 0.));
                        mat.optics = Some(match field {
                            "Pr" => Optics::new(v, optics.metallic()),
                            "Pm" => Optics::new(optics.roughness(), v),
                            _ => Optics {
                                metallic: optics.metallic,
                                ..Optics::phong(v)
                            },
                        });
                    }
                }
                "d" | "Tr" => {
                    if let Ok(t) = value.trim_start_matches("-halo ").trim().parse::<f32>()
                        && (0.0..=1.).contains(&t)
                    {
                        let alpha = if field == "d" { t } else { 1. - t };
                        mat.glass = alpha < 0.99;
                        mat.hidden = alpha <= 0.;
                    }
                }
                "map_Kd" => {
                    let Some(path) = local(&key, value) else {
                        continue;
                    };
                    if let Some(id) = map_ids.get(&path) {
                        mat.image = Some(*id);
                        continue;
                    }
                    if images.len() >= 64 {
                        return Err("Use up to 64 OBJ colour maps.".into());
                    }
                    let Ok(data) = storage::member(&mut archive, &path, remaining) else {
                        continue;
                    };
                    remaining -= data.len();
                    let Ok(image) = decode_image(&data) else {
                        continue;
                    };
                    pixels += image.as_raw().len();
                    if pixels > 96 * 1024 * 1024 {
                        return Err("Too many decoded OBJ texture pixels.".into());
                    }
                    let index = images.len();
                    map_ids.insert(path, index);
                    images.insert(index, image);
                    mat.image = Some(index);
                }
                _ => (),
            }
        }
    }
    Material::merge(&mut materials, &decor.paint);
    obj_vertices(&obj, &materials, images, poses, layout)
}
