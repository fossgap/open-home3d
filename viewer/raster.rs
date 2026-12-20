//! CPU renderer for offline tours without WebGL 2. A depth pass resolves
//! visibility before sampling a single material and light set per pixel.
//! The glTF vertex layout is shared with the accelerated path. All buffers
//! are allocated and owned here, and the loader makes no calls during a copy.
use std::cell::RefCell;
#[path = "raster/lighting.rs"]
mod lighting;
#[path = "raster/texture.rs"]
mod texture;
#[path = "raster/triangles.rs"]
mod triangles;
use texture::Image;
use triangles::{Hit, Shadow, Vertex};

type V = [f32; 3];
#[inline]
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
fn scaled(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn normalized(a: V) -> V {
    scaled(a, 1. / dot(a, a).max(1e-14).sqrt())
}

#[derive(Default, Copy, Clone)]
struct Camera {
    eye: V,
    right: V,
    up: V,
    forward: V,
    angle: f32,
    inside: bool,
    moving: bool,
}

#[derive(Default)]
struct Part {
    start: usize,
    end: usize,
    material: usize,
    glass: bool,
}
#[derive(Clone, Copy, Default)]
struct Material {
    texture: usize,
    relief: usize,
    properties: usize,
    glow: usize,
    metal: f32,
    gloss: f32,
    emission: V,
}
#[derive(Clone, Copy, Default)]
struct Face {
    material: usize,
    texels: f32,
    tangent: [f32; 4],
}
#[derive(Default)]
struct Buffer {
    w: usize,
    h: usize,
    hit: Vec<Hit>,
    glass: Vec<u32>,
    color: Vec<u32>,
}
impl Buffer {
    fn reset(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.hit.resize(w * h, Hit::default());
        self.hit.fill(Hit::default());
        self.glass.resize(w * h, 0);
        self.glass.fill(0);
        self.color.resize(w * h, 0);
    }
}
#[derive(Default)]
struct Scene {
    vertices: Vec<Vertex>,
    faces: Vec<Face>,
    parts: Vec<Part>,
    materials: Vec<Material>,
    images: Vec<Image>,
    visible: Vec<u32>,
    previous: Vec<u32>,
    sun: V,
    sky: usize,
    tint: V,
    lights: Vec<[f32; 8]>,
    center: V,
    span: f32,
    contact: usize,
    rect: [f32; 4],
    level: f32,
    shadow: Shadow,
    screen: Buffer,
    camera: Camera,
    transfer: lighting::Transfer,
}
impl Scene {
    fn prepare(&mut self) {
        self.faces.resize(self.vertices.len() / 3, Face::default());
        for p in &self.parts {
            let m = self.materials[p.material];
            let mapped = [m.texture, m.relief, m.properties, m.glow]
                .iter()
                .any(|&n| n < self.images.len());
            for i in (p.start..p.end).step_by(3) {
                let mut texels = 0.;
                let mut tangent = [0.; 4];
                if mapped {
                    // World-space texel density sets a mip level for distant surfaces.
                    let [a, b, c] = [self.vertices[i], self.vertices[i + 1], self.vertices[i + 2]];
                    let area = cross(sub(b.p, a.p), sub(c.p, a.p));
                    let uv = (b.uv[0] - a.uv[0]) * (c.uv[1] - a.uv[1])
                        - (c.uv[0] - a.uv[0]) * (b.uv[1] - a.uv[1]);
                    texels = (uv.abs() / dot(area, area).sqrt().max(1e-9)).sqrt();
                    if m.relief < self.images.len() && uv.abs() > 1e-12 {
                        let s = scaled(sub(b.p, a.p), c.uv[1] - a.uv[1]);
                        let t = scaled(sub(c.p, a.p), b.uv[1] - a.uv[1]);
                        let [x, y, z] = normalized(scaled(sub(s, t), uv.signum()));
                        tangent = [x, y, z, (dot(area, a.normal) * uv).signum()];
                    }
                }
                self.faces[i / 3] = Face {
                    material: p.material,
                    texels,
                    tangent,
                };
            }
        }
        self.previous.clear();
    }
    fn render(&mut self, w: usize, h: usize) {
        self.screen.reset(w, h);
        let moved = self.visible != self.previous;
        if moved {
            self.previous.clone_from(&self.visible);
            self.shadow.begin(self.center, self.sun, self.span);
        }
        for &idx in &self.visible {
            let Some(part) = self.parts.get(idx as usize) else {
                continue;
            };
            let vertices = &self.vertices[part.start..part.end];
            if moved && !part.glass {
                self.shadow.cast(vertices)
            }
            self.screen
                .draw(self.camera, vertices, part.start, part.glass)
        }
        self.shade()
    }
}

thread_local! {static SCENE:RefCell<Scene>=RefCell::new(Scene::default());}
#[unsafe(no_mangle)]
pub extern "C" fn vertices(len: usize) -> *mut Vertex {
    SCENE.with_borrow_mut(|s| {
        if len > 12_000_000 || !len.is_multiple_of(3) {
            return std::ptr::null_mut();
        }
        s.vertices.resize(len, Vertex::default());
        s.vertices.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn part(
    start: usize,
    count: usize,
    texture: usize,
    gloss: f32,
    glass: bool,
    relief: usize,
    emit_r: f32,
    emit_g: f32,
    emit_b: f32,
    metal: f32,
    properties: usize,
    glow: usize,
) {
    SCENE.with_borrow_mut(|s| {
        if !start.is_multiple_of(3)
            || !count.is_multiple_of(3)
            || start.saturating_add(count) > s.vertices.len()
        {
            return;
        }
        let material = s.materials.len();
        s.materials.push(Material {
            texture,
            gloss,
            relief,
            emission: [emit_r, emit_g, emit_b],
            metal,
            properties,
            glow,
        });
        s.parts.push(Part {
            start,
            end: start + count,
            material,
            glass,
        });
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn image(w: usize, h: usize, levels: bool) -> *mut u8 {
    SCENE.with_borrow_mut(|s| {
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return std::ptr::null_mut();
        }
        let mut img = Image::new(w, h, levels);
        let bytes = img.pixels_mut();
        s.images.push(img);
        bytes
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn prepare(x: f32, y: f32, z: f32, sky: usize, r: f32, g: f32, b: f32) {
    SCENE.with_borrow_mut(|s| {
        s.sun = [x, y, z];
        s.sky = sky;
        s.tint = [r, g, b].map(|v| v.powf(1. / 2.2));
        let mut linear = vec![false; s.images.len()];
        for mat in &s.materials {
            for n in [mat.relief, mat.properties] {
                if let Some(flag) = linear.get_mut(n) {
                    *flag = true;
                }
            }
        }
        for (img, normal) in s.images.iter_mut().zip(linear) {
            img.filter(normal)
        }
        s.prepare();
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn floor_view(
    x: f32,
    y: f32,
    z: f32,
    span: f32,
    level: f32,
    contact: usize,
    x0: f32,
    z0: f32,
    w: f32,
    h: f32,
) {
    SCENE.with_borrow_mut(|s| {
        s.center = [x, y, z];
        s.span = span;
        s.level = level;
        s.contact = contact;
        s.rect = [x0, z0, w, h];
        s.lights.clear();
        s.previous.clear()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn lamps(count: usize) -> *mut f32 {
    SCENE.with_borrow_mut(|s| {
        if count > 2_097_152 {
            return std::ptr::null_mut();
        }
        s.lights.resize(count, [0.; 8]);
        s.lights.as_mut_ptr().cast()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn visible(len: usize) -> *mut u32 {
    SCENE.with_borrow_mut(|s| {
        if len > s.parts.len() {
            return std::ptr::null_mut();
        }
        s.visible.resize(len, 0);
        s.visible.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn camera(
    x: f32,
    y: f32,
    z: f32,
    rx: f32,
    ry: f32,
    rz: f32,
    ux: f32,
    uy: f32,
    uz: f32,
    fx: f32,
    fy: f32,
    fz: f32,
    angle: f32,
    inside: bool,
    moving: bool,
) {
    SCENE.with_borrow_mut(|s| {
        s.camera = Camera {
            eye: [x, y, z],
            right: [rx, ry, rz],
            up: [ux, uy, uz],
            forward: [fx, fy, fz],
            angle,
            inside,
            moving,
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn draw(w: usize, h: usize) -> *const u8 {
    SCENE.with_borrow_mut(|s| {
        if w == 0 || h == 0 || w.saturating_mul(h) > 2_100_000 {
            return std::ptr::null();
        }
        s.render(w, h);
        s.screen.color.as_ptr().cast()
    })
}
#[cfg(test)]
#[path = "raster/checks.rs"]
mod checks;
