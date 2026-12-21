//! Floor contact shading for the real-time renderer. The translucent mesh is
//! clipped to existing slab and rug triangles, including actual stairwell holes.
use super::*;
use std::collections::HashSet;

fn material(
    images: &mut Assets<Image>,
    surfaces: &mut Assets<StandardMaterial>,
    width: u32,
    height: u32,
    data: Vec<u8>,
) -> Handle<StandardMaterial> {
    let image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    surfaces.add(StandardMaterial {
        base_color_texture: Some(images.add(image)),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    })
}

pub(super) fn refresh(
    editor: &Editor,
    entities: &mut Vec<Entity>,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    for id in entities.drain(..) {
        commands.entity(id).despawn();
    }
    let project = editor.display_project();
    for level in project
        .levels
        .iter()
        .filter(|l| editor.show_building() || l.id == editor.floor().id)
    {
        let Some(map) = scene::ContactMap::build(level) else {
            continue;
        };
        let receivers: HashSet<_> = level
            .rooms
            .iter()
            .map(|r| r.id)
            .chain(
                level
                    .items
                    .iter()
                    .filter(|i| i.kind == "rug" && i.elevation < 30.)
                    .map(|i| i.id),
            )
            .collect();
        let mut positions = vec![];
        let mut uv = vec![];
        for part in editor
            .scene
            .parts
            .iter()
            .filter(|p| p.role == Role::Solid && receivers.contains(&p.id))
        {
            for triangle in part
                .vertices
                .chunks_exact(3)
                .filter(|t| t[0].normal.y > 0.999)
            {
                for v in triangle {
                    positions.push((v.position + Vec3::Y * 0.0012).to_array());
                    uv.push(map.uv(v.position.xz()).to_array());
                }
            }
        }
        if positions.is_empty() {
            continue;
        }
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            vec![Vec3::Y.to_array(); positions.len()],
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        let shade = material(
            images,
            surfaces,
            map.image.width(),
            map.image.height(),
            map.image.into_raw(),
        );
        let id = commands
            .spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(shade),
                NotShadowCaster,
            ))
            .id();
        entities.push(id)
    }
}

/// A moving, feathered contact beneath each shoe.
pub(super) fn footprints(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let d = Vec2::new(x as f32 - 31.5, y as f32 - 31.5).length_squared() / 1024.;
            let alpha = 155. * (1. - d).max(0.).powi(3);
            pixels.extend([17, 16, 24, alpha as u8])
        }
    }
    let mat = material(images, surfaces, 64, 64, pixels);
    let mesh = meshes.add(Plane3d::default().mesh().size(1., 1.));
    for side in [-1., 1.] {
        commands.spawn((
            Avatar::Footprint(side),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            NotShadowCaster,
            Visibility::Hidden,
        ));
    }
}
