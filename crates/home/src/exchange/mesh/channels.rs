//! Register the five glTF texture inputs to the colour UVs used by the
//! editor. Bake only during import. Reopening the archive recomputes UVs
//! from the original primitives and the recorded cell size.
use super::*;
use gltf::texture::WrappingMode as Wrap;
use image::Rgba;
use std::ops::Range;

const COLOUR: usize = 0;
const NORMAL: usize = 1;
const FINISH: usize = 2;
const GLOW: usize = 3;
const OCCLUSION: usize = 4;
const MAPS: usize = 5;

pub(crate) struct Layers {
    pub tile: u16,
    pub normal: Option<RgbaImage>,
    pub orm: Option<RgbaImage>,
    pub emissive: Option<RgbaImage>,
}

#[derive(Clone, Copy, PartialEq)]
struct Source {
    index: usize,
    uv: u32,
    wrap: [Wrap; 2],
    nearest: bool,
}
impl Source {
    fn new(t: gltf::Texture<'_>, uv: u32) -> Self {
        let sampler = t.sampler();
        Self {
            index: t.source().index(),
            uv,
            wrap: [sampler.wrap_s(), sampler.wrap_t()],
            nearest: sampler.mag_filter() == Some(gltf::texture::MagFilter::Nearest),
        }
    }
    fn sample(&self, img: &RgbaImage, uv: Vec2, layer: usize) -> Rgba<u8> {
        let at = |v: f32, mode: Wrap, n: u32| {
            let t = match mode {
                Wrap::Repeat => v.rem_euclid(1.),
                Wrap::MirroredRepeat => 1. - (v.rem_euclid(2.) - 1.).abs(),
                Wrap::ClampToEdge => v.clamp(0., 1.),
            };
            let pos = t * n as f32 - 0.5;
            let wrap = |index: i32| {
                if mode == Wrap::Repeat {
                    index.rem_euclid(n as i32) as u32
                } else {
                    index.clamp(0, n as i32 - 1) as u32
                }
            };
            if self.nearest {
                let coord = wrap((pos + 0.5).floor() as i32);
                return (coord, coord, 0.);
            }
            let a = pos.floor() as i32;
            (wrap(a), wrap(a + 1), pos - a as f32)
        };
        let (x, x1, u) = at(uv.x, self.wrap[0], img.width());
        let (y, y1, v) = at(uv.y, self.wrap[1], img.height());
        let a = img[(x, y)];
        if (u == 0. || x == x1) && (v == 0. || y == y1) {
            return a;
        }
        let (b, c, d) = (img[(x1, y)], img[(x, y1)], img[(x1, y1)]);
        if a == b && a == c && a == d {
            return a;
        }
        // Colour and light mix in linear space. Keep the ORM channels,
        // tangent-space normals and alpha in their original linear units.
        static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
        let lut =
            LINEAR.get_or_init(|| std::array::from_fn(|i| crate::scene::linear([i as u8; 3])[0]));
        Rgba(std::array::from_fn(|k| {
            let colour = k < 3 && matches!(layer, COLOUR | GLOW);
            let f = |v: Rgba<u8>| {
                if colour {
                    lut[v[k] as usize]
                } else {
                    v[k] as f32
                }
            };
            let value = (f(a) * (1. - u) + f(b) * u) * (1. - v) + (f(c) * (1. - u) + f(d) * u) * v;
            if colour {
                srgb(value)
            } else {
                value.round() as u8
            }
        }))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Maps {
    layers: [Option<Source>; MAPS],
    scale: f32,
    strength: f32,
}
impl Maps {
    pub fn from(m: gltf::Material<'_>) -> Self {
        let p = m.pbr_metallic_roughness();
        let texture = |t: gltf::texture::Info<'_>| Source::new(t.texture(), t.tex_coord());
        let normal = m.normal_texture();
        let occlusion = m.occlusion_texture();
        Self {
            scale: normal
                .as_ref()
                .map_or(1., |t| t.scale().clamp(-1000., 1000.)),
            strength: occlusion
                .as_ref()
                .map_or(1., |t| t.strength().clamp(0., 1.)),
            layers: [
                p.base_color_texture().map(texture),
                normal.map(|t| Source::new(t.texture(), t.tex_coord())),
                p.metallic_roughness_texture().map(texture),
                m.emissive_texture()
                    .filter(|_| {
                        m.emissive_strength().unwrap_or(1.) > 0.
                            && m.emissive_factor().iter().any(|&v| v > 0.)
                    })
                    .map(texture),
                occlusion.map(|t| Source::new(t.texture(), t.tex_coord())),
            ],
        }
    }
    pub fn primary(&self) -> u32 {
        self.layers.iter().flatten().next().map_or(0, |t| t.uv)
    }
    pub fn sets(&self) -> impl Iterator<Item = u32> + '_ {
        self.layers.iter().flatten().map(|t| t.uv)
    }
    fn apply(&self, layer: usize, mut pixel: Rgba<u8>, target: &mut Rgba<u8>) {
        match layer {
            FINISH => {
                target[1] = pixel[1];
                target[2] = pixel[2];
            }
            OCCLUSION => {
                target[0] = (255. - self.strength * (255. - pixel[0] as f32)).round() as u8
            }
            NORMAL if self.scale != 1. => {
                let mut n = Vec3::new(pixel[0] as f32, pixel[1] as f32, pixel[2] as f32)
                    * (2. / 255.)
                    - Vec3::ONE;
                n.x *= self.scale;
                n.y *= self.scale;
                let unit = n.try_normalize().unwrap_or(Vec3::Z);
                for k in 0..3 {
                    pixel[k] = ((unit[k] + 1.) * 127.5).round() as u8;
                }
                *target = pixel;
            }
            _ => *target = pixel,
        }
    }
}

struct Secondary {
    range: Range<usize>,
    slot: usize,
    set: u32,
    coords: Vec<Vec2>,
}
#[derive(Default)]
pub(super) struct Table {
    slots: Vec<Maps>,
    secondary: Vec<Secondary>,
    images: BTreeMap<usize, RgbaImage>,
    image_bytes: usize,
}
#[derive(Clone, Copy, Debug, Default)]
struct Bounds {
    origin: Vec2,
    span: Vec2,
    cell: Vec2,
}

impl Table {
    pub(super) fn diffuse(images: BTreeMap<usize, RgbaImage>) -> Self {
        let slots = images
            .keys()
            .map(|&index| {
                let mut layers = [None; MAPS];
                layers[COLOUR] = Some(Source {
                    index,
                    uv: 0,
                    wrap: [Wrap::Repeat; 2],
                    nearest: false,
                });
                Maps {
                    layers,
                    scale: 1.,
                    strength: 1.,
                }
            })
            .collect();
        Self {
            images,
            slots,
            ..Default::default()
        }
    }

    pub fn register(
        &mut self,
        maps: Maps,
        images: &[gltf::Image<'_>],
        buffers: &[Vec<u8>],
        bake: bool,
    ) -> Result<Option<usize>> {
        if maps.layers.iter().all(Option::is_none) {
            return Ok(None);
        }
        if let Some(slot) = self.slots.iter().position(|m| *m == maps) {
            return Ok(Some(slot));
        }
        if self.slots.len() >= 64 {
            return Err("Use at most 64 distinct material map sets.".into());
        }
        if bake {
            for source in maps.layers.into_iter().flatten() {
                let key = source.index;
                if self.images.contains_key(&key) {
                    continue;
                }
                if self.images.len() >= 64 {
                    return Err("Use up to 64 texture maps.".into());
                }
                let rgba =
                    embedded_image(images.get(key).ok_or("Missing glTF map")?.source(), buffers)?;
                self.image_bytes += rgba.len();
                if self.image_bytes > 64 * 1024 * 1024 {
                    return Err("Embedded textures exceed the 64 MiB image budget".into());
                }
                self.images.insert(key, rgba);
            }
        }
        let slot = self.slots.len();
        self.slots.push(maps);
        Ok(Some(slot))
    }

    pub fn auxiliary(
        &mut self,
        slot: usize,
        range: Range<usize>,
        set: u32,
        coords: Vec<Vec2>,
    ) -> Result<()> {
        if coords.len() != range.len()
            || coords
                .iter()
                .any(|c| !c.is_finite() || c.abs().max_element() > 1e6)
        {
            return Err("Invalid glTF secondary UVs".into());
        }
        self.secondary.push(Secondary {
            slot,
            range,
            set,
            coords,
        });
        Ok(())
    }

    pub fn pack(
        self,
        mut vertices: Vec<ModelVertex>,
        spans: Vec<(Range<usize>, Option<usize>)>,
        recorded: Option<u16>,
    ) -> Result<Imported> {
        if self.slots.is_empty() {
            return Ok(Imported {
                vertices,
                texture: None,
                layers: None,
            });
        }
        let grid = ((self.slots.len() + 1) as f32).sqrt().ceil() as u32;
        // A single, repeating set needs neither a gutter nor a rescale.
        // Each layer can retain its original size, including a non-square map.
        let direct = self.slots.len() == 1
            && spans.iter().all(|(_, key)| key.is_some())
            && self.secondary.is_empty()
            && self.slots[0]
                .layers
                .iter()
                .flatten()
                .all(|m| m.wrap == [Wrap::Repeat; 2]);
        let mut layout = vec![
            Bounds {
                origin: Vec2::splat(f32::INFINITY),
                span: Vec2::splat(f32::NEG_INFINITY),
                ..Default::default()
            };
            self.slots.len()
        ];
        let mut resolution = 16;
        for (span, id) in &spans {
            let Some(i) = *id else { continue };
            let b = &mut layout[i];
            for v in &vertices[span.clone()] {
                let uv = v.uv.ok_or("Missing UVs for a textured glTF material")?;
                if !uv.is_finite() || uv.abs().max_element() > 1e6 {
                    return Err("Invalid texture coordinates".into());
                }
                b.origin = b.origin.min(uv.floor());
                b.span = b.span.max(uv.ceil());
            }
        }
        for b in &mut layout {
            if !b.origin.is_finite() {
                b.origin = Vec2::ZERO
            }
            b.span = (b.span - b.origin).max(Vec2::ONE);
        }
        for (i, slot) in self.slots.iter().enumerate() {
            for channel in slot.layers.iter().flatten() {
                if let Some(image) = self.images.get(&channel.index) {
                    let size =
                        Vec2::new(image.width() as f32, image.height() as f32) * layout[i].span;
                    resolution = resolution.max(size.max_element().min(2048.) as u32 + 2);
                }
            }
        }
        let tile = recorded.map(u32::from).unwrap_or_else(|| {
            if direct {
                1
            } else {
                resolution.min(2048 / grid)
            }
        });
        if tile != 1 && !(8..=2048 / grid).contains(&tile) {
            return Err("Invalid registered texture layout".into());
        }
        if tile > 1 {
            for (i, b) in layout.iter_mut().enumerate() {
                let k = i as u32 + 1;
                b.cell = Vec2::new((k % grid * tile) as f32, (k / grid * tile) as f32);
            }
            for (span, id) in spans {
                for v in &mut vertices[span] {
                    v.uv = Some(if let Some(k) = id {
                        let b = layout[k];
                        let uv = (v.uv.unwrap() - b.origin) / b.span;
                        (b.cell + Vec2::splat(1.) + uv * (tile - 2) as f32) / (grid * tile) as f32
                    } else {
                        Vec2::splat(0.5 / grid as f32)
                    });
                }
            }
        }
        if recorded.is_some() {
            return Ok(Imported {
                vertices,
                texture: None,
                layers: None,
            });
        }
        let mut made: [Option<RgbaImage>; 4] = Default::default();
        for layer in 0..MAPS {
            let target = if layer == OCCLUSION { FINISH } else { layer };
            for (i, slot) in self.slots.iter().enumerate() {
                let Some(src) = slot.layers[layer] else {
                    continue;
                };
                let image = &self.images[&src.index];
                let (w, h) = if tile > 1 {
                    (tile * grid, tile * grid)
                } else if target == FINISH {
                    [FINISH, OCCLUSION]
                        .into_iter()
                        .filter_map(|k| slot.layers[k])
                        .map(|s| self.images[&s.index].dimensions())
                        .fold((1, 1), |(a, b), (x, y)| (a.max(x), b.max(y)))
                } else {
                    image.dimensions()
                };
                if tile == 1
                    && w == image.width()
                    && h == image.height()
                    && (layer == COLOUR || layer == GLOW || layer == NORMAL && slot.scale == 1.)
                {
                    made[target] = Some(image.clone());
                    continue;
                }
                let neutral = if layer == NORMAL {
                    [128, 128, 255, 255]
                } else {
                    [255; 4]
                };
                let atlas =
                    made[target].get_or_insert_with(|| RgbaImage::from_pixel(w, h, Rgba(neutral)));
                if src.uv != slot.primary() {
                    continue;
                }
                let b = layout[i];
                let (width, height) = if tile > 1 { (tile, tile) } else { (w, h) };
                for y in 0..height {
                    for x in 0..width {
                        let at = Vec2::new(x as f32, y as f32);
                        let uv = if tile > 1 {
                            let uv = (at - Vec2::splat(0.5)) / (tile - 2) as f32;
                            b.origin + uv * b.span
                        } else {
                            (at + Vec2::splat(0.5)) / Vec2::new(w as f32, h as f32)
                        };
                        let value = src.sample(image, uv, layer);
                        slot.apply(
                            layer,
                            value,
                            &mut atlas[(x + b.cell.x as u32, y + b.cell.y as u32)],
                        );
                    }
                }
            }
        }
        self.bake_secondary(&vertices, &mut made, tile, grid)?;
        let [texture, normal, orm, emissive] = made;
        Ok(Imported {
            vertices,
            texture,
            layers: Some(Layers {
                tile: tile as u16,
                normal,
                orm,
                emissive,
            }),
        })
    }
}

impl Table {
    /// A glTF light map may have a second UV set. Reproject only those
    /// layers, directly onto each triangle of the primary map. Count every
    /// tested texel so many overlapping triangles have bounded import cost.
    fn bake_secondary(
        &self,
        vertices: &[ModelVertex],
        layers: &mut [Option<RgbaImage>; 4],
        tile: u32,
        grid: u32,
    ) -> Result<()> {
        if self.secondary.is_empty() {
            return Ok(());
        }
        let side = tile * grid;
        let mut written = vec![0u8; (side * side) as usize];
        let mut budget = 64_000_000usize;
        for extra in &self.secondary {
            let maps = &self.slots[extra.slot];
            for (layer, source) in maps.layers.iter().enumerate() {
                let Some(src) = source.filter(|s| s.uv == extra.set) else {
                    continue;
                };
                let target = if layer == OCCLUSION { FINISH } else { layer };
                let atlas = layers[target].as_mut().ok_or("Missing material layer")?;
                let dims = Vec2::new(atlas.width() as f32, atlas.height() as f32);
                let image = &self.images[&src.index];
                for (face, uv) in vertices[extra.range.clone()]
                    .chunks_exact(3)
                    .zip(extra.coords.chunks_exact(3))
                {
                    let [a, b, c] = [0, 1, 2].map(|i| face[i].uv.unwrap() * dims);
                    let den = (b - a).perp_dot(c - a);
                    if den.abs() < 1e-10 {
                        continue;
                    }
                    let lo = a.min(b).min(c).floor().max(Vec2::ZERO);
                    let hi = a.max(b).max(c).ceil().min(dims);
                    for y in lo.y as u32..hi.y as u32 {
                        for x in lo.x as u32..hi.x as u32 {
                            budget = budget
                                .checked_sub(1)
                                .ok_or("Too many overlapping UVs on this model")?;
                            let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                            let u = at.perp_dot(c - a) / den;
                            let v = (b - a).perp_dot(at) / den;
                            if u >= -1e-6 && v >= -1e-6 && u + v <= 1.000001 {
                                let coord = uv[0] * (1. - u - v) + uv[1] * u + uv[2] * v;
                                maps.apply(
                                    layer,
                                    src.sample(image, coord, layer),
                                    &mut atlas[(x, y)],
                                );
                                written[(y * side + x) as usize] |= 1 << layer;
                            }
                        }
                    }
                }
            }
        }
        pad_islands(layers, &written, tile, side);
        Ok(())
    }
}

/// Cover the neighbouring texel of each secondary island so bilinear
/// filtering at UV seams does not blend light or normal data with white.
/// Leave other channels in a packed ORM map untouched.
fn pad_islands(layers: &mut [Option<RgbaImage>; 4], written: &[u8], tile: u32, side: u32) {
    let neighbours = [
        (-1, 0),
        (1, 0),
        (0, 1),
        (0, -1),
        (-1, -1),
        (1, -1),
        (-1, 1),
        (1, 1),
    ];
    for (offset, &mask) in written.iter().enumerate() {
        if mask == 0 {
            continue;
        }
        let (x, y) = (offset as u32 % side, offset as u32 / side);
        for (dx, dy) in neighbours {
            let (a, b) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
            if a / tile != x / tile || b / tile != y / tile {
                continue;
            }
            let mut bits = mask & !written[(b * side + a) as usize];
            while bits > 0 {
                let layer = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let target = if layer == OCCLUSION { FINISH } else { layer };
                let Some(image) = &mut layers[target] else {
                    continue;
                };
                let from = image[(x, y)];
                let to = &mut image[(a, b)];
                match layer {
                    OCCLUSION => to[0] = from[0],
                    FINISH => {
                        to[1] = from[1];
                        to[2] = from[2];
                    }
                    _ => *to = from,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_before_packing_respects_wrap_and_colour_space() {
        let mut image = RgbaImage::from_pixel(2, 1, Rgba([0, 0, 0, 255]));
        image[(1, 0)] = Rgba([255; 4]);
        let mut src = Source {
            index: 0,
            uv: 0,
            wrap: [Wrap::Repeat; 2],
            nearest: false,
        };
        for x in [-1., 0., 0.5, 1., 2.] {
            assert_eq!(src.sample(&image, Vec2::new(x, 0.), COLOUR)[0], 188);
            assert_eq!(src.sample(&image, Vec2::new(x, 0.), GLOW)[0], 188);
            assert_eq!(src.sample(&image, Vec2::new(x, 0.), FINISH)[0], 128);
        }
        src.wrap[0] = Wrap::ClampToEdge;
        assert_eq!(src.sample(&image, Vec2::new(-1., 0.), GLOW)[0], 0);
        src.wrap[0] = Wrap::MirroredRepeat;
        assert_eq!(src.sample(&image, Vec2::new(-1., 0.), GLOW)[0], 255);
        src.nearest = true;
        assert_eq!(src.sample(&image, Vec2::new(1.49, 0.), GLOW)[0], 255);
        assert_eq!(src.sample(&image, Vec2::new(1.51, 0.), GLOW)[0], 0);
    }
    #[test]
    fn reprojected_occlusion_padding_leaves_roughness_and_other_tiles_alone() {
        let mut img = RgbaImage::from_pixel(8, 8, Rgba([255, 5, 10, 255]));
        img[(3, 2)] = Rgba([25, 35, 45, 255]);
        let mut written = vec![0; 64];
        written[19] = 1 << OCCLUSION;
        let mut layers = [None, None, Some(img), None];
        pad_islands(&mut layers, &written, 4, 8);
        let img = layers[FINISH].as_ref().unwrap();
        assert_eq!(img[(2, 2)].0, [25, 5, 10, 255]);
        assert_eq!(img[(3, 2)].0, [25, 35, 45, 255]);
        assert_eq!(img[(4, 2)].0, [255, 5, 10, 255]);
    }
}
