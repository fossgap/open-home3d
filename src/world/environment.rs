use super::*;
use std::f32::consts::{PI, TAU};

/// A distant, unlit sphere that stays centred on the visitor. It never
/// contributes shadows, bounds, selections, floor geometry or saved objects.
#[derive(Default)]
pub(super) struct Environment {
    entity: Option<Entity>,
    material: Option<Handle<StandardMaterial>>,
    sun: Option<Vec3>,
    eye: Option<Vec3>,
}

impl Environment {
    pub fn update(
        &mut self,
        eye: Option<Vec3>,
        sun: Vec3,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
    ) {
        if self.eye == eye && (eye.is_none() || self.sun == Some(sun)) {
            return;
        }
        let Some(position) = eye else {
            if let Some(id) = self.entity {
                commands.entity(id).insert(Visibility::Hidden);
            }
            self.eye = None;
            return;
        };
        if let Some(id) = self.entity {
            commands
                .entity(id)
                .insert((Visibility::Visible, Transform::from_translation(position)));
        } else {
            let pixels = scene::scenery();
            let mut image = Image::new(
                Extent3d {
                    width: pixels.width(),
                    height: pixels.height(),
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                pixels.as_raw().to_vec(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            );
            image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                mag_filter: ImageFilterMode::Linear,
                min_filter: ImageFilterMode::Linear,
                ..default()
            });
            let material = materials.add(StandardMaterial {
                base_color_texture: Some(images.add(image)),
                unlit: true,
                cull_mode: None,
                ..default()
            });
            self.entity = Some(
                commands
                    .spawn((
                        Mesh3d(meshes.add(dome())),
                        MeshMaterial3d(material.clone()),
                        NotShadowCaster,
                        Transform::from_translation(position),
                    ))
                    .id(),
            );
            self.material = Some(material);
        }
        if self.sun != Some(sun)
            && let Some(mat) = self.material.as_ref().and_then(|id| materials.get_mut(id))
        {
            let [r, g, b] = scene::sky_tint(sun).to_array();
            mat.base_color = Color::linear_rgb(r * 1.25, g * 1.25, b * 1.25);
        }
        self.eye = eye;
        self.sun = Some(sun);
    }
}

fn dome() -> Mesh {
    let mut positions = vec![];
    let mut normals = vec![];
    let mut uvs = vec![];
    let mut indices = vec![];
    const STEPS: u16 = 64;
    for j in 0..=STEPS / 2 {
        let v = j as f32 * 2. / STEPS as f32;
        let (r, y) = (v * PI).sin_cos();
        for i in 0..=STEPS {
            let u = i as f32 / STEPS as f32;
            let (x, z) = ((u - 0.5) * TAU).sin_cos();
            let normal = Vec3::new(r * x, y, -r * z);
            positions.push((normal * 4500.).to_array());
            normals.push((-normal).to_array());
            uvs.push([u, v]);
            if j > 0 && i > 0 {
                let b = j * (STEPS + 1) + i;
                let a = b - STEPS - 1;
                indices.extend([a - 1, b - 1, b, a - 1, b, a]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(bevy::mesh::Indices::U16(indices))
}
