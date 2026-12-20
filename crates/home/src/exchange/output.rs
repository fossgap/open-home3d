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
    Dae,
    Studio,
    DaeBundle,
    StudioBundle,
    Kmz,
    KmzLocated,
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
            Self::Dae => &["dae"],
            Self::Studio => &["3ds"],
            Self::DaeBundle => &["dae.zip"],
            Self::StudioBundle => &["3ds.zip"],
            Self::Kmz | Self::KmzLocated => &["kmz"],
            Self::Pdf => &["pdf"],
            Self::Svg => &["svg"],
            Self::Png => &["png"],
        }
    }
    pub fn from_path(path: &std::path::Path) -> Result<Self> {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        for kind in [Self::DaeBundle, Self::StudioBundle] {
            if name
                .strip_suffix(kind.ext()[0])
                .is_some_and(|stem| stem.ends_with('.'))
            {
                return Ok(kind);
            }
        }
        Self::from_extension(
            path.extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default(),
        )
    }
    pub fn from_extension(name: &str) -> Result<Self> {
        use Output::*;
        [
            List,
            Json,
            Html,
            Glb,
            Gltf,
            Obj,
            ObjBundle,
            Dae,
            Studio,
            DaeBundle,
            StudioBundle,
            Kmz,
            Pdf,
            Svg,
            Png,
        ]
        .into_iter()
        .find(|f| f.ext().contains(&name.to_lowercase().as_str()))
        .ok_or(
            "Use .pdf, .svg, .png, .glb, .gltf, .obj, .dae, .3ds, .kmz, .zip, .html, .csv or .json"
                .into(),
        )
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
            Self::Glb
            | Self::Gltf
            | Self::Obj
            | Self::ObjBundle
            | Self::Dae
            | Self::Studio
            | Self::DaeBundle
            | Self::StudioBundle
            | Self::Kmz
            | Self::KmzLocated => {
                let scene = if all_levels {
                    scene::Scene::all_levels(p)
                } else {
                    scene::Scene::build(p, level)
                };
                match self {
                    Self::ObjBundle => super::obj_bundle(p, &scene),
                    Self::Obj => Ok(super::obj(p, &scene).into_bytes()),
                    Self::Glb | Self::Gltf => super::gltf(p, &scene, self == Self::Glb),
                    _ => super::legacy_export::export(p, &scene, self),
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
