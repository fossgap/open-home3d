//! Static COLLADA meshes. Bind symbols on each instance, not globally,
//! because two furniture parts may reuse a mesh with different finishes.
use super::*;

fn uri<'a>(n: Node<'a, '_>, key: &str) -> Result<&'a str> {
    n.attribute(key)
        .and_then(|s| s.strip_prefix('#'))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Expected a local COLLADA reference.".into())
}
fn index(n: Node, key: &str, otherwise: usize) -> Result<usize> {
    n.attribute(key)
        .map(|s| s.parse().map_err(err))
        .unwrap_or(Ok(otherwise))
}
fn floats(n: Node, limit: usize) -> Result<Vec<f32>> {
    let mut result = Vec::new();
    for token in n.text().unwrap_or("").split_ascii_whitespace() {
        let x = token.parse::<f32>().map_err(err)?;
        if result.len() >= limit || !x.is_finite() {
            return Err("Invalid or oversized COLLADA float array.".into());
        }
        result.push(x);
    }
    Ok(result)
}
fn ids(n: Node) -> Result<Vec<usize>> {
    let mut out = vec![];
    for token in n.text().unwrap_or("").split_ascii_whitespace() {
        if out.len() >= MAX_VERTICES * 8 {
            return Err("Too many COLLADA indices.".into());
        }
        out.push(token.parse().map_err(err)?);
    }
    Ok(out)
}

struct Source {
    values: Vec<f32>,
    offset: usize,
    count: usize,
    stride: usize,
}
impl Source {
    fn get(&self, idx: usize, n: usize) -> Result<&[f32]> {
        if idx >= self.count || n > self.stride {
            return Err("COLLADA index out of bounds.".into());
        }
        let start = idx * self.stride + self.offset;
        self.values
            .get(start..start + n)
            .ok_or_else(|| "Truncated COLLADA vertex.".into())
    }
    fn parse(node: Node) -> Result<Option<Self>> {
        let Some(data) = node.children().find(|c| c.has_tag_name("float_array")) else {
            return Ok(None);
        };
        let values = floats(data, MAX_VERTICES * 4)?;
        if index(data, "count", values.len())? != values.len() {
            return Err("Wrong COLLADA float count.".into());
        }
        let acc = node.descendants().find(|c| c.has_tag_name("accessor"));
        let (offset, stride, count) = if let Some(acc) = acc {
            let stride = index(acc, "stride", 1)?;
            let offset = index(acc, "offset", 0)?;
            let count = index(acc, "count", values.len() / stride.max(1))?;
            (offset, stride, count)
        } else {
            (0, 3, values.len() / 3)
        };
        if stride == 0
            || stride > 32
            || offset > values.len()
            || count > (values.len() - offset) / stride
        {
            return Err("Invalid COLLADA source accessor.".into());
        }
        Ok(Some(Self {
            values,
            offset,
            count,
            stride,
        }))
    }
}

struct Batch {
    symbol: String,
    faces: Vec<[ModelVertex; 3]>,
}
impl Batch {
    fn polygon(&mut self, vertices: &[ModelVertex]) -> Result<()> {
        if !(3..=4096).contains(&vertices.len()) {
            return Err("Invalid COLLADA polygon size.".into());
        }
        triangulate(vertices, |face| self.faces.push(face.map(|i| vertices[i])))
    }
}

fn geometry(mesh: Node, total: &mut usize) -> Result<Vec<Batch>> {
    let mut sources = BTreeMap::new();
    let mut aliases = BTreeMap::new();
    let mut vertex_normals = BTreeMap::new();
    for node in mesh.children().filter(Node::is_element) {
        let Some(id) = node.attribute("id") else {
            continue;
        };
        if node.has_tag_name("source")
            && let Some(s) = Source::parse(node)?
        {
            sources.insert(id, s);
        }
        if node.has_tag_name("vertices") {
            let pos = node
                .children()
                .find(|n| n.attribute("semantic") == Some("POSITION"))
                .ok_or("Missing COLLADA positions.")?;
            aliases.insert(id, uri(pos, "source")?);
            if let Some(n) = node
                .children()
                .find(|c| c.attribute("semantic") == Some("NORMAL"))
            {
                vertex_normals.insert(id, uri(n, "source")?);
            }
        }
    }
    let mut result = Vec::new();
    for primitive in mesh.children().filter(Node::is_element) {
        let kind = primitive.tag_name().name();
        if !matches!(
            kind,
            "triangles" | "polylist" | "polygons" | "trifans" | "tristrips"
        ) {
            continue;
        }
        let mut batch = Batch {
            symbol: primitive.attribute("material").unwrap_or("").to_string(),
            faces: vec![],
        };
        let mut stride = 1;
        let mut positions = None;
        let mut normals = None;
        let mut uv = None;
        let mut colors = None;
        for input in primitive.children().filter(|n| n.has_tag_name("input")) {
            let offset = index(input, "offset", 0)?;
            if offset >= 32 {
                return Err("Oversized COLLADA input stride.".into());
            }
            stride = stride.max(offset + 1);
            let name = uri(input, "source")?;
            let src = sources.get(aliases.get(name).copied().unwrap_or(name));
            match input.attribute("semantic").unwrap_or("") {
                "VERTEX" | "POSITION" => {
                    positions = src.map(|s| (offset, s));
                    if normals.is_none() {
                        normals = vertex_normals
                            .get(name)
                            .and_then(|n| sources.get(n))
                            .map(|s| (offset, s));
                    }
                }
                "NORMAL" => normals = src.map(|s| (offset, s)),
                "TEXCOORD" if uv.is_none() || input.attribute("set") == Some("0") => {
                    uv = src.map(|s| (offset, s))
                }
                "COLOR" => colors = src.map(|s| (offset, s)),
                _ => {}
            }
        }
        let (at, points) = positions.ok_or("Missing COLLADA position array.")?;
        let read_vertex = |v: &[usize]| -> Result<ModelVertex> {
            let point = Vec3::from_slice(points.get(v[at], 3)?);
            let uv = if let Some((i, source)) = uv {
                let st = source.get(v[i], 2)?;
                Some(Vec2::new(st[0], 1. - st[1]))
            } else {
                None
            };
            let color = if let Some((i, source)) = colors {
                Vec3::from_slice(source.get(v[i], 3)?).to_array().map(srgb)
            } else {
                [255; 3]
            };
            let normal = if let Some((i, source)) = normals {
                Vec3::from_slice(source.get(v[i], 3)?)
            } else {
                Vec3::ZERO
            };
            Ok(ModelVertex {
                point,
                normal,
                emission: Vec3::ZERO,
                uv,
                color,
                glass: false,
                hinge: 0,
                hidden: false,
                diffuser: false,
                optics: None,
            })
        };
        let counts = primitive
            .children()
            .find(|n| n.has_tag_name("vcount"))
            .map(ids)
            .transpose()?
            .unwrap_or_default();
        let mut counts = counts.into_iter();
        for p in primitive.children().filter(|n| n.has_tag_name("p")) {
            let data = ids(p)?;
            if !data.len().is_multiple_of(stride) || data.len() / stride > MAX_VERTICES {
                return Err("Invalid COLLADA index stride.".into());
            }
            let verts = data
                .chunks_exact(stride)
                .map(read_vertex)
                .collect::<Result<Vec<_>>>()?;
            if matches!(kind, "trifans" | "tristrips") {
                for i in 2..verts.len() {
                    let mut tri = [
                        verts[if kind == "trifans" { 0 } else { i - 2 }],
                        verts[i - 1],
                        verts[i],
                    ];
                    if kind == "tristrips" && i % 2 == 1 {
                        tri.swap(0, 1);
                    }
                    batch.faces.push(tri);
                }
            } else {
                let mut tail = verts.as_slice();
                while !tail.is_empty() {
                    let n = match kind {
                        "polylist" => counts.next().ok_or("COLLADA polygon count missing.")?,
                        "triangles" => 3,
                        _ => tail.len(),
                    };
                    let (poly, rest) = tail.split_at_checked(n).ok_or("Truncated COLLADA face.")?;
                    batch.polygon(poly)?;
                    tail = rest;
                }
            }
            if batch.faces.len() > MAX_VERTICES / 3 {
                return Err("Too many COLLADA faces.".into());
            }
        }
        if counts.next().is_some() {
            return Err("Unused COLLADA polygon counts.".into());
        }
        *total += batch.faces.len() * 3;
        if *total > MAX_VERTICES {
            return Err("Too many COLLADA mesh vertices.".into());
        }
        result.push(batch);
    }
    Ok(result)
}

fn materials(scene: &mut SceneData, doc: &Document) -> Result<BTreeMap<String, Material>> {
    let mut images = BTreeMap::new();
    for image in doc.descendants().filter(|n| n.has_tag_name("image")) {
        if let Some(id) = image.attribute("id")
            && let Some(src) = image.descendants().find(|c| c.has_tag_name("init_from"))
            && let Some(link) = src
                .text()
                .or_else(|| src.children().find(|n| n.has_tag_name("ref"))?.text())
        {
            images.insert(id, link.trim());
        }
    }
    let mut effects = BTreeMap::new();
    for fx in doc.descendants().filter(|n| n.has_tag_name("effect")) {
        let Some(id) = fx.attribute("id") else {
            continue;
        };
        let mut mat = Material::named(id);
        let mut params = BTreeMap::new();
        for n in fx.descendants().filter(|n| n.has_tag_name("newparam")) {
            if let Some(sid) = n.attribute("sid")
                && let Some(value) = n
                    .descendants()
                    .find(|c| c.has_tag_name("source") || c.has_tag_name("init_from"))
                    .and_then(|c| c.text())
            {
                params.insert(sid, value.trim());
            }
        }
        if let Some(transparent) = fx.descendants().find(|c| c.has_tag_name("transparent")) {
            let rgba = transparent
                .children()
                .find(|c| c.has_tag_name("color"))
                .map(|n| floats(n, 4))
                .transpose()?
                .unwrap_or_else(|| vec![1.; 4]);
            let factor = fx
                .descendants()
                .find(|c| c.has_tag_name("transparency"))
                .and_then(|c| c.children().find(|n| n.has_tag_name("float")))
                .and_then(|n| n.text())
                .and_then(|s| s.trim().parse::<f32>().ok())
                .unwrap_or(1.);
            let opaque = transparent.attribute("opaque").unwrap_or("A_ONE");
            let channel = if opaque.starts_with("RGB") && rgba.len() >= 3 {
                rgba[..3].iter().sum::<f32>() / 3.
            } else {
                rgba.get(3).copied().unwrap_or(1.)
            };
            let opacity = if opaque.ends_with("ZERO") {
                1. - channel * factor
            } else {
                channel * factor
            };
            mat.glass = opacity < 0.99;
            mat.hidden = opacity <= 0.;
        }
        if let Some(v) = fx
            .descendants()
            .find(|c| c.has_tag_name("shininess"))
            .and_then(|n| n.children().find(|c| c.has_tag_name("float")))
            .and_then(|n| n.text())
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
        {
            mat.optics = Some(Optics::phong(v));
        }
        if let Some(rgb) = fx
            .descendants()
            .find(|c| c.has_tag_name("emission"))
            .and_then(|n| n.children().find(|c| c.has_tag_name("color")))
        {
            let rgba = floats(rgb, 4)?;
            if rgba.len() >= 3 {
                mat.emission = Vec3::from_slice(&rgba).clamp(Vec3::ZERO, Vec3::splat(1e4));
            }
        }
        if let Some(diffuse) = fx.descendants().find(|c| c.has_tag_name("diffuse")) {
            if let Some(rgb) = diffuse.children().find(|c| c.has_tag_name("color")) {
                let rgb = floats(rgb, 4)?;
                if let [r, g, b, ..] = rgb.as_slice() {
                    mat.color = [*r, *g, *b].map(srgb);
                }
            }
            if let Some(mut map) = diffuse
                .children()
                .find(|c| c.has_tag_name("texture"))
                .and_then(|t| t.attribute("texture"))
            {
                for _ in 0..4 {
                    if let Some(key) = params.get(map) {
                        map = key;
                    } else {
                        break;
                    }
                }
                if let Some(link) = images.get(map) {
                    mat.image = scene.image(link)?;
                }
            }
        }
        effects.insert(id, mat);
    }
    let mut library = BTreeMap::new();
    for material in doc.descendants().filter(|c| c.has_tag_name("material")) {
        if let Some(id) = material.attribute("id") {
            let effect = material
                .children()
                .find(|c| c.has_tag_name("instance_effect"))
                .and_then(|n| uri(n, "url").ok());
            let mat = effect
                .and_then(|k| effects.get(k))
                .copied()
                .unwrap_or_else(|| Material::named(id));
            let paint = material
                .attribute("name")
                .and_then(|n| scene.overrides.get(n))
                .map_or(mat, |edit| edit.styled(mat));
            library.insert(id.to_owned(), paint);
        }
    }
    Material::merge(&mut library, &scene.overrides);
    Ok(library)
}
fn local_matrix(n: Node) -> Result<Mat4> {
    let mut out = Mat4::IDENTITY;
    for t in n.children().filter(Node::is_element) {
        let tag = t.tag_name().name();
        if !matches!(tag, "matrix" | "scale" | "translate" | "rotate") {
            continue;
        }
        let data = floats(t, 16)?;
        out *= match (tag, data.as_slice()) {
            ("matrix", numbers) if numbers.len() == 16 => {
                Mat4::from_cols_slice(numbers).transpose()
            }
            ("scale", [x, y, z]) => Mat4::from_scale(Vec3::new(*x, *y, *z)),
            ("translate", [x, y, z]) => Mat4::from_translation(Vec3::new(*x, *y, *z)),
            ("rotate", [x, y, z, degrees]) => {
                let axis = Vec3::new(*x, *y, *z)
                    .try_normalize()
                    .ok_or("Empty COLLADA rotation axis.")?;
                Mat4::from_quat(Quat::from_axis_angle(axis, degrees.to_radians()))
            }
            _ => return Err("Invalid COLLADA transform.".into()),
        };
    }
    if !out.is_finite() {
        return Err("Invalid COLLADA node matrix.".into());
    }
    Ok(out)
}

struct Graph<'a, 'input> {
    nodes: BTreeMap<&'a str, Node<'a, 'input>>,
    meshes: BTreeMap<&'a str, Vec<Batch>>,
    library: BTreeMap<String, Material>,
    remaining: usize,
}
impl<'a, 'input> Graph<'a, 'input> {
    fn draw(
        &mut self,
        scene: &mut SceneData,
        node: Node<'a, 'input>,
        model: Mat4,
        depth: u32,
    ) -> Result<()> {
        if depth > 64 || self.remaining == 0 {
            return Err("Cyclic or oversized COLLADA scene.".into());
        }
        self.remaining -= 1;
        let model = model * local_matrix(node)?;
        for child in node.children().filter(Node::is_element) {
            match child.tag_name().name() {
                "node" => self.draw(scene, child, model, depth + 1)?,
                "instance_node" => {
                    let n = *self
                        .nodes
                        .get(uri(child, "url")?)
                        .ok_or("Unknown COLLADA instance node.")?;
                    self.draw(scene, n, model, depth + 1)?;
                }
                "instance_geometry" => {
                    let mut bindings = BTreeMap::new();
                    for entry in child
                        .descendants()
                        .filter(|c| c.has_tag_name("instance_material"))
                    {
                        if let Some(name) = entry.attribute("symbol") {
                            bindings.insert(name, uri(entry, "target")?);
                        }
                    }
                    let batches = self
                        .meshes
                        .get(uri(child, "url")?)
                        .ok_or("Unknown COLLADA geometry instance.")?;
                    for batch in batches {
                        let name = bindings
                            .get(batch.symbol.as_str())
                            .copied()
                            .unwrap_or(&batch.symbol);
                        let mat = self
                            .library
                            .get(name)
                            .copied()
                            .unwrap_or_else(|| Material::named(name));
                        for tri in &batch.faces {
                            scene.triangle(*tri, mat, model)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
pub(super) fn read(scene: &mut SceneData, bytes: &[u8], transform: Mat4) -> Result<()> {
    let doc = xml(bytes)?;
    if !doc.root_element().has_tag_name("COLLADA") {
        return Err("Expected a COLLADA file.".into());
    }
    let mut count = 0;
    let mut meshes = BTreeMap::new();
    for g in doc.descendants().filter(|n| n.has_tag_name("geometry")) {
        if let Some(id) = g.attribute("id")
            && let Some(mesh) = g.children().find(|n| n.has_tag_name("mesh"))
        {
            meshes.insert(id, geometry(mesh, &mut count)?);
        }
    }
    let up = doc
        .descendants()
        .find(|n| n.has_tag_name("up_axis"))
        .and_then(|n| n.text())
        .unwrap_or("Y_UP")
        .trim();
    // Honour each model's own metre scale before placing multiple models.
    let scale = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("asset"))
        .and_then(|n| n.children().find(|n| n.has_tag_name("unit")))
        .and_then(|n| n.attribute("meter"))
        .unwrap_or("1")
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.)
        .ok_or("Invalid COLLADA unit.")?;
    let transform = transform
        * Mat4::from_scale(Vec3::splat(scale))
        * match up {
            "Z_UP" => Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            "X_UP" => Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2),
            _ => Mat4::IDENTITY,
        };
    let nodes = doc
        .descendants()
        .filter(|n| n.has_tag_name("node"))
        .filter_map(|n| Some((n.attribute("id")?, n)))
        .collect();
    let library = materials(scene, &doc)?;
    let mut graph = Graph {
        nodes,
        meshes,
        library,
        remaining: 32768,
    };
    let active = doc
        .descendants()
        .find(|n| n.has_tag_name("instance_visual_scene"))
        .map(|n| uri(n, "url"))
        .transpose()?;
    if let Some(root) = doc.descendants().find(|n| {
        n.has_tag_name("visual_scene") && active.is_none_or(|id| n.attribute("id") == Some(id))
    }) {
        graph.draw(scene, root, transform, 0)?;
    } else if active.is_some() {
        return Err("Unknown COLLADA visual scene.".into());
    } else {
        for batch in graph.meshes.values().flatten() {
            let mat = graph
                .library
                .get(&batch.symbol)
                .copied()
                .unwrap_or_default();
            for tri in &batch.faces {
                scene.triangle(*tri, mat, transform)?;
            }
        }
    }
    Ok(())
}
