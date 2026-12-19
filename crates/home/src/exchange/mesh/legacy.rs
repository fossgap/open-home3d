//! Interchange scenes share the same texture atlas, face budget and model
//! normalisation as OBJ and glTF. All dependent paths stay inside the archive.
use super::*;
use glam::{Mat4, Quat};
use roxmltree::{Document, Node};
use std::io::{Cursor, Write};
use wavefront::Material;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
mod collada;
mod studio;
pub(in crate::exchange) const DAE: &str = "model/vnd.collada+xml";
pub(in crate::exchange) const STUDIO: &str = "model/3ds";
pub(in crate::exchange) const KMZ: &str = "application/vnd.google-earth.kmz";
pub(in crate::exchange) const ARCHIVE: &str = "model/vnd.openhome3d.scene+zip";

fn xml(bytes: &[u8]) -> Result<Document<'_>> {
    Document::parse_with_options(
        std::str::from_utf8(bytes).map_err(err)?,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: 500_000,
        },
    )
    .map_err(err)
}
fn local(origin: &str, link: &str) -> Option<String> {
    let link = link.trim();
    if link.is_empty()
        || link.len() > 2048
        || link.starts_with(['/', '\\'])
        || link.contains([':', char::from(0)])
    {
        return None;
    }
    let link = link.replace('\\', "/").replace("%20", " ");
    let mut parts: Vec<_> = origin.split('/').collect();
    parts.pop();
    for p in link.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}
fn kind(name: &str, bytes: &[u8]) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if bytes.starts_with(b"MM") || lower.ends_with(".3ds") {
        Some(STUDIO)
    } else if lower.ends_with(".dae")
        || String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).contains("<COLLADA")
    {
        Some(DAE)
    } else if bytes.starts_with(b"glTF") || lower.ends_with(".glb") {
        Some("model/gltf-binary")
    } else if lower.ends_with(".gltf") {
        Some("model/gltf+json")
    } else if lower.ends_with(".kmz") {
        Some(KMZ)
    } else if lower.ends_with(".zip") || bytes.starts_with(b"PK\x03\x04") {
        Some(ARCHIVE)
    } else {
        None
    }
}
pub(in crate::exchange) fn bundle(
    name: &str,
    bytes: Vec<u8>,
    mut read: impl FnMut(&str, usize) -> Result<Vec<u8>>,
) -> Result<(&'static str, Vec<u8>)> {
    let Some(mime) = kind(name, &bytes) else {
        return wavefront::bundle(name, bytes, read);
    };
    let names = match mime {
        DAE => xml(&bytes)
            .map(|d| {
                d.descendants()
                    .filter(|n| n.has_tag_name("image"))
                    .filter_map(|n| {
                        n.descendants()
                            .find(|c| c.has_tag_name("init_from"))?
                            .text()
                    })
                    .filter_map(|s| local(name, s))
                    .take(64)
                    .collect()
            })
            .unwrap_or_default(),
        STUDIO => studio::maps(&bytes)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|s| local(name, &s))
            .take(64)
            .collect::<Vec<_>>(),
        _ => return Ok((mime, bytes)),
    };
    let mut maps = BTreeMap::new();
    let mut remaining = ASSET_LIMIT.saturating_sub(bytes.len());
    for path in names {
        if path != name
            && !maps.contains_key(&path)
            && let Ok(data) = read(&path, remaining)
            && decode_image(&data).is_ok()
        {
            remaining = remaining.saturating_sub(data.len());
            maps.insert(path, data);
        }
    }
    if maps.is_empty() {
        return Ok((mime, bytes));
    }
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let file = if name.to_lowercase().ends_with(".dae") || name.to_lowercase().ends_with(".3ds") {
        name.to_owned()
    } else {
        format!("{name}.{}", if mime == DAE { "dae" } else { "3ds" })
    };
    maps.insert(file, bytes);
    for (path, data) in maps {
        out.start_file(
            path,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(err)?;
        out.write_all(&data).map_err(err)?;
    }
    Ok((ARCHIVE, out.finish().map_err(err)?.into_inner()))
}

#[derive(Default)]
struct SceneData {
    out: Vec<ModelVertex>,
    overrides: BTreeMap<String, Material>,
    spans: Vec<(std::ops::Range<usize>, Option<usize>)>,
    images: BTreeMap<usize, RgbaImage>,
    maps: BTreeMap<String, usize>,
    pixels: usize,
    origin: String,
    files: BTreeMap<String, Vec<u8>>,
    aliases: BTreeMap<String, String>,
}
impl SceneData {
    fn image(&mut self, link: &str) -> Result<Option<usize>> {
        let Some(key) = self
            .aliases
            .get(link)
            .cloned()
            .or_else(|| local(&self.origin, link))
        else {
            return Ok(None);
        };
        if let Some(&id) = self.maps.get(&key) {
            return Ok(Some(id));
        }
        let Some((_, bytes)) = self.files.get_key_value(&key).or_else(|| {
            self.files
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(&key))
        }) else {
            return Ok(None);
        };
        if self.images.len() >= 64 {
            return Err("Use up to 64 texture maps.".into());
        }
        let img = decode_image(bytes)?;
        self.pixels += img.width() as usize * img.height() as usize;
        if self.pixels > 32_000_000 {
            return Err("Too many decoded texture pixels.".into());
        }
        let id = self.images.len();
        self.maps.insert(key, id);
        self.images.insert(id, img);
        Ok(Some(id))
    }
    fn triangle(
        &mut self,
        mut tri: [ModelVertex; 3],
        mat: Material,
        transform: Mat4,
    ) -> Result<()> {
        if self.out.len() + 3 > MAX_VERTICES {
            return Err("Too many triangles in this model.".into());
        }
        let normals = normal_matrix(glam::Mat3::from_mat4(transform));
        for v in &mut tri {
            v.point = transform.transform_point3(v.point);
            v.normal = normals * v.normal;
            mat.shade(v);
        }
        if transform.determinant() < 0. {
            tri.swap(1, 2);
        }
        let start = self.out.len();
        self.out.extend(tri);
        if let Some((range, key)) = self.spans.last_mut()
            && *key == mat.image
        {
            range.end = start + 3;
        } else {
            self.spans.push((start..start + 3, mat.image));
        }
        Ok(())
    }
    fn read(&mut self, mime: &str, bytes: &[u8], transform: Mat4) -> Result<()> {
        match mime {
            DAE => collada::read(self, bytes, transform),
            STUDIO => studio::read(self, bytes, transform),
            _ => Err("Unsupported scene in archive".into()),
        }
    }
    fn finish(self) -> Imported {
        pack(self.out, self.spans, self.images)
    }
}
pub(super) fn read(
    mime: &str,
    bytes: &[u8],
    decor: Decor,
    style: &ModelStyle,
    bake: bool,
) -> Result<Imported> {
    let mut scene = SceneData {
        overrides: decor.paint,
        images: decor.images,
        pixels: decor.pixels,
        ..SceneData::default()
    };
    if !matches!(mime, KMZ | ARCHIVE) {
        scene.read(mime, bytes, Mat4::IDENTITY)?;
        return Ok(scene.finish());
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
    if archive.len() > 1024 {
        return Err("Use a scene with at most 1,024 entries.".into());
    }
    let mut names: Vec<_> = archive
        .file_names()
        .filter(|n| !n.starts_with("__MACOSX/") && !n.ends_with('/'))
        .map(str::to_owned)
        .collect();
    names.sort();
    if names
        .iter()
        .any(|n| local("", n).as_deref() != Some(&n.replace("%20", " ")))
    {
        return Err("Use simple relative paths inside model archives.".into());
    }
    let models: Vec<_> = names
        .iter()
        .filter(|n| {
            matches!(
                n.rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str(),
                "3ds" | "dae" | "obj" | "glb" | "gltf"
            )
        })
        .collect();
    let mut transform = Mat4::IDENTITY;
    let mut remaining = ASSET_LIMIT;
    let mut chosen = None;
    if let Some(main) = names
        .iter()
        .find(|n| n.eq_ignore_ascii_case("doc.kml"))
        .or_else(|| names.iter().find(|n| n.to_lowercase().ends_with(".kml")))
    {
        let bytes = storage::member(&mut archive, main, 2 * 1024 * 1024)?;
        remaining -= bytes.len();
        let kml = xml(&bytes)?;
        let mut models = kml.descendants().filter(|n| n.has_tag_name("Model"));
        if let Some(model) = models.next() {
            if models.next().is_some() {
                return Err("Use one KML model per imported item.".into());
            }
            let text = |tag: &str| {
                model
                    .descendants()
                    .find(|n| n.has_tag_name(tag))
                    .and_then(|n| n.text())
            };
            let file = local(main, text("href").ok_or("KML has no model link.")?)
                .ok_or("KML model links must be local.")?;
            chosen = Some(file);
            for alias in model.descendants().filter(|n| n.has_tag_name("Alias")) {
                let field = |tag: &str| {
                    alias
                        .children()
                        .find(|n| n.has_tag_name(tag))
                        .and_then(|n| n.text())
                };
                if let (Some(source), Some(target)) = (field("sourceHref"), field("targetHref"))
                    && let Some(src) = local(main, source)
                {
                    scene.aliases.insert(target.to_owned(), src);
                }
            }
            let number = |tag: &str, default: f32| {
                text(tag)
                    .and_then(|s| s.trim().parse::<f32>().ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(default)
            };
            transform = Mat4::from_rotation_y(-number("heading", 0.).to_radians())
                * Mat4::from_rotation_x(number("tilt", 0.).to_radians())
                * Mat4::from_rotation_z(-number("roll", 0.).to_radians())
                * Mat4::from_scale(Vec3::new(number("x", 1.), number("z", 1.), number("y", 1.)));
        }
    }
    let file = match (chosen, models.as_slice()) {
        (Some(path), _) => path,
        (None, [one]) => (*one).clone(),
        _ => {
            return Err(
                "Include exactly one OBJ, DAE, 3DS or embedded glTF model in the ZIP.".into(),
            );
        }
    };
    if file.to_lowercase().ends_with(".obj") {
        return wavefront::read(
            bytes,
            Decor {
                paint: scene.overrides,
                images: scene.images,
                pixels: scene.pixels,
            },
            &style.poses,
        );
    }
    let data = storage::member(&mut archive, &file, remaining)?;
    remaining -= data.len();
    let mime = kind(&file, &data).ok_or("Unknown archived model.")?;
    if matches!(mime, "model/gltf-binary" | "model/gltf+json") {
        return gltf_vertices(&data, bake, style.map_tile);
    }
    if !matches!(mime, STUDIO | DAE) {
        return Err("Nested model archives are unsupported.".into());
    }
    scene.origin = file;
    for key in names {
        if matches!(
            key.rsplit('.').next().unwrap_or("").to_lowercase().as_str(),
            "jpg" | "png" | "webp" | "jpeg"
        ) {
            let bytes = storage::member(&mut archive, &key, remaining)?;
            remaining -= bytes.len();
            scene.files.insert(key, bytes);
        }
    }
    scene.read(mime, &data, transform)?;
    Ok(scene.finish())
}
