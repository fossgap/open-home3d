//! Single-file delivery keeps relative map paths portable and makes publishing
//! an OBJ, its material library and all textures one atomic operation.
use crate::{
    scene::{self, Scene},
    storage::err,
    *,
};
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

pub fn obj_bundle(p: &Project, scene: &Scene) -> Result<Vec<u8>> {
    if scene.parts.is_empty() {
        return Err("Add visible geometry before exporting".into());
    }
    let mut output = ZipWriter::new(Cursor::new(Vec::new()));
    let file = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    output.start_file("scene.obj", file).map_err(err)?;
    writeln!(output, "# Open Home 3D. Metres, Y up.").map_err(err)?;
    for line in super::credits(p, scene) {
        writeln!(output, "# {}", line.replace(['\r', '\n'], " ")).map_err(err)?;
    }
    writeln!(output, "mtllib scene.mtl").map_err(err)?;
    let mut mtl = Vec::new();
    let mut palette = BTreeMap::new();
    let mut maps = BTreeMap::new();
    let mut images = Vec::new();
    let mut next = 1u64;
    let mut using = None;

    for (index, part) in scene.parts.iter().enumerate() {
        let surface = &part.surface;
        let key = surface
            .texture
            .clone()
            .unwrap_or_else(|| format!("{:?}", surface.finish));
        let map = if let Some(value) = maps.get(&key) {
            *value
        } else {
            let value = if let Some(img) = scene::image_for(p, surface) {
                images.push(super::png(&img)?);
                Some(images.len())
            } else {
                None
            };
            maps.insert(key, value);
            value
        };
        let glass = part.role.is_glass();
        let glow = part.emission.to_array().map(f32::to_bits);
        let optics = surface.optics();
        let metal = optics.metallic() > 0.;
        let gloss = metal || glass || optics.roughness() < 0.34;
        writeln!(output, "o object_{}_{}", part.id, index).map_err(err)?;
        let mut known = HashMap::new();
        for tri in part.vertices.chunks_exact(3) {
            // Prefer plain Kd so software that cannot use vertex colours keeps
            // all paints on multi-coloured pieces. Retain true gradients via RGB.
            let uniform = tri.iter().all(|v| v.color == tri[0].color);
            let mut paint = if uniform { tri[0].color } else { [255; 3] };
            if palette.len() >= 4000 && !palette.contains_key(&(map, paint, optics, glass, glow)) {
                paint = [255; 3];
            }
            let key = (map, paint, optics, glass, glow);
            let id = if let Some(id) = palette.get(&key) {
                *id
            } else {
                let id = palette.len() + 1;
                palette.insert(key, id);
                let [r, g, b, _] = scene::linear(paint);
                let shine = if metal {
                    0.72
                } else if gloss {
                    0.34
                } else {
                    0.04
                };
                writeln!(
                    mtl,
                    "newmtl finish{id}\nKd {r:.7} {g:.7} {b:.7}\nKs {shine} {shine} {shine}"
                )
                .map_err(err)?;
                if part.emission.max_element() > 0. {
                    let [r, g, b] = part.emission.to_array();
                    writeln!(mtl, "Ke {r:.7} {g:.7} {b:.7}").map_err(err)?;
                }
                writeln!(
                    mtl,
                    "Ns {}\nPr {}\nPm {}",
                    ((2. / optics.roughness().max(0.01).powi(4)) - 2.)
                        .clamp(0., 1000.)
                        .round(),
                    optics.roughness(),
                    optics.metallic()
                )
                .map_err(err)?;
                if glass {
                    writeln!(mtl, "d 0.28\nNi 1.52\nillum 4").map_err(err)?;
                } else {
                    writeln!(mtl, "d 1\nillum 2").map_err(err)?;
                }
                if let Some(i) = map {
                    writeln!(mtl, "map_Kd textures/colour{i}.png").map_err(err)?;
                }
                id
            };
            if using != Some(id) {
                writeln!(output, "usemtl finish{id}").map_err(err)?;
                using = Some(id);
            }
            let mut indices = [0u64; 3];
            for (slot, v) in indices.iter_mut().zip(tri) {
                let rgb = if uniform && paint == v.color {
                    [255; 3]
                } else {
                    v.color
                };
                let key = (
                    v.position.to_array().map(f32::to_bits),
                    v.uv.to_array().map(f32::to_bits),
                    v.normal.to_array().map(f32::to_bits),
                    rgb,
                );
                if let Some(&known_id) = known.get(&key) {
                    *slot = known_id;
                    continue;
                }
                *slot = next;
                known.insert(key, next);
                next += 1;
                let [x, y, z] = v.position.to_array();
                let [nx, ny, nz] = v.normal.to_array();
                let [u, t] = v.uv.to_array();
                write!(output, "v {x} {y} {z}").map_err(err)?;
                if rgb != [255; 3] {
                    let [r, g, b] = rgb.map(|c| c as f32 / 255.);
                    write!(output, " {r:.5} {g:.5} {b:.5}").map_err(err)?;
                }
                writeln!(output, "\nvt {u} {}\nvn {nx} {ny} {nz}", 1. - t).map_err(err)?;
            }
            let [a, b, c] = indices;
            writeln!(output, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}").map_err(err)?;
        }
    }
    output.start_file("scene.mtl", file).map_err(err)?;
    output.write_all(&mtl).map_err(err)?;
    for (i, png) in images.iter().enumerate() {
        output
            .start_file(
                format!("textures/colour{}.png", i + 1),
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
            )
            .map_err(err)?;
        output.write_all(png).map_err(err)?;
    }
    Ok(output.finish().map_err(err)?.into_inner())
}
