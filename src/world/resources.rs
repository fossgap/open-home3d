use super::*;
use home_model::Item;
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
    stride: [f32; 2],
}

#[derive(Resource, Default)]
pub(super) struct Cache {
    pub target: Handle<Image>,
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
    pub fn clean(&mut self, editor: &Editor) {
        self.textures
            .retain(|key, _| key.len() != 64 || editor.project().assets.contains_key(key));
        if self.models.len() > 512 {
            self.models.clear()
        }
        if self.finishes.len() > 256 {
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
            "{}:{}:{}:{}:{}:{:?}:{:?}:{:?}:{:?}",
            i.kind,
            i.width,
            i.depth,
            i.height,
            i.sections,
            i.surface.color,
            i.surface.texture,
            i.model,
            i.photo_mask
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
                        let Some(mut preview) = scene::distant_furniture(i, project) else {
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
        let glass = part.role == Role::Glass;
        let surface = &part.surface;
        let texture = surface
            .texture
            .clone()
            .unwrap_or_else(|| format!("{:?}", surface.finish));
        let key = format!("{}:{:?}:{}", texture, surface.finish, glass);
        if let Some(handles) = self.finishes.get(&key) {
            return handles.clone();
        }
        if !self.textures.contains_key(&texture)
            && let Some(img) = scene::image_for(editor.project(), surface)
        {
            let mut image = Image::new(
                Extent3d {
                    width: img.width(),
                    height: img.height(),
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                img.into_raw(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            );
            image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                mag_filter: ImageFilterMode::Linear,
                min_filter: ImageFilterMode::Linear,
                ..default()
            });
            self.textures.insert(texture.clone(), images.add(image));
        }
        let handles = [false, true].map(|selected| {
            surfaces.add(StandardMaterial {
                base_color: Color::srgba(1., 1., 1., if glass { 0.25 } else { 1. }),
                base_color_texture: self.textures.get(&texture).cloned(),
                alpha_mode: if glass {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Opaque
                },
                double_sided: true,
                cull_mode: None,
                metallic: if surface.finish == Finish::Metal {
                    0.45
                } else {
                    0.
                },
                perceptual_roughness: match surface.finish {
                    Finish::Metal | Finish::Gloss => 0.21,
                    Finish::Tile => 0.4,
                    Finish::Linen => 0.92,
                    _ => 0.68,
                },
                emissive: if selected {
                    LinearRgba::new(0.01, 0.11, 0.33, 1.)
                } else {
                    LinearRgba::BLACK
                },
                ..default()
            })
        });
        self.finishes.insert(key, handles.clone());
        handles
    }
}
fn mesh(part: &scene::Part, transform: Transform) -> Mesh {
    let mut positions = Vec::with_capacity(part.vertices.len());
    let mut normals = Vec::with_capacity(positions.capacity());
    let mut colors = Vec::with_capacity(positions.capacity());
    let mut uv = Vec::with_capacity(positions.capacity());
    let inverse = transform.rotation.inverse();
    for v in &part.vertices {
        positions.push((inverse * (v.position - transform.translation)).to_array());
        normals.push((inverse * v.normal).to_array());
        colors.push(scene::linear(v.color));
        uv.push(v.uv.to_array())
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
}
