use super::*;
use crate::{exchange, scene};

/// Resolve URL-encoded *member names*, never URLs or filesystem paths.
/// Literal percent symbols are tried first. Reject encoded path separators
/// and re-check component boundaries after decoding.
fn decoded_member(path: &str) -> Result<String> {
    let bad = || "Expected a relative archive member".to_string();
    if path.len() > 4096 {
        return Err(bad());
    }
    let mut out = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(c) = bytes.next() {
        if c == b'%' {
            let mut hex = || {
                bytes
                    .next()
                    .and_then(|b| (b as char).to_digit(16))
                    .ok_or_else(bad)
            };
            let decoded = (hex()? * 16 + hex()?) as u8;
            if decoded == b'/' {
                return Err(bad());
            }
            out.push(decoded);
        } else {
            out.push(c);
        }
    }
    let decoded = String::from_utf8(out).map_err(err)?;
    if decoded.contains([':', '\\', '\0'])
        || decoded.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return Err(bad());
    }
    Ok(decoded)
}

pub(super) fn wire_light(mime: &str, data: &[u8]) -> bool {
    mime == "model/obj"
        && data
            .split(|b| *b == b'\n')
            .any(|line| line.starts_with(b"g sweethome3d_light_source"))
        && !data
            .split(|b| *b == b'\n')
            .any(|line| line.trim_ascii_start().starts_with(b"f "))
}

pub(super) fn polish(n: Node, key: &str) -> Option<Optics> {
    let value = n.attribute(key)?.parse::<f32>().ok()?;
    // Architectural fields are primitive floats. Zero is also the omitted default.
    if value.is_finite() && (key == "shininess" || value > 0.) {
        Some(Optics::polish(value))
    } else {
        None
    }
}

struct MaterialInfo {
    treads: Option<Box<TreadSeries>>,
    terrain: Option<std::sync::Arc<HeightField>>,
    closed: bool,
    rest: Option<u8>,
    texture: Option<String>,
    colored: bool,
}

pub(super) struct Contents<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    images: HashMap<String, Option<(String, u32)>>,
    models: HashMap<String, Option<String>>,
    variants: HashMap<String, Option<MaterialInfo>>,
    budget: usize,
    pub warnings: Vec<String>,
}
impl<'a> Contents<'a> {
    pub fn new(zip: zip::ZipArchive<Cursor<&'a [u8]>>, metadata: usize) -> Self {
        Self {
            zip,
            images: HashMap::new(),
            models: HashMap::new(),
            variants: HashMap::new(),
            budget: PROJECT_LIMIT.saturating_sub(metadata),
            warnings: vec![],
        }
    }
    fn resolve(&self, path: &str) -> Result<String> {
        if path.len() <= 4096
            && !path.contains([':', '\\', '\0'])
            && !path.split('/').any(|p| matches!(p, "" | "." | ".."))
            && self.zip.index_for_name(path).is_some()
        {
            return Ok(path.to_string());
        }
        decoded_member(path)
    }
    pub fn take(&mut self, path: &str, limit: usize) -> Result<Vec<u8>> {
        let path = self.resolve(path)?;
        let bytes = member(&mut self.zip, &path, self.budget.min(limit))?;
        self.budget -= bytes.len();
        Ok(bytes)
    }
    fn image(&mut self, n: Node, p: &mut Project) -> Option<(String, u32)> {
        let key = n.attribute("image")?;
        if let Some(result) = self.images.get(key) {
            return result.clone();
        }
        let result = (|| -> Result<_> {
            let raw = self.take(key, ASSET_LIMIT)?;
            let reader = image::ImageReader::new(Cursor::new(&raw))
                .with_guessed_format()
                .map_err(err)?;
            let (w, _) = reader.into_dimensions().map_err(err)?;
            exchange::decode_image(&raw)?;
            let name = n.attribute("name").unwrap_or("Imported image");
            let mime = exchange::media(&raw);
            let digest = p.asset(
                raw,
                name.into(),
                mime,
                "Imported image",
                "Check source licence",
            )?;
            Ok((digest, w))
        })();
        if let Err(e) = &result {
            self.warnings.push(format!("Skipped image {key}. {e}"));
        }
        let entry = result.ok();
        self.images.insert(key.to_owned(), entry.clone());
        entry
    }
    pub fn texture(&mut self, n: Node, attribute: &str, p: &mut Project) -> Option<Surface> {
        let node = n.children().find(|c| {
            c.has_tag_name("texture") && c.attribute("attribute").unwrap_or("texture") == attribute
        })?;
        let (key, _) = self.image(node, p)?;
        let mut surface = Surface::new([255; 3], Finish::Matte);
        surface.texture = Some(key);
        let scale = attr(node, "scale", 1.).unwrap_or(1.).clamp(0.001, 1000.);
        let mapping = TextureMapping {
            angle: attr(node, "angle", 0.)
                .unwrap_or(0.)
                .to_degrees()
                .rem_euclid(360.) as f32,
            offset: [
                attr(node, "xOffset", 0.).unwrap_or(0.) as f32,
                -attr(node, "yOffset", 0.).unwrap_or(0.) as f32,
            ],
            scale: scale as f32,
        };
        if mapping != TextureMapping::default() && mapping.valid() {
            surface.mapping = Some(mapping);
        }
        let mut size = ["width", "height"].map(|s| attr(node, s, 100.).unwrap_or(100.));
        // A missing physical size is written as -1 on imported maps.
        // The source then maps one repeat per metre, before user scaling.
        if size.iter().any(|d| *d <= 0.) {
            size = [100.; 2];
        }
        surface.repeat = Some(size.map(|d| (d * scale * 10.).clamp(1., 100_000.) as f32));
        Some(surface)
    }
    pub fn wall(&mut self, n: Node, p: &mut Project, w: &mut Wall) {
        *w.baseboards = Baseboards::none();
        for (face, key) in [(WallSide::Left, "leftSide"), (WallSide::Right, "rightSide")] {
            let mut paint = self.texture(n, &format!("{key}Texture"), p).or_else(|| {
                color(n, &format!("{key}Color")).map(|c| Surface::new(c, Finish::Matte))
            });
            if let Some(optics) = polish(n, &format!("{key}Shininess")) {
                paint.get_or_insert_with(|| w.surface.clone()).optics = Some(optics);
            }
            w.set_face(face, paint);
            let name = format!("{key}Baseboard");
            if let Some(b) = n.children().find(|c| {
                c.has_tag_name("baseboard") && c.attribute("attribute") == Some(name.as_str())
            }) {
                let thickness = attr(b, "thickness", 1.).unwrap_or(1.) * 10.;
                let height = attr(b, "height", 7.).unwrap_or(7.) * 10.;
                if (0.1..=500.).contains(&thickness) && (0.1..=50000.).contains(&height) {
                    let surface = self
                        .texture(b, "texture", p)
                        .or_else(|| color(b, "color").map(|c| Surface::new(c, Finish::Matte)));
                    w.baseboards.set(
                        face,
                        Some(Baseboard {
                            thickness,
                            height,
                            surface,
                        }),
                    );
                } else {
                    self.warnings
                        .push(format!("Wall {} · Invalid baseboard dimensions.", w.id));
                }
            }
        }
    }
    pub fn blueprint(&mut self, n: Node, p: &mut Project, level: usize) -> Result<()> {
        if let Some((asset, pixels)) = self.image(n, p) {
            let from = pt(
                attr(n, "scaleDistanceXStart", 0.)?,
                attr(n, "scaleDistanceYStart", 0.)?,
            );
            let to = pt(
                attr(n, "scaleDistanceXEnd", 0.)?,
                attr(n, "scaleDistanceYEnd", 0.)?,
            );
            let width = attr(n, "scaleDistance", 0.)? * 10. * pixels as f64 / from.distance(to);
            let origin = -pos(n, "Origin")?;
            if !valid(origin) || !(10.0..=1e6).contains(&width) {
                self.warnings
                    .push("Skipped a background image without a valid scale.".into());
                return Ok(());
            }
            p.levels[level].layers[3].hidden = n.attribute("visible") == Some("false");
            p.levels[level].blueprint = Some(Blueprint {
                pdf: None,
                correction: None,
                asset,
                original: None,
                origin,
                width,
                opacity: 0.5,
            });
        }
        Ok(())
    }
}

pub(super) fn compass(n: Node, p: &mut Project) -> Result<()> {
    for (field, key, max) in [
        (&mut p.sun.latitude, "latitude", 90.),
        (&mut p.sun.longitude, "longitude", 180.),
    ] {
        let v = attr(n, key, field.to_radians())?.to_degrees();
        if v.abs() <= max + 0.001 {
            *field = v.clamp(-max, max)
        }
    }
    p.sun.north = attr(n, "northDirection", 0.)?.to_degrees().rem_euclid(360.);
    Ok(())
}

pub(super) fn viewpoint(n: Node, p: &mut Project) -> Result<()> {
    let position = pos(n, "")?;
    let z = attr(n, "z", 160.)? * 10.;
    let Some(level) = p
        .levels
        .iter_mut()
        .filter(|l| l.elevation <= z)
        .max_by(|a, b| a.elevation.total_cmp(&b.elevation))
    else {
        return Ok(());
    };
    if level.shots.len() >= 256 {
        return Ok(());
    }
    let yaw = attr(n, "yaw", 0.)? as f32;
    let pitch = attr(n, "pitch", 0.)? as f32;
    let eye = scene::xyz(position, z - level.elevation);
    let direction = glam::vec3(
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    );
    // The source uses a horizontal lens. Our saved camera stores vertical
    // field of view, converted at the default widescreen recording aspect.
    let horizontal = attr(n, "fieldOfView", 1.13446)? as f32;
    let pose = scene::CameraPose {
        eye,
        target: eye + direction,
        fov: 2. * ((horizontal / 2.).tan() * 9. / 16.).atan(),
    };
    if pose.valid() {
        level.shots.push(scene::Shot {
            pose,
            cutaway: false,
        });
    }
    Ok(())
}

pub(super) fn orientation(
    rotation: Option<&str>,
    mirror: bool,
    pitch: f32,
    roll: f32,
) -> Result<[f32; 9]> {
    use glam::{Mat3, Vec3};
    let mut m = if let Some(raw) = rotation {
        let a = raw
            .split_ascii_whitespace()
            .take(10)
            .map(|s| s.parse::<f32>().map_err(err))
            .collect::<Result<Vec<_>>>()?;
        if a.len() != 9 {
            return Err("Expected nine model rotation values.".into());
        }
        Mat3::from_cols_slice(&a).transpose()
    } else {
        Mat3::IDENTITY
    };
    m = Mat3::from_rotation_z(-roll) * Mat3::from_rotation_x(-pitch) * m;
    if mirror {
        m = Mat3::from_diagonal(Vec3::new(-1., 1., 1.)) * m;
    }
    if !m.is_finite()
        || m.determinant().abs() < 0.0001
        || m.to_cols_array().iter().any(|x| x.abs() > 10.)
    {
        return Err("Invalid model rotation.".into());
    }
    Ok(m.to_cols_array())
}

impl Contents<'_> {
    pub(super) fn original(
        &mut self,
        model: &str,
        credit: &str,
        p: &mut Project,
    ) -> Result<String> {
        let (path, mime, bytes) = self.model_data(model)?;
        p.asset(bytes, path, mime, credit, "Check source licence")
    }
    fn model_data(&mut self, model: &str) -> Result<(String, &'static str, Vec<u8>)> {
        let path = self.resolve(model)?;
        let data = self.take(&path, ASSET_LIMIT)?;
        let (mime, bytes) =
            exchange::mesh::legacy::bundle(&path, data, |file, limit| self.take(file, limit))?;
        Ok((path, mime, bytes))
    }
    pub fn dress(&mut self, node: Node, p: &mut Project, i: &mut Item) -> Result<()> {
        let paint = color(node, "color");
        let texture = self.texture(node, "texture", p);
        if let Some(tx) = &texture {
            i.surface = tx.clone();
        }
        let response = polish(node, "shininess");
        i.surface.optics = response;
        let Some(model) = node.attribute("model") else {
            return Ok(());
        };
        if !self.models.contains_key(model) {
            let hash = match self.model_data(model) {
                Ok((_, mime, bytes)) if i.lamp.is_some() && wire_light(mime, &bytes) => None,
                Ok((path, mime, bytes)) => Some(p.asset(
                    bytes,
                    path,
                    mime,
                    node.attribute("creator").unwrap_or("Imported model"),
                    "Check source licence",
                )?),
                Err(e) => {
                    self.warnings.push(format!(
                        "The 3D model for {} was missing. Its saved dimensions were used. {e}",
                        i.name
                    ));
                    None
                }
            };
            self.models.insert(model.to_owned(), hash);
        }
        let Some(hash) = &self.models[model] else {
            return Ok(());
        };
        i.model = Some(hash.clone());
        let axes = orientation(
            node.attribute("modelRotation"),
            node.attribute("modelMirrored") == Some("true"),
            attr(node, "pitch", 0.)? as f32,
            attr(node, "roll", 0.)? as f32,
        )
        .unwrap_or_else(|e| {
            self.warnings.push(format!("{} · {e}", i.name));
            ModelStyle::default().axes
        });
        let mut style = ModelStyle {
            axes,
            repaint: paint.is_some() || texture.is_some(),
            diffusers: node
                .children()
                .filter(|c| c.has_tag_name("lightSourceMaterial"))
                .filter_map(|c| c.attribute("name"))
                .take(128)
                .map(ToOwned::to_owned)
                .collect(),
            ..Default::default()
        };
        for node in node.children().filter(|n| n.has_tag_name("transformation")) {
            let key = node.attribute("name").unwrap_or("");
            let matrix = node
                .attribute("matrix")
                .unwrap_or("")
                .split_ascii_whitespace()
                .take(13)
                .map(str::parse::<f32>)
                .collect::<std::result::Result<Vec<_>, _>>()
                .ok()
                .and_then(|v| <[f32; 12]>::try_from(v).ok());
            if let Some(m) = matrix
                && !key.is_empty()
                && key.len() <= 512
                && m.iter().all(|v| v.abs() <= 1e7)
                && style.poses.len() < 128
            {
                style.poses.insert(key.to_owned(), m);
            } else {
                self.warnings
                    .push(format!("{} · Invalid component transform.", i.name))
            }
        }
        if !style.repaint {
            for mat in node.children().filter(|n| n.has_tag_name("material")) {
                let Some(name) = mat.attribute("name") else {
                    continue;
                };
                if mat.attribute("color").is_some_and(|s| {
                    let s = s.trim_start_matches('#');
                    s.len() == 8 && s.starts_with("00")
                }) {
                    style.hidden.insert(name.to_owned());
                    continue;
                }
                let optics = polish(mat, "shininess");
                if let Some(mut s) = self
                    .texture(mat, "texture", p)
                    .or_else(|| color(mat, "color").map(|c| Surface::new(c, Finish::Matte)))
                {
                    s.optics = optics;
                    style.materials.insert(name.to_owned(), s);
                } else if let Some(optics) = optics {
                    style.optics.insert(name.to_owned(), optics);
                }
            }
        }
        if !style.valid() {
            self.warnings
                .push(format!("Skipped invalid material settings for {}.", i.name));
            style.materials.clear();
            style.hidden.clear();
            style.diffusers.clear();
            style.optics.clear();
        }
        if style != ModelStyle::default() {
            i.model_style = Some(Box::new(style));
        }
        let mut key = i.model_key().unwrap();
        if let Some(m) = &i.mount {
            key.push_str(&format!("{m:?}:{}:{}", i.width, i.depth))
        }
        if HeightField::candidate(i) {
            key.push_str(&format!(":terrain:{}:{}:{}", i.width, i.depth, i.height));
        }
        if i.shaft.is_some() {
            key.push_str(&format!(":stair:{}:{}:{}", i.width, i.depth, i.height));
        }
        if !self.variants.contains_key(&key) {
            let material = match exchange::mesh::item_geometry(p, i) {
                Ok(mesh) => {
                    let colored =
                        mesh.texture.is_some() || mesh.vertices.iter().any(|v| v.color != [255; 3]);
                    let map = mesh
                        .texture
                        .map(|img| {
                            p.asset(
                                exchange::png(&img)?,
                                format!("{model} · colour map"),
                                "image/png",
                                "Imported colour map",
                                "Check source licence",
                            )
                        })
                        .transpose()?;
                    let treads = i
                        .shaft
                        .as_ref()
                        .and_then(|_| TreadSeries::read(i, &mesh.vertices));
                    Some(MaterialInfo {
                        terrain: HeightField::read_shape(i, &mesh.vertices, treads.is_some()),
                        treads,
                        closed: i.mount.is_some() && WallMount::is_closed(&mesh.vertices),
                        rest: i.mount.as_ref().and_then(|m| {
                            m.initial_pose(&mesh.vertices, i.width, i.depth, i.height)
                        }),
                        texture: map,
                        colored,
                    })
                }
                Err(reason) => {
                    self.warnings.push(format!("The 3D model for {} is unsupported. Its saved dimensions were used. {reason}",i.name));
                    None
                }
            };
            self.variants.insert(key.clone(), material);
        }
        if let Some(info) = &self.variants[&key] {
            i.height_field = info.terrain.clone();
            if let Some(shaft) = &mut i.shaft {
                shaft.treads = info.treads.clone();
            }
            if let Some(m) = &mut i.mount {
                m.closed = info.closed;
                m.rest = info.rest;
            }
            if texture.is_none() {
                i.surface = Surface::new(
                    paint.unwrap_or(if info.colored { [255; 3] } else { [211; 3] }),
                    Finish::Matte,
                );
                i.surface.texture = info.texture.clone();
                i.surface.optics = response;
            }
        } else {
            i.model = None;
            i.model_style = None;
        }
        Ok(())
    }
}
