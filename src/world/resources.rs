use super::*;
use home_model::{Item, MapChannel};
use std::time::Instant;

#[derive(PartialEq)]
struct Frame {
    pose: scene::CameraPose,
    size: (u32, u32),
    revision: u64,
    view: View,
    selection: Vec<Id>,
    cutaway: bool,
    shadows: bool,
    sunlight: [f32; 3],
    horizon: home_model::Horizon,
    stride: [f32; 2],
}

#[derive(Resource, Default)]
pub(super) struct Cache {
    pub target: Handle<Image>,
    pub environment: environment::Environment,
    pub contacts: Vec<Entity>,
    textures: HashMap<String, Handle<Image>>,
    // Shared handles let Bevy batch identical pieces of furniture.
    models: HashMap<String, Handle<Mesh>>,
    finishes: HashMap<String, [Handle<StandardMaterial>; 2]>,
    pub generation: Option<u64>,
    pub lights: Vec<scene::Light>,
    previous: Option<Frame>,
    changed_at: Option<Instant>,
}
impl Cache {
    pub fn pause(&mut self) {
        self.previous = None
    }
    pub fn needs_frame(&mut self, e: &Editor, pose: scene::CameraPose) -> bool {
        let frame = Frame {
            pose,
            size: e.render_size(),
            revision: e.generation,
            view: e.view,
            selection: e.selection.clone(),
            cutaway: e.cutaway,
            shadows: e.render_shadows(),
            stride: [e.stride, e.stride_weight],
            sunlight: e.project().sun.direction(),
            horizon: e.project().sun.horizon.clone(),
        };
        let now = Instant::now();
        if self.previous.as_ref() != Some(&frame) {
            self.changed_at = Some(now);
            self.previous = Some(frame);
        } else if e.throttle_drag() {
            return false;
        }
        // Keep rendering briefly while the graphics backend compiles shaders.
        if self
            .changed_at
            .is_some_and(|then| now.duration_since(then) > Duration::from_secs(2))
        {
            return false;
        }
        true
    }
    pub fn clean(&mut self, editor: &Editor, full_rebuild: bool) {
        self.textures.retain(|key, _| {
            let id = key.rsplit(':').next().unwrap_or(key);
            id.len() != 64 || editor.project().assets.contains_key(id)
        });
        // A storey switch can replace every caster at once. Fresh handles
        // keep Bevy's indirect shadow batches in sync with the new set.
        // Ordinary edits still share meshes and materials with unchanged parts.
        if full_rebuild || self.models.len() > 512 {
            self.models.clear()
        }
        if full_rebuild || self.finishes.len() > 256 {
            self.finishes.clear()
        }
    }
    pub fn model(
        &mut self,
        meshes: &mut Assets<Mesh>,
        part: &scene::Part,
        item: Option<(&Item, f64)>,
        project: &home_model::Project,
    ) -> (Handle<Mesh>, Transform, Option<Detail>) {
        let Some((i, level)) = item else {
            return (
                meshes.add(mesh(part, Transform::IDENTITY)),
                Transform::IDENTITY,
                None,
            );
        };
        let transform = Transform::from_translation(scene::xyz(i.pos, i.elevation + level))
            .with_rotation(Quat::from_rotation_y(-i.angle.to_radians() as f32));
        let key = format!(
            "{}:{}:{}:{}:{}:{:?}:{:?}:{:?}:{:?}:{:?}",
            i.kind,
            i.width,
            i.depth,
            i.height,
            i.sections,
            i.surface,
            i.model,
            (&i.photo_mask, &i.photo_views),
            i.construction,
            (
                &i.model_style,
                part.role.is_glass(),
                part.surface.optics,
                part.detail_finish(),
                part.diffuser(),
                part.emission
            )
        );
        let handle = self
            .models
            .entry(key.clone())
            .or_insert_with(|| meshes.add(mesh(part, transform)))
            .clone();
        let detail =
            if part.triangle_count() > 80 && i.model.is_none() && !i.kind.starts_with("photo-") {
                let far = self
                    .models
                    .entry(format!("distant:{key}"))
                    .or_insert_with(|| {
                        let Some(mut preview) = part.distant(i, project) else {
                            return handle.clone();
                        };
                        if preview.triangle_count() >= part.triangle_count() {
                            return handle.clone();
                        }
                        for v in &mut preview.vertices {
                            v.position.y += level as f32 / 1000.;
                        }
                        meshes.add(mesh(&preview, transform))
                    })
                    .clone();
                (far != handle).then(|| Detail {
                    full: handle.clone(),
                    far,
                    extent: i.width.max(i.height).max(i.depth) as f32 / 1000.,
                    center: transform.translation + Vec3::Y * (i.height as f32 / 2000.),
                })
            } else {
                None
            };
        (handle, transform, detail)
    }
    pub fn materials(
        &mut self,
        editor: &Editor,
        part: &scene::Part,
        images: &mut Assets<Image>,
        surfaces: &mut Assets<StandardMaterial>,
    ) -> [Handle<StandardMaterial>; 2] {
        let glass = part.role.is_glass();
        let surface = &part.surface;
        let texture = surface
            .texture
            .clone()
            .unwrap_or_else(|| format!("{:?}", surface.finish));
        let key = format!(
            "{}:{:?}:{:?}:{}:{:?}:{:?}",
            texture, surface.finish, surface.optics, glass, part.emission, surface.maps
        );
        if let Some(handles) = self.finishes.get(&key) {
            return handles.clone();
        }
        if !self.textures.contains_key(&texture)
            && let Some(img) = scene::image_for(editor.project(), surface)
        {
            let image = repeating(
                img.width(),
                img.height(),
                img.into_raw(),
                TextureFormat::Rgba8UnormSrgb,
            );
            self.textures.insert(texture.clone(), images.add(image));
        }
        let mut map = |channel| {
            let key = scene::map_key(surface, channel)?;
            if let Some(image) = self.textures.get(&key) {
                return Some(image.clone());
            }
            let pixels = scene::map_image(editor.project(), surface, channel)?;
            let format = match channel {
                MapChannel::Colour | MapChannel::Emissive => TextureFormat::Rgba8UnormSrgb,
                MapChannel::Normal | MapChannel::Orm => TextureFormat::Rgba8Unorm,
            };
            let image = images.add(repeating(
                pixels.width(),
                pixels.height(),
                pixels.into_raw(),
                format,
            ));
            self.textures.insert(key, image.clone());
            Some(image)
        };
        let normal_map_texture = if glass { None } else { map(MapChannel::Normal) };
        let properties = map(MapChannel::Orm);
        let emission = map(MapChannel::Emissive);
        let handles = [false, true].map(|selected| {
            surfaces.add(StandardMaterial {
                base_color: Color::srgba(1., 1., 1., if glass { 0.25 } else { 1. }),
                base_color_texture: self.textures.get(&texture).cloned(),
                normal_map_texture: normal_map_texture.clone(),
                metallic_roughness_texture: properties.clone(),
                occlusion_texture: properties.clone(),
                emissive_texture: emission.clone(),
                alpha_mode: if glass {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Opaque
                },
                double_sided: true,
                cull_mode: None,
                metallic: surface.metallic(),
                perceptual_roughness: surface.roughness(),
                emissive: {
                    let highlight = if selected {
                        Vec3::new(0.01, 0.11, 0.33)
                    } else {
                        Vec3::ZERO
                    };
                    let rgb = part.emission + highlight;
                    LinearRgba::new(rgb.x, rgb.y, rgb.z, 1.)
                },
                ..default()
            })
        });
        self.finishes.insert(key, handles.clone());
        handles
    }
}
fn repeating(width: u32, height: u32, bytes: Vec<u8>, format: TextureFormat) -> Image {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    mipmaps(&mut image);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}
fn mesh(part: &scene::Part, transform: Transform) -> Mesh {
    // Deduplicate only bit-identical vertices. Hard edges and UV seams must keep
    // separate normals and texture coordinates. Share the result across instances.
    let mut unique = HashMap::with_capacity(part.vertices.len().min(4096));
    let mut indices = Vec::with_capacity(part.vertices.len());
    let mut positions = Vec::with_capacity(part.vertices.len() * 2 / 3);
    let mut normals = Vec::with_capacity(positions.capacity());
    let mut colors = Vec::with_capacity(positions.capacity());
    let mut uv = Vec::with_capacity(positions.capacity());
    let inverse = transform.rotation.inverse();
    let relief = !part.role.is_glass() && part.surface.has_relief();
    let mut tangents = Vec::new();
    for tri in part.vertices.chunks_exact(3) {
        for v in tri {
            let tangent = relief.then(|| scene::tangent(tri, v.normal));
            let key = (
                v.position.to_array().map(f32::to_bits),
                v.normal.to_array().map(f32::to_bits),
                v.color,
                v.uv.to_array().map(f32::to_bits),
                tangent.map(|t| t.map(f32::to_bits)),
            );
            let index = *unique.entry(key).or_insert(positions.len() as u32);
            indices.push(index);
            if index != positions.len() as u32 {
                continue;
            }
            positions.push((inverse * (v.position - transform.translation)).to_array());
            normals.push((inverse * v.normal).to_array());
            colors.push(scene::linear(v.color));
            uv.push(v.uv.to_array());
            if let Some([x, y, z, sign]) = tangent {
                tangents.push((inverse * Vec3::new(x, y, z)).extend(sign).to_array());
            }
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(if unique.len() <= u16::MAX as usize {
        bevy::mesh::Indices::U16(indices.into_iter().map(|n| n as u16).collect())
    } else {
        bevy::mesh::Indices::U32(indices)
    });
    if relief {
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
    }
    mesh
}

/// Generate packed RGBA8 mip levels for repeating surfaces. A single bilinear
/// sample makes the floor grain sparkle at oblique angles. Average RGB in
/// approximately linear light, with linear alpha. Include odd image edges.
fn mipmaps(image: &mut Image) {
    let (width, height) = (image.width(), image.height());
    if let Some(data) = image.data.as_mut() {
        image.texture_descriptor.mip_level_count = downsample(
            data,
            width,
            height,
            image.texture_descriptor.format.is_srgb(),
        );
    }
}
pub(super) fn mip_chain(data: &mut Vec<u8>, width: u32, height: u32) -> u32 {
    downsample(data, width, height, true)
}
fn downsample(data: &mut Vec<u8>, width: u32, height: u32, srgb: bool) -> u32 {
    let (mut width, mut height) = (width as usize, height as usize);
    let mut levels = 1;
    let mut start = 0;
    while width > 1 || height > 1 {
        let next = data.len();
        let w = (width / 2).max(1);
        let h = (height / 2).max(1);
        data.reserve(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let mut sums = [0u32; 4];
                let mut count = 0;
                for sy in y * height / h..(y + 1) * height / h {
                    for sx in x * width / w..(x + 1) * width / w {
                        let j = start + 4 * (sy * width + sx);
                        for (c, sum) in sums.iter_mut().enumerate() {
                            let value = data[j + c] as u32;
                            *sum += if c == 3 || !srgb {
                                value
                            } else {
                                value * value
                            };
                        }
                        count += 1;
                    }
                }
                for v in &sums[..3] {
                    let mean = *v as f32 / count as f32;
                    data.push(if srgb { mean.sqrt() } else { mean }.round() as u8);
                }
                data.push(((sums[3] + count / 2) / count) as u8);
            }
        }
        start = next;
        (width, height) = (w, h);
        levels += 1;
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_map_mips_average_signed_directions_in_linear_space() {
        let map = repeating(
            2,
            1,
            vec![39, 127, 219, 255, 217, 129, 219, 255],
            TextureFormat::Rgba8Unorm,
        );
        assert_eq!(&map.data.unwrap()[8..], &[128, 128, 219, 255]);
    }
    #[test]
    fn odd_rectangular_textures_keep_edges_and_opaque_alpha() {
        let mut bytes = vec![0; 5 * 3 * 4];
        for p in bytes.chunks_exact_mut(4) {
            p[3] = 255
        }
        bytes[56] = 255;
        let mut img = Image::new(
            Extent3d {
                width: 5,
                height: 3,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            bytes,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        mipmaps(&mut img);
        assert_eq!(img.texture_descriptor.mip_level_count, 3);
        let bytes = img.data.unwrap();
        assert_eq!(bytes.len(), (15 + 2 + 1) * 4);
        assert!(bytes[68] > 0);
        assert!(bytes.chunks_exact(4).all(|p| p[3] == 255));
    }
}
