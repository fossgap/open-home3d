//! OpenGL startup and shadow texture compatibility for Bevy 0.17 and wgpu 26.
use super::*;

pub(super) struct DisplaySetup;
impl Plugin for DisplaySetup {
    fn build(&self, _app: &mut App) {
        #[cfg(feature = "gles")]
        if let Err(message) = wayland::prepare(_app) {
            warn!("Could not initialise the Wayland graphics surface. {message}");
        }
    }
}

#[cfg(feature = "gles")]
pub(super) mod wayland;
/// GL has one shared context. A slow shader link on a cold driver cache
/// can hold that context longer than wgpu's worker lock timeout. The
/// selected backend is known only after RenderPlugin finishes, including
/// when Vulkan automatically falls back to GL.
pub(super) struct GlPipelineSetup;
impl Plugin for GlPipelineSetup {
    fn build(&self, _: &mut App) {}
    fn finish(&self, app: &mut App) {
        use bevy::render::{
            RenderApp,
            render_resource::PipelineCache,
            renderer::{RenderAdapter, RenderDevice},
            settings::Backends,
        };
        let world = app.sub_app_mut(RenderApp).world_mut();
        if Backends::from(world.resource::<RenderAdapterInfo>().backend) == Backends::GL {
            let device = world.resource::<RenderDevice>().clone();
            let adapter = world.resource::<RenderAdapter>().clone();
            // The initially empty cache has no queued pipelines yet.
            world.insert_resource(PipelineCache::new(device, adapter, true));
            reserve_gl_shadow_array(world);
            // The desktop's point lamps use contact shadows. This array is
            // unused by the scene. The directional sun map is independent.
            app.insert_resource(bevy::light::PointLightShadowMap { size: 16 });
            app.add_systems(PostUpdate, skip_unused_cube_shadow_sampling);
        }
    }
}

// Bevy includes a level-zero cube-array shadow comparison in the PBR shader
// even when all point lamps use contact shadows. That instruction requires
// GL_EXT_texture_shadow_lod on desktop GL. Leave 2D sun sampling untouched.
fn skip_unused_cube_shadow_sampling(mut shaders: ResMut<Assets<Shader>>, mut ready: Local<bool>) {
    use bevy::shader::{ShaderImport, Source};

    if *ready {
        return;
    }
    let Some(id) = shaders.iter().find_map(|(id, shader)| {
        matches!(&shader.import_path, ShaderImport::Custom(name) if name == "bevy_pbr::shadow_sampling")
            .then_some(id)
    }) else {
        return;
    };
    *ready = true;
    let Some(shader) = shaders.get_mut(id) else {
        return;
    };
    if let Source::Wgsl(source) = &mut shader.source
        && let Some(replacement) = without_cube_lookup(source)
    {
        *source = replacement.into();
    } else {
        warn!("Unexpected Bevy cube shadow shader. Check OpenGL compatibility.");
    }
}

fn without_cube_lookup(source: &str) -> Option<String> {
    let start = source.find("fn sample_shadow_cubemap_hardware(")?;
    let start = start + source[start..].find('{')? + 1;
    let end = start + source[start..].find('}')?;
    let body = &source[start..end];
    if body.contains('{') || !body.contains("point_shadow_textures") {
        return None;
    }
    Some(format!(
        "{} return 1.0; {}",
        &source[..start],
        &source[end..]
    ))
}

#[test]
fn cube_fallback_leaves_other_shadow_functions_intact() {
    let cube = "fn sample_shadow_cubemap_hardware() -> f32";
    let body = "return textureSampleCompareLevel(view_bindings::point_shadow_textures);";
    let sun = "fn sample_shadow_map_hardware() -> f32 { return sunlight(); }";
    let source = format!("{sun}\n{cube} {{ {body} }}\n{sun}");
    assert_eq!(
        without_cube_lookup(&source),
        Some(format!("{sun}\n{cube} {{ return 1.0; }}\n{sun}"))
    );
    assert!(without_cube_lookup(sun).is_none());
    assert!(without_cube_lookup(&format!("{cube} {{ if x {{ {body} }} }}")).is_none());
}

/// Bevy 0.17 binds an array of shadow cubes even when no point lamp casts
/// shadows. Six square layers select GL_TEXTURE_CUBE_MAP in wgpu-hal 26,
/// making Bevy's CubeArray view incompatible. With shadows off, a single
/// sun layer has the same issue for D2Array. Reserve two cube and two spot
/// slots so both texture arrays have an unambiguous layout. They have no
/// scene entities, clusters or light views, so no draw calls or irradiance
/// are added. Recheck this workaround when upgrading either crate.
fn reserve_gl_shadow_array(world: &mut World) {
    use bevy::{
        camera::primitives::CubemapFrusta, pbr::ExtractedPointLight, render::sync_world::MainEntity,
    };
    for spot in [false, false, true, true] {
        let slot = world
            .spawn((
                MainEntity::from(Entity::PLACEHOLDER),
                ExtractedPointLight {
                    color: default(),
                    intensity: 0.,
                    range: 1.,
                    radius: 0.,
                    transform: default(),
                    shadows_enabled: true,
                    shadow_depth_bias: 0.,
                    shadow_normal_bias: 0.,
                    shadow_map_near_z: 0.1,
                    spot_light_angles: spot.then_some((0.2, 0.5)),
                    volumetric: false,
                    soft_shadows_enabled: false,
                    affects_lightmapped_mesh_diffuse: false,
                },
            ))
            .id();
        // The light observer adds this component on spawn. Leave it off
        // array slots so prepare_lights skips the shadow drawing passes.
        world.flush();
        let mut slot = world.entity_mut(slot);
        slot.remove::<bevy::pbr::LightViewEntities>();
        if spot {
            slot.insert((
                bevy::camera::primitives::Frustum::default(),
                bevy::pbr::RenderVisibleMeshEntities::default(),
            ));
        } else {
            slot.insert((
                CubemapFrusta::default(),
                bevy::pbr::RenderCubemapVisibleEntities::default(),
            ));
        }
    }
}
