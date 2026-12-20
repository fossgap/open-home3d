//! Bounded, asset-local geometry and material ingestion. Never fetch sidecars.
use super::decode_image;
use crate::{
    storage::{ASSET_LIMIT, err},
    *,
};
use base64::Engine;
use glam::{Vec2, Vec3};
use image::RgbaImage;
use std::collections::{BTreeMap, HashSet};

mod channels;
pub(super) mod legacy;
mod pose;
pub(super) mod wavefront;
const MAX_VERTICES: usize = 750_000;

#[derive(Clone, Copy, Debug)]
pub struct ModelVertex {
    pub point: Vec3,
    /// In the same local frame as the point. Zero selects the geometric normal.
    pub normal: Vec3,
    /// Linear radiance of a self-lit model material, independent of lamp state.
    pub emission: Vec3,
    pub color: Paint,
    pub uv: Option<Vec2>,
    /// A translucent pane is drawn separately from the solid frame.
    pub glass: bool,
    pub optics: Option<Optics>,
    pub(crate) hidden: bool,
    pub(crate) diffuser: bool,
    /// One-based leaf index in a model that declares moving components.
    pub hinge: u8,
}
// Cofactors give the inverse transpose up to a common scale. Fold in
// orientation to match the winding reversal on mirrored source instances.
// For singular transforms fall back to the surviving triangle's normal.
fn normal_matrix(m: glam::Mat3) -> glam::Mat3 {
    let sign = m.determinant();
    if !sign.is_finite() || sign == 0. {
        return glam::Mat3::ZERO;
    }
    glam::Mat3::from_cols(
        m.y_axis.cross(m.z_axis),
        m.z_axis.cross(m.x_axis),
        m.x_axis.cross(m.y_axis),
    ) * sign.signum()
}
pub fn model_triangles(asset: &Asset) -> Result<Vec<Vec3>> {
    Ok(model_vertices(asset)?
        .into_iter()
        .map(|v| v.point)
        .collect())
}
pub fn model_vertices(asset: &Asset) -> Result<Vec<ModelVertex>> {
    Ok(read_model(&asset.media, &asset.bytes)?.vertices)
}
pub(crate) struct Imported {
    pub vertices: Vec<ModelVertex>,
    pub texture: Option<RgbaImage>,
    pub layers: Option<channels::Layers>,
}
#[derive(Default)]
struct Decor {
    paint: BTreeMap<String, wavefront::Material>,
    images: BTreeMap<usize, RgbaImage>,
    pixels: usize,
}
pub(crate) fn item_geometry(p: &Project, i: &Item) -> Result<Imported> {
    let a = p
        .assets
        .get(i.model.as_ref().ok_or("Missing model")?)
        .ok_or("Missing model asset")?;
    let Some(style) = &i.model_style else {
        return read_styled(
            &a.media,
            &a.bytes,
            Decor::default(),
            &ModelStyle::default(),
            false,
        )
        .map(|(model, _)| model);
    };
    if !style.valid() {
        return Err("Invalid model style".into());
    }
    let mut decor = Decor::default();
    let mut known = BTreeMap::new();
    for (name, m) in &style.materials {
        let image = if let Some(hash) = &m.texture {
            if let Some(&id) = known.get(hash) {
                Some(id)
            } else {
                let img =
                    decode_image(&p.assets.get(hash).ok_or("Missing model colour map")?.bytes)?;
                decor.pixels += img.as_raw().len() / 4;
                if decor.images.len() >= 64 || decor.pixels > 24_000_000 {
                    return Err("Too many model colour maps.".into());
                }
                let id = 1000 + decor.images.len();
                decor.images.insert(id, img);
                known.insert(hash, id);
                Some(id)
            }
        } else {
            None
        };
        decor.paint.insert(
            name.clone(),
            wavefront::Material {
                color: m.color,
                image,
                glass: wavefront::Material::named(name).glass,
                optics: m.optics,
                mapping: m.mapping,
                ..Default::default()
            },
        );
    }
    for name in style
        .hidden
        .iter()
        .chain(style.optics.keys())
        .chain(&style.diffusers)
    {
        let mat = decor
            .paint
            .entry(name.clone())
            .or_insert_with(|| wavefront::Material {
                inherit: true,
                ..wavefront::Material::named(name)
            });
        mat.hidden = style.hidden.contains(name);
        mat.diffuser = style.diffusers.contains(name);
        mat.optics = style.optics.get(name).copied().or(mat.optics);
    }
    read_styled(&a.media, &a.bytes, decor, style, false).map(|(model, _)| model)
}
pub(super) fn read_model(media: &str, bytes: &[u8]) -> Result<Imported> {
    measured_model(media, bytes).map(|(model, _)| model)
}
pub(super) fn measured_model(media: &str, bytes: &[u8]) -> Result<(Imported, Vec3)> {
    read_styled(media, bytes, Decor::default(), &ModelStyle::default(), true)
}
fn read_styled(
    media: &str,
    bytes: &[u8],
    decor: Decor,
    style: &ModelStyle,
    bake: bool,
) -> Result<(Imported, Vec3)> {
    if bytes.len() > ASSET_LIMIT {
        return Err("Model is larger than 48 MiB".into());
    }
    let layout = Layout::new(bake, style.map_tile);
    let Imported {
        mut vertices,
        mut texture,
        layers,
    } = match media {
        "model/obj" => obj_vertices(bytes, &decor.paint, decor.images, &style.poses, layout)?,
        wavefront::BUNDLE => wavefront::read(bytes, decor, &style.poses, layout)?,
        legacy::ARCHIVE | legacy::KMZ | legacy::DAE | legacy::STUDIO => {
            legacy::read(media, bytes, decor, style, bake)?
        }
        "model/gltf-binary" | "model/gltf+json" => gltf_vertices(bytes, bake, style.map_tile)?,
        _ => return Err("Unsupported mesh".into()),
    };
    if style.repaint {
        texture = None;
        for v in &mut vertices {
            v.color = [255; 3];
            v.emission = Vec3::ZERO;
            v.optics = None;
        }
    }
    let axes = glam::Mat3::from_cols_array(&style.axes);
    if axes != glam::Mat3::IDENTITY {
        let n = normal_matrix(axes);
        for v in &mut vertices {
            v.point = axes * v.point;
            v.normal = (n * v.normal).normalize_or_zero();
        }
        if axes.determinant() < 0. {
            for tri in vertices.chunks_exact_mut(3) {
                tri.swap(1, 2);
            }
        }
    }
    if vertices.is_empty()
        || vertices.iter().any(|v| {
            !v.point.is_finite()
                || v.point.abs().max_element() > 1e9
                || v.uv
                    .is_some_and(|uv| !uv.is_finite() || uv.abs().max_element() > 1e6)
        })
    {
        return Err("Model contains no usable triangles or invalid coordinates".into());
    }
    let min = vertices.iter().map(|v| v.point).reduce(Vec3::min).unwrap();
    let max = vertices.iter().map(|v| v.point).reduce(Vec3::max).unwrap();
    let size = (max - min).max(Vec3::splat(1e-8));
    let pivot = Vec3::new((min.x + max.x) * 0.5, min.y, (min.z + max.z) * 0.5);
    for v in &mut vertices {
        v.point = (v.point - pivot) / size;
        // The inverse transpose of the bounding-box normalization
        // multiplies a normal by the unnormalized axis lengths.
        v.normal = (v.normal * size).normalize_or_zero();
    }
    if !vertices.chunks_exact(3).any(|tri| {
        (tri[1].point - tri[0].point)
            .cross(tri[2].point - tri[0].point)
            .length_squared()
            > 1e-15
    }) {
        return Err("Model has no non-degenerate triangles".into());
    }
    // Invisible parts still define the author's reference box. Remove them
    // after normalisation so a hidden frame cannot stretch an inset panel.
    vertices.retain(|v| !v.hidden);
    Ok((
        Imported {
            vertices,
            texture,
            layers,
        },
        size,
    ))
}

/// A fan triangulation fills the empty centre of a U-shaped door frame.
/// Project the face along its dominant normal and preserve its winding.
fn triangulate(vertices: &[ModelVertex], mut emit: impl FnMut([usize; 3])) -> Result<()> {
    if vertices
        .iter()
        .any(|v| !v.point.is_finite() || v.point.abs().max_element() > 1e9)
    {
        return Err("Invalid face coordinates.".into());
    }
    if vertices.len() == 3 {
        emit([0, 1, 2]);
        return Ok(());
    }
    let normal = vertices
        .iter()
        .zip(vertices.iter().cycle().skip(1))
        .fold(Vec3::ZERO, |n, (v, w)| n + v.point.cross(w.point));
    let m = normal.abs();
    let indices = if m.x >= m.y && m.x >= m.z {
        [1, 2]
    } else if m.y >= m.z {
        [2, 0]
    } else {
        [0, 1]
    };
    let flat: Vec<_> = vertices
        .iter()
        .flat_map(|v| indices.map(|i| v.point[i] as f64))
        .collect();
    let ids = earcutr::earcut(&flat, &[], 2).map_err(err)?;
    for tri in ids.chunks_exact(3) {
        let mut indices = [tri[0], tri[1], tri[2]];
        let face = indices.map(|i| vertices[i]);
        if (face[1].point - face[0].point)
            .cross(face[2].point - face[0].point)
            .dot(normal)
            < 0.
        {
            indices.swap(1, 2);
        }
        emit(indices);
    }
    Ok(())
}

fn obj_index(value: &str, count: usize, seen: usize) -> Result<usize> {
    let n = value.parse::<i64>().map_err(err)?;
    let index = if n < 0 { seen as i64 + n } else { n - 1 };
    if index < 0 || index >= count as i64 {
        return Err("Bad OBJ index".into());
    }
    Ok(index as usize)
}
fn obj_vertices(
    data: &[u8],
    materials: &BTreeMap<String, wavefront::Material>,
    images: BTreeMap<usize, RgbaImage>,
    poses: &pose::Poses,
    layout: Layout,
) -> Result<Imported> {
    let mut material = wavefront::Material::default();
    let mut pane = false;
    let mut hinge = 0;
    let mut placement = None;
    let mut spans: Vec<(std::ops::Range<usize>, Option<usize>)> = vec![];
    let text = String::from_utf8_lossy(data);
    let mut points = vec![];
    let mut uv = vec![];
    let mut normals = vec![];
    let mut out = vec![];
    // Positive references can point forward, including UVs shared between
    // submeshes. Negative references stay relative to the face's own line.
    for line in text.lines() {
        let mut tokens = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_ascii_whitespace();
        match tokens.next() {
            Some("v") => {
                let mut num = || {
                    tokens
                        .next()
                        .ok_or("Missing OBJ coordinate")?
                        .parse::<f32>()
                        .map_err(err)
                };
                let point = Vec3::new(num()?, num()?, num()?);
                // Widely used OBJ extension with an RGB triple after XYZ.
                let extra: Vec<_> = tokens.take(5).collect();
                let mut color = [255; 3];
                if extra.len() == 3 || extra.len() == 4 {
                    let start = extra.len() - 3;
                    for k in 0..3 {
                        let value = extra[k + start].parse::<f32>().map_err(err)?;
                        if !value.is_finite() {
                            return Err("Bad OBJ colour".into());
                        }
                        color[k] = if value <= 1. {
                            (value * 255.).round() as u8
                        } else {
                            value.round() as u8
                        };
                    }
                }
                points.push(ModelVertex {
                    point,
                    normal: Vec3::ZERO,
                    emission: Vec3::ZERO,
                    color,
                    hinge: 0,
                    hidden: false,
                    diffuser: false,
                    optics: None,
                    glass: false,
                    uv: None,
                });
                if points.len() > MAX_VERTICES {
                    return Err("Too many OBJ vertices".into());
                }
            }
            Some("vn") => {
                let mut value = || {
                    tokens
                        .next()
                        .ok_or("Missing OBJ normal")?
                        .parse::<f32>()
                        .map_err(err)
                };
                normals.push(Vec3::new(value()?, value()?, value()?).normalize_or_zero());
                if normals.len() > MAX_VERTICES {
                    return Err("Too many OBJ normals".into());
                }
            }
            Some("vt") => {
                let u = tokens
                    .next()
                    .ok_or("Missing OBJ texture coordinate")?
                    .parse::<f32>()
                    .map_err(err)?;
                let v = tokens.next().unwrap_or("0").parse::<f32>().map_err(err)?;
                uv.push(Vec2::new(u, 1. - v));
                if uv.len() > MAX_VERTICES {
                    return Err("Too many texture coordinates".into());
                }
            }
            _ => (),
        }
    }
    let (mut seen_points, mut seen_uv, mut seen_normals) = (0, 0, 0);
    let mut group = 0u32;
    let mut corners = Vec::new();
    let mut averaged = std::collections::HashMap::<(u32, usize), Vec3>::new();
    for line in text.lines() {
        let mut tokens = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_ascii_whitespace();
        match tokens.next() {
            Some("s") => {
                group = match tokens.next() {
                    Some("on") => 1,
                    Some(n) => n.parse().unwrap_or(0),
                    None => 0,
                }
            }
            Some("v") => seen_points += 1,
            Some("vt") => seen_uv += 1,
            Some("vn") => seen_normals += 1,
            Some("g" | "o") => {
                pane = false;
                hinge = 0;
                placement = None;
                for g in tokens {
                    if placement.is_none() {
                        placement = pose::group(poses, g);
                    }
                    pane |= g.starts_with("sweethome3d_window_pane");
                    if let Some(suffix) = g
                        .strip_prefix("sweethome3d_opening_on_hinge_")
                        .or_else(|| g.strip_prefix("sweethome3d_window_pane_on_hinge_"))
                    {
                        hinge = suffix
                            .split('_')
                            .next()
                            .and_then(|n| n.parse::<u8>().ok())
                            .unwrap_or(0);
                    }
                }
            }
            Some("usemtl") => {
                let name = line
                    .split('#')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .strip_prefix("usemtl")
                    .unwrap_or("")
                    .trim();
                if name.len() > 512 {
                    return Err("OBJ material name is too long.".into());
                }
                material = materials
                    .get(name)
                    .copied()
                    .unwrap_or_else(|| wavefront::Material::named(name));
            }
            Some("f") => {
                let mut face = vec![];
                let mut indices = vec![];
                for word in tokens {
                    let mut fields = word.split('/');
                    let index = obj_index(fields.next().unwrap_or(""), points.len(), seen_points)?;
                    if group != 0 {
                        indices.push(index)
                    }
                    let mut vertex = points[index];
                    if let Some(t) = fields.next().filter(|v| !v.is_empty()) {
                        vertex.uv = Some(uv[obj_index(t, uv.len(), seen_uv)?])
                    }
                    if let Some(n) = fields.next().filter(|v| !v.is_empty()) {
                        // Some exporters leave dangling vn references on
                        // otherwise intact faces. Keep the geometric normal.
                        if let Ok(index) = obj_index(n, normals.len(), seen_normals) {
                            vertex.normal = normals[index];
                        }
                    }
                    if let Some(matrix) = placement {
                        vertex.point = matrix.transform_point3(vertex.point);
                        vertex.normal =
                            normal_matrix(glam::Mat3::from_mat4(matrix)) * vertex.normal;
                    }
                    material.shade(&mut vertex);
                    vertex.glass |= pane;
                    vertex.hinge = hinge;
                    face.push(vertex);
                    if face.len() > 8192 {
                        return Err("Oversized OBJ polygon".into());
                    }
                }
                if face.len() < 3 {
                    continue;
                }
                let map = material
                    .image
                    .filter(|_| face.iter().all(|v| v.uv.is_some()));
                if spans.last().is_none_or(|(_, entry)| *entry != map) {
                    spans.push((out.len()..out.len(), map));
                }
                if placement.is_some_and(|m| m.determinant() < 0.) {
                    face.reverse();
                    indices.reverse();
                }
                triangulate(&face, |ids| {
                    let tri = ids.map(|j| face[j]);
                    if group != 0 {
                        let n = (tri[1].point - tri[0].point).cross(tri[2].point - tri[0].point);
                        for (k, j) in ids.into_iter().enumerate() {
                            if tri[k].normal == Vec3::ZERO {
                                let key = (group, indices[j]);
                                *averaged.entry(key).or_default() += n;
                                corners.push((out.len() + k, key));
                            }
                        }
                    }
                    out.extend(tri)
                })?;
                if out.len() > MAX_VERTICES {
                    return Err("Use a mesh with at most 250,000 triangles".into());
                }
                spans.last_mut().unwrap().0.end = out.len();
            }
            _ => (),
        }
    }
    for (index, key) in corners {
        out[index].normal = averaged[&key].normalize_or_zero();
    }
    layout.pack(out, spans, images)
}

fn embedded_image(source: gltf::image::Source<'_>, buffers: &[Vec<u8>]) -> Result<RgbaImage> {
    let decoded;
    let data = match source {
        gltf::image::Source::View { view, .. } => {
            &buffers[view.buffer().index()][view.offset()..view.offset() + view.length()]
        }
        gltf::image::Source::Uri { uri, .. } => {
            if !uri.starts_with("data:image/") {
                return Err("Embed the colour texture in your glTF or GLB".into());
            }
            decoded = base64::engine::general_purpose::STANDARD
                .decode(uri.split_once(";base64,").ok_or("Expected base64 image")?.1)
                .map_err(err)?;
            &decoded
        }
    };
    decode_image(data)
}
pub(super) fn srgb(value: f32) -> u8 {
    let value = value.clamp(0., 1.);
    let s = if value <= 0.0031308 {
        12.92 * value
    } else {
        1.055 * value.powf(1. / 2.4) - 0.055
    };
    (255. * s).round() as u8
}
fn gltf_vertices(data: &[u8], bake: bool, recorded: Option<u16>) -> Result<Imported> {
    let doc = gltf::Gltf::from_slice(data).map_err(err)?;
    if doc.buffers().len() > 256 || doc.nodes().len() > 32768 || doc.accessors().len() > 65536 {
        return Err("glTF exceeds the scene budget".into());
    }
    let mut buffers = vec![];
    let mut total = 0;
    for buf in doc.buffers() {
        let data = match buf.source() {
            gltf::buffer::Source::Bin => {
                doc.blob.as_ref().ok_or("Missing GLB binary chunk")?.clone()
            }
            gltf::buffer::Source::Uri(uri) => {
                if !uri.starts_with("data:") {
                    return Err("Choose GLB or glTF with embedded buffers".into());
                }
                base64::engine::general_purpose::STANDARD
                    .decode(
                        uri.split_once(";base64,")
                            .ok_or("Expected base64 glTF buffer")?
                            .1,
                    )
                    .map_err(err)?
            }
        };
        total += data.len();
        if data.len() < buf.length() || total > ASSET_LIMIT {
            return Err("Invalid glTF buffer length".into());
        }
        buffers.push(data);
    }
    for view in doc.views() {
        if view.offset().saturating_add(view.length()) > buffers[view.buffer().index()].len() {
            return Err("Out-of-range glTF view".into());
        }
    }
    for acc in doc.accessors() {
        if acc.count() > MAX_VERTICES || acc.sparse().is_some() {
            return Err("Oversized or sparse glTF accessor".into());
        }
        if let Some(view) = acc.view() {
            let stride = view.stride().unwrap_or(acc.size());
            if acc.count() == 0
                || stride < acc.size()
                || acc
                    .offset()
                    .saturating_add((acc.count() - 1).saturating_mul(stride))
                    .saturating_add(acc.size())
                    > view.length()
            {
                return Err("Invalid glTF accessor".into());
            }
        } else {
            return Err("Missing glTF buffer view".into());
        }
    }
    let scene = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .ok_or("Missing glTF scene")?;
    let mut stack: Vec<_> = scene.nodes().map(|n| (n, glam::Mat4::IDENTITY)).collect();
    stack.reverse();
    let mut visited = HashSet::new();
    let mut out = vec![];
    let mut spans = vec![];
    let mut images = BTreeMap::new();
    let mut image_bytes = 0;
    let mut points_read = 0;
    let layered = recorded.is_some()
        || bake
            && doc.materials().any(|m| {
                m.normal_texture().is_some()
                    || m.occlusion_texture().is_some()
                    || m.emissive_texture().is_some()
                    || m.pbr_metallic_roughness()
                        .metallic_roughness_texture()
                        .is_some()
            });
    let mut channels = channels::Table::default();
    let sources: Vec<_> = if layered && bake {
        doc.images().collect()
    } else {
        vec![]
    };
    while let Some((node, world)) = stack.pop() {
        if !visited.insert(node.index()) {
            return Err("Repeated or cyclic glTF node".into());
        }
        let world = world * glam::Mat4::from_cols_array_2d(&node.transform().matrix());
        let start = stack.len();
        stack.extend(node.children().map(|n| (n, world)));
        stack[start..].reverse();
        let Some(mesh) = node.mesh() else { continue };
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            // gltf::mesh::Reader expects the component types to have been checked.
            use gltf::accessor::{DataType as T, Dimensions as D};
            use gltf::mesh::Semantic;
            let position = primitive
                .get(&Semantic::Positions)
                .ok_or("Missing glTF positions")?;
            points_read += position.count();
            if points_read > MAX_VERTICES * 4
                || position.dimensions() != D::Vec3
                || position.data_type() != T::F32
            {
                return Err("Invalid or oversized position array".into());
            }
            if let Some(ix) = primitive.indices()
                && (!matches!(ix.data_type(), T::U8 | T::U16 | T::U32)
                    || ix.dimensions() != D::Scalar)
            {
                return Err("Invalid glTF index type".into());
            }
            let pbr = primitive.material().pbr_metallic_roughness();
            let [r, g, b, alpha] = pbr.base_color_factor();
            let glass = primitive.material().alpha_mode() == gltf::material::AlphaMode::Blend
                && alpha < 0.99;
            let material = Vec3::new(r, g, b);
            let emission = Vec3::from(primitive.material().emissive_factor())
                * primitive.material().emissive_strength().unwrap_or(1.);
            if !emission.is_finite() || emission.min_element() < 0. {
                return Err("Invalid glTF emissive colour or strength".into());
            }
            let texture = pbr.base_color_texture();
            let maps = channels::Maps::from(primitive.material());
            let uv_set = if layered {
                maps.primary()
            } else {
                texture.as_ref().map_or(0, |t| t.tex_coord())
            };
            for (semantic, acc) in primitive.attributes() {
                match semantic {
                    Semantic::Normals => {
                        if acc.dimensions() != D::Vec3
                            || acc.data_type() != T::F32
                            || acc.count() != position.count()
                        {
                            return Err("Invalid glTF normal array".into());
                        }
                        continue;
                    }
                    Semantic::Colors(0) => {
                        if !matches!(acc.dimensions(), D::Vec3 | D::Vec4) {
                            return Err("Invalid vertex colour dimensions".into());
                        }
                    }
                    Semantic::TexCoords(n)
                        if n == uv_set || (layered && maps.sets().any(|s| s == n)) =>
                    {
                        if acc.dimensions() != D::Vec2 {
                            return Err("Invalid UV dimensions".into());
                        }
                    }
                    _ => continue,
                }
                if !matches!(acc.data_type(), T::U8 | T::U16 | T::F32)
                    || acc.count() != position.count()
                {
                    return Err("Invalid glTF colour or texture coordinates".into());
                }
            }
            let reader = primitive.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
            let mut normals = reader.read_normals();
            let normal_transform = normal_matrix(glam::Mat3::from_mat4(world));
            let mut colors = reader.read_colors(0).map(|values| values.into_rgb_f32());
            let mut coords = reader
                .read_tex_coords(uv_set)
                .map(|values| values.into_f32());
            let key = if layered {
                channels.register(maps, &sources, &buffers, bake)?
            } else if let Some(info) = texture {
                if coords.is_none() {
                    return Err("Missing UVs for a textured glTF material".into());
                }
                let image = info.texture().source();
                let key = image.index();
                let count = images.len();
                if let std::collections::btree_map::Entry::Vacant(slot) = images.entry(key) {
                    let rgba = embedded_image(image.source(), &buffers)?;
                    image_bytes += rgba.len();
                    if image_bytes > 64 * 1024 * 1024 || count >= 64 {
                        return Err("Embedded textures exceed the 64 MiB image budget".into());
                    }
                    slot.insert(rgba);
                }
                Some(key)
            } else {
                None
            };
            let vertices: Vec<_> = reader
                .read_positions()
                .ok_or("Missing glTF positions")?
                .map(|v| {
                    let color = colors
                        .as_mut()
                        .and_then(Iterator::next)
                        .map_or(Vec3::ONE, Vec3::from)
                        * material;
                    let uv = coords.as_mut().and_then(Iterator::next).map(Vec2::from);
                    ModelVertex {
                        point: world.transform_point3(Vec3::from(v)),
                        normal: normals
                            .as_mut()
                            .and_then(Iterator::next)
                            .map_or(Vec3::ZERO, |n| normal_transform * Vec3::from(n)),
                        emission: emission.min(Vec3::splat(1e4)),
                        color: color.to_array().map(srgb),
                        uv,
                        glass,
                        hidden: glass && alpha <= 0.,
                        diffuser: false,
                        optics: Some(Optics::new(pbr.roughness_factor(), pbr.metallic_factor())),
                        hinge: 0,
                    }
                })
                .collect();
            let start = out.len();
            if let Some(indices) = reader.read_indices() {
                for idx in indices.into_u32() {
                    out.push(*vertices.get(idx as usize).ok_or("Bad glTF index")?);
                    if out.len() > MAX_VERTICES {
                        return Err("Too many triangles".into());
                    }
                }
            } else {
                out.extend(vertices)
            }
            if out.len() > MAX_VERTICES || !(out.len() - start).is_multiple_of(3) {
                return Err("Invalid triangle count".into());
            }
            if world.determinant() < 0. {
                for tri in out[start..].chunks_exact_mut(3) {
                    tri.swap(1, 2)
                }
            }
            if bake
                && layered
                && let Some(slot) = key
            {
                let mut sets = HashSet::new();
                for set in maps.sets().filter(|&n| n != uv_set && sets.insert(n)) {
                    let entries = reader
                        .read_tex_coords(set)
                        .ok_or("Missing secondary texture coordinate set")?
                        .into_f32()
                        .map(Vec2::from)
                        .collect::<Vec<_>>();
                    let mut extra = if let Some(indices) = reader.read_indices() {
                        indices
                            .into_u32()
                            .map(|n| entries.get(n as usize).copied().ok_or("Bad glTF UV index"))
                            .collect::<std::result::Result<Vec<_>, _>>()?
                    } else {
                        entries
                    };
                    if world.determinant() < 0. {
                        for tri in extra.chunks_exact_mut(3) {
                            tri.swap(1, 2)
                        }
                    }
                    channels.auxiliary(slot, start..out.len(), set, extra)?;
                }
            }
            spans.push((start..out.len(), key));
        }
    }
    if layered {
        return channels.pack(out, spans, recorded);
    }
    Ok(pack(out, spans, images))
}
/// Existing projects store an atlas made with their original registration.
/// Rebuild that mapping exactly. New imports can sample the entire pattern
/// across faces that span more than one texture repeat, like glTF.
#[derive(Clone, Copy)]
enum Layout {
    Original,
    Repeating(Option<u16>),
}
impl Layout {
    fn new(bake: bool, tile: Option<u16>) -> Self {
        if bake || tile.is_some() {
            Self::Repeating(tile)
        } else {
            Self::Original
        }
    }
    fn pack(
        self,
        mut vertices: Vec<ModelVertex>,
        mut spans: Vec<(std::ops::Range<usize>, Option<usize>)>,
        images: BTreeMap<usize, RgbaImage>,
    ) -> Result<Imported> {
        let Self::Repeating(tile) = self else {
            return Ok(pack(vertices, spans, images));
        };
        if images.is_empty()
            || images.len() == 1 && spans.iter().all(|(_, key)| key.is_some()) && tile.is_none()
        {
            return Ok(pack(vertices, spans, images));
        }
        let slots = images
            .keys()
            .enumerate()
            .map(|(i, &key)| (key, i))
            .collect::<BTreeMap<_, _>>();
        for (range, key) in &mut spans {
            if let Some(id) = key {
                *id = *slots.get(id).ok_or("Missing surface image.")?;
                for v in &mut vertices[range.clone()] {
                    v.uv.get_or_insert(Vec2::ZERO);
                }
            }
        }
        channels::Table::diffuse(images).pack(vertices, spans, tile)
    }
}
fn pack(
    mut out: Vec<ModelVertex>,
    spans: Vec<(std::ops::Range<usize>, Option<usize>)>,
    mut images: BTreeMap<usize, RgbaImage>,
) -> Imported {
    let texture = if images.is_empty() {
        None
    } else if images.len() == 1 && spans.iter().all(|(_, key)| key.is_some()) {
        images.pop_first().map(|(_, image)| image)
    } else {
        Some(atlas(&mut out, &spans, &images))
    };
    Imported {
        vertices: out,
        texture,
        layers: None,
    }
}

// Items have one paintable finish. Pack distinct embedded colour maps in stable
// image-index order so the same UVs can be regenerated from a saved original.
fn atlas(
    vertices: &mut [ModelVertex],
    spans: &[(std::ops::Range<usize>, Option<usize>)],
    images: &BTreeMap<usize, RgbaImage>,
) -> RgbaImage {
    let side = ((images.len() + 1) as f32).sqrt().ceil() as u32;
    let tile = (2048 / side).min(
        images
            .values()
            .map(|i| i.width().max(i.height()) + 2)
            .max()
            .unwrap_or(8)
            .max(8),
    );
    let size = tile * side;
    let mut atlas = RgbaImage::from_pixel(size, size, image::Rgba([255; 4]));
    // Tile zero is white for untextured materials.
    let mut cells = BTreeMap::new();
    for (n, (key, image)) in images.iter().enumerate() {
        let idx = n as u32 + 1;
        let x = idx % side * tile;
        let y = idx / side * tile;
        let cell = image::imageops::thumbnail(image, tile - 2, tile - 2);
        // Keep a one-pixel gutter on each side for filtered samples.
        for j in 0..tile {
            for i in 0..tile {
                atlas[(x + i, y + j)] = cell[(i.clamp(1, tile - 2) - 1, j.clamp(1, tile - 2) - 1)];
            }
        }
        cells.insert(*key, Vec2::new(x as f32, y as f32) + Vec2::splat(1.5));
    }
    let blank = Vec2::splat(0.5 / side as f32);
    for (range, key) in spans {
        for tri in vertices[range.clone()].chunks_exact_mut(3) {
            let Some(key) = key else {
                for v in tri {
                    v.uv = Some(blank)
                }
                continue;
            };
            let uv = [0, 1, 2].map(|i| tri[i].uv.unwrap_or_default());
            let origin = uv[0].min(uv[1]).min(uv[2]).floor();
            let fits = uv.iter().all(|v| (*v - origin).max_element() <= 1.00001);
            for (v, coord) in tri.iter_mut().zip(uv) {
                if fits {
                    v.uv = Some((cells[key] + (coord - origin) * (tile - 3) as f32) / size as f32);
                } else {
                    // A triangle spanning multiple repeats cannot share one tile
                    // without a seam. Fold its samples into vertex colours.
                    let image = &images[key];
                    let sample =
                        |n: f32, max: u32| ((n.rem_euclid(1.) * max as f32) as u32).min(max - 1);
                    let pixel = image[(
                        sample(coord.x, image.width()),
                        sample(coord.y, image.height()),
                    )];
                    v.color =
                        std::array::from_fn(|i| (v.color[i] as u16 * pixel[i] as u16 / 255) as u8);
                    v.uv = Some(blank);
                }
            }
        }
    }
    atlas
}
