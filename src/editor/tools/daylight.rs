use super::*;

fn slider<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    label: &str,
    step: f64,
) {
    let mut slider = egui::Slider::new(value, range.clone()).text(tr(label));
    if step > 0. {
        slider = slider.step_by(step);
        if step == 0.1 {
            slider = slider.fixed_decimals(1);
        }
    }
    let response = ui.add(slider);
    // A very quick press and release between two rendered frames can have
    // a click position but no drag position in egui. Only recover a click
    // inside the visible rail. The adjacent input keeps its normal focus.
    if !response.changed()
        && response.enabled()
        && let Some(point) = ui.input(|i| {
            (i.pointer.primary_pressed() && i.pointer.primary_clicked())
                .then(|| i.pointer.interact_pos())
                .flatten()
        })
    {
        let mut rail = response.rect;
        rail.set_width(ui.spacing().slider_width);
        if ui.rect_contains_pointer(rail) && rail.contains(point) {
            let ratio = match ui.visuals().handle_shape {
                egui::style::HandleShape::Circle => 1.,
                egui::style::HandleShape::Rect { aspect_ratio } => aspect_ratio,
            };
            let edge = ratio * ui.spacing().interact_size.y / 2.5;
            let t = egui::remap_clamp(point.x, rail.left() + edge..=rail.right() - edge, 0.0..=1.);
            let mut n = egui::lerp(range.start().to_f64()..=range.end().to_f64(), t as f64);
            if step > 0. {
                n = (n / step).round() * step;
            }
            if T::INTEGRAL {
                n = n.round();
            }
            *value = T::from_f64(n);
        }
    }
}

fn solar_controls(ui: &mut Ui, sun: &mut Sun) {
    slider(ui, &mut sun.hour, 0.0..=24., "Hour UTC", 0.25);
    ui.horizontal(|ui| {
        ui.label(tr("Date"));
        let (mut month, mut day) = sun.date();
        let mut year = sun.year;
        ui.add(egui::DragValue::new(&mut year).range(1..=9999))
            .on_hover_text(tr("Year"));
        ui.add(egui::DragValue::new(&mut month).range(1..=12))
            .on_hover_text(tr("Month"));
        ui.add(egui::DragValue::new(&mut day).range(1..=31))
            .on_hover_text(tr("Day"));
        sun.set_date(year, month, day);
    });
    let days = sun.days();
    slider(ui, &mut sun.day, 1..=days, "Day of year", 0.);
    slider(ui, &mut sun.latitude, -90.0..=90., "Latitude", 0.);
    slider(ui, &mut sun.longitude, -180.0..=180., "Longitude", 0.);
    slider(ui, &mut sun.north, -180.0..=180., "North °", 0.);
}

impl Editor {
    pub(super) fn daylight_window(&mut self, ctx: &egui::Context) {
        let mut sun = self.project().sun.clone();
        let mut open = self.tools.light;
        if let Some(key) = sun.horizon.asset() {
            self.tools.panorama = Some(key.to_owned());
        }
        let top = if ctx.content_rect().height() < 650. {
            84.
        } else {
            151.
        };
        let available = (ctx.content_rect().height() - top - 68.).max(142.);
        let window = egui::Window::new(tr("Daylight"))
            .anchor(Align2::RIGHT_TOP, [-14., top])
            .collapsible(false)
            .resizable(false)
            .default_width(340.);
        let window = if available < 590. {
            window
                .default_height(available)
                .max_height(available)
                .vscroll(true)
        } else {
            window
        };
        window
            .open(&mut open)
            .show(ctx, |ui| self.daylight_controls(ui, &mut sun));
        self.tools.light = open;
        if self.project().sun != sun {
            let mut p = self.history.project().clone();
            p.sun = sun;
            if let Err(e) = self.history.amend("Daylight", p) {
                self.fail(e)
            }
            self.last_edit = Instant::now();
        }
    }
}

impl Editor {
    fn daylight_controls(&mut self, ui: &mut Ui, sun: &mut Sun) {
        solar_controls(ui, sun);
        ui.checkbox(&mut self.shadows, tr("Cast shadows"));
        let hint = tr(
            "Use simplified lighting at native resolution for large walkthroughs. Limit other large previews to 896 px. Exports keep full quality.",
        );
        ui.checkbox(&mut self.speed, tr("Faster preview"))
            .on_hover_text(hint);
        ui.separator();
        let horizon = &mut sun.horizon;
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(tr("View outside")).strong());
            if ui
                .button(tr("Import panorama…"))
                .on_hover_text(tr("2:1 panorama in HDR, PNG, JPEG or WebP format"))
                .clicked()
            {
                self.file(FileOp::Panorama);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut horizon.source, Landscape::Meadow, tr("Meadow"));
            ui.selectable_value(&mut horizon.source, Landscape::Hills, tr("Hills"));
            if let Some(key) = self
                .tools
                .panorama
                .as_ref()
                .filter(|key| self.project().assets.contains_key(*key))
            {
                ui.selectable_value(
                    &mut horizon.source,
                    Landscape::Image(key.clone()),
                    tr("My panorama"),
                );
            }
        });
        if let Some(a) = horizon
            .asset()
            .and_then(|key| self.project().assets.get(key))
        {
            ui.add(egui::Label::new(egui::RichText::new(&a.name).small()).truncate());
        }
        slider(ui, &mut horizon.turn, -180..=180, "View angle °", 0.);
        let mut ev = horizon.exposure as f32 * 0.1;
        slider(ui, &mut ev, -3.0..=3.0, "Exposure EV", 0.1);
        horizon.exposure = (ev * 10.).round() as i8;
        if self.view == View::Orbit {
            ui.small(tr("Switch to Walk or Follow to see the landscape."));
        }
        ui.add_space(4.);
    }
}
