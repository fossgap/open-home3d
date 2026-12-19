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
mod wayland;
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
        }
    }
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
