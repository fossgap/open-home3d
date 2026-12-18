use super::*;
use crate::{exchange, scene};

pub(super) struct Contents<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    images: HashMap<String, Option<(String, u32)>>,
    budget: usize,
    pub warnings: Vec<String>,
}
impl<'a> Contents<'a> {
    pub fn new(zip: zip::ZipArchive<Cursor<&'a [u8]>>, metadata: usize) -> Self {
        Self {
            zip,
            images: HashMap::new(),
            budget: PROJECT_LIMIT.saturating_sub(metadata),
            warnings: vec![],
        }
    }
    pub fn take(&mut self, path: &str, limit: usize) -> Result<Vec<u8>> {
        let bytes = member(&mut self.zip, path, self.budget.min(limit))?;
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
        let node = n
            .children()
            .find(|c| c.has_tag_name("texture") && c.attribute("attribute") == Some(attribute))?;
        let (key, _) = self.image(node, p)?;
        let mut surface = Surface::new([255; 3], Finish::Matte);
        surface.texture = Some(key);
        let scale = attr(node, "scale", 1.).unwrap_or(1.);
        surface.repeat = Some(["width", "height"].map(|s| {
            (attr(node, s, 100.).unwrap_or(100.) * scale * 10.).clamp(1., 100_000.) as f32
        }));
        Some(surface)
    }
    pub fn wall(&mut self, n: Node, p: &mut Project, w: &mut Wall) {
        for (face, key) in [(WallSide::Left, "leftSide"), (WallSide::Right, "rightSide")] {
            let paint = self.texture(n, &format!("{key}Texture"), p).or_else(|| {
                color(n, &format!("{key}Color")).map(|c| Surface::new(c, Finish::Matte))
            });
            w.set_face(face, paint);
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
