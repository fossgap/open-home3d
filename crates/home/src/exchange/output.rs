use super::{Drawing, Paper};
pub use crate::estimate::shopping;
use crate::*;
pub fn estimate(p: &Project) -> (f64, f64, f64) {
    let totals = p.estimate();
    (totals.floors, totals.walls, totals.furniture)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    List,
    Json,
    Html,
    Glb,
    Gltf,
    Obj,
    ObjBundle,
    Pdf,
    Svg,
    Png,
}
impl Output {
    pub fn ext(self) -> &'static [&'static str] {
        match self {
            Self::List => &["csv"],
            Self::Json => &["json"],
            Self::Html => &["html", "htm"],
            Self::Glb => &["glb"],
            Self::Gltf => &["gltf"],
            Self::Obj => &["obj"],
            Self::ObjBundle => &["zip"],
            Self::Pdf => &["pdf"],
            Self::Svg => &["svg"],
            Self::Png => &["png"],
        }
    }
    pub fn from_extension(name: &str) -> Result<Self> {
        use Output::*;
        [List, Json, Html, Glb, Gltf, Obj, ObjBundle, Pdf, Svg, Png]
            .into_iter()
            .find(|f| f.ext().contains(&name.to_lowercase().as_str()))
            .ok_or("Use .pdf, .svg, .png, .glb, .gltf, .obj, .zip, .html, .csv or .json".into())
    }
    pub fn bytes(
        self,
        p: &Project,
        level: usize,
        paper: Paper,
        width: u32,
        all_levels: bool,
    ) -> Result<Vec<u8>> {
        p.validate()?;
        if level >= p.levels.len() {
            return Err("Unknown level".into());
        }
        match self {
            Self::Json => serde_json::to_vec_pretty(p).map_err(storage::err),
            Self::List => Ok(shopping(p).into_bytes()),
            Self::Html => super::tour(p, level, all_levels),
            Self::Glb | Self::Gltf | Self::Obj | Self::ObjBundle => {
                let scene = if all_levels {
                    scene::Scene::all_levels(p)
                } else {
                    scene::Scene::build(p, level)
                };
                if self == Self::ObjBundle {
                    super::obj_bundle(p, &scene)
                } else if self == Self::Obj {
                    Ok(super::obj(p, &scene).into_bytes())
                } else {
                    super::gltf(p, &scene, self == Self::Glb)
                }
            }
            Self::Pdf => paper.pdf(p, level, all_levels),
            Self::Svg | Self::Png => {
                if paper.pages(p, all_levels) > 1 {
                    return Err(
                        "Choose PDF for a multi-page drawing or export a single sheet.".into(),
                    );
                }
                let page = Drawing::page(p, level, paper, all_levels, 0)?;
                if self == Self::Svg {
                    Ok(page.svg().into_bytes())
                } else {
                    super::png(&page.raster(width)?)
                }
            }
        }
    }
}
