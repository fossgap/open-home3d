//! Measured model loading and review share one bounded decode. Nothing is
//! added to a catalogue until the dimensions are valid and accepted.
use super::{ModelVertex, asset_name, png};
use crate::{storage::*, *};
use glam::{Mat3, Vec3};
use std::collections::BTreeMap;
use std::path::Path;

/// Use the source model's proportions or fit it to explicit measurements.
/// OBJ and 3DS are commonly unitless. glTF uses metres and COLLADA has
/// already applied its unit conversion before the bounding box is taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModelSize {
    MillimetresPerUnit(f64),
    Exact([f64; 3]),
}
pub fn import_mesh(p: &mut Project, path: &Path, size: [f64; 3]) -> Result<String> {
    import_scaled_mesh(p, path, ModelSize::Exact(size))
}
pub fn import_scaled_mesh(p: &mut Project, path: &Path, scale: ModelSize) -> Result<String> {
    ModelImport::read(path)?.insert(p, scale, ModelUp::Y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ModelUp {
    X,
    #[default]
    Y,
    Z,
}
impl ModelUp {
    pub(crate) fn axes(self) -> Mat3 {
        match self {
            Self::X => Mat3::from_cols(Vec3::Y, -Vec3::X, Vec3::Z),
            Self::Y => Mat3::IDENTITY,
            Self::Z => Mat3::from_cols(Vec3::X, -Vec3::Z, Vec3::Y),
        }
    }
    fn permute(self, extent: Vec3) -> Vec3 {
        (self.axes() * extent).abs()
    }
}
pub struct ModelImport {
    item: Item,
    assets: BTreeMap<String, Asset>,
    extent: Vec3,
    pub(crate) vertices: Vec<ModelVertex>,
    pub(crate) texture: Option<image::RgbaImage>,
}
impl ModelImport {
    pub fn read(path: &Path) -> Result<Self> {
        let bytes = read_bytes(path, ASSET_LIMIT)?;
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let mime = match ext.as_str() {
            "obj" => "model/obj",
            "zip" => super::mesh::legacy::ARCHIVE,
            "dae" => super::mesh::legacy::DAE,
            "3ds" => super::mesh::legacy::STUDIO,
            "kmz" => super::mesh::legacy::KMZ,
            "gltf" => "model/gltf+json",
            "glb" => "model/gltf-binary",
            _ => return Err("Choose OBJ, DAE, 3DS, KMZ, model ZIP, GLB or embedded glTF".into()),
        };
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self::from_bytes(bytes, mime, name, asset_name(path))
    }

    pub(crate) fn from_bytes(
        bytes: Vec<u8>,
        mime: &str,
        name: String,
        source: String,
    ) -> Result<Self> {
        let (data, extent) = super::mesh::measured_model(mime, &bytes)?;
        let mut item = make("block", 0, Point::ZERO).unwrap();
        item.name = name;

        if !item.valid() {
            return Err("Invalid model dimensions".into());
        }
        let texture = data.texture.as_ref().map(png).transpose()?;
        // Stage asset handles so an oversized map cannot leave half an
        // import in the user's library. Source bytes are shared, not copied.
        let mut staged = Project::blank();

        let hash = staged.asset(bytes, source.clone(), mime, "Owner", "Private")?;
        item.kind = format!("model-{hash}");
        item.model = Some(hash);

        let colored = texture.is_some() || data.vertices.iter().any(|v| v.color != [255; 3]);
        item.surface = Surface::new(if colored { [255; 3] } else { [210; 3] }, Finish::Matte);
        if let Some(texture) = texture {
            let name = format!("{source} · embedded colour map");
            item.surface.texture =
                Some(staged.asset(texture, name, "image/png", "Owner", "Private")?);
        }
        if let Some(maps) = data.layers {
            item.model_style = Some(Box::new(ModelStyle {
                map_tile: Some(maps.tile),
                ..ModelStyle::default()
            }));
            for (kind, label, image) in [
                (MapChannel::Normal, "normal", maps.normal),
                (
                    MapChannel::Orm,
                    "occlusion, roughness and metallic",
                    maps.orm,
                ),
                (MapChannel::Emissive, "emissive", maps.emissive),
            ] {
                if let Some(image) = image {
                    let name = format!("{source} · embedded {label} map");
                    let key = staged.asset(png(&image)?, name, "image/png", "Owner", "Private")?;
                    item.surface.set_map(kind, Some(key));
                }
            }
        }

        Ok(Self {
            item,
            assets: staged.assets,
            extent,
            vertices: data.vertices,
            texture: data.texture,
        })
    }
    pub fn name(&self) -> &str {
        &self.item.name
    }
    pub fn triangles(&self) -> usize {
        self.vertices.len() / 3
    }
    pub fn credits(&mut self, credit: &str, license: &str) {
        for asset in self.assets.values_mut() {
            asset.credit = credit.to_owned();
            asset.license = license.to_owned();
        }
    }
    pub fn dimensions(&self, scale: ModelSize, up: ModelUp) -> Result<[f64; 3]> {
        let extent = up.permute(self.extent);
        let size = match scale {
            ModelSize::Exact(size) => size,
            ModelSize::MillimetresPerUnit(unit) => {
                if !unit.is_finite() || unit <= 0. {
                    return Err("Invalid model dimensions".into());
                }
                let size = [extent.x, extent.z, extent.y].map(|v| v as f64 * unit);
                if size.iter().any(|d| *d > 100_000.01) || size.iter().all(|d| *d < 0.1) {
                    return Err(
                        "Check the model units or enter dimensions between 0.1 mm and 100 m."
                            .into(),
                    );
                }
                size.map(|d| (d * 100.).round().clamp(10., 10_000_000.) / 100.)
            }
        };

        if !size.iter().all(|mm| (0.1..=100_000.).contains(mm)) {
            return Err("Invalid model dimensions".into());
        }
        Ok(size)
    }
    /// Prepare a model for either a library import or a placed assembly.
    pub(crate) fn fitted(
        mut self,
        scale: ModelSize,
        up: ModelUp,
    ) -> Result<(Item, BTreeMap<String, Asset>)> {
        let size = self.dimensions(scale, up)?;
        let mut item = self.item;
        [item.width, item.depth, item.height] = size;
        if up != ModelUp::Y {
            let rotate = up.axes();
            let centre = Vec3::Y * 0.5;
            for v in &mut self.vertices {
                v.point = rotate * (v.point - centre) + centre;
                v.normal = rotate * v.normal;
            }
            item.model_style.get_or_insert_with(Default::default).axes = rotate.to_cols_array();
        }
        item.height_field = crate::HeightField::read(&item, &self.vertices);
        Ok((item, self.assets))
    }

    pub fn insert(self, p: &mut Project, scale: ModelSize, up: ModelUp) -> Result<String> {
        let (item, assets) = self.fitted(scale, up)?;
        let mut staged = p.clone();
        let key = item.kind.clone();
        staged.custom.retain(|i| i.library_key() != key);
        staged.custom.push(item);
        for (hash, asset) in assets {
            staged.assets.entry(hash).or_insert(asset);
        }
        staged.validate()?;
        check_space(&staged)?;
        *p = staged;
        Ok(key)
    }
}
