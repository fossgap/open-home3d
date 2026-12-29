//! Vulkan compute tracing. Share the CPU renderer's acceleration structure,
//! materials and camera paths. Upload static geometry once for a whole movie.
//! One bounded batch is submitted at a time for cancellable, low-memory output.
use super::*;
use crate::{
    render::{Media, Progress, Settings},
    storage::err,
};
use futures_lite::future::block_on;
use std::sync::{Arc, Mutex, OnceLock};
use wgpu::{self as w, BufferUsages as Usage, util::DeviceExt};

pub(crate) fn adapters() -> Vec<w::Adapter> {
    // Concurrent exports can race inside the native Vulkan loader if each
    // initializes and unloads its own instance. Share the instance, but
    // enumerate afresh so that adapter choices still reflect current devices.
    static INSTANCE: OnceLock<w::Instance> = OnceLock::new();
    let instance = INSTANCE.get_or_init(|| {
        w::Instance::new(&w::InstanceDescriptor {
            backends: w::Backends::VULKAN,
            ..Default::default()
        })
    });
    let mut list = instance.enumerate_adapters(w::Backends::VULKAN);
    list.sort_by_key(|a| match a.get_info().device_type {
        w::DeviceType::DiscreteGpu => 0,
        w::DeviceType::IntegratedGpu => 1,
        w::DeviceType::VirtualGpu => 2,
        w::DeviceType::Other => 3,
        w::DeviceType::Cpu => 4,
    });
    list
}
fn select_adapter(
    list: &[w::AdapterInfo],
    forced: bool,
    preferred: Option<&str>,
    env: Option<&str>,
) -> Option<usize> {
    let hardware = |i: &w::AdapterInfo| {
        matches!(
            i.device_type,
            w::DeviceType::IntegratedGpu | w::DeviceType::DiscreteGpu | w::DeviceType::VirtualGpu
        )
    };
    // Keep OH3D_GPU's substring matching for scripts. A choice in the
    // editor is an exact name, so similarly named cards cannot swap places.
    if let Some(value) = env {
        let value = value.to_lowercase();
        return list
            .iter()
            .position(|i| (forced || hardware(i)) && i.name.to_lowercase().contains(&value));
    }
    if let Some(name) = preferred {
        match list.iter().position(|i| i.name.eq_ignore_ascii_case(name)) {
            Some(index) => return (forced || hardware(&list[index])).then_some(index),
            None if forced => return None,
            None => (),
        }
    }
    list.iter().position(|i| forced || hardware(i))
}

pub(crate) fn devices() -> Vec<serde_json::Value> {
    adapters()
        .iter()
        .map(|a| {
            let i = a.get_info();
            serde_json::json!({"backend": format!("{:?}",i.backend), "name":i.name,
            "vendor":i.vendor,"device":i.device,"type":format!("{:?}",i.device_type),
            "driver":i.driver,"driver_info":i.driver_info,
            "max_binding_bytes":a.limits().max_storage_buffer_binding_size})
        })
        .collect()
}

type Errors = Arc<Mutex<Option<String>>>;
fn check(error: &Errors) -> Result<()> {
    if let Some(reason) = error.lock().map_err(err)?.take() {
        return Err(reason);
    }
    Ok(())
}
pub(crate) struct Gpu {
    pub description: String,
    device: w::Device,
    queue: w::Queue,
    pipeline: w::ComputePipeline,
    group: w::BindGroup,
    camera: w::Buffer,
    materials: w::Buffer,
    result: w::Buffer,
    readback: w::Buffer,
    batch: u32,
    maps: Vec<[u32; 3]>,
    failure: Errors,
    housings: BTreeMap<crate::Id, u32>,
}

fn vec_bits(x: Vec3, w: u32) -> [u32; 4] {
    [x.x.to_bits(), x.y.to_bits(), x.z.to_bits(), w]
}
fn normals(n: Vec3) -> u32 {
    let [x, y, z] = n
        .to_array()
        .map(|f| (f.clamp(-1., 1.) * 127.).round() as i8 as u8);
    u32::from_le_bytes([x, y, z, 0])
}
fn storage(device: &w::Device, label: &str, bytes: &[u8]) -> w::Buffer {
    device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytes,
        usage: Usage::STORAGE,
    })
}
fn buffer(device: &w::Device, label: &str, usage: Usage, size: u64) -> w::Buffer {
    device.create_buffer(&w::BufferDescriptor {
        label: Some(label),
        usage,
        size,
        mapped_at_creation: false,
    })
}

const FIRST_PANE: usize = 9;
const CAMERA_WORDS: usize = FIRST_PANE + daylight::MAX_PANES * 2;
impl Gpu {
    pub fn new(world: &World<'_>, cfg: Settings, preferred: Option<&str>) -> Result<Option<Self>> {
        let forced = cfg.device == crate::render::RenderDevice::Gpu;
        let mut list = adapters();
        let infos: Vec<_> = list.iter().map(w::Adapter::get_info).collect();
        let env = std::env::var("OH3D_GPU").ok();
        let Some(index) = select_adapter(&infos, forced, preferred, env.as_deref()) else {
            if forced {
                return Err("No matching Vulkan compute adapter. Choose Automatic in Graphics or run render-devices to list available devices.".into());
            }
            return Ok(None);
        };
        let adapter = list.swap_remove(index);
        let info = &infos[index];
        let cpu = info.device_type == w::DeviceType::Cpu;
        let batch = if cpu { 8192 } else { 131072 };
        let description = format!("Vulkan · {} · {:?}", info.name, info.device_type);
        let caps = adapter.limits();
        let tex_bytes = world
            .textures
            .iter()
            .map(|t| t.as_raw().len())
            .sum::<usize>()
            + world.environment.display.as_raw().len()
            + world.environment.radiance.as_raw().len();
        let probe_bytes = if cfg.samples >= 4 {
            cfg.width.div_ceil(6) as usize * cfg.height.div_ceil(6) as usize * 96
        } else {
            96
        };
        let needed = [
            probe_bytes,
            world.tris.len() * 48,
            (world.nodes.len() + world.lights.records.len()) * 32,
            world.material.len() * 80,
            tex_bytes,
            batch as usize * 16,
        ]
        .into_iter()
        .max()
        .unwrap() as u64;
        if needed > caps.max_storage_buffer_binding_size as u64
            || needed > caps.max_buffer_size
            || caps.max_storage_buffers_per_shader_stage < 7
        {
            return Err(format!(
                "{} cannot bind this scene. Try a single level or CPU rendering.",
                info.name
            ));
        }
        let limits = w::Limits {
            max_storage_buffer_binding_size: needed as u32,
            max_buffer_size: needed.max(65536),
            max_storage_buffers_per_shader_stage: 7,
            ..w::Limits::downlevel_defaults()
        };
        let (device, queue) = block_on(adapter.request_device(&w::DeviceDescriptor {
            label: Some("Open Home 3D offline renderer"),
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(err)?;
        let failure = Errors::default();
        let target = failure.clone();
        device.on_uncaptured_error(Box::new(move |e| {
            if let Ok(mut msg) = target.lock() {
                *msg = Some(e.to_string())
            }
        }));
        let target = failure.clone();
        device.set_device_lost_callback(move |_, reason| {
            if let Ok(mut msg) = target.lock() {
                *msg = Some(format!("Vulkan device lost. {reason}"))
            }
        });
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Home ray tracing"),
            source: w::ShaderSource::Wgsl(include_str!("ray.wgsl").into()),
        });
        check(&failure)?;
        let pipeline = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
            label: Some("Trace and integrate"),
            layout: None,
            module: &module,
            entry_point: Some("trace_pixels"),
            compilation_options: Default::default(),
            cache: None,
        });
        check(&failure)?;
        let mut housings = BTreeMap::new();
        let nodes = {
            let mut raw = Vec::with_capacity((world.nodes.len() + world.lights.records.len()) * 2);
            // Reverse postorder is root, right, left. Store the index to
            // resume at when a whole subtree misses, avoiding a private
            // stack inside nested diffuse and shadow queries.
            let mut next = vec![u32::MAX; world.nodes.len()];
            for (idx, node) in world.nodes.iter().enumerate().rev() {
                if let Children::Pair(l, r, _) = node.children {
                    debug_assert_eq!(r, idx - 1);
                    next[l] = next[idx];
                    next[r] = l as u32;
                }
            }
            for (index, n) in world.nodes.iter().enumerate() {
                let (a, b) = match n.children {
                    Children::Faces(first, end) => (0x80000000 | first as u32, end as u32),
                    Children::Pair(_, _, _) => (0, next[index]),
                };
                raw.push(vec_bits(n.lo, a));
                raw.push(vec_bits(n.hi, b));
            }
            // Store the lamp hierarchy after the geometry root. Both use
            // the same 32-byte layout, so the number of GPU bindings stays
            // constant. Every bulb in a fixture ignores its own housing.
            for record in &world.lights.records {
                match *record {
                    scene::LampRecord::Bounds { lo, hi, end } => {
                        raw.push(vec_bits(lo, end as u32));
                        raw.push(vec_bits(hi, 0));
                    }
                    scene::LampRecord::Source(lamp) => {
                        let slot = housings.len() as u32 + 1;
                        let housing = *housings.entry(lamp.id).or_insert(slot);
                        raw.push(vec_bits(lamp.position, lamp.radius.to_bits()));
                        raw.push(vec_bits(lamp.radiance(), housing));
                    }
                }
            }
            storage(&device, "BVH", bytemuck::cast_slice(&raw))
        };
        let geometry = {
            let mut raw = Vec::with_capacity(world.tris.len() * 3);
            for t in &world.tris {
                raw.push(vec_bits(t.a, t.part as u32));
                raw.push(vec_bits(
                    t.u,
                    (if t.mirror { 1.0_f32 } else { 0.0 }).to_bits(),
                ));
                raw.push(vec_bits(t.v, 0));
            }
            storage(&device, "Triangles", bytemuck::cast_slice(&raw))
        };
        let vertices = {
            let mut raw = Vec::with_capacity(world.tris.len() * 3);
            for t in &world.tris {
                for v in &world.scene.parts[t.part].vertices[t.vertex..t.vertex + 3] {
                    let [r, g, b] = v.color;
                    raw.push([
                        v.uv.x.to_bits(),
                        v.uv.y.to_bits(),
                        normals(v.normal),
                        u32::from_le_bytes([r, g, b, 255]),
                    ]);
                }
            }
            storage(&device, "Vertex attributes", bytemuck::cast_slice(&raw))
        };
        let mut maps = Vec::new();
        let textures = {
            let mut rgba = Vec::with_capacity(tex_bytes);
            rgba.extend_from_slice(world.environment.display.as_raw());
            rgba.extend_from_slice(world.environment.radiance.as_raw());
            for map in &world.textures {
                maps.push([(rgba.len() / 4) as u32, map.width(), map.height()]);
                rgba.extend_from_slice(map.as_raw());
            }
            storage(&device, "Colour maps", &rgba)
        };
        check(&failure)?;
        let camera = buffer(
            &device,
            "Camera and panes",
            Usage::UNIFORM | Usage::COPY_DST,
            (CAMERA_WORDS * 16) as u64,
        );
        let materials = buffer(
            &device,
            "Visible materials",
            Usage::STORAGE | Usage::COPY_DST,
            (world.material.len() * 80) as u64,
        );
        let result = buffer(
            &device,
            "Radiance",
            Usage::STORAGE | Usage::COPY_SRC,
            batch as u64 * 16,
        );
        let readback = buffer(
            &device,
            "Tile readback",
            Usage::MAP_READ | Usage::COPY_DST,
            batch as u64 * 16,
        );
        let probes = buffer(
            &device,
            "Indirect lighting grid",
            Usage::STORAGE,
            probe_bytes as u64,
        );
        let bindings = [
            &camera, &nodes, &geometry, &vertices, &materials, &textures, &result, &probes,
        ];
        let entries: Vec<_> = bindings
            .iter()
            .enumerate()
            .map(|(i, b)| w::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        let group = device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("Scene inputs"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        check(&failure)?;
        Ok(Some(Self {
            device,
            queue,
            description,
            pipeline,
            group,
            camera,
            materials,
            result,
            readback,
            batch,
            maps,
            housings,
            failure,
        }))
    }
    fn surfaces(&self, world: &World, shot: Shot) {
        let dir = (shot.pose.eye - shot.pose.target).normalize();
        let mut packed = Vec::with_capacity(world.material.len() * 5);
        for (mat, part) in world.material.iter().zip(&world.scene.parts) {
            let [offset, w, h] = mat.texture.map(|n| self.maps[n]).unwrap_or_default();
            let flags = part.visible(dir, shot.cutaway) as u32
                | ((mat.glass as u32) << 1)
                | ((mat.fabric as u32) << 3)
                | (((mat.metallic * 255.).round() as u32) << 8);
            let lamp = self.housings.get(&part.id).copied().unwrap_or_default();
            let roughness = mat.roughness;
            packed.push([offset, w, h, flags]);
            let layer = |map: Option<usize>| map.map(|n| self.maps[n]).unwrap_or_default();
            let [relief, nw, nh] = layer(mat.relief);
            let [orm, ow, oh] = layer(mat.properties);
            let [glow, ew, eh] = layer(mat.glow);
            packed.push([mat.reflect.to_bits(), roughness.to_bits(), lamp, relief]);
            packed.push(vec_bits(mat.emission, 1f32.to_bits()));
            packed.push([orm, ow, oh, nw]);
            packed.push([glow, ew, eh, nh]);
        }
        self.queue
            .write_buffer(&self.materials, 0, bytemuck::cast_slice(&packed));
    }
    fn run(&self, camera: &[[u32; 4]; CAMERA_WORDS], n: u32, read: bool) -> Result<()> {
        self.queue
            .write_buffer(&self.camera, 0, bytemuck::cast_slice(camera));
        let mut encoder = self
            .device
            .create_command_encoder(&w::CommandEncoderDescriptor {
                label: Some("Trace tile"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&w::ComputePassDescriptor {
                label: Some("Ray integration"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.dispatch_workgroups(n.div_ceil(64), 1, 1);
        }
        if read {
            encoder.copy_buffer_to_buffer(&self.result, 0, &self.readback, 0, n as u64 * 16);
        }
        let index = self.queue.submit([encoder.finish()]);
        self.device
            .poll(w::PollType::WaitForSubmissionIndex(index))
            .map_err(err)?;
        check(&self.failure)
    }
    fn read(&self, out: &mut Vec<u8>, n: u32, samples: u32) -> Result<()> {
        let slice = self.readback.slice(0..n as u64 * 16);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(w::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(w::PollType::Wait).map_err(err)?;
        rx.recv().map_err(err)?.map_err(err)?;
        {
            let data = slice.get_mapped_range();
            for pixel in bytemuck::cast_slice::<u8, [f32; 4]>(&data) {
                let [r, g, b, _] = pixel.map(|v| super::srgb(v / samples as f32));
                out.extend([r, g, b, 255]);
            }
        }
        self.readback.unmap();
        check(&self.failure)
    }
    pub fn frame(
        &mut self,
        world: &World,
        shot: Shot,
        cfg: Settings,
        progress: &Progress,
    ) -> Result<Vec<u8>> {
        progress.check()?;
        self.surfaces(world, shot);
        let pose = shot.pose;
        let forward = (pose.target - pose.eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let f = (pose.fov / 2.).tan();
        let mut cam = [[0u32; 4]; CAMERA_WORDS];
        cam[0] = vec_bits(pose.eye, world.sky_turn.to_bits());
        cam[1] = vec_bits(forward, forward.x.atan2(-forward.z).to_bits());
        cam[2] = vec_bits(right * (f * cfg.aspect()), 0);
        cam[3] = vec_bits(up * f, world.sky_gain.to_bits());
        cam[4] = vec_bits(world.sun, world.day.to_bits());
        cam[5] = vec_bits(
            scene::sky_tint(world.sun),
            (world.panes.len() as f32).to_bits(),
        );
        for (i, pane) in world.panes.iter().enumerate() {
            cam[FIRST_PANE + i * 2] = vec_bits(pane.center, pane.width.to_bits());
            cam[FIRST_PANE + i * 2 + 1] = vec_bits(pane.normal, pane.height.to_bits());
        }
        cam[6] = [
            cfg.width,
            cfg.height,
            cfg.samples,
            (cfg.media == Media::Panorama) as u32 | ((shot.cutaway as u32) << 1),
        ];
        let pixels = cfg.width * cfg.height;
        let mut out = Vec::with_capacity(pixels as usize * 4);
        let mut done = 0usize;
        let mut reserved = 0;
        if !shot.cutaway && cfg.samples >= 4 {
            reserved = cfg.height as usize / 6;
            let grid = cfg.width.div_ceil(6) * cfg.height.div_ceil(6);
            let rays = (cfg.samples * 2).clamp(24, 72);
            // Separate dispatches establish visibility between gathering and
            // smoothing. No invocation ever reads a neighbour still being written.
            for phase in [1, 2] {
                let batch = if phase == 1 {
                    self.batch / 8
                } else {
                    self.batch
                };
                for start in (0..grid).step_by(batch as usize) {
                    let n = (grid - start).min(batch);
                    cam[7] = [
                        start,
                        n,
                        world.nodes.len() as u32 - 1,
                        world.lights.records.len() as u32,
                    ];
                    let jobs = if phase == 1 { rays } else { 1 };
                    for first in (0..jobs).step_by(8) {
                        progress.check()?;
                        cam[8] = [first, 8.min(jobs - first), phase, rays];
                        self.run(&cam, n, false)?;
                    }
                    if phase == 1 {
                        let rows = (start + n) as usize * reserved / grid as usize;
                        progress.advance(rows - done);
                        done = rows;
                    }
                }
            }
        }
        for start in (0..pixels).step_by(self.batch as usize) {
            let n = (pixels - start).min(self.batch);
            cam[7] = [
                start,
                n,
                world.nodes.len() as u32 - 1,
                world.lights.records.len() as u32,
            ];
            for sample in (0..cfg.samples).step_by(4) {
                progress.check()?;
                let count = (cfg.samples - sample).min(4);
                let last = sample + count == cfg.samples;
                cam[8] = [sample, count, 0, 0];
                self.run(&cam, n, last)?;
                if last {
                    self.read(&mut out, n, cfg.samples)?;
                }
                let rows = ((start as u64 * cfg.samples as u64
                    + n as u64 * (sample + count) as u64)
                    / (cfg.width as u64 * cfg.samples as u64)) as usize;
                let rows = reserved + rows * (cfg.height as usize - reserved) / cfg.height as usize;
                progress.advance(rows - done);
                done = rows;
            }
        }
        Ok(out)
    }
}

#[test]
fn compute_kernel_validates_without_a_device() {
    use w::naga::{
        front::wgsl,
        valid::{Capabilities, ValidationFlags, Validator},
    };
    let text = include_str!("ray.wgsl");
    let module = wgsl::parse_str(text).unwrap_or_else(|e| panic!("{}", e.emit_to_string(text)));
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(text)));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_gpu_preferences_coexist_with_environment_overrides_and_automatic_fallback() {
        let adapter = |name: &str, device_type| w::AdapterInfo {
            name: name.into(),
            device_type,
            backend: w::Backend::Vulkan,
            vendor: 0,
            device: 0,
            driver: String::new(),
            driver_info: String::new(),
        };
        let list = [
            adapter("Card Pro", w::DeviceType::DiscreteGpu),
            adapter("Card", w::DeviceType::IntegratedGpu),
            adapter("Software", w::DeviceType::Cpu),
        ];
        let choose = |forced, name, env| select_adapter(&list, forced, name, env);
        assert_eq!(choose(false, None, None), Some(0));
        assert_eq!(choose(false, Some("CARD"), None), Some(1));
        assert_eq!(choose(true, Some("Card"), Some("prO")), Some(0));
        assert_eq!(choose(false, Some("Card"), Some("Missing")), None);
        assert_eq!(choose(false, Some("Disconnected"), None), Some(0));
        assert_eq!(choose(true, Some("Disconnected"), None), None);
        assert_eq!(choose(false, Some("Software"), None), None);
        assert_eq!(choose(true, Some("Software"), None), Some(2));
        assert_eq!(select_adapter(&[], true, None, None), None);
    }
}
