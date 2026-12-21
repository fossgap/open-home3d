use crate::editor::{Editor, View};
mod avatar;
mod contacts;
mod environment;
mod gl;
#[cfg(all(feature = "gles", target_os = "linux"))]
pub(crate) use gl::wayland::offload;
mod lamps;
mod present;
mod preview;
mod resources;
mod shortcuts;
use avatar::Avatar;
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster},
    prelude::*,
    render::{
        render_resource::{Extent3d, PrimitiveTopology, TextureDimension, TextureFormat},
        renderer::RenderAdapterInfo,
    },
    window::{WindowCloseRequested, WindowResizeConstraints, WindowResolution},
    winit::{UpdateMode, WinitSettings},
};
use bevy_egui::{
    EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, EguiTextureHandle,
    EguiUserTextures, PrimaryEguiContext,
};
use home_model::{
    Id,
    scene::{self, Role},
};
use resources::Cache;
use std::{collections::HashMap, time::Duration};

pub fn launch(mut editor: Editor) -> Option<Vec<std::ffi::OsString>> {
    let restart = editor.restart.clone();
    let renderer = editor.renderer_settings();
    let size = std::env::var("OH3D_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        })
        .unwrap_or((1440, 900));
    let fullscreen =
        editor.benchmark_active() && std::env::var("OH3D_BENCH_FULLSCREEN").is_ok_and(|s| s == "1");
    App::new()
        .insert_resource(editor)
        .insert_resource(DirectionalLightShadowMap { size: 1024 })
        .init_resource::<Cache>()
        .insert_resource(WinitSettings {
            focused_mode: UpdateMode::reactive(Duration::from_millis(250)),
            unfocused_mode: UpdateMode::reactive_low_power(Duration::from_millis(700)),
        })
        .add_plugins(
            DefaultPlugins
                .set(bevy::render::RenderPlugin {
                    render_creation: renderer.into(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Open Home 3D".into(),
                        name: Some("org.openhome3d.OpenHome3D".into()),
                        resolution: WindowResolution::new(size.0, size.1),
                        mode: if fullscreen {
                            bevy::window::WindowMode::BorderlessFullscreen(
                                bevy::window::MonitorSelection::Current,
                            )
                        } else {
                            default()
                        },
                        desired_maximum_frame_latency: std::num::NonZeroU32::new(2),
                        present_mode: if std::env::var("OH3D_VSYNC").is_ok_and(|s| s == "0") {
                            bevy::window::PresentMode::AutoNoVsync
                        } else {
                            bevy::window::PresentMode::AutoVsync
                        },
                        resize_constraints: WindowResizeConstraints {
                            min_width: 860.,
                            min_height: 550.,
                            ..default()
                        },
                        ..default()
                    }),
                    close_when_requested: false,
                    ..default()
                })
                .add_before::<bevy::render::RenderPlugin>(gl::DisplaySetup)
                .add_after::<bevy::render::RenderPlugin>(gl::GlPipelineSetup)
                .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>(),
        )
        .add_plugins(EguiPlugin::default())
        .add_plugins(preview::WalkPreview)
        .add_plugins(present::Present)
        .add_systems(Startup, (graphics, setup, compositor).chain())
        .add_systems(
            PreUpdate,
            (shortcuts::collect, shortcuts::accessibility)
                .in_set(bevy_egui::EguiInputSet::ReadBevyMessages),
        )
        .add_systems(EguiPrimaryContextPass, controls)
        .add_systems(
            PostUpdate,
            font_atlas_alpha.after(bevy_egui::update_egui_textures_system),
        )
        .add_systems(
            PostUpdate,
            capture_plan.after(bevy_egui::EguiPostUpdateSet::EndPass),
        )
        // The egui pass can run more than once. Apply its final viewport once,
        // before Bevy computes the active camera list and shadow cascades.
        // Toggling Camera::is_active later leaves a shadow view without a cascade.
        .add_systems(
            PostUpdate,
            draw.after(bevy_egui::EguiPostUpdateSet::EndPass)
                .before(bevy::camera::CameraUpdateSystems)
                .before(bevy::transform::TransformSystems::Propagate)
                .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
        )
        .run();
    restart.get().cloned()
}
#[derive(Component)]
struct Viewer;
#[derive(Component)]
struct Shape {
    role: Role,
    id: Id,
    generation: u64,
    materials: [Handle<StandardMaterial>; 2],
    detail: Option<Detail>,
}
struct Detail {
    full: Handle<Mesh>,
    far: Handle<Mesh>,
    center: Vec3,
    extent: f32,
}
#[derive(Component)]
struct Lamp;

#[derive(Component)]
struct Daylight;
fn graphics(
    info: Res<RenderAdapterInfo>,
    display: Res<bevy::winit::DisplayHandleWrapper>,
    mut editor: ResMut<Editor>,
) {
    use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    editor.display = match display.0.display_handle().map(|d| d.as_raw()) {
        Ok(RawDisplayHandle::Xcb(_) | RawDisplayHandle::Xlib(_)) => "X11",
        Ok(RawDisplayHandle::Wayland(_)) => "Wayland",
        _ => "Unknown",
    };
    editor.driver_ids = [info.vendor, info.device];
    editor.adapter = format!("{:?} · {}", info.backend, info.name);
    editor.driver = format!("{} {}", info.driver, info.driver_info);
    editor.device_type = format!("{:?}", info.device_type);
    editor.software = info.device_type == wgpu::DeviceType::Cpu;
    editor.graphics_started(&info);
    editor.window_pass = std::env::var("OH3D_COMPOSITE").map_or(editor.software, |s| s == "1");
    editor.direct_walk = !std::env::var("OH3D_FAST_WALK").is_ok_and(|s| s == "0");
    let automatic = matches!(
        info.device_type,
        wgpu::DeviceType::Cpu | wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::VirtualGpu
    );
    editor.speed = std::env::var("OH3D_DRAFT").map_or(automatic, |s| s == "1");
}

fn setup(
    mut commands: Commands,
    mut settings: ResMut<EguiGlobalSettings>,
    mut editor: ResMut<Editor>,
    mut images: ResMut<Assets<Image>>,
    mut textures: ResMut<EguiUserTextures>,
    mut cache: ResMut<Cache>,
) {
    settings.auto_create_primary_context = false;
    // Route text and editor shortcuts through the same ordered key stream.
    settings
        .input_system_settings
        .run_write_keyboard_input_messages_system = false;
    settings.input_system_settings.run_write_ime_messages_system = false;
    cache.target = images.add(Image::new_target_texture(
        8,
        8,
        TextureFormat::Bgra8UnormSrgb,
    ));
    editor.texture = Some(textures.add_image(EguiTextureHandle::Weak(cache.target.id())));
    commands.spawn((
        Viewer,
        Camera3d::default(),
        Camera {
            target: RenderTarget::Image(cache.target.clone().into()),
            order: -1,
            ..default()
        },
        Tonemapping::TonyMcMapface,
        if editor.speed && editor.floor().items.len() >= 120 {
            Msaa::Off
        } else {
            Msaa::Sample4
        },
    ));
    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        RenderLayers::none(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::WHITE),
            ..default()
        },
        Msaa::Off,
    ));
    commands.spawn((
        Daylight,
        DirectionalLight {
            shadows_enabled: true,
            shadow_depth_bias: 0.035,
            shadow_normal_bias: 1.55,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            maximum_distance: 60.,
            first_cascade_far_bound: 16.,
            ..default()
        }
        .build(),
    ));
}
fn compositor(editor: Res<Editor>, mut shaders: ResMut<Assets<Shader>>) {
    if editor.software {
        // Keep the original hardware pipeline. On llvmpipe the full-screen
        // linear-to-sRGB round trip alone can take longer than drawing a plan.
        shaders
            .insert(
                bevy_egui::render::EGUI_SHADER_HANDLE.id(),
                Shader::from_wgsl(
                    include_str!("world/composite.wgsl"),
                    "open_home3d/composite.wgsl",
                ),
            )
            .expect("the egui shader has a fixed UUID");
    }
}
fn controls(
    mut contexts: EguiContexts,
    mut e: ResMut<Editor>,
    mut close: MessageReader<WindowCloseRequested>,
    mut settings: Single<&mut bevy_egui::EguiContextSettings, With<PrimaryEguiContext>>,
    window: Single<&Window>,
    mut exit: MessageWriter<AppExit>,
    mut drop_files: MessageReader<FileDragAndDrop>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if close.read().next().is_some() {
        e.request_close()
    }
    for file in drop_files.read() {
        if let FileDragAndDrop::DroppedFile { path_buf, .. } = file {
            e.dropped(path_buf.clone(), ctx.pointer_latest_pos())
        }
    }
    e.ui(ctx);
    let scale = e.scale_for_window(window.width(), window.height());
    if settings.scale_factor != scale {
        settings.scale_factor = scale;
        ctx.request_repaint()
    }
    if e.exit {
        exit.write(AppExit::Success);
    }
    Ok(())
}
// bevy_egui 0.38.1 uses straight alpha for full uploads, but writes
// premultiplied bytes on partial updates. When new glyphs are added (e.g.
// opening File), an updated rectangle may also contain existing labels.
// Match the full upload so the same text always has the same antialiasing.
fn font_atlas_alpha(
    output: Query<(Entity, &bevy_egui::EguiRenderOutput)>,
    textures: Res<bevy_egui::EguiManagedTextures>,
    mut images: ResMut<Assets<Image>>,
) {
    for (entity, frame) in &output {
        for (id, delta) in &frame.textures_delta.set {
            let (bevy_egui::egui::TextureId::Managed(0), Some([x, y])) = (id, delta.pos) else {
                continue;
            };
            let Some(texture) = textures.get(&(entity, 0)) else {
                continue;
            };
            let Some(atlas) = images.get_mut(&texture.handle) else {
                continue;
            };
            let bevy_egui::egui::ImageData::Color(source) = &delta.image;
            let stride = atlas.width() as usize;
            if x + source.width() > stride
                || y + source.height() > atlas.height() as usize
                || source.width() == 0
            {
                continue;
            }
            let Some(data) = atlas.data.as_mut() else {
                continue;
            };
            for (row, pixels) in source.pixels.chunks_exact(source.width()).enumerate() {
                let offset = 4 * (stride * (y + row) + x);
                for (out, pixel) in data[offset..].chunks_exact_mut(4).zip(pixels) {
                    out.copy_from_slice(&pixel.to_srgba_unmultiplied());
                }
            }
        }
    }
}

fn capture_plan(mut commands: Commands, mut editor: ResMut<Editor>) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    let Some((start, [x, y, right, bottom])) = editor.take_picture_request() else {
        return;
    };
    commands.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut editor: ResMut<Editor>| {
            let plan = event
                .image
                .clone()
                .try_into_dynamic()
                .ok()
                .and_then(|frame| {
                    (x < right && y < bottom && right <= frame.width() && bottom <= frame.height())
                        .then(|| frame.crop_imm(x, y, right - x, bottom - y).into_rgba8())
                });
            editor.picture_captured(start, plan);
        },
    );
}
fn show(visible: bool) -> Visibility {
    if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    }
}
type ViewerData = (
    &'static mut Camera,
    &'static mut Projection,
    &'static mut Transform,
    &'static mut Msaa,
);
type SunData = (&'static mut DirectionalLight, &'static mut Transform);
type ShapeData = (
    Entity,
    &'static Shape,
    &'static mut Visibility,
    &'static mut MeshMaterial3d<StandardMaterial>,
    &'static mut Mesh3d,
);
type BoneData = (
    &'static Avatar,
    &'static mut Transform,
    &'static mut Visibility,
);

#[derive(bevy::ecs::system::SystemParam)]
struct SceneEntities<'w, 's> {
    cam: Single<'w, 's, ViewerData, With<Viewer>>,
    sun: Single<'w, 's, SunData, (With<Daylight>, Without<Viewer>)>,
    objects: Query<'w, 's, ShapeData, Without<Avatar>>,
    lamps: Query<'w, 's, Entity, With<Lamp>>,
    avatar: Query<'w, 's, BoneData, (Without<Viewer>, Without<Daylight>)>,
}

#[derive(bevy::ecs::system::SystemParam)]
struct SceneAssets<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    surfaces: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
}

fn draw(
    mut commands: Commands,
    e: Res<Editor>,
    mut cache: ResMut<Cache>,
    mut ambient: ResMut<AmbientLight>,
    clusters: Res<bevy::light::cluster::GlobalClusterSettings>,
    entities: SceneEntities,
    assets: SceneAssets,
) {
    let SceneEntities {
        mut cam,
        mut sun,
        mut objects,
        lamps,
        mut avatar,
    } = entities;
    let SceneAssets {
        mut meshes,
        mut surfaces,
        mut images,
    } = assets;
    let rect = e.viewport;
    let (cam, proj, transform, msaa) = &mut *cam;
    cam.is_active = rect.width() > 2. && rect.height() > 2. && !e.fast_walk();
    if !cam.is_active {
        cache.pause();
        return;
    }
    // The target stays available to egui when only the plan or inspector changes.
    // Avoid repeatedly shading an unchanged apartment on the software adapter.
    if e.pending_mesh {
        cam.is_active = false;
        return;
    }
    let pose = e.pose();
    cam.is_active = cache.needs_frame(&e, pose);
    if !cam.is_active {
        return;
    }
    let (width, height) = e.render_size();
    let samples = if e.speed && (!e.render_shadows() || width * height > 1_000_000) {
        Msaa::Off
    } else {
        Msaa::Sample4
    };
    if **msaa != samples {
        **msaa = samples;
    }
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    if images
        .get(&cache.target)
        .is_some_and(|image| image.texture_descriptor.size != size)
    {
        images.get_mut(&cache.target).unwrap().resize(size);
    }
    let normal = (pose.eye - pose.target).normalize_or_zero();
    let cut = e.view == View::Orbit && e.cutaway;
    **transform = Transform::from_translation(pose.eye).looking_at(pose.target, Vec3::Y);
    if let Projection::Perspective(lens) = &mut **proj {
        lens.fov = pose.fov;
        lens.near = 0.035;
        lens.far = 5000.;
    }
    let dir = Vec3::from_array(e.project().sun.direction());
    cache.environment.update(
        (e.view != View::Orbit).then_some(pose.eye),
        e.project(),
        &mut commands,
        &mut meshes,
        &mut surfaces,
        &mut images,
    );
    let daylight = dir.y.max(0.);
    let (sun, rotation) = &mut *sun;
    **rotation = Transform::from_translation(dir * 20.).looking_at(
        Vec3::ZERO,
        if dir.y.abs() > 0.998 {
            Vec3::Z
        } else {
            Vec3::Y
        },
    );
    sun.illuminance = daylight.powf(0.45) * 11500.;
    sun.color = Color::srgb(1., 0.78 + daylight * 0.2, 0.59 + daylight * 0.32);
    sun.shadows_enabled = e.render_shadows();
    ambient.brightness = 120. + daylight.sqrt() * 950.;
    ambient.color = Color::srgb(0.91, 0.945, 1.);
    cam.clear_color = ClearColorConfig::Custom(if daylight > 0. {
        Color::srgb_u8(226, 232, 237)
    } else {
        Color::srgb_u8(25, 36, 55)
    });
    let changed = cache.generation != Some(e.generation);
    let mut new_parts = std::collections::HashSet::new();
    let mut replacements = HashMap::<Id, Vec<Entity>>::new();
    if changed {
        new_parts.extend(e.scene.parts.iter().map(|p| p.generation))
    }
    let is_selected = crate::editor::selection_filter(&e.selection);
    let focal_px = height as f32 / (2. * (pose.fov / 2.).tan());
    for (entity, shape, mut visible, mut mat, mut model) in &mut objects {
        if changed && !new_parts.remove(&shape.generation) {
            // Keep each object's render identity across changes of storey,
            // pose or mesh. Reuse its entity for a replacement part below.
            replacements.entry(shape.id).or_default().push(entity);
            continue;
        }
        let v = show(shape.role.visible(normal, cut) || e.inspecting_roof(shape.id));
        if *visible != v {
            *visible = v
        }
        let selected = is_selected(shape.id);
        if let Some(detail) = &shape.detail {
            // The crossover is in screen pixels and has hysteresis to avoid
            // repeated mesh swaps when the camera sits near the threshold.
            let px = detail.extent * focal_px;
            let limit = if model.0 == detail.far { 38. } else { 32. };
            let distant = e.speed
                && !selected
                && px * px < limit * limit * detail.center.distance_squared(pose.eye);
            let desired = if distant { &detail.far } else { &detail.full };
            if model.0 != *desired {
                model.0 = desired.clone()
            }
        }
        let desired = &shape.materials[selected as usize];
        if mat.0 != *desired {
            mat.0 = desired.clone()
        }
    }
    if changed {
        cache.generation = Some(e.generation);
        cache.clean(&e, new_parts.len() == e.scene.parts.len());
        contacts::refresh(
            &e,
            &mut cache.contacts,
            &mut commands,
            &mut meshes,
            &mut surfaces,
            &mut images,
        );
        let items: HashMap<_, _> = e
            .project()
            .levels
            .iter()
            .flat_map(|l| l.items.iter().map(move |i| (i.id, (i, l.elevation))))
            .collect();
        for part in e
            .scene
            .parts
            .iter()
            .filter(|p| new_parts.contains(&p.generation))
        {
            let item = items
                .get(&part.id)
                .map(|&(i, h)| (i, if e.show_building() { h } else { 0. }));
            let (handle, transform, detail) = cache.model(&mut meshes, part, item, e.project());
            let materials = cache.materials(&e, part, &mut images, &mut surfaces);
            let mat = materials[is_selected(part.id) as usize].clone();
            let mut ent = match replacements.get_mut(&part.id).and_then(Vec::pop) {
                Some(entity) => {
                    let mut e = commands.entity(entity);
                    e.remove::<bevy::camera::primitives::Aabb>();
                    e
                }
                None => commands.spawn_empty(),
            };
            ent.insert((
                Shape {
                    role: part.role,
                    id: part.id,
                    generation: part.generation,
                    materials,
                    detail,
                },
                Mesh3d(handle),
                transform,
                MeshMaterial3d(mat),
                show(part.visible(normal, cut) || e.inspecting_roof(part.id)),
            ));
            if part.role.is_glass() {
                ent.insert(NotShadowCaster);
            } else {
                ent.remove::<NotShadowCaster>();
            }
        }
        for entity in replacements.into_values().flatten() {
            commands.entity(entity).despawn();
        }
        if cache.lights != e.scene.lights {
            for ent in &lamps {
                commands.entity(ent).despawn();
            }
            cache.lights = e.scene.lights.clone();
            lamps::spawn(&mut commands, &clusters, &e.scene.lights);
        }
    }
    if e.view == View::Follow && avatar.is_empty() {
        avatar::spawn(&mut commands, &mut meshes, &mut surfaces);
        contacts::footprints(&mut commands, &mut meshes, &mut surfaces, &mut images)
    }
    let following = e.view == View::Follow
        && pose.eye.distance(scene::xyz(
            e.walker,
            e.feet + scene::eye_height(e.visitor_height()),
        )) > 1.05 * e.visitor_scale();
    for (bone, mut transform, mut v) in &mut avatar {
        if *v != show(following) {
            *v = show(following)
        }
        if following {
            *transform = bone.transform(&e)
        }
    }
}
