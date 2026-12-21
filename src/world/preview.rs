//! Dense walk mode. Draw the scene into the 2D camera's native-size target
//! before the editor overlays. There is no offscreen copy or enlarged image.
mod submission;
use super::{Editor, Vec2, Vec3, scene};
use bevy::{
    core_pipeline::core_2d::graph::{Core2d, Node2d},
    prelude::{App, Mat4, Plugin, Res, ResMut, Resource, World},
    render::{
        Extract, ExtractSchedule, RenderApp,
        render_graph::{Node, NodeRunError, RenderGraph, RenderGraphContext, RenderLabel},
        renderer::{RenderContext, RenderDevice, RenderQueue},
        view::ViewTarget,
    },
};
use bevy_egui::render::graph::NodeEgui;
use home_model::{Id, Surface};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use submission::{Draw, Frustum, Stream};
use wgpu::{self as w, util::DeviceExt};

pub(super) struct WalkPreview;
#[derive(Clone, Debug, Hash, PartialEq, Eq, RenderLabel)]
pub(super) struct WalkPass;
impl Plugin for WalkPreview {
    fn build(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render
            .init_resource::<Preview>()
            .add_systems(ExtractSchedule, extract);
        let mut graph = render.world_mut().resource_mut::<RenderGraph>();
        let graph = graph.get_sub_graph_mut(Core2d).unwrap();
        graph.add_node(WalkPass, WalkPass);
        graph.add_node_edge(Node2d::EndMainPassPostProcessing, WalkPass);
        graph.add_node_edge(WalkPass, NodeEgui::EguiPass);
    }
}

#[derive(Resource, Default)]
struct Preview {
    view: Option<View>,
    scene: Option<Geometry>,
    bindings: Option<Bindings>,
    pipelines: [OnceLock<Pipelines>; 2],
    depth: Mutex<Option<(w::Extent3d, w::TextureView)>>,
}
struct View {
    rect: [u32; 4],
    pose: scene::CameraPose,
}
struct Bindings {
    camera: w::Buffer,
    view: w::BindGroup,
    image_layout: w::BindGroupLayout,
    layout: w::PipelineLayout,
    sampler: w::Sampler,
}
impl Bindings {
    fn new(device: &w::Device) -> Self {
        let camera = device.create_buffer(&w::BufferDescriptor {
            label: Some("Walk camera"),
            size: 80,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_layout = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("Walk camera layout"),
            entries: &[w::BindGroupLayoutEntry {
                binding: 0,
                visibility: w::ShaderStages::VERTEX,
                ty: w::BindingType::Buffer {
                    ty: w::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let view = device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("Walk camera binding"),
            layout: &camera_layout,
            entries: &[w::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let image_layout = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("Walk colour map layout"),
            entries: &[
                w::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: w::ShaderStages::FRAGMENT,
                    ty: w::BindingType::Texture {
                        sample_type: w::TextureSampleType::Float { filterable: true },
                        view_dimension: w::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                w::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: w::ShaderStages::FRAGMENT,
                    ty: w::BindingType::Sampler(w::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: Some("Walk layout"),
            bind_group_layouts: &[&camera_layout, &image_layout, &image_layout],
            push_constant_ranges: &[],
        });
        let sampler = device.create_sampler(&w::SamplerDescriptor {
            address_mode_u: w::AddressMode::Repeat,
            address_mode_v: w::AddressMode::Repeat,
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            camera,
            view,
            image_layout,
            layout,
            sampler,
        }
    }
    fn map(
        &self,
        device: &w::Device,
        queue: &w::Queue,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> w::BindGroup {
        let mut pixels = rgba.to_vec();
        let levels = super::resources::mip_chain(&mut pixels, w, h);
        let tex = device.create_texture_with_data(
            queue,
            &w::TextureDescriptor {
                label: Some("Walk colour map"),
                size: w::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: w::TextureFormat::Rgba8Unorm,
                usage: w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            w::util::TextureDataOrder::LayerMajor,
            &pixels,
        );
        let view = tex.create_view(&Default::default());
        device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("Walk texture"),
            layout: &self.image_layout,
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: w::BindingResource::TextureView(&view),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: w::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }
}
const DEPTH: w::TextureFormat = w::TextureFormat::Depth32Float;
struct Pipelines([w::RenderPipeline; 6]);
impl Pipelines {
    fn new(device: &w::Device, b: &Bindings, format: w::TextureFormat) -> Self {
        let shader = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Native walk preview"),
            source: w::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });
        Self(std::array::from_fn(|mode| {
            let blend = (mode == 2).then_some(w::BlendState::ALPHA_BLENDING);
            device.create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some("Dense walk"),
                layout: Some(&b.layout),
                vertex: w::VertexState {
                    module: &shader,
                    entry_point: Some("project"),
                    compilation_options: Default::default(),
                    buffers: &[w::VertexBufferLayout {
                        array_stride: 28,
                        step_mode: w::VertexStepMode::Vertex,
                        attributes: &w::vertex_attr_array![0=>Float32x3,1=>Unorm8x4,2=>Float32x2,3=>Unorm16x2],
                    }],
                },
                primitive: w::PrimitiveState {
                    cull_mode:(mode>=4).then_some(w::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(w::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: mode != 2,
                    depth_compare: w::CompareFunction::GreaterEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(w::FragmentState {
                    module: &shader,
                    entry_point: Some(match mode {1 | 5 => "mapped",3 => "floor_colour", _ => "solid"}),
                    compilation_options: Default::default(),
                    targets: &[Some(w::ColorTargetState {
                        format,
                        blend,
                        write_mask: w::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        }))
    }
}

type Packed = [u32; 7];
fn vertex(point: Vec3, rgb: [u8; 3], alpha: u8, uv: Vec2) -> Packed {
    [
        point.x.to_bits(),
        point.y.to_bits(),
        point.z.to_bits(),
        u32::from_le_bytes([rgb[0], rgb[1], rgb[2], alpha]),
        uv.x.to_bits(),
        uv.y.to_bits(),
        0,
    ]
}
struct Batch {
    middle: Vec3,
    half: Vec3,
    radius: f32,
    texture: usize,
    contact: usize,
    closed: bool,
    glass: bool,
    full: std::ops::Range<u32>,
    far: Option<std::ops::Range<u32>>,
}
struct Geometry {
    generation: u64,
    selection: Vec<Id>,
    sun: Vec3,
    horizon: home_model::Horizon,
    buffer: w::Buffer,
    indices: w::Buffer,
    stream: Option<Stream>,
    maps: Vec<w::BindGroup>,
    batches: Vec<Batch>,
    dome: std::ops::Range<u32>,
}
struct Lighting<'a> {
    sun: Vec3,
    sky: Vec3,
    direct: Vec3,
    lamps: scene::LightTree,
    emission: Vec3,
    contact: Option<&'a scene::ContactMap>,
}
impl Lighting<'_> {
    fn append(
        &self,
        out: &mut Vec<Packed>,
        vertices: &[scene::Vertex],
        offset: Vec3,
        glass: bool,
        selected: bool,
    ) -> std::ops::Range<u32> {
        let start = out.len() as u32;
        for v in vertices {
            let at = v.position + offset;
            let n = v.normal;
            let mut illumination =
                self.sky * (0.78 + n.y * 0.22) + self.direct * self.sun.dot(n).max(0.);
            for lamp in self.lamps.near(at) {
                let delta = lamp.position - at;
                let d = delta.length_squared();
                if d >= 20. {
                    continue;
                }
                let cosine = (delta.dot(n) / d.max(0.001).sqrt()).max(0.);
                illumination +=
                    lamp.radiance() * cosine * (1. - d / 20.).powi(2) / (0.32 + d) * 1.8;
            }
            let mut color = Vec3::from_array(v.color.map(|c| c as f32 / 255.));
            if selected {
                color = color.lerp(Vec3::new(0.25, 0.64, 1.), 0.5);
            }
            let rgb = (color * color * illumination + self.emission)
                .to_array()
                .map(|n| (n.sqrt() * 255.).round() as u8);
            let mut packed = vertex(at, rgb, if glass { 70 } else { 255 }, v.uv);
            if let Some(map) = self.contact {
                let p = map.uv(Vec2::new(at.x, at.z)).clamp(Vec2::ZERO, Vec2::ONE) * 65535.;
                packed[6] = p.x.round() as u32 | ((p.y.round() as u32) << 16);
            }
            out.push(packed);
        }
        start..out.len() as u32
    }
}
fn background(out: &mut Vec<Packed>, sun: Vec3) -> std::ops::Range<u32> {
    let first = out.len() as u32;
    let color = scene::sky_tint(sun)
        .to_array()
        .map(|n| (n.sqrt() * 255.) as u8);
    let at = |x: usize, y: usize| {
        let uv = Vec2::new(x as f32 / 64., y as f32 / 32.);
        let (s, c) = ((uv.x - 0.5) * std::f32::consts::TAU).sin_cos();
        let (z, q) = ((0.5 - uv.y) * std::f32::consts::PI).sin_cos();
        vertex(Vec3::new(s * q, z, -c * q) * 3000., color, 0, uv)
    };
    for y in 0..32 {
        for x in 0..64 {
            let [a, b, c, d] = [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)];
            out.extend([a, b, c, c, d, a])
        }
    }
    first..out.len() as u32
}
impl Geometry {
    fn new(e: &Editor, device: &w::Device, queue: &w::Queue, b: &Bindings, sun: Vec3) -> Self {
        let day = (sun.y * 4. + 0.08).clamp(0., 1.);
        let mut light = Lighting {
            sun,
            sky: Vec3::new(0.06, 0.09, 0.18).lerp(Vec3::new(0.74, 0.79, 0.87), day),
            direct: Vec3::new(1., 0.67 + 0.24 * sun.y, 0.42 + 0.38 * sun.y) * day * 0.78,
            lamps: scene::LightTree::new(&e.scene.lights),
            emission: Vec3::ZERO,
            contact: None,
        };
        let items: HashMap<_, _> = e
            .project()
            .levels
            .iter()
            .flat_map(|l| l.items.iter().map(move |i| (i.id, (i, l.elevation))))
            .collect();
        let mut data = Vec::new();
        let mut batches = Vec::new();
        let mut maps = vec![b.map(device, queue, 1, 1, &[255; 4])];
        let mut contacts = HashMap::new();
        let mut floor_contacts = HashMap::new();
        for level in e
            .display_project()
            .levels
            .iter()
            .filter(|l| e.show_building() || l.id == e.floor().id)
        {
            if let Some(map) = scene::ContactMap::walk(level) {
                let key = maps.len();
                maps.push(b.map(
                    device,
                    queue,
                    map.image.width(),
                    map.image.height(),
                    map.image.as_raw(),
                ));
                contacts.insert(key, map);
                for r in &level.rooms {
                    floor_contacts.insert(r.id, key);
                }
                for i in level
                    .items
                    .iter()
                    .filter(|i| i.kind == "rug" && i.elevation < 30.)
                {
                    floor_contacts.insert(i.id, key);
                }
            }
        }
        let mut known = HashMap::new();
        let mut map = |surface: &Surface| {
            let key = surface
                .texture
                .clone()
                .unwrap_or_else(|| format!("{:?}", surface.finish));
            *known.entry(key).or_insert_with(|| {
                if let Some(img) = scene::image_for(e.project(), surface) {
                    maps.push(b.map(device, queue, img.width(), img.height(), img.as_raw()));
                    maps.len() - 1
                } else {
                    0
                }
            })
        };
        let is_selected = crate::editor::selection_filter(&e.selection);
        for part in &e.scene.parts {
            if part.vertices.is_empty() {
                continue;
            }
            let (mut lo, mut hi) = part.bounds();
            let texture = map(&part.surface);
            let glass = part.role.is_glass();
            let contact = if part.role == scene::Role::Solid {
                *floor_contacts.get(&part.id).unwrap_or(&0)
            } else {
                0
            };
            light.contact = contacts.get(&contact);
            light.emission = part.emission;
            let selected = is_selected(part.id);
            let full = light.append(&mut data, &part.vertices, Vec3::ZERO, glass, selected);
            let far = if !selected
                && part.triangle_count() > 80
                && let Some(&(item, y)) = items.get(&part.id)
                && let Some(simple) = part.distant(item, e.project())
                && simple.vertices.len() < part.vertices.len()
            {
                let offset = if e.show_building() {
                    Vec3::Y * (y as f32 * 0.001)
                } else {
                    Vec3::ZERO
                };
                let (a, b) = simple.bounds();
                lo = lo.min(a + offset);
                hi = hi.max(b + offset);
                Some(light.append(&mut data, &simple.vertices, offset, glass, false))
            } else {
                None
            };
            let half = (hi - lo) * 0.5;
            batches.push(Batch {
                middle: (lo + hi) * 0.5,
                half,
                radius: half.length(),
                contact,
                // Panels, imported meshes, plants and other open surfaces
                // remain double sided. Only cull known solid primitives.
                closed: items.get(&part.id).is_some_and(|(i, _)| {
                    i.model.is_none()
                        && matches!(
                            i.kind.as_str(),
                            "chair"
                                | "sofa"
                                | "bed"
                                | "single"
                                | "dining"
                                | "office"
                                | "stool"
                                | "round"
                                | "desk"
                                | "table"
                                | "coffee"
                                | "bench"
                                | "nightstand"
                                | "dresser"
                                | "console"
                                | "wardrobe"
                                | "tv"
                                | "screen"
                        )
                }),
                texture,
                glass,
                full,
                far,
            });
        }
        let panorama = scene::environment(e.project());
        let sky = panorama
            .as_ref()
            .map(|m| m.prepared(&e.project().sun.horizon))
            .unwrap_or_else(|_| std::borrow::Cow::Borrowed(scene::scenery()));
        maps.push(b.map(device, queue, sky.width(), sky.height(), sky.as_raw()));
        let dome = background(&mut data, sun);
        // Most vertices are shared by neighbouring triangles. Keep indices
        // local to small blocks during packing so scratch memory stays bounded.
        let mut unique = HashMap::new();
        let mut indices = Vec::with_capacity(data.len());
        let mut used = 0;
        for i in 0..data.len() {
            if i % 4096 == 0 {
                unique.clear();
            }
            let v = data[i];
            let idx = *unique.entry(v).or_insert_with(|| {
                data[used] = v;
                used += 1;
                (used - 1) as u32
            });
            indices.push(idx);
        }
        data.truncate(used);
        let index_buffer = device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("Walk indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: w::BufferUsages::INDEX,
        });
        let buffer = device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("Static walk triangles"),
            contents: bytemuck::cast_slice(&data),
            usage: w::BufferUsages::VERTEX,
        });
        Self {
            generation: e.generation,
            selection: e.selection.clone(),
            horizon: e.project().sun.horizon.clone(),
            sun,
            buffer,
            indices: index_buffer,
            stream: Stream::new(device, indices),
            maps,
            batches,
            dome,
        }
    }
}
fn extract(
    mut preview: ResMut<Preview>,
    e: Extract<Res<Editor>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let viewport = e.viewport;
    if !e.fast_walk() || viewport.width() <= 2. || viewport.height() <= 2. {
        if preview.view.take().is_some() {
            preview.scene = None;
            *preview.depth.lock().unwrap() = None;
        }
        return;
    }
    let (w, h) = e.render_size();
    let x = (viewport.min.x * e.scale).round() as u32;
    let y = (viewport.min.y * e.scale).round() as u32;
    let pose = e.pose();
    preview.view = Some(View {
        rect: [x, y, w, h],
        pose,
    });
    let sun = Vec3::from_array(e.project().sun.direction());
    let device = device.wgpu_device();
    let needs = preview.scene.as_ref().is_none_or(|s| {
        s.generation != e.generation
            || s.selection != e.selection
            || s.sun != sun
            || s.horizon != e.project().sun.horizon
    });
    if needs && (!e.pending_mesh || preview.scene.is_none()) {
        let bindings = preview
            .bindings
            .get_or_insert_with(|| Bindings::new(device));
        preview.scene = Some(Geometry::new(&e, device, &queue, bindings, sun));
    }
}

impl Node for WalkPass {
    fn run<'w>(
        &self,
        graph: &mut RenderGraphContext,
        ctx: &mut RenderContext<'w>,
        world: &'w World,
    ) -> Result<(), NodeRunError> {
        let p = world.resource::<Preview>();
        let (Some(view), Some(g), Some(bindings)) = (&p.view, &p.scene, &p.bindings) else {
            return Ok(());
        };
        let Some(target) = world.get::<ViewTarget>(graph.view_entity()) else {
            return Ok(());
        };
        let device = world.resource::<RenderDevice>().wgpu_device();
        let queue = world.resource::<RenderQueue>();
        let size = target.main_texture().size();
        let [x, y, w, h] = view.rect;
        let width = w.min(size.width.saturating_sub(x));
        let height = h.min(size.height.saturating_sub(y));
        if width == 0 || height == 0 {
            return Ok(());
        }
        let mut depth = p.depth.lock().unwrap();
        if depth.as_ref().is_none_or(|(old, _)| *old != size) {
            let texture = device.create_texture(&w::TextureDescriptor {
                label: Some("Walk depth"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: DEPTH,
                usage: w::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            *depth = Some((size, texture.create_view(&Default::default())));
        }
        use bevy::render::{camera::ExtractedCamera, render_graph::RenderSubGraph};
        let window = world
            .get::<ExtractedCamera>(graph.view_entity())
            .is_some_and(|cam| cam.render_graph == super::present::WindowGraph.intern());
        let format = if window {
            target.out_texture_format()
        } else {
            target.main_texture_format()
        };
        let pipelines = &p.pipelines[usize::from(window)]
            .get_or_init(|| Pipelines::new(device, bindings, format))
            .0;
        let pose = view.pose;
        let aspect = width as f32 / height as f32;
        let camera = Mat4::look_at_rh(pose.eye, pose.target, Vec3::Y);
        let clip = Mat4::perspective_infinite_reverse_rh(pose.fov, aspect, 0.035) * camera;
        let mut uniform = [0f32; 20];
        uniform[..16].copy_from_slice(&clip.to_cols_array());
        uniform[16..19].copy_from_slice(&pose.eye.to_array());
        queue.write_buffer(&bindings.camera, 0, bytemuck::cast_slice(&uniform));

        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&w::RenderPassDescriptor {
                label: Some("Walk at window resolution"),
                color_attachments: &[Some(if window {
                    target.out_texture_color_attachment(Some(bevy::prelude::LinearRgba::WHITE))
                } else {
                    target.get_unsampled_color_attachment()
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &depth.as_ref().unwrap().1,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(0.),
                        store: w::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0., 1.);
        pass.set_scissor_rect(x, y, width, height);
        pass.set_vertex_buffer(0, g.buffer.slice(..));
        pass.set_bind_group(0, &bindings.view, &[]);
        let tan = (pose.fov * 0.5).tan();
        let slope = Vec2::new(tan * aspect, tan);
        let frustum = Frustum::new(camera, slope, 0.035);
        let focal = height as f32 / (2. * tan);
        let mut visible = Vec::with_capacity(g.batches.len() + 1);
        for b in &g.batches {
            let Some(z) = frustum.depth(b.middle - pose.eye, b.half) else {
                continue;
            };
            let mode = if b.contact != 0 {
                3
            } else if b.glass {
                2
            } else {
                usize::from(b.closed) * 4 + usize::from(b.texture != 0)
            };
            let range = if b.radius * focal < z * 86. {
                b.far.as_ref().unwrap_or(&b.full)
            } else {
                &b.full
            };
            visible.push(Draw {
                mode,
                texture: b.texture,
                depth: z,
                range: range.clone(),
                contact: b.contact,
            });
        }
        visible.push(Draw {
            mode: 1,
            texture: g.maps.len() - 1,
            depth: f32::MAX,
            range: g.dome.clone(),
            contact: 0,
        });
        Draw::sort(&mut visible);
        let indices = g
            .stream
            .as_ref()
            .and_then(|stream| stream.submit(&mut visible, queue))
            .unwrap_or(&g.indices);
        pass.set_index_buffer(indices.slice(..), w::IndexFormat::Uint32);
        let mut mode = usize::MAX;
        let mut active = usize::MAX;
        let mut shadow = usize::MAX;
        for Draw {
            mode: next,
            texture,
            range,
            contact,
            ..
        } in visible
        {
            if shadow != contact {
                pass.set_bind_group(2, &g.maps[contact], &[]);
                shadow = contact;
            }
            if next != mode {
                pass.set_pipeline(&pipelines[next]);
                mode = next;
            }
            if texture != active {
                pass.set_bind_group(1, &g.maps[texture], &[]);
                active = texture;
            }
            pass.draw_indexed(range, 0, 0..1);
        }
        Ok(())
    }
}
