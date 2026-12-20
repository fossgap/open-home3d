//! 3D Studio R3 chunks. Mesh coordinates are world metres in Z-up axes.
//! Splitting vertices at seams and hard edges lets a single smoothing bit
//! join adjacent faces everywhere else.
use super::*;

struct File(Vec<u8>);
impl File {
    fn word(&mut self, value: u16) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn float(&mut self, value: f32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn text(&mut self, name: &str) {
        self.0.extend_from_slice(name.as_bytes());
        self.0.push(0)
    }
    fn chunk(&mut self, tag: u16, write: impl FnOnce(&mut Self)) {
        let start = self.0.len();
        self.word(tag);
        self.0.extend_from_slice(&[0; 4]);
        write(self);
        // The entire output length is checked before returning any bytes.
        let len = (self.0.len() - start) as u32;
        self.0[start + 2..start + 6].copy_from_slice(&len.to_le_bytes());
    }
    fn percent(&mut self, value: f32) {
        self.chunk(0x0030, |f| {
            f.word((value.clamp(0., 1.) * 100.).round() as u16)
        });
    }
    fn colour(&mut self, tag: u16, paint: Paint) {
        self.chunk(tag, |f| f.chunk(0x0011, |f| f.0.extend_from_slice(&paint)));
    }
    fn material(&mut self, id: usize, m: Material) {
        self.chunk(0xafff, |f| {
            f.chunk(0xa000, |f| f.text(&format!("finish{id}")));
            f.colour(0xa020, m.paint);
            let shine = if m.glass {
                90
            } else {
                (10. + 174. * m.optics.metallic()) as u8
            };
            f.colour(0xa030, [shine; 3]);
            f.chunk(0xa040, |f| {
                f.percent(((0.86 - m.optics.roughness()).max(0.) / 0.74).powi(2))
            });
            f.chunk(0xa041, |f| f.percent(shine as f32 / 255.));
            if m.glass {
                f.chunk(0xa050, |f| f.percent(0.72));
                f.chunk(0xa081, |_| {}); // two sided
            }
            let intensity = m.light.into_iter().map(f32::from_bits).fold(0., f32::max);
            if intensity > 0. {
                f.chunk(0xa084, |f| f.percent(intensity));
            }
            f.chunk(0xa100, |f| f.word(3)); // Phong
            if let Some(i) = m.image {
                f.chunk(0xa200, |f| {
                    f.percent(1.);
                    f.chunk(0xa300, |f| f.text(&filename(i)));
                });
            }
        });
    }
    fn mesh(&mut self, id: usize, m: &Mesh) {
        self.chunk(0x4000, |f| {
            f.text(&format!("M{id:08}"));
            f.chunk(0x4100, |f| {
                f.chunk(0x4110, |f| {
                    f.word(m.vertices.len() as u16);
                    for v in &m.vertices {
                        f.float(v.position.x);
                        f.float(-v.position.z);
                        f.float(v.position.y);
                    }
                });
                f.chunk(0x4140, |f| {
                    f.word(m.vertices.len() as u16);
                    for v in &m.vertices {
                        f.float(v.uv.x);
                        f.float(1. - v.uv.y);
                    }
                });
                f.chunk(0x4120, |f| {
                    f.word(m.count as u16);
                    for &[a, b, c] in m.groups.values().flatten() {
                        f.word(a);
                        f.word(b);
                        f.word(c);
                        f.word(7);
                    }
                    let mut first = 0;
                    for (id, group) in &m.groups {
                        f.chunk(0x4130, |f| {
                            f.text(&format!("finish{id}"));
                            f.word(group.len() as u16);
                            for i in first..first + group.len() {
                                f.word(i as u16);
                            }
                        });
                        first += group.len();
                    }
                    f.chunk(0x4150, |f| {
                        for _ in 0..m.count {
                            f.0.extend_from_slice(&1u32.to_le_bytes())
                        }
                    });
                });
                f.chunk(0x4160, |f| {
                    for i in 0..12 {
                        f.float(if matches!(i, 0 | 4 | 8) { 1. } else { 0. });
                    }
                });
            });
        });
    }
}
pub(super) fn encode(model: &Model) -> Result<Vec<u8>> {
    let mut file = File(Vec::new());
    file.chunk(0x4d4d, |f| {
        f.chunk(0x0002, |f| f.0.extend_from_slice(&3u32.to_le_bytes()));
        f.chunk(0x3d3d, |f| {
            f.chunk(0x3d3e, |f| f.0.extend_from_slice(&3u32.to_le_bytes()));
            f.chunk(0x0100, |f| f.float(1.));
            for (i, &m) in model.materials.iter().enumerate() {
                f.material(i, m);
            }
            for (i, m) in model.meshes.iter().enumerate() {
                f.mesh(i, m);
            }
            if !model.credits.is_empty() {
                f.chunk(0x8000, |f| {
                    f.chunk(0x8001, |f| {
                        f.chunk(0x8002, |f| f.text("Open Home 3D"));
                        for line in &model.credits {
                            f.chunk(0x8003, |f| f.text(&line.replace('\0', " ")));
                        }
                    })
                });
            }
        });
    });
    if file.0.len() > u32::MAX as usize {
        return Err("3DS file too large. Export one floor at a time.".into());
    }
    Ok(file.0)
}
