//! Parametric furniture compiles to an ordinary, self-contained GLB. The
//! recipe in its extras travels with copies, floor templates and catalogues.
//! No external files, executable expressions or runtime model dependencies.
mod geometry;
mod texture;
mod vanity;
use crate::{exchange, scene, storage, *};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub use texture::{Sample, Swatch};
pub use vanity::Vanity;

const PREFIX: &str = "assembly-";
const SOURCE: &str = "Open Home 3D · assembled furniture";
pub const MAX_PARTS: usize = 96;
pub const MAX_MATERIALS: usize = 16;
pub const MAX_SWATCHES: usize = 8;
// User imports, earlier catalogue variants and saved layouts may share assets.
fn retire_unused(staged: &mut Project, old: &Item) {
    let used = staged.used_assets();
    let retired: Vec<_> = old
        .asset_keys()
        .filter(|key| {
            !used.contains(key.as_str())
                && staged.assets.get(*key).is_some_and(|a| a.source == SOURCE)
        })
        .collect();
    for key in retired {
        staged.assets.remove(key);
    }
}
const MAX_TRIANGLES: usize = 32_000;
const MAX_COPIES: usize = 256;
const MAX_RECIPE: usize = 768 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub name: String,
    pub materials: Vec<Material>,
    pub parts: Vec<Component>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub name: String,
    #[serde(default)]
    pub finish: Finish,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Paint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metallic: Option<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub glass: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swatch: Option<Swatch>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Box,
    Panel,
    Frame,
    Drawer,
    Cylinder,
    Ellipsoid,
    Beam,
    Rod,
    Mesh,
}

fn one() -> usize {
    1
}
fn single(n: &usize) -> bool {
    *n == 1
}
fn zero(v: &[f32; 3]) -> bool {
    *v == [0.; 3]
}

/// All local coordinates are [right, front, up] in mm, before placement.
/// A named part can represent e.g. one bank of shelves or one drawer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub name: String,
    pub shape: Shape,
    pub material: String,
    #[serde(default)]
    pub at: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "zero")]
    pub rotate: [f32; 3],
    #[serde(default = "one", skip_serializing_if = "single")]
    pub count: usize,
    #[serde(default, skip_serializing_if = "zero")]
    pub step: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rail_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notch: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Point>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vertices: Vec<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triangles: Vec<[usize; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uv: Vec<[f32; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vertical_grain: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    /// Lower left rear corner, including open drawers and projecting details.
    pub min: [f64; 3],
    pub size: [f64; 3],
    pub triangles: usize,
    pub copies: usize,
}

impl Metrics {
    pub fn center(&self) -> Point {
        pt(
            self.min[0] + self.size[0] * 0.5,
            self.min[1] + self.size[1] * 0.5,
        )
    }
}

fn label(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 120 && !name.chars().any(char::is_control)
}

impl Design {
    fn validate(&self) -> Result<()> {
        if !label(&self.name)
            || !(1..=MAX_PARTS).contains(&self.parts.len())
            || !(1..=MAX_MATERIALS).contains(&self.materials.len())
        {
            return Err(format!(
                "Give the piece a short name, 1–{MAX_PARTS} parts and 1–{MAX_MATERIALS} materials."
            ));
        }
        let mut names = BTreeSet::new();
        let mut photos = 0;
        for m in &self.materials {
            if !label(&m.name) || !names.insert(&m.name) {
                return Err("Use unique, nonempty material names up to 120 bytes.".into());
            }
            if [m.roughness, m.metallic]
                .into_iter()
                .flatten()
                .any(|v| !(0.0..=1.).contains(&v))
            {
                return Err("Metallic and roughness must be between 0 and 1.".into());
            }
            if let Some(swatch) = &m.swatch {
                photos += 1;
                if photos > MAX_SWATCHES {
                    return Err(format!("Use up to {MAX_SWATCHES} photo samples per piece."));
                }
                swatch.check()?;
            }
        }
        let mut parts = BTreeSet::new();
        let mut copies = 0;
        for c in &self.parts {
            if !label(&c.name) || !parts.insert(&c.name) {
                return Err("Use unique, nonempty part names up to 120 bytes.".into());
            }
            if !names.contains(&c.material) {
                return Err(format!(
                    "Part {} needs a material from this piece's palette.",
                    c.name
                ));
            }
            if !(1..=64).contains(&c.count) || (c.count > 1 && zero(&c.step)) {
                return Err(format!(
                    "{} needs count 1–64 and a step for repeated parts.",
                    c.name
                ));
            }
            copies += c.count;
            if copies > MAX_COPIES {
                return Err(format!("Use at most {MAX_COPIES} parts including copies."));
            }
        }
        if serde_json::to_vec(self).map_err(storage::err)?.len() > MAX_RECIPE {
            return Err("The furniture design is too large. Simplify the geometry.".into());
        }
        Ok(())
    }

    pub fn metrics(&self) -> Result<Metrics> {
        self.geometry().map(|(_, m)| m)
    }

    pub fn is_assembly(item: &Item) -> bool {
        item.model
            .as_ref()
            .is_some_and(|key| item.kind.strip_prefix(PREFIX) == Some(key.as_str()))
    }

    /// Only read the known recipe on our own generated models. Never expose
    /// arbitrary glTF extras, embedded images or import information to chat.
    pub fn read(p: &Project, item: &Item) -> Result<Self> {
        #[derive(Deserialize)]
        struct Manifest {
            extras: Extras,
        }
        #[derive(Deserialize)]
        struct Extras {
            oh3d_furniture_v1: Design,
        }
        const ERR: &str = "Choose a piece built with build_furniture.";
        if !Self::is_assembly(item) {
            return Err(ERR.into());
        }
        let asset = p.assets.get(item.model.as_ref().ok_or(ERR)?).ok_or(ERR)?;
        let bytes = asset.bytes.as_slice();
        if asset.media != "model/gltf-binary"
            || bytes.len() < 20
            || &bytes[..4] != b"glTF"
            || &bytes[16..20] != b"JSON"
        {
            return Err(ERR.into());
        }
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        if len > 2 * 1024 * 1024 || len > bytes.len() - 20 {
            return Err(ERR.into());
        }
        let data: Manifest = serde_json::from_slice(&bytes[20..20 + len]).map_err(|_| ERR)?;
        let d = data.extras.oh3d_furniture_v1;
        d.validate()?;
        Ok(d)
    }

    fn compile(&self) -> Result<(Item, BTreeMap<String, Asset>)> {
        let (mut scene, metrics) = self.geometry()?;
        let mut textures = Project::blank();
        for (index, material) in self.materials.iter().enumerate() {
            if let Some(part) = scene.parts.iter_mut().find(|p| p.id == index as Id + 1) {
                let on_drawers = self
                    .parts
                    .iter()
                    .any(|c| c.shape == Shape::Drawer && c.material == material.name);
                part.surface = material.surface(&mut textures, on_drawers)?;
            }
        }
        let bytes = exchange::gltf_with_extras(
            &textures,
            &scene,
            true,
            Some(serde_json::json!({"oh3d_furniture_v1":self})),
        )?;
        let model = exchange::ModelImport::from_bytes(
            bytes,
            "model/gltf-binary",
            self.name.clone(),
            format!("{}.glb", self.name),
        )?;
        let (mut item, mut assets) = model.fitted(
            exchange::ModelSize::Exact(metrics.size),
            exchange::ModelUp::Y,
        )?;
        item.kind = format!(
            "{PREFIX}{}",
            item.model.as_ref().ok_or("Missing assembled model.")?
        );
        for asset in assets.values_mut() {
            asset.source = SOURCE.to_owned();
        }
        // All material colours, including plain white, are already in the mesh.
        item.surface.color = [255; 3];
        item.price = 0.;
        Ok((item, assets))
    }

    /// Replay the same self-contained command on approval, in the CLI and
    /// during revision. Keep a placed instance distinct from its library copy.
    pub(crate) fn apply(
        &self,
        p: &mut Project,
        level: usize,
        id: Option<Id>,
        at: Point,
        angle: f64,
        catalogue: bool,
    ) -> Result<Id> {
        let previous = if let Some(id) = id {
            let item = p.levels[level]
                .items
                .iter()
                .find(|i| i.id == id)
                .ok_or("Unknown furniture ID.")?;
            if !Self::is_assembly(item) {
                return Err("Only an assembled piece can be revised by parts.".into());
            }
            Some((item, Self::read(p, item)?))
        } else {
            None
        };
        let mut staged = p.clone();
        let mut item = if let Some((old, design)) = &previous
            && design == self
            && old.name == self.name
        {
            // Moving a piece or saving a preset does not require remeshing
            // and must keep the user's instance-specific appearance.
            (*old).clone()
        } else {
            let (mut item, assets) = self.compile()?;
            for (hash, asset) in assets {
                staged.assets.entry(hash).or_insert(asset);
            }
            if let Some((old, design)) = &previous {
                // Keep the user's scale if the instance has since been resized.
                let size = design.metrics()?.size;
                item.width *= old.width / size[0];
                item.depth *= old.depth / size[1];
                item.height *= old.height / size[2];
                item.price = old.price;
                item.elevation = old.elevation;
                item.group = old.group;
                item.surface.color = old.surface.color;
                item.surface.optics = old.surface.optics;
                item.surface.product.clone_from(&old.surface.product);
            }
            item
        };
        if catalogue {
            item.preset = Some(staged.remember(&item)?);
        }
        let id = id.unwrap_or_else(|| staged.id());
        item.id = id;
        item.pos = at;
        item.angle = angle;
        let floor = &mut staged.levels[level];
        if let Some((old, _)) = previous {
            *floor.items.iter_mut().find(|i| i.id == id).unwrap() = item;
            // A revised one-off model may no longer need its old GLB or
            // sampled map. Preserve other imports, presets and layout copies.
            retire_unused(&mut staged, old);
        } else {
            item.elevation = floor.drop_height(&item);
            floor.items.push(item);
        }
        staged.validate()?;
        storage::check_space(&staged)?;
        *p = staged;
        Ok(id)
    }
}
