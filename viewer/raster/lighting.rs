use super::*;

pub(super) struct Transfer {
    linear: [f32; 256],
    output: [u8; 4096],
}
impl Default for Transfer {
    fn default() -> Self {
        Self {
            linear: std::array::from_fn(|i| {
                let v = i as f32 / 255.;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            }),
            output: std::array::from_fn(|i| {
                let v = i as f32 / 2048.;
                (255. * (v / (1. + (v - 0.78).max(0.) * 0.65)).powf(1. / 2.2) + 0.5) as u8
            }),
        }
    }
}
#[inline]
fn pack([r, g, b]: [u8; 3]) -> u32 {
    u32::from_le_bytes([r, g, b, 255])
}
impl Scene {
    pub fn shade(&mut self) {
        let s = &self.screen;
        let (w, h) = (s.w, s.h);
        let camera = self.camera;
        let axes = 2. * camera.angle / h as f32;
        let transfer = &self.transfer;
        let day = (self.sun[1] * 6. + 0.08).clamp(0., 1.);
        let fill = add([0.11, 0.135, 0.21], scaled([0.64, 0.655, 0.64], day));
        let bg = pack(
            [0.09 + 0.79 * day, 0.13 + 0.78 * day, 0.23 + 0.71 * day].map(|c| (255. * c) as u8),
        );
        let sky = self.images.get(self.sky).filter(|_| camera.inside);
        let mask = self.images.get(self.contact);
        let [ox, oz, wc, hc] = self.rect;
        for row in 0..h {
            let down = (h as f32 * 0.5 - row as f32 - 0.5) * axes;
            let base = add(camera.forward, scaled(camera.up, down));
            // While moving, adjacent pixels on the same triangle can reuse
            // irradiance. Texture, coverage and glass stay per pixel.
            let mut cached_light = ([0.; 3], 0., [0.; 3]);
            let mut cached_face = u32::MAX;
            let mut next_light = 0;
            for col in 0..w {
                let idx = row * w + col;
                let hit = self.screen.hit[idx];
                let across = (col as f32 + 0.5 - w as f32 * 0.5) * axes;
                let ray = add(base, scaled(camera.right, across));
                let mut color = if hit.z > 0. {
                    let p = add(camera.eye, scaled(ray, hit.z.recip()));
                    let i = hit.first as usize;
                    let face = self.faces[i / 3];
                    let mat = self.materials[face.material];
                    let a = &self.vertices[i];
                    let b = &self.vertices[i + 1];
                    let c = &self.vertices[i + 2];
                    let interpolate =
                        |x: f32, y: f32, z: f32| x + (y - x) * hit.u + (z - x) * hit.v;
                    let uv = [0, 1].map(|j| interpolate(a.uv[j], b.uv[j], c.uv[j]));
                    let density = face.texels * axes / hit.z;
                    let linear = |s: f32| transfer.linear[(s * 255. + 0.5) as u8 as usize];
                    let [occlusion, roughness, metal] = self
                        .images
                        .get(mat.properties)
                        .map_or([1.; 3], |i| i.material(uv, density));
                    let gloss = 1. - (1. - mat.gloss) * roughness;
                    let metal = mat.metal * metal;
                    let (light, spec, reflection) = if camera.moving
                        && cached_face == hit.first
                        && col < next_light
                    {
                        cached_light
                    } else {
                        let mut normal = normalized(
                            [0, 1, 2].map(|j| interpolate(a.normal[j], b.normal[j], c.normal[j])),
                        );
                        let reverse = dot(normal, ray) > 0.;
                        if reverse {
                            normal = scaled(normal, -1.)
                        }
                        let direct = if day > 0. {
                            self.shadow.visibility(add(p, scaled(normal, 0.006))) * day
                        } else {
                            0.
                        };
                        if !camera.moving
                            && face.tangent[3] != 0.
                            && let Some(map) = self.images.get(mat.relief)
                        {
                            let [x, y, z, w] = face.tangent;
                            let axis = [x, y, z];
                            let right = normalized(sub(axis, scaled(normal, dot(axis, normal))));
                            let up = scaled(cross(normal, right), if reverse { -w } else { w });
                            let [t, b, n] = map.material(uv, density).map(|v| 2. * v - 1.);
                            let bent = normalized(add(
                                add(scaled(right, t), scaled(up, b)),
                                scaled(normal, n),
                            ));
                            if dot(bent, ray) < -0.001 {
                                normal = bent
                            }
                        }
                        let nd = dot(normal, self.sun).max(0.);
                        let mut light = add(
                            scaled(fill, (0.82 + 0.18 * normal[1]) * occlusion),
                            scaled([1., 0.89, 0.72], nd * direct),
                        );
                        let mut cursor = 0;
                        while let Some(&[x, y, z, tag, r, g, b, _]) = self.lights.get(cursor) {
                            cursor += 1;
                            if tag < 0. {
                                if p[0] < x
                                    || p[1] < y
                                    || p[2] < z
                                    || p[0] > r
                                    || p[1] > g
                                    || p[2] > b
                                {
                                    cursor = cursor.max((-tag) as usize);
                                }
                                continue;
                            }
                            let delta = sub([x, y, z], p);
                            let d2 = dot(delta, delta);
                            if d2 >= 25. {
                                continue;
                            }
                            let fade = 1. - (d2 * 0.04).powi(2);
                            let gain = fade * fade * (1. - day * 0.55) / (0.4 + d2)
                                * (0.25 + dot(normal, delta).max(0.) / d2.max(1e-10).sqrt());
                            light = add(light, scaled([r, g, b], gain));
                        }
                        let height = (p[1] - self.level).abs();
                        if height < 0.12
                            && let Some(map) = mask
                        {
                            let contact = map.opacity((p[0] - ox) / wc, (p[2] - oz) / hc);
                            let t = ((height - 0.021) / 0.099).clamp(0., 1.);
                            light = scaled(
                                light,
                                1. - contact
                                    * (1. - t * t * (3. - 2. * t))
                                    * (0.89 - 0.38 * direct * nd),
                            );
                        }
                        let spec = if !camera.moving && gloss > 0. && direct > 0. {
                            let halfway = normalized(sub(self.sun, normalized(ray)));
                            dot(normal, halfway).max(0.).powi(48) * direct * gloss * gloss * 0.65
                        } else {
                            0.
                        };
                        cached_face = hit.first;
                        next_light = col + 4;
                        let env = if metal > 0.01
                            && let Some(map) = self.images.get(self.sky)
                        {
                            let r = normalized(sub(ray, scaled(normal, 2. * dot(ray, normal))));
                            let u = r[0].atan2(-r[2]) / std::f32::consts::TAU + 0.5;
                            let v = r[1].clamp(-1., 1.).acos() / std::f32::consts::PI;
                            let radiance = map.environment(u, v, 1. - gloss);
                            [0, 1, 2].map(|j| {
                                linear(self.tint[j] * radiance[j]) * metal * gloss * gloss * 0.42
                            })
                        } else {
                            [0.; 3]
                        };
                        cached_light = (light, spec, env);
                        cached_light
                    };
                    let tex = if let Some(texture) = self.images.get(mat.texture) {
                        texture.material(uv, density).map(linear)
                    } else {
                        [1.; 3]
                    };
                    let glow = self
                        .images
                        .get(mat.glow)
                        .map_or([1.; 3], |i| i.material(uv, density).map(linear));
                    pack([0, 1, 2].map(|j| {
                        let tint =
                            interpolate(a.color[j] as f32, b.color[j] as f32, c.color[j] as f32)
                                / 255.;
                        let base = tint * tex[j];
                        let c = base * (light[j] * (1. - metal * 0.2) + reflection[j])
                            + spec * (1. + (base - 1.) * metal)
                            + mat.emission[j] * glow[j];
                        transfer.output[((c * 2048.) as usize).min(4095)]
                    }))
                } else if let Some(sky) = sky {
                    let p = normalized(ray);
                    let u = p[0].atan2(-p[2]) / std::f32::consts::TAU + 0.5;
                    let v = p[1].clamp(-1., 1.).acos() / std::f32::consts::PI;
                    let rgb = sky.sky(u, v);
                    pack([0, 1, 2].map(|k| (rgb[k] * self.tint[k] * 255.) as u8))
                } else {
                    bg
                };
                // Composite a single layer for paired front and back faces of a pane.
                let pane = self.screen.glass[idx];
                if pane > 0 {
                    let tint = self.vertices[pane as usize - 1].color;
                    let under = color.to_le_bytes();
                    color = pack([0, 1, 2].map(|k| {
                        (under[k] as f32 * 0.76
                            + transfer.output[tint[k] as usize * 8] as f32 * 0.24)
                            as u8
                    }));
                }
                self.screen.color[idx] = color;
            }
        }
    }
}
