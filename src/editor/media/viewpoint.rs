use super::*;
use bevy::math::vec3;

#[derive(Clone, Copy, PartialEq)]
struct Controls {
    plan: Point,
    height: f64,
    bearing: f64,
    pitch: f64,
    lens: f64,
    cutaway: bool,
}
impl Controls {
    fn from(shot: Shot) -> Self {
        let v = shot.pose.target - shot.pose.eye;
        Self {
            plan: scene::on_plan(shot.pose.eye),
            height: f64::from(shot.pose.eye.y) * 1000.,
            bearing: f64::from(v.x.atan2(-v.z)).to_degrees().rem_euclid(360.),
            pitch: f64::from(v.y.atan2(v.x.hypot(v.z))).to_degrees(),
            lens: f64::from(shot.pose.fov).to_degrees(),
            cutaway: shot.cutaway,
        }
    }

    fn apply(self, source: Shot) -> Shot {
        // Do not change unrelated pose fields by rounding them through
        // the display units. A lens edit must keep the original ray.
        let base = Self::from(source);
        let mut pose = source.pose;
        let delta = scene::xyz(self.plan - base.plan, self.height - base.height);
        pose.eye += delta;
        pose.target += delta;
        if self.lens != base.lens {
            pose.fov = self.lens.to_radians() as f32;
        }
        if self.bearing != base.bearing || self.pitch != base.pitch {
            let (s, c) = self.bearing.to_radians().sin_cos();
            let (y, d) = self.pitch.to_radians().sin_cos();
            let unit = vec3((s * d) as f32, y as f32, (-c * d) as f32);
            pose.target = pose.eye + unit * source.pose.eye.distance(source.pose.target);
        }
        Shot {
            pose,
            cutaway: self.cutaway,
        }
    }

    fn fields(&mut self, ui: &mut Ui, imperial: bool) {
        panels::value(ui, "Plan X", &mut self.plan.x, -1e9..=1e9, imperial);
        panels::value(ui, "Plan Y", &mut self.plan.y, -1e9..=1e9, imperial);
        panels::value(ui, "Eye height", &mut self.height, -1e9..=1e9, imperial);
        panels::number(ui, "Heading", &mut self.bearing, 0.0..=360., "°");
        panels::number(ui, "Tilt", &mut self.pitch, -90.0..=90., "°");
        panels::number(
            ui,
            "Vertical field of view",
            &mut self.lens,
            0.57..=179.4,
            "°",
        );
        ui.checkbox(&mut self.cutaway, tr("Cutaway"));
    }
}

pub(in crate::editor) struct Viewpoint {
    level: usize,
    revision: u64,
    index: usize,
    source: Shot,
    values: Controls,
    preview: Preview,
}

impl Viewpoint {
    pub(super) fn new(editor: &Editor, index: usize) -> Self {
        let source = editor.floor().shots[index];
        Self {
            level: editor.level,
            revision: editor.history.revision(),
            index,
            source,
            values: Controls::from(source),
            preview: Preview::new(editor),
        }
    }

    fn image(&mut self, ui: &mut Ui, editor: &Editor) {
        ui.set_width(384.);
        let shot = self.values.apply(self.source);
        if shot.pose.valid() {
            self.preview.camera(ui, editor, shot);
        } else {
            note_box(
                ui,
                tr("Choose a valid lens and tilt the camera away from vertical."),
            );
        }
        let guide =
            "Heading turns clockwise from the top of the plan. Height is measured from this floor.";
        ui.label(sub(tr(guide)));
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, editor: &mut Editor) -> bool {
        if self.level != editor.level
            || self.revision != editor.history.revision()
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            return false;
        }
        let mut open = true;
        let mut done = false;
        dialog(ctx, "Edit viewpoint", 421.)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.set_width(738.);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| self.image(ui, editor));
                    ui.add_space(12.);
                    ui.vertical(|ui| {
                        ui.set_width(320.);
                        self.values.fields(ui, editor.project().imperial);
                    });
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    let shot = self.values.apply(self.source);
                    if ui
                        .add_enabled_ui(shot.pose.valid(), |ui| primary(ui, "Save changes"))
                        .inner
                        .clicked()
                    {
                        let (level, index) = (self.level, self.index);
                        let old = editor.floor().shots[index];
                        if old == shot
                            || editor
                                .change("Edit viewpoint", |p| {
                                    p.levels[level].shots[index] = shot;
                                    Ok(())
                                })
                                .is_some()
                        {
                            done = true;
                        }
                    }
                    if ui.button(tr("Use current view")).clicked() {
                        self.source = editor.current_viewpoint();
                        self.values = Controls::from(self.source);
                    }
                    if ui.button(tr("Reset")).clicked() {
                        self.source = editor.floor().shots[self.index];
                        self.values = Controls::from(self.source);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        done = true
                    }
                });
            });
        open && !done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lens_rotation_and_height_keep_the_rest_of_the_pose() {
        let source = Shot {
            pose: CameraPose {
                eye: vec3(3.43, 1.77, -4.71),
                target: vec3(3.01, 1.9, -6.64),
                fov: 0.61,
            },
            cutaway: false,
        };
        let mut c = Controls::from(source);
        assert_eq!(c.apply(source), source);
        c.lens = 55.;
        let lens = c.apply(source).pose;
        assert_eq!(
            (lens.eye, lens.target),
            (source.pose.eye, source.pose.target)
        );
        assert_eq!(lens.fov, 55_f32.to_radians());
        c.bearing = 90.;
        c.pitch = 0.;
        c.height += 120.;
        let at = c.apply(source).pose;
        assert!((at.eye.y - 1.89).abs() < 1e-5);
        let ray = at.target - at.eye;
        assert!((ray.length() - source.pose.eye.distance(source.pose.target)).abs() < 1e-5);
        assert!(ray.normalize().abs_diff_eq(vec3(1., 0., 0.), 1e-5));
    }
}
