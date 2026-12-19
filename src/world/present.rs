//! Draw the editor and native Walk into the window attachment. Bevy's 2D
//! graph normally draws, resolves and then samples the whole image again,
//! even at 1:1. Keep that path available for callbacks and driver diagnosis.
use super::preview::WalkPass;
use bevy::{
    core_pipeline::core_2d::graph::Core2d,
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        camera::{CameraRenderGraph, ExtractedCamera},
        render_graph::{
            Node, NodeRunError, RenderGraph, RenderGraphContext, RenderLabel, RenderSubGraph,
        },
        render_resource::*,
        renderer::{RenderContext, RenderDevice, RenderQueue},
        sync_world::MainEntity,
        view::{ExtractedView, ExtractedWindow, ExtractedWindows, ViewTarget, prepare_windows},
    },
};
use bevy_egui::{
    EguiRenderOutput, PrimaryEguiContext, RenderComputedScaleFactor,
    egui::{self, epaint::Primitive},
    render::{
        EguiCameraView, EguiPipeline, EguiPipelineKey,
        systems::{
            EguiTextureBindGroups, EguiTextureId, EguiTransforms,
            prepare_egui_render_target_data_system,
        },
    },
};
use std::collections::HashMap;

#[derive(Clone, Debug, Hash, PartialEq, Eq, RenderSubGraph)]
pub(super) struct WindowGraph;
#[derive(Clone, Debug, Hash, PartialEq, Eq, RenderLabel)]
struct Overlay;

pub(super) struct Present;

impl Plugin for Present {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            choose.after(bevy_egui::EguiPostUpdateSet::ProcessOutput),
        );
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let mut graph = RenderGraph::default();
        graph.add_node(WalkPass, WalkPass);
        graph.add_node(Overlay, Overlay);
        graph.add_node_edge(WalkPass, Overlay);
        render
            .world_mut()
            .resource_mut::<RenderGraph>()
            .add_sub_graph(WindowGraph, graph);
        render
            .init_resource::<Motion>()
            .add_systems(ExtractSchedule, motion)
            .add_systems(
                Render,
                defer
                    .before(prepare_windows)
                    .in_set(RenderSystems::ManageViews),
            )
            .add_systems(Render, restore.in_set(RenderSystems::Cleanup));
        render.init_resource::<Sheet>().add_systems(
            Render,
            prepare
                .in_set(RenderSystems::Prepare)
                .before(prepare_egui_render_target_data_system),
        );
    }
}

// A pointer event also asks egui for follow-up animation frames. During a
// large plan drag the mesh is already waiting for motion to stop. If the
// pointer stayed still, leave the last frame on screen instead of filling
// the presentation queue with copies. Always acquire for release or resize.
#[derive(Resource, Default)]
struct Motion {
    last: Option<(std::time::Instant, Vec2)>,
    duplicate: bool,
    window: Option<ExtractedWindow>,
}
fn motion(
    editor: Extract<Res<super::Editor>>,
    windows: Extract<Query<&Window>>,
    mut state: ResMut<Motion>,
) {
    let cursor = windows.single().ok().and_then(Window::cursor_position);
    let next = editor.plan_motion().zip(cursor);
    state.duplicate = next.is_some() && state.last == next;
    state.last = next;
}
fn defer(mut windows: ResMut<ExtractedWindows>, mut motion: ResMut<Motion>) {
    if motion.duplicate
        && windows.len() == 1
        && let Some(id) = windows.primary
        && let Some(w) = windows.get(&id)
        && !w.size_changed
        && !w.present_mode_changed
        && w.swap_chain_texture.is_none()
        && w.swap_chain_texture_format.is_some()
    {
        motion.window = windows.remove(&id);
    }
}
fn restore(mut windows: ResMut<ExtractedWindows>, mut motion: ResMut<Motion>) {
    if let Some(window) = motion.window.take() {
        windows.insert(window.entity, window);
    }
}

fn choose(
    settings: Res<super::Editor>,
    mut windows: Query<(&mut CameraRenderGraph, &EguiRenderOutput), With<PrimaryEguiContext>>,
) {
    for (mut graph, output) in &mut windows {
        if settings.window_pass
            && output
                .paint_jobs
                .iter()
                .all(|job| matches!(job.primitive, Primitive::Mesh(_)))
        {
            graph.set(WindowGraph);
        } else {
            graph.set(Core2d);
        }
    }
}

struct Batch {
    texture: EguiTextureId,
    clip: URect,
    range: std::ops::Range<u32>,
}

#[derive(Resource)]
struct Sheet {
    vertices: RawBufferVec<egui::epaint::Vertex>,
    indices: RawBufferVec<u32>,
    batches: Vec<Batch>,
    pipelines: HashMap<TextureFormat, CachedRenderPipelineId>,
}
impl Default for Sheet {
    fn default() -> Self {
        Self {
            vertices: RawBufferVec::new(BufferUsages::VERTEX),
            indices: RawBufferVec::new(BufferUsages::INDEX),
            batches: vec![],
            pipelines: HashMap::new(),
        }
    }
}

impl Sheet {
    fn append(&mut self, mesh: &egui::Mesh, clip: URect, owner: MainEntity) {
        if clip.is_empty() || mesh.indices.is_empty() {
            return;
        }
        let start = self.indices.len() as u32;
        let base = self.vertices.len() as u32;
        self.vertices.values_mut().extend_from_slice(&mesh.vertices);
        self.indices
            .values_mut()
            .extend(mesh.indices.iter().map(|&i| i + base));
        let texture = match mesh.texture_id {
            egui::TextureId::Managed(id) => EguiTextureId::Managed(owner, id),
            egui::TextureId::User(id) => EguiTextureId::User(id),
        };
        self.batches.push(Batch {
            texture,
            clip,
            range: start..self.indices.len() as u32,
        });
    }
}

// One editor camera. Reuse egui's texture bindings, DPI transform and exact
// pipeline settings. Consume each mesh once before the ordinary 2D preparer.
fn prepare(
    cameras: Query<(&ExtractedCamera, &ViewTarget, &EguiCameraView)>,
    mut outputs: Query<(
        &ExtractedView,
        &RenderComputedScaleFactor,
        &mut EguiRenderOutput,
    )>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    pipeline: Res<EguiPipeline>,
    cache: Res<PipelineCache>,
    mut sheet: ResMut<Sheet>,
) {
    sheet.vertices.clear();
    sheet.indices.clear();
    sheet.batches.clear();
    for (camera, target, link) in cameras.iter() {
        if camera.render_graph != WindowGraph.intern() {
            continue;
        }
        let Some(size) = camera.physical_target_size else {
            continue;
        };
        let Ok((view, scale, mut output)) = outputs.get_mut(link.0) else {
            continue;
        };
        let format = target.out_texture_format();
        sheet.pipelines.entry(format).or_insert_with(|| {
            let mut desc = pipeline.specialize(EguiPipelineKey { hdr: false });
            desc.label = Some("Editor window".into());
            desc.fragment.as_mut().unwrap().targets[0]
                .as_mut()
                .unwrap()
                .format = format;
            cache.queue_render_pipeline(desc)
        });
        let owner = view.retained_view_entity.main_entity;
        let pixels = |p: egui::Pos2| {
            let point = p * scale.scale_factor;
            UVec2::new(point.x.round() as u32, point.y.round() as u32).min(size)
        };
        for job in output.paint_jobs.drain(..) {
            if let Primitive::Mesh(mesh) = job.primitive {
                let rect = job.clip_rect;
                sheet.append(
                    &mesh,
                    URect {
                        min: pixels(rect.min),
                        max: pixels(rect.max),
                    },
                    owner,
                );
            }
        }
        sheet.vertices.write_buffer(&device, &queue);
        sheet.indices.write_buffer(&device, &queue);
        break;
    }
}

impl Node for Overlay {
    fn run<'w>(
        &self,
        graph: &mut RenderGraphContext,
        ctx: &mut RenderContext<'w>,
        world: &'w World,
    ) -> Result<(), NodeRunError> {
        let entity = graph.view_entity();
        let Some(target) = world.get::<ViewTarget>(entity) else {
            return Ok(());
        };
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("Editor at window resolution"),
            color_attachments: &[Some(
                target.out_texture_color_attachment(Some(LinearRgba::WHITE)),
            )],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        let sheet = world.resource::<Sheet>();
        if sheet.batches.is_empty() {
            return Ok(());
        }
        let transforms = world.resource::<EguiTransforms>();
        let textures = world.resource::<EguiTextureBindGroups>();
        let cache = world.resource::<PipelineCache>();
        let (Some(view), Some(pipeline), Some(vertices), Some(indices), Some((_, projection))) = (
            world.get::<ExtractedView>(entity),
            sheet
                .pipelines
                .get(&target.out_texture_format())
                .and_then(|id| cache.get_render_pipeline(*id)),
            sheet.vertices.buffer(),
            sheet.indices.buffer(),
            &transforms.bind_group,
        ) else {
            return Ok(());
        };
        let offset = transforms.offsets[&view.retained_view_entity.main_entity];
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, projection, &[offset]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_index_buffer(indices.slice(..), 0, IndexFormat::Uint32);
        let mut previous = None;
        for batch in &sheet.batches {
            let Some((group, page)) = textures.0.get(&batch.texture) else {
                continue;
            };
            let rect = batch.clip;
            if previous != Some(rect) {
                pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
                previous = Some(rect);
            }
            pass.set_bind_group(1, group, &[]);
            if let Some(page) = page {
                pass.set_push_constants(ShaderStages::FRAGMENT, 0, bytemuck::bytes_of(page));
            }
            pass.draw_indexed(batch.range.clone(), 0, 0..1);
        }
        Ok(())
    }
}
