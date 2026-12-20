//! Static models for editors that predate glTF. Bake the per-surface tint
//! into diffuse maps because a COLLADA common profile selects either a map
//! or a colour, and different 3DS readers combine them differently.
use super::{Output, credits, escape, png};
use crate::{
    scene::{self, Scene, Vertex},
    storage::err,
    *,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
mod collada;
mod studio;

// 3DS uses 16-bit indices. This is also the triangle limit per Google Earth
// Model. Split between complete triangles, including inside imported assets.
const FACES: usize = u16::MAX as usize / 3;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Material {
    paint: Paint,
    optics: Optics,
    glass: bool,
    light: [u32; 3],
    image: Option<usize>,
}
struct Mesh {
    owner: Id,
    vertices: Vec<Vertex>,
    groups: BTreeMap<usize, Vec<[u16; 3]>>,
    count: usize,
    gradients: bool,
}
struct Model {
    materials: Vec<Material>,
    meshes: Vec<Mesh>,
    pictures: Vec<Vec<u8>>,
    credits: Vec<String>,
    timestamp: String,
}

fn filename(index: usize) -> String {
    format!("T{index:07}.PNG")
}

#[derive(Default)]
struct Images {
    indices: BTreeMap<(String, Paint), usize>,
    data: Vec<Vec<u8>>,
    bytes: usize,
}

impl Images {
    fn add(&mut self, p: &Project, surface: &Surface, tint: Paint) -> Result<usize> {
        let key = (
            surface
                .texture
                .clone()
                .unwrap_or_else(|| format!("{:?}", surface.finish)),
            tint,
        );
        if let Some(&known) = self.indices.get(&key) {
            return Ok(known);
        }
        if self.data.len() >= 1000 {
            return Err("Too many colour maps. Export a GLB or one floor at a time.".into());
        }
        let mut img = scene::image_for(p, surface).ok_or("Missing surface image.")?;
        let paint = scene::linear(tint);
        let table: [Paint; 256] = std::array::from_fn(|value| {
            let channel = scene::linear([value as u8; 3])[0];
            std::array::from_fn(|i| super::mesh::srgb(channel * paint[i]))
        });
        let bytes = if img
            .pixels()
            .all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255)
        {
            // A built-in pattern is already a byte of lightness per texel.
            // Use it as the palette index. Every tinted texel is exact.
            let indices = img.pixels().map(|p| p[0]).collect::<Vec<_>>();
            let mut data = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut data, img.width(), img.height());
                encoder.set_color(png::ColorType::Indexed);
                encoder.set_depth(png::BitDepth::Eight);
                encoder.set_palette(table.as_flattened());
                let mut writer = encoder.write_header().map_err(err)?;
                writer.write_image_data(&indices).map_err(err)?;
                writer.finish().map_err(err)?;
            }
            data
        } else {
            if tint != [255; 3] {
                for pixel in img.pixels_mut() {
                    for i in 0..3 {
                        pixel[i] = table[pixel[i] as usize][i];
                    }
                }
            }
            png(&img)?
        };
        self.bytes += bytes.len();
        if self.bytes > storage::PROJECT_LIMIT {
            return Err("Too many colour maps. Export a GLB or one floor at a time.".into());
        }
        let id = self.data.len();
        self.indices.insert(key, id);
        self.data.push(bytes);
        Ok(id)
    }
}
impl Model {
    fn from_scene(p: &Project, scene: &Scene, maps: bool, studio: bool) -> Result<Self> {
        let mut images = Images::default();
        let mut finishes = BTreeMap::new();
        let mut materials = Vec::new();
        let mut meshes = Vec::new();
        let mut remaining = FACES;
        for part in &scene.parts {
            let surface = &part.surface;
            let textured = maps && (surface.texture.is_some() || surface.finish.textured());
            let mut triangles = part.vertices.chunks_exact(3);
            while triangles.len() > 0 {
                let count = remaining.min(triangles.len());
                remaining -= count;
                if remaining == 0 {
                    remaining = FACES;
                }
                let mut mesh = Mesh {
                    owner: part.id,
                    vertices: vec![],
                    groups: BTreeMap::new(),
                    count,
                    gradients: false,
                };
                let mut ids = HashMap::new();
                for tri in triangles.by_ref().take(count) {
                    let uniform = tri[0].color == tri[1].color && tri[1].color == tri[2].color;
                    let gradient = !uniform && !studio;
                    mesh.gradients |= gradient;
                    let mut paint = if uniform {
                        tri[0].color
                    } else if gradient {
                        [255; 3]
                    } else {
                        std::array::from_fn(|c| {
                            ((tri.iter().map(|v| u16::from(v.color[c])).sum::<u16>() + 1) / 3) as u8
                        })
                    };
                    let image = if textured {
                        let index = images.add(p, surface, paint)?;
                        paint = [255; 3];
                        Some(index)
                    } else {
                        None
                    };
                    let key = Material {
                        paint,
                        optics: surface.optics(),
                        glass: part.role.is_glass(),
                        light: part.emission.to_array().map(f32::to_bits),
                        image,
                    };
                    let mat = *finishes.entry(key).or_insert_with(|| {
                        materials.push(key);
                        materials.len() - 1
                    });
                    if materials.len() > 32_767 {
                        return Err(
                            "Too many materials. Export a GLB or one floor at a time.".into()
                        );
                    }
                    let face = std::array::from_fn(|corner| {
                        let mut v = tri[corner];
                        if !gradient {
                            v.color = [255; 3]
                        }
                        let key = (
                            v.position.to_array().map(f32::to_bits),
                            v.normal.to_array().map(f32::to_bits),
                            v.uv.to_array().map(f32::to_bits),
                            v.color,
                        );
                        *ids.entry(key).or_insert_with(|| {
                            let i = mesh.vertices.len() as u16;
                            mesh.vertices.push(v);
                            i
                        })
                    });
                    mesh.groups.entry(mat).or_default().push(face);
                }
                meshes.push(mesh);
            }
        }
        if meshes.is_empty() {
            return Err("Add visible geometry before exporting".into());
        }
        Ok(Self {
            meshes,
            pictures: images.data,
            credits: credits(p, scene),
            materials,
            timestamp: storage::utc_timestamp(std::time::SystemTime::now())
                .unwrap_or_else(|| "1970-01-01T00:00:00Z".into()),
        })
    }
}

pub(super) fn export(p: &Project, scene: &Scene, output: Output) -> Result<Vec<u8>> {
    use Output::*;
    let model = Model::from_scene(
        p,
        scene,
        !matches!(output, Dae | Studio),
        matches!(output, Studio | StudioBundle),
    )?;
    if output == Studio {
        return studio::encode(&model);
    }
    if output == Dae {
        return Ok(collada::encode(&model, &model.meshes).into_bytes());
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let file = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut add = |path: &str, data: &[u8]| -> Result<()> {
        zip.start_file(path, file).map_err(err)?;
        zip.write_all(data).map_err(err)
    };
    let folder = match output {
        DaeBundle => {
            add(
                "scene.dae",
                collada::encode(&model, &model.meshes).as_bytes(),
            )?;
            ""
        }
        StudioBundle => {
            add("SCENE.3DS", &studio::encode(&model)?)?;
            ""
        }
        Kmz | KmzLocated => {
            let mut groups = Vec::new();
            let (mut start, mut triangles) = (0, 0);
            for (i, mesh) in model.meshes.iter().enumerate() {
                if mesh.count + triangles > FACES {
                    groups.push(&model.meshes[start..i]);
                    start = i;
                    triangles = 0;
                }
                triangles += mesh.count;
            }
            groups.push(&model.meshes[start..]);
            let location = (output == KmzLocated).then_some(&p.sun);
            add(
                "doc.kml",
                collada::placemarks(groups.len(), location).as_bytes(),
            )?;
            for (i, group) in groups.iter().enumerate() {
                add(
                    &format!("models/home{i}.dae"),
                    collada::encode(&model, group).as_bytes(),
                )?;
            }
            "models/"
        }
        _ => unreachable!(),
    };
    if !model.credits.is_empty() {
        add("CREDITS.txt", model.credits.join("\n").as_bytes())?;
    }
    for (i, bytes) in model.pictures.iter().enumerate() {
        zip.start_file(
            format!("{folder}{}", filename(i)),
            file.compression_method(CompressionMethod::Stored),
        )
        .map_err(err)?;
        zip.write_all(bytes).map_err(err)?;
    }
    Ok(zip.finish().map_err(err)?.into_inner())
}
