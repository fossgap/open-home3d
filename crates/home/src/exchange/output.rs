use super::{Drawing, Paper};
use crate::*;
pub fn estimate(p: &Project) -> (f64, f64, f64) {
    let gross = p.levels.iter().map(Level::area).sum::<f64>();
    let openings = p
        .stair_links(false)
        .iter()
        .map(Stairway::opening_area)
        .sum::<f64>();
    let area = (gross - openings).max(0.);
    let walls = p
        .levels
        .iter()
        .flat_map(|l| &l.walls)
        .map(|w| {
            (w.length() * (w.height + w.end_height)
                - 2. * w.openings.iter().map(|o| o.width * o.height).sum::<f64>())
                / 1e6
        })
        .sum();
    let amount = p
        .levels
        .iter()
        .flat_map(|l| &l.items)
        .map(|i| i.price)
        .sum();
    (area, walls, amount)
}
pub fn shopping(p: &Project) -> String {
    let quote = |s: &str| {
        format!(
            "\"{}{}\"",
            if s.trim_start().starts_with(['=', '+', '-', '@']) {
                "'"
            } else {
                ""
            },
            s.replace('"', "\"\"")
        )
    };
    let mut list = String::from("Level,Item,Width mm,Depth mm,Height mm,EUR\n");
    for l in &p.levels {
        for i in &l.items {
            list.push_str(&format!(
                "{},{},{},{},{},{:.2}\n",
                quote(&l.name),
                quote(&i.name),
                i.width,
                i.depth,
                i.height,
                i.price
            ));
        }
    }
    let (a, w, t) = estimate(p);
    list.push_str(&format!(
        ",Flooring,,,,{:.2}\n,Paint,,,,{:.2}\n,Total,,,,{:.2}\n",
        a * p.floor_cost,
        w * p.paint_cost,
        t + a * p.floor_cost + w * p.paint_cost
    ));
    list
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
