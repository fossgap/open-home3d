mod checkpoint;
use super::trace::{Path as LightPath, Rng, World, srgb};
use crate::{
    Level, Point, Project, Result, exchange,
    scene::{CameraPose, Scene, Shot},
    storage,
};
use glam::{Vec3, vec3};
use image::RgbaImage;
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Still,
    Panorama,
    Movie,
}
impl Media {
    pub fn extension(self) -> &'static str {
        if self == Self::Movie { "mp4" } else { "png" }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenderDevice {
    #[default]
    Auto,
    Cpu,
    Gpu,
}
pub fn devices() -> Vec<serde_json::Value> {
    #[cfg(feature = "gpu")]
    {
        super::trace::gpu::devices()
    }
    #[cfg(not(feature = "gpu"))]
    {
        vec![]
    }
}

/// Same devices and order as render-devices, without parsing the CLI's JSON.
#[cfg(feature = "gpu")]
pub fn vulkan_adapters() -> Vec<wgpu::AdapterInfo> {
    super::trace::gpu::adapters()
        .iter()
        .map(wgpu::Adapter::get_info)
        .collect()
}

/// A device preference belongs to the machine running the job. Keep it
/// separate from saved render settings and the recovery file's frame key,
/// which already includes the actual renderer used.
pub struct RenderRequest<'a> {
    pub settings: Settings,
    pub adapter: Option<&'a str>,
}

impl From<Settings> for RenderRequest<'_> {
    fn from(settings: Settings) -> Self {
        Self {
            settings,
            adapter: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub device: RenderDevice,
    pub media: Media,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub seconds: u32,
    pub fps: u32,
    /// Keep a private recovery file next to the MP4 until publication.
    pub resume: bool,
    pub all_levels: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            device: RenderDevice::Auto,
            media: Media::Still,
            width: 1280,
            height: 720,
            samples: 4,
            seconds: 6,
            fps: 24,
            resume: false,
            all_levels: false,
        }
    }
}
impl Settings {
    pub fn validate(self) -> Result<()> {
        if !(64..=8192).contains(&self.width)
            || !(32..=8192).contains(&self.height)
            || self.width * self.height > 34_000_000
            || !(1..=128).contains(&self.samples)
        {
            return Err("Use 64–8192 pixels wide, 32–8192 high and 1–128 samples.".into());
        }
        if self.media == Media::Panorama && self.width != self.height * 2 {
            return Err("Panoramas must be twice as wide as they are high.".into());
        }
        if self.media == Media::Movie
            && (!(1..=120).contains(&self.seconds)
                || !(1..=60).contains(&self.fps)
                || !self.width.is_multiple_of(2)
                || !self.height.is_multiple_of(2))
        {
            return Err(
                "Movies need even dimensions, 1–120 seconds and 1–60 frames per second.".into(),
            );
        }
        Ok(())
    }
    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }
    /// Camera poses in the editor and project file are relative to one level.
    pub fn orbit(
        &self,
        p: &Project,
        l: &Level,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        shift: Point,
    ) -> CameraPose {
        if self.all_levels {
            CameraPose::building(p, self.aspect(), yaw, pitch, zoom, shift).raised(-l.elevation)
        } else {
            CameraPose::orbit(l, self.aspect(), yaw, pitch, zoom, shift)
        }
    }
    pub fn entrance(&self, p: &Project, l: &Level) -> CameraPose {
        if self.all_levels
            && let Some(index) = p.levels.iter().position(|f| f.id == l.id)
        {
            let (at, yaw) =
                crate::Stairway::entrance_in(l, index, &p.stairways(), &p.through_cuts(l));
            CameraPose::walk(at, yaw, -0.14, false, l)
        } else {
            let (at, yaw) = crate::visit_start_in(l, &p.through_cuts(l));
            CameraPose::walk(at, yaw, -0.14, false, l)
        }
    }
    pub fn default_shot(&self, p: &Project, l: &Level) -> Shot {
        let visible = p.for_display();
        let p = visible.as_ref();
        let l = p.levels.iter().find(|level| level.id == l.id).unwrap_or(l);
        if self.media == Media::Panorama {
            Shot {
                pose: self.entrance(p, l),
                cutaway: false,
            }
        } else {
            Shot {
                pose: self.orbit(p, l, 0.46, 0.93, 1., Point::ZERO),
                cutaway: true,
            }
        }
    }
}
#[derive(Default)]
pub struct Progress {
    cancel: AtomicBool,
    rows: AtomicUsize,
    backend: std::sync::Mutex<String>,
    total: AtomicUsize,
    reused: AtomicUsize,
}
impl Progress {
    pub fn reused_frames(&self) -> usize {
        self.reused.load(Ordering::Relaxed)
    }
    pub fn backend(&self) -> String {
        self.backend
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn report(&self, backend: String) {
        *self.backend.lock().unwrap_or_else(|e| e.into_inner()) = backend;
    }
    pub(super) fn advance(&self, n: usize) {
        self.rows.fetch_add(n, Ordering::Relaxed);
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn fraction(&self) -> f32 {
        self.rows.load(Ordering::Relaxed) as f32 / self.total.load(Ordering::Relaxed).max(1) as f32
    }
    pub(super) fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err("Render cancelled".into())
        } else {
            Ok(())
        }
    }
}
struct Renderer<'a> {
    world: &'a World<'a>,
    #[cfg(feature = "gpu")]
    gpu: Option<super::trace::gpu::Gpu>,
}
impl<'a> Renderer<'a> {
    fn new(world: &'a World<'a>, request: RenderRequest<'_>, progress: &Progress) -> Result<Self> {
        let cfg = request.settings;
        let device = cfg.device;
        progress.check()?;
        #[cfg(feature = "gpu")]
        if device != RenderDevice::Cpu {
            match super::trace::gpu::Gpu::new(world, cfg, request.adapter) {
                Ok(Some(gpu)) => {
                    progress.report(gpu.description.clone());
                    return Ok(Self {
                        world,
                        gpu: Some(gpu),
                    });
                }
                Ok(None) => (),
                Err(e) if device == RenderDevice::Gpu => return Err(e),
                Err(e) => {
                    progress.report(format!("CPU · Vulkan unavailable ({e})"));
                    return Ok(Self { world, gpu: None });
                }
            }
        }
        if device == RenderDevice::Gpu {
            return Err(
                "GPU rendering needs a Vulkan adapter and a build with the gpu feature.".into(),
            );
        }
        progress.report("CPU".into());
        Ok(Self {
            world,
            #[cfg(feature = "gpu")]
            gpu: None,
        })
    }
    fn frame(&mut self, shot: Shot, cfg: Settings, progress: &Progress) -> Result<RgbaImage> {
        progress.check()?;
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &mut self.gpu {
            let start = progress.rows.load(Ordering::Relaxed);
            match gpu.frame(self.world, shot, cfg, progress) {
                Ok(data) => return finish(data, cfg, progress),
                Err(e) if cfg.device == RenderDevice::Gpu || progress.is_cancelled() => {
                    return Err(e);
                }
                Err(e) => {
                    progress.rows.store(start, Ordering::Relaxed);
                    progress.report(format!("CPU · Vulkan stopped ({e})"));
                    self.gpu = None;
                }
            }
        }
        cpu_frame(self.world, shot, cfg, progress)
    }
}
fn cpu_frame(
    world: &World<'_>,
    shot: Shot,
    cfg: Settings,
    progress: &Progress,
) -> Result<RgbaImage> {
    let view = world.view(shot, cfg.samples > 1);
    let pose = shot.pose;
    let forward = (pose.target - pose.eye).normalize();
    let right = forward.cross(Vec3::Y).normalize();
    let up = right.cross(forward);
    let f = (pose.fov / 2.).tan();
    let heading = forward.x.atan2(-forward.z);
    let (width, height) = (cfg.width as usize, cfg.height as usize);
    let mut buffer = vec![0u8; width * height * 4];
    let count = cfg.samples;
    let project_ray = |u: f32, v: f32| {
        if cfg.media == Media::Panorama {
            let (s, c) = ((u - 0.5) * TAU + heading).sin_cos();
            let (z, q) = ((0.5 - v) * PI).sin_cos();
            vec3(s * q, z, -c * q)
        } else {
            (forward + right * ((2. * u - 1.) * cfg.aspect() * f) + up * ((1. - 2. * v) * f))
                .normalize()
        }
    };
    let grid = view.indirect(pose.eye, project_ray, cfg, progress)?;
    buffer
        .par_chunks_exact_mut(width * 4)
        .enumerate()
        .try_for_each(|(y, row)| -> Result<()> {
            progress.check()?;
            for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                let seed = ((y * width + x) as u32).wrapping_mul(0x9e3779b9) ^ 0x81d0a6ce;
                let mut offsets = Rng(seed ^ 0x9af8aafd);
                let angle = offsets.next();
                let radius = offsets.next();
                let mut radiance = Vec3::ZERO;
                for k in 0..count {
                    let mut rng = Rng(seed ^ k.wrapping_mul(0x85ebca6b));
                    let disk = glam::vec2(
                        (k as f32 + radius) / count as f32,
                        angle + k as f32 * 0.618034,
                    );
                    // Low discrepancy pixel samples with deterministic per-pixel jitter.
                    let (dx, dy) = if count == 1 {
                        (0.5, 0.5)
                    } else {
                        (
                            (k as f32 + rng.next()) / count as f32,
                            (k as f32 * 0.618034 + rng.next() * 0.32).fract(),
                        )
                    };
                    let u = (x as f32 + dx) / width as f32;
                    let v = (y as f32 + dy) / height as f32;
                    let ray = project_ray(u, v);
                    radiance += view.sample(
                        pose.eye,
                        ray,
                        &mut rng,
                        LightPath::Camera(grid.as_ref(), glam::vec2(u, v), disk),
                    )
                }
                let [r, g, b] = (radiance / count as f32).to_array().map(srgb);
                pixel.copy_from_slice(&[r, g, b, 255]);
            }
            progress.advance(1);
            Ok(())
        })?;
    finish(buffer, cfg, progress)
}
fn finish(buffer: Vec<u8>, cfg: Settings, progress: &Progress) -> Result<RgbaImage> {
    let buffer = super::filter::smooth(buffer, cfg, progress)?;
    RgbaImage::from_raw(cfg.width, cfg.height, buffer)
        .ok_or("Could not allocate output image.".into())
}
/// Avoid a zero-length direction and take the short way around the compass
/// when two cameras look in opposite directions.
pub fn tween(a: Shot, b: Shot, t: f32) -> Shot {
    let t = t.clamp(0., 1.);
    let eye = a.pose.eye.lerp(b.pose.eye, t);
    let angles = |s: Shot| {
        let v = (s.pose.target - s.pose.eye).normalize();
        (v.x.atan2(-v.z), v.y.clamp(-1., 1.).asin())
    };
    let (x, y) = angles(a);
    let (u, v) = angles(b);
    let yaw = x + ((u - x + PI).rem_euclid(TAU) - PI) * t;
    let pitch = y + (v - y) * t;
    let dir = vec3(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    );
    Shot {
        pose: CameraPose {
            eye,
            target: eye + dir,
            fov: a.pose.fov + (b.pose.fov - a.pose.fov) * t,
        },
        cutaway: if t < 0.5 { a.cutaway } else { b.cutaway },
    }
}
fn motion(p: &Project, level: &Level, cfg: Settings, t: f32) -> Shot {
    if level.shots.len() < 2 {
        return Shot {
            pose: cfg.orbit(p, level, 0.46 + t * TAU, 0.87, 1., Point::ZERO),
            cutaway: true,
        };
    }
    if t <= 0. {
        return level.shots[0];
    }
    if t >= 1. {
        return level.shots[level.shots.len() - 1];
    }
    let position = t * (level.shots.len() - 1) as f32;
    let start = (position as usize).min(level.shots.len() - 2);
    tween(
        level.shots[start],
        level.shots[start + 1],
        position - start as f32,
    )
}
fn landscape(p: &Project) -> Option<String> {
    // Keep an imported credit in a single bounded tag. Process arguments and
    // PNG text chunks cannot contain embedded NUL characters.
    p.landscape_credit()
        .map(|s| s.chars().filter(|c| !c.is_control()).take(4096).collect())
}
fn encode_image(image: &RgbaImage, credit: Option<String>) -> Result<Vec<u8>> {
    let Some(credit) = credit else {
        return exchange::png(image);
    };
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, image.width(), image.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder
            .add_itxt_chunk("Environment".into(), credit)
            .map_err(storage::err)?;
        let mut writer = encoder.write_header().map_err(storage::err)?;
        writer
            .write_image_data(image.as_raw())
            .map_err(storage::err)?;
        writer.finish().map_err(storage::err)?;
    }
    Ok(bytes)
}
const NEED_VIDEO: &str = "Video export needs FFmpeg with libx264 or libaom-av1.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Codec {
    H264,
    Av1,
}

impl Codec {
    fn select(list: &str) -> Result<Self> {
        let has = |name| {
            list.lines().any(|row| {
                let mut fields = row.split_ascii_whitespace();
                fields.next().is_some_and(|flags| flags.starts_with('V'))
                    && fields.next() == Some(name)
            })
        };
        if has("libx264") {
            Ok(Self::H264)
        } else if has("libaom-av1") {
            Ok(Self::Av1)
        } else {
            Err(NEED_VIDEO.into())
        }
    }

    fn discover() -> Result<Self> {
        // The default Freedesktop runtime supplies libaom but no libx264.
        // Query the actual installation before tracing any movie frames.
        let list = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-encoders",
            ])
            .output()
            .map_err(|_| NEED_VIDEO)?;
        if !list.status.success() {
            return Err(NEED_VIDEO.into());
        }
        Self::select(&String::from_utf8_lossy(&list.stdout))
    }

    fn options(self) -> &'static [&'static str] {
        match self {
            Self::H264 => &["-c:v", "libx264", "-preset", "fast", "-crf", "18"],
            Self::Av1 => &[
                "-c:v",
                "libaom-av1",
                "-cpu-used",
                "7",
                "-threads",
                "4",
                "-row-mt",
                "1",
                "-crf",
                "26",
                "-b:v",
                "0",
            ],
        }
    }
}

#[test]
fn prefer_h264_and_accept_software_av1_without_assuming_a_hardware_encoder() {
    let av1 = " V....D h264_vaapi   H.264\n V....D libx264rgb H.264 RGB\n V....D libaom-av1  AV1";
    assert_eq!(Codec::select(av1).unwrap(), Codec::Av1);
    assert_eq!(
        Codec::select(&format!("{av1}\n V....D libx264   H.264")).unwrap(),
        Codec::H264
    );
    assert!(Codec::select(" V....D h264_nvenc\n A....D libx264\n V....D test libx264").is_err());
}

fn movie(
    renderer: &mut Renderer<'_>,
    p: &Project,
    l: &Level,
    cfg: Settings,
    path: &Path,
    progress: &Progress,
    replace: bool,
) -> Result<()> {
    let codec = Codec::discover()?;
    let dir = storage::parent(path);
    let file = tempfile::Builder::new()
        .prefix(".open-home3d-")
        .suffix(".mp4")
        .tempfile_in(dir)
        .map_err(storage::err)?;
    let mut cache = if cfg.resume {
        Some(checkpoint::Frames::open(
            path,
            p,
            l,
            cfg,
            &progress.backend(),
        )?)
    } else {
        None
    };
    let mut encoder = Command::new("ffmpeg");
    encoder
        .args([
            "-nostdin",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{}x{}", cfg.width, cfg.height),
            "-r",
            &cfg.fps.to_string(),
            "-i",
            "pipe:0",
            "-an",
        ])
        .args(codec.options())
        .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
    if let Some(credit) = landscape(p) {
        encoder.arg("-metadata").arg(format!("comment={credit}"));
    }
    let mut process = encoder
        .arg(file.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|_| NEED_VIDEO)?;
    let frames = cfg.seconds * cfg.fps;
    let result = (|| -> Result<()> {
        let mut input = process
            .stdin
            .take()
            .ok_or("Cannot open the encoder input.")?;
        for i in 0..frames {
            progress.check()?;
            if let Some(cache) = &mut cache
                && let Some(bytes) = cache.load(i)?
            {
                input.write_all(&bytes).map_err(storage::err)?;
                progress.reused.fetch_add(1, Ordering::Relaxed);
                progress.advance(cfg.height as usize);
                continue;
            }
            let image = renderer.frame(movie_shot(p, l, cfg, i), cfg, progress)?;
            if let Some(cache) = &mut cache {
                cache.store(i, image.as_raw())?;
            }
            input.write_all(image.as_raw()).map_err(storage::err)?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = process.kill();
    }
    let status = process.wait().map_err(storage::err)?;
    result?;
    progress.check()?;
    if !status.success() {
        return Err(format!(
            "Video encoding failed ({status}). Check FFmpeg and available storage."
        ));
    }
    file.as_file().sync_all().map_err(storage::err)?;
    progress.check()?;
    storage::finish_output(file, path, replace)?;
    if let Some(cache) = cache {
        cache.finish()?;
    }
    Ok(())
}
/// Render exactly one frame with the same camera interpolation, floor
/// selection, material evaluation and colour conversion used for final
/// output. A zero-based movie frame can be inspected without an encoder.
pub fn render_frame<'a>(
    p: &Project,
    idx: usize,
    shot: Shot,
    request: impl Into<RenderRequest<'a>>,
    frame: u32,
    progress: &Progress,
) -> Result<RgbaImage> {
    let request = request.into();
    let cfg = request.settings;
    let (scene, level) = prepare_job(p, idx, shot, cfg, Some(frame), progress)?;
    let world = World::new(p, &scene)?;
    let shot = match cfg.media {
        Media::Movie => movie_shot(p, level, cfg, frame),
        _ => shot,
    };
    Renderer::new(&world, request, progress)?.frame(shot, cfg, progress)
}

fn movie_shot(p: &Project, level: &Level, cfg: Settings, frame: u32) -> Shot {
    let t = frame as f32 / (cfg.seconds * cfg.fps - 1).max(1) as f32;
    motion(p, level, cfg, t)
}

fn prepare_job<'a>(
    p: &'a Project,
    idx: usize,
    shot: Shot,
    cfg: Settings,
    single: Option<u32>,
    progress: &Progress,
) -> Result<(Scene, &'a Level)> {
    cfg.validate()?;
    p.validate()?;
    let level = p.levels.get(idx).ok_or("Unknown level")?;
    if !shot.pose.valid() {
        return Err("Choose a valid camera view.".into());
    }
    let count = if cfg.media == Media::Movie {
        cfg.seconds * cfg.fps
    } else {
        1
    };
    if single.is_some_and(|frame| frame >= count) {
        return Err("The requested frame is outside the camera path.".into());
    }
    progress.check()?;
    let frames = if single.is_some() { 1 } else { count };
    progress.rows.store(0, Ordering::Relaxed);
    progress.reused.store(0, Ordering::Relaxed);
    progress
        .total
        .store((cfg.height * frames) as usize, Ordering::Relaxed);
    let s = if cfg.all_levels {
        Scene::levels_relative_to(p, level.elevation)
    } else {
        Scene::build(p, idx)
    };
    progress.check()?;
    Ok((s, level))
}

pub fn capture(
    p: &Project,
    idx: usize,
    shot: Shot,
    cfg: Settings,
    path: &Path,
    progress: &Progress,
) -> Result<()> {
    capture_checked(p, idx, shot, cfg, path, progress, true)
}
pub fn capture_checked<'a>(
    p: &Project,
    idx: usize,
    shot: Shot,
    request: impl Into<RenderRequest<'a>>,
    path: &Path,
    progress: &Progress,
    replace: bool,
) -> Result<()> {
    let request = request.into();
    let cfg = request.settings;
    let (s, l) = prepare_job(p, idx, shot, cfg, None, progress)?;
    let world = World::new(p, &s)?;
    let mut renderer = Renderer::new(&world, request, progress)?;
    if cfg.media == Media::Movie {
        return movie(&mut renderer, p, l, cfg, path, progress, replace);
    }
    let image = renderer.frame(shot, cfg, progress)?;
    progress.check()?;
    let data = encode_image(&image, if shot.cutaway { None } else { landscape(p) })?;
    progress.check()?;
    storage::write_output(path, &data, replace)
}
