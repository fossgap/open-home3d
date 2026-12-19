//! Multiple importance sampling for diffuse skylight. A narrow or distant
//! window is easy to miss when sampling the entire hemisphere. Give it extra
//! samples, then divide out the combined density so adding a pane cannot
//! manufacture light. The actual scene still determines all visibility.
use super::*;

pub(super) const MAX_PANES: usize = 16;

#[derive(Clone, Copy)]
pub(super) struct Pane {
    pub center: Vec3,
    pub normal: Vec3,
    pub width: f32,
    pub height: f32,
}
impl Pane {
    fn tangent(normal: Vec3) -> Vec3 {
        vec3(-normal.z, 0., normal.x)
    }
    pub fn from_scene(scene: &Scene) -> Vec<Self> {
        let mut panes = vec![];
        for part in &scene.parts {
            let scene::Role::Glass(Some(axis)) = part.role else {
                continue;
            };
            let normal = vec3(axis.x, 0., axis.y).normalize_or_zero();
            if normal == Vec3::ZERO || part.vertices.is_empty() {
                continue;
            }
            let u = Self::tangent(normal);
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            // Bound the glazing in wall coordinates. The rectangle may
            // contain mullions, recesses or part of an arched surround.
            for v in &part.vertices {
                let p = v.position;
                let local = vec3(p.dot(u), p.y, p.dot(normal));
                lo = lo.min(local);
                hi = hi.max(local);
            }
            let size = hi - lo;
            let c = (lo + hi) * 0.5;
            if size.x > 0.02 && size.y > 0.02 {
                panes.push(Self {
                    center: u * c.x + Vec3::Y * c.y + normal * c.z,
                    normal,
                    width: size.x,
                    height: size.y,
                });
            }
        }
        let area = |p: &Self| p.width * p.height;
        panes.sort_by(|a, b| area(b).total_cmp(&area(a)));
        panes.truncate(MAX_PANES);
        panes
    }
    fn aim(self, point: Vec3, u: f32, v: f32) -> Vec3 {
        (self.center - point
            + Self::tangent(self.normal) * ((u - 0.5) * self.width)
            + Vec3::Y * ((v - 0.5) * self.height))
            .normalize_or_zero()
    }
    fn density(self, point: Vec3, ray: Vec3) -> f32 {
        let dot = ray.dot(self.normal);
        if dot.abs() < 1e-6 {
            return 0.;
        }
        let delta = point - self.center;
        let t = -delta.dot(self.normal) / dot;
        if t < EPS {
            return 0.;
        }
        let p = delta + ray * t;
        if p.dot(Self::tangent(self.normal)).abs() > 0.5 * self.width
            || p.y.abs() > 0.5 * self.height
        {
            return 0.;
        }
        // The Jacobian of area sampling in solid angle measure.
        t * t / (self.width * self.height * dot.abs())
    }
}
/// Balance heuristic for N cosine samples and N*ratio area samples. This
/// weight multiplies the incident radiance under *both* proposals. Surface
/// hits come solely from the cosine term and never receive this weight.
fn balance(panes: &[Pane], point: Vec3, ray: Vec3, cos: f32, ratio: f32) -> f32 {
    if cos <= 0. {
        return 0.;
    }
    if panes.is_empty() {
        return 1.;
    }
    let q = panes.iter().map(|p| p.density(point, ray)).sum::<f32>() / panes.len() as f32;
    cos / (cos + std::f32::consts::PI * ratio * q)
}

impl World<'_> {
    pub(super) fn skylight(&self, ray: Vec3) -> Vec3 {
        let incoming = self.environment_sample(&self.environment.radiance, ray);
        scene::sky_tint(self.sun)
            * vec3(0.88, 0.95, 1.)
            * (3.4 + ray.y * 1.65)
            * incoming
            * (self.sky_gain * (255. / 128.))
    }
    pub(super) fn sky_sample(&self, point: Vec3, n: Vec3, ray: Vec3, ratio: f32) -> Vec3 {
        self.skylight(ray) * balance(&self.panes, point, ray, n.dot(ray), ratio)
    }
}
impl View<'_> {
    pub(super) fn window_sample(&self, point: Vec3, n: Vec3, ratio: f32, rng: &mut Rng) -> Vec3 {
        let panes = &self.world.panes;
        if panes.is_empty() {
            return Vec3::ZERO;
        }
        let idx = (rng.next() * panes.len() as f32) as usize;
        let ray = panes[idx].aim(point, rng.next(), rng.next());
        if n.dot(ray) <= 0. || self.cast(point, ray, 5000., Ray::Sun).is_some() {
            return Vec3::ZERO;
        }
        self.world.sky_sample(point, n, ray, ratio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn overlapping_rectangles_do_not_increase_uniform_sky_energy() {
        let front = Pane {
            center: Vec3::Z,
            normal: -Vec3::Z,
            width: 2.,
            height: 2.,
        };
        let rear = Pane {
            center: Vec3::Z * 2.,
            width: 3.,
            height: 4.,
            ..front
        };
        let origin = Vec3::ZERO;
        assert_eq!(front.density(origin, Vec3::Z), 0.25);
        assert_eq!(front.density(origin, -Vec3::Z), 0.);
        assert_eq!(front.density(origin, Vec3::X), 0.);
        let panes = [front, rear];
        let count = 30000;
        let mut total = 0f64;
        let mut rng = Rng(781);
        for i in 0..count {
            let r2 = (i as f32 + 0.5) / count as f32;
            let (s, c) = (i as f32 * TAU * 0.618034).sin_cos();
            let ray = vec3(c * r2.sqrt(), s * r2.sqrt(), (1. - r2).sqrt());
            total += balance(&panes, origin, ray, ray.z, 1. / 3.) as f64;
            if i % 3 == 0 {
                let ray = panes[i % 2].aim(origin, rng.next(), rng.next());
                total += balance(&panes, origin, ray, ray.z, 1. / 3.) as f64;
            }
        }
        let energy = total / count as f64;
        assert!((energy - 1.).abs() < 0.004, "Energy {energy}");
    }

    #[test]
    fn a_solid_wall_blocks_all_added_daylight_samples() {
        let mut p = Project::blank();
        p.room_rect(0, crate::Point::ZERO, crate::pt(3300., 3000.))
            .unwrap();
        let scene = Scene::build(&p, 0);
        let mut world = World::new(&p, &scene).unwrap();
        let mut rng = Rng(935);
        let point = vec3(1.65, 1.3, 1.5);
        world.panes = vec![Pane {
            center: vec3(1.65, 1.3, 3.8),
            normal: Vec3::Z,
            width: 1.,
            height: 1.,
        }];
        let v = View {
            world: &world,
            visible: vec![true; scene.parts.len()],
            studio: false,
            quality: true,
        };
        for _ in 0..48 {
            assert_eq!(
                v.window_sample(point, Vec3::Z, 1. / 3., &mut rng),
                Vec3::ZERO
            );
        }
    }
}
