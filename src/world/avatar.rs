//! The visitor is an articulated scale reference, 1.74 m at the default height.
//! Phase follows distance actually travelled, so walking into a wall stops it.
use super::*;

#[derive(Component, Clone, Copy)]
pub(super) enum Avatar {
    Torso,
    Waist,
    Hips,
    Neck,
    Head,
    Hair,
    Back,
    Collar,
    UpperArm(f32),
    Sleeve(f32),
    Hand(f32),
    Thigh(f32),
    Calf(f32),
    Shoe(f32),
    Footprint(f32),
    Ear(f32),
}
pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let paint = [
        [49, 106, 129],
        [43, 55, 78],
        [193, 139, 102],
        [62, 44, 37],
        [227, 217, 193],
        [66, 51, 43],
    ]
    .map(|[r, g, b]| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(r, g, b),
            perceptual_roughness: 0.83,
            ..default()
        })
    });
    let ball = meshes.add(Sphere::new(0.5));
    let elongated = meshes.add(Capsule3d::new(0.5, 1.));
    let mut add = |bone: Avatar, color: usize, limb: bool| {
        commands.spawn((
            bone,
            Mesh3d(if limb {
                elongated.clone()
            } else {
                ball.clone()
            }),
            MeshMaterial3d(paint[color].clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    };
    use Avatar::*;
    for (bone, color) in [
        (Torso, 0),
        (Waist, 0),
        (Hips, 1),
        (Neck, 2),
        (Head, 2),
        (Hair, 3),
        (Back, 3),
        (Collar, 4),
    ] {
        add(bone, color, false)
    }
    for side in [-1., 1.] {
        add(UpperArm(side), 0, true);
        add(Sleeve(side), 0, true);
        add(Hand(side), 2, false);
        add(Thigh(side), 1, true);
        add(Calf(side), 1, true);
        add(Shoe(side), 5, false);
        add(Ear(side), 2, false);
    }
}
impl Avatar {
    pub fn transform(self, e: &Editor) -> Transform {
        use Avatar::*;
        let lift = e.stride_weight;
        let phase = e.stride;
        let sway = phase.sin() * lift;
        let bob = (2. * phase).cos() * 0.017 * lift;
        let hip = Vec3::new(sway * 0.023, 0.904 + bob, 0.);
        let chest = hip + Vec3::new(-sway * 0.018, 0.361, -0.032 * lift);
        let head = chest + Vec3::new(0., 0.343, -0.022);
        let body = |p: Vec3, x: f32, y: f32, z: f32| {
            Transform::from_translation(p).with_scale(Vec3::new(x, y, z))
        };
        let limb = |a: Vec3, b: Vec3, d: f32| {
            let axis = b - a;
            Transform::from_translation(a.lerp(b, 0.5))
                .with_scale(Vec3::new(d, (axis.length() + d * 0.48) * 0.5, d))
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, axis.normalize()))
        };
        let local = match self {
            Hips => body(hip, 0.341, 0.26, 0.24),
            Waist => body(hip + Vec3::Y * 0.163, 0.357, 0.385, 0.24),
            Torso => body(chest, 0.413, 0.478, 0.241),
            Neck => body(head - Vec3::Y * 0.113, 0.118, 0.174, 0.124),
            Head => body(head, 0.182, 0.231, 0.21),
            Hair => body(head + Vec3::new(0., 0.062, 0.018), 0.199, 0.158, 0.218),
            Back => body(head + Vec3::new(0., 0.001, 0.062), 0.189, 0.163, 0.133),
            Collar => body(chest + Vec3::new(0., 0.182, 0.025), 0.239, 0.091, 0.224),
            Ear(s) => body(head + Vec3::new(s * 0.089, -0.008, 0.), 0.034, 0.061, 0.046),
            Thigh(s) | Calf(s) | Shoe(s) | Footprint(s) => {
                let ankle = Vec3::new(
                    0.093 * s,
                    0.1 + (phase.cos() * s).max(0.) * lift * 0.095,
                    -s * sway * 0.28,
                );
                let top = hip + Vec3::new(s * 0.088, 0., 0.);
                // Two-link inverse kinematics. Point the bending plane forwards.
                let axis = ankle - top;
                let perpendicular = axis.cross(Vec3::X).normalize_or_zero();
                let knee = top.lerp(ankle, 0.5)
                    - perpendicular
                        * (0.427_f32.powi(2) - axis.length_squared() * 0.25)
                            .max(0.)
                            .sqrt();
                match self {
                    Thigh(_) => limb(top, knee, 0.161),
                    Calf(_) => limb(knee, ankle, 0.126),
                    Footprint(_) => {
                        let planted = 1. - (phase.cos() * s).max(0.) * lift * 0.42;
                        body(
                            Vec3::new(ankle.x, 0.003, ankle.z - 0.067),
                            0.42 * planted,
                            1.,
                            0.62 * planted,
                        )
                    }
                    _ => body(ankle + Vec3::new(0., -0.037, -0.067), 0.129, 0.126, 0.266),
                }
            }
            UpperArm(s) | Sleeve(s) | Hand(s) => {
                let shoulder = chest + Vec3::new(s * 0.189, 0.106, -s * sway * 0.035);
                let elbow = shoulder + Vec3::new(s * 0.034, -0.292, s * sway * 0.12 + 0.035);
                let wrist = elbow + Vec3::new(s * 0.01, -0.25, s * sway * 0.104 - 0.095);
                match self {
                    UpperArm(_) => limb(shoulder, elbow, 0.135),
                    Sleeve(_) => limb(elbow, wrist, 0.112),
                    _ => body(wrist + Vec3::new(0., -0.05, -0.029), 0.079, 0.159, 0.093),
                }
            }
        };
        Transform::from_translation(scene::xyz(e.walker, e.feet))
            .with_rotation(Quat::from_rotation_y(-e.heading))
            .with_scale(Vec3::splat(e.visitor_scale()))
            .mul_transform(local)
    }
}
