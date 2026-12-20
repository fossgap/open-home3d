use crate::{
    scene::{self, Scene},
    *,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::fmt::Write as _;

pub fn credits(p: &Project, scene: &Scene) -> Vec<String> {
    use std::collections::BTreeSet;
    let visible: BTreeSet<_> = scene.parts.iter().map(|s| s.id).collect();
    let used: BTreeSet<_> = scene
        .parts
        .iter()
        .flat_map(|s| s.surface.asset_keys())
        .chain(
            p.levels
                .iter()
                .flat_map(|l| &l.items)
                .filter(|i| visible.contains(&i.id))
                .flat_map(Item::asset_keys),
        )
        .collect();
    used.into_iter()
        .filter_map(|key| p.assets.get(key))
        .map(|a| format!("{} · {} · {} · {}", a.name, a.source, a.credit, a.license))
        .collect()
}
pub fn obj(p: &Project, scene: &Scene) -> String {
    let mut result = String::from("# Open Home 3D. Metres, Y up. Vertex RGB extension.\n");
    for credit in credits(p, scene) {
        let _ = writeln!(result, "# {}", credit.replace(['\n', '\r'], " "));
    }
    let mut count = 1;
    for part in &scene.parts {
        let _ = writeln!(result, "o object_{}", part.id);
        for v in &part.vertices {
            let [x, y, z] = v.position.to_array();
            let [r, g, b] = v.color.map(|n| n as f32 / 255.);
            let _ = writeln!(result, "v {x:.6} {y:.6} {z:.6} {r:.4} {g:.4} {b:.4}");
            let [a, b, c] = v.normal.to_array();
            let _ = writeln!(result, "vn {a:.7} {b:.7} {c:.7}");
        }
        for _ in part.vertices.chunks_exact(3) {
            let (a, b, c) = (count, count + 1, count + 2);
            let _ = writeln!(result, "f {a}//{a} {b}//{b} {c}//{c}");
            count += 3;
        }
    }
    result
}
fn padded(data: &mut Vec<u8>, pad: u8) {
    while !data.len().is_multiple_of(4) {
        data.push(pad)
    }
}
fn chunk(result: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    result.extend_from_slice(&(data.len() as u32).to_le_bytes());
    result.extend_from_slice(kind);
    result.extend_from_slice(data)
}
/// glTF and GLB use a self-contained buffer. No paths or external model loaders.
pub fn gltf(p: &Project, scene: &Scene, binary: bool) -> Result<Vec<u8>> {
    gltf_with_extras(p, scene, binary, None)
}

pub(crate) fn gltf_with_extras(
    p: &Project,
    scene: &Scene,
    binary: bool,
    extras: Option<Value>,
) -> Result<Vec<u8>> {
    if scene.parts.is_empty() {
        return Err("Add visible geometry before exporting".into());
    }
    let mut data = vec![];
    let mut nodes = vec![];
    let mut views = vec![];
    let mut accessors = vec![];
    let mut meshes = vec![];
    let mut materials = vec![];
    let mut images = vec![];
    let mut textures = vec![];
    let mut keys = vec![];
    let mut extensions = vec![];
    for part in &scene.parts {
        let start = data.len();
        let buffer = views.len();
        let count = part.vertices.len();
        let base = accessors.len();
        let m = &part.surface;
        for v in &part.vertices {
            for n in v.position.to_array().into_iter().chain(v.normal.to_array()) {
                data.extend(n.to_le_bytes())
            }
            data.extend(scene::linear(v.color).map(|c| (c * 255.).round() as u8));
            for n in v.uv.to_array() {
                data.extend(n.to_le_bytes())
            }
        }
        views.push(json!({"buffer":0,"byteOffset":start,"byteStride":36,"byteLength":data.len()-start,"target":34962}));
        let (lo, hi) = part.bounds();
        accessors.push(json!({"bufferView":buffer,"byteOffset":0,"count":count,"type":"VEC3","componentType":5126,"min":lo.to_array(),"max":hi.to_array()}));
        accessors.push(json!({"bufferView":buffer,"byteOffset":12,"count":count,"type":"VEC3","componentType":5126}));
        accessors.push(json!({"bufferView":buffer,"byteOffset":24,"count":count,"type":"VEC4","componentType":5121,"normalized":true}));
        accessors.push(json!({"bufferView":buffer,"byteOffset":28,"count":count,"type":"VEC2","componentType":5126}));
        let mut props = json!({
            "metallicFactor":m.metallic(),
            "roughnessFactor":m.roughness()
        });
        if part.role.is_glass() {
            props["baseColorFactor"] = json!([1., 1., 1., 0.28])
        }
        let mut map = |channel: Option<MapChannel>| -> Result<Option<usize>> {
            let key = if let Some(c) = channel {
                let Some(key) = scene::map_key(m, c) else {
                    return Ok(None);
                };
                key
            } else {
                m.texture
                    .clone()
                    .unwrap_or_else(|| format!("{:?}", m.finish))
            };
            if let Some(id) = keys.iter().position(|k| k == &key) {
                return Ok(Some(id));
            }
            let image = match channel {
                Some(c) => scene::map_image(p, m, c),
                None => scene::image_for(p, m),
            };
            let Some(image) = image else { return Ok(None) };
            let blob = super::png(&image)?;
            let id = images.len();
            keys.push(key);
            images.push(json!({"bufferView":views.len(),"mimeType":"image/png"}));
            views.push(json!({"buffer":0,"byteOffset":data.len(),"byteLength":blob.len()}));
            data.extend(blob);
            padded(&mut data, 0);
            textures.push(json!({"source":id}));
            Ok(Some(id))
        };
        if let Some(idx) = map(None)? {
            props["baseColorTexture"] = json!({"index":idx});
        }
        let mut spec = json!({"pbrMetallicRoughness":props,"doubleSided":true,"alphaMode":if part.role.is_glass(){"BLEND"}else{"OPAQUE"}});
        if let Some(idx) = map(Some(MapChannel::Orm))? {
            spec["pbrMetallicRoughness"]["metallicRoughnessTexture"] = json!({"index":idx});
            spec["occlusionTexture"] = json!({"index":idx});
        }
        if let Some(idx) = map(Some(MapChannel::Emissive))? {
            spec["emissiveTexture"] = json!({"index":idx});
        }
        if part.emission.max_element() > 0. {
            let strength = part.emission.max_element().max(1.);
            spec["emissiveFactor"] = json!((part.emission / strength).to_array());
            if strength > 1. {
                if extensions.is_empty() {
                    extensions.push("KHR_materials_emissive_strength");
                }
                spec["extensions"] =
                    json!({"KHR_materials_emissive_strength":{"emissiveStrength":strength}});
            }
        }
        let mut attrs =
            json!({"POSITION":base,"NORMAL":base+1,"COLOR_0":base+2,"TEXCOORD_0":base+3});
        if !part.role.is_glass()
            && let Some(index) = map(Some(MapChannel::Normal))?
        {
            // Keep the 36-byte position/colour record intact. Tangents are
            // an optional parallel stream for materials with a normal map.
            spec["normalTexture"] = json!({"index":index});
            attrs["TANGENT"] = json!(accessors.len());
            accessors.push(
                json!({"bufferView":views.len(),"count":count,"type":"VEC4","componentType":5126}),
            );
            views.push(
                json!({"buffer":0,"byteOffset":data.len(),"byteLength":count*16,"target":34962}),
            );
            for tri in part.vertices.chunks_exact(3) {
                for v in tri {
                    for t in scene::tangent(tri, v.normal) {
                        data.extend(t.to_le_bytes());
                    }
                }
            }
        }
        let material = materials.len();
        materials.push(spec);
        nodes.push(json!({"mesh":meshes.len(),"name":format!("Object {}",part.id)}));
        meshes.push(json!({"primitives":[{"attributes":attrs,"material":material}]}));
    }
    let mut lights = vec![];
    for light in &scene.lights {
        let index = lights.len();
        // Scale a 100% domestic bulb to 800 lumens spread over 4π sr.
        let intensity = 8. * light.settings.power as f32 / (4. * std::f32::consts::PI);
        let color = light.settings.color.map(|n| n as f32 / 255.);
        lights.push(json!({"type":"point","name":format!("Lamp {}",light.id),"intensity":intensity,"range":5.,"color":color}));
        nodes.push(json!({"translation":light.position.to_array(),"extensions":{"KHR_lights_punctual":{"light":index}}}));
    }
    let mut root = json!({"asset":{"version":"2.0","generator":"Open Home 3D","copyright":credits(p,scene).join(" / ")},
        "scene":0,"scenes":[{"nodes":(0..nodes.len()).collect::<Vec<_>>()}],"nodes":nodes,"meshes":meshes,
        "materials":materials,"buffers":[{"byteLength":data.len()}],"bufferViews":views,"accessors":accessors});
    if let Some(extras) = extras {
        root["extras"] = extras;
    }
    if !lights.is_empty() {
        extensions.push("KHR_lights_punctual");
        root["extensions"] = json!({"KHR_lights_punctual":{"lights":lights}});
    }
    if !extensions.is_empty() {
        root["extensionsUsed"] = json!(extensions);
    }
    if !images.is_empty() {
        root["images"] = Value::Array(images);
        root["textures"] = Value::Array(textures)
    }
    if !binary {
        root["buffers"][0]["uri"] = format!(
            "data:application/octet-stream;base64,{}",
            STANDARD.encode(&data)
        )
        .into();
        return serde_json::to_vec(&root).map_err(storage::err);
    }
    let mut manifest = serde_json::to_vec(&root).map_err(storage::err)?;
    padded(&mut manifest, b' ');
    let length = 28 + manifest.len() + data.len();
    let mut out = Vec::with_capacity(length);
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend(u32::try_from(length).map_err(storage::err)?.to_le_bytes());
    chunk(&mut out, b"JSON", &manifest);
    chunk(&mut out, b"BIN\0", &data);
    Ok(out)
}
