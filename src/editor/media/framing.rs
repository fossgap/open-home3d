//! Saved views carry their own lens, pivot and height. The live cameras
//! normally choose these from the floor bounds or the standing height.
//! Keep the recorded framing when the panel changes shape or a render
//! uses a different aspect ratio.
use super::*;

#[derive(Clone, Copy)]
pub(in crate::editor) struct Framing {
    pose: CameraPose,
    mode: View,
    // These are the controls at the moment Visit was pressed.
    heading: f32,
    tilt: f32,
    rise: f64,
}

pub(super) fn mode(shot: Shot) -> View {
    // Walking cameras (including imported observer cameras) look one
    // metre ahead. An orbit instead points at a pivot. Lens widths can
    // overlap, particularly on imported narrow-angle observer cameras.
    let length = shot.pose.eye.distance(shot.pose.target);
    if !shot.cutaway && (length - 1.).abs() < 0.001 {
        View::Walk
    } else {
        View::Orbit
    }
}

impl Editor {
    pub(super) fn recall(&mut self, shot: Shot) {
        let pose = shot.pose;
        let mode = mode(shot);
        self.view = mode;
        let mut dir = pose.target - pose.eye;
        if mode == View::Orbit {
            dir = -dir;
        }
        let tilt = dir.y.atan2(dir.x.hypot(dir.z));
        let heading = if mode == View::Walk {
            self.walker = scene::on_plan(pose.eye);
            self.plan.reveal = Some(self.walker);
            self.heading = dir.x.atan2(-dir.z);
            self.look = tilt;
            self.heading
        } else {
            self.cutaway = shot.cutaway;
            self.shift = Point::ZERO;
            self.distance = 1.;
            self.yaw = dir.x.atan2(dir.z);
            self.pitch = tilt;
            self.yaw
        };
        self.all_levels = false;
        if self.layout == Layout::Plan {
            self.layout = Layout::Split
        }
        self.refresh();
        self.framing = Some(Framing {
            pose,
            mode,
            heading,
            tilt,
            rise: self.floor_rise(),
        });
        self.tools.capture = false;
    }

    pub(super) fn floor_rise(&self) -> f64 {
        if self.show_building() {
            self.feet - self.floor().elevation
        } else {
            0.
        }
    }

    /// Always return a floor-local pose, just as it appears in the file.
    pub(in crate::editor) fn framed_pose(&self) -> Option<CameraPose> {
        let frame = self.framing.filter(|f| f.mode == self.view)?;
        let mut pose = frame.pose;
        let (heading, tilt) = if self.view == View::Walk {
            (self.heading, self.look)
        } else {
            (self.yaw, self.pitch)
        };
        // Preserve the actual saved floats when the camera hasn't moved.
        // This also avoids quantizing a very steep viewing direction.
        let turned = (heading, tilt) != (frame.heading, frame.tilt);
        let direction = |sign: f32| {
            bevy::math::Vec3::new(
                heading.sin() * tilt.cos(),
                tilt.sin(),
                sign * heading.cos() * tilt.cos(),
            )
        };
        let extent = pose.eye.distance(pose.target);
        if self.view == View::Walk {
            let at = self.walker - scene::on_plan(pose.eye);
            let delta = scene::xyz(at, self.floor_rise() - frame.rise);
            pose.eye += delta;
            if turned {
                pose.target = pose.eye + direction(-1.) * extent;
            } else {
                pose.target += delta;
            }
        } else {
            let delta = scene::xyz(self.shift, 0.);
            pose.target += delta;
            if turned || self.distance != 1. {
                pose.eye = pose.target + direction(1.) * (extent / self.distance);
            } else {
                pose.eye += delta;
            }
        }
        Some(pose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::vec3;

    fn view(pose: CameraPose, cutaway: bool) -> Shot {
        Shot { pose, cutaway }
    }

    #[test]
    fn narrow_observer_and_wide_cutaway_preserve_exact_framing() {
        let mut editor = Editor::from_project(Project::duplex(), None);
        editor.level = 1;
        editor.refresh();
        let observer = view(
            CameraPose {
                eye: vec3(3.12, 1.3, 1.32),
                target: vec3(3.12, 0.7, 0.52),
                fov: 0.41,
            },
            false,
        );
        let orbit = view(
            CameraPose {
                eye: vec3(-12.4, 11.02, 6.18),
                target: vec3(3.45, 0.125, 1.2),
                fov: 1.04,
            },
            true,
        );
        for shot in [observer, orbit] {
            editor.recall(shot);
            assert_eq!(
                editor.view,
                if shot.cutaway {
                    View::Orbit
                } else {
                    View::Walk
                }
            );
            for width in [340., 1400.] {
                editor.viewport = Rect::from_min_size(Pos2::ZERO, vec2(width, 720.));
                let rendered = if editor.show_building() {
                    shot.pose.raised(editor.floor().elevation)
                } else {
                    shot.pose
                };
                assert_eq!(editor.pose(), rendered);
                assert_eq!(editor.capture_shot(Settings::default()), shot);
            }
            if shot.cutaway {
                editor.yaw += 0.1;
                editor.distance = 2.;
                let at = editor.pose();
                assert_eq!(at.target, shot.pose.target);
                assert!(
                    (at.eye.distance(at.target) * 2. - shot.pose.eye.distance(shot.pose.target))
                        .abs()
                        < 0.0001
                );
            } else {
                editor.walker.x += 200.;
                editor.heading -= 0.5;
                let at = editor.capture_shot(Settings::default()).pose;
                assert!((at.eye.x - shot.pose.eye.x - 0.2).abs() < 0.00001);
                assert_eq!(at.eye.y, shot.pose.eye.y);
                assert_ne!(at.target, shot.pose.target);
            }
            assert_eq!(editor.pose().fov, shot.pose.fov);
            editor.reset_camera();
            assert!(editor.framed_pose().is_none());
        }
    }

    #[test]
    #[ignore = "set SH3D_TEST_FILE to the official userGuideExample.sh3d"]
    fn visiting_every_migrated_camera_retains_its_lens_and_height() {
        let file = std::env::var_os("SH3D_TEST_FILE")
            .expect("Pass the official example via SH3D_TEST_FILE");
        let p = exchange::import_sh3d(std::path::Path::new(&file))
            .unwrap()
            .project;
        let mut editor = Editor::from_project(p, None);
        let mut count = 0;
        for i in 0..editor.project().levels.len() {
            editor.level = i;
            for shot in editor.floor().shots.clone() {
                editor.recall(shot);
                assert_eq!(editor.capture_shot(Settings::default()), shot);
                count += 1;
            }
        }
        assert!(count > 0);
    }
}
