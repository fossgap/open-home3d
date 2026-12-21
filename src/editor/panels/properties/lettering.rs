use super::*;

pub(super) fn edit(ui: &mut Ui, text: &mut String, style: &mut LabelStyle, focus: bool) {
    let mut field = egui::TextEdit::multiline(text)
        .desired_rows(3)
        .desired_width(f32::INFINITY)
        .hint_text(tr("Label text"))
        .char_limit(4096)
        .margin(egui::Margin::symmetric(6, 5))
        .show(ui);
    accessibility::field(&field.response, "Label", focus);
    if focus && field.response.enabled() {
        field
            .state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::select_all(&field.galley)));
        field.state.store(ui.ctx(), field.response.id);
        field.response.scroll_to_me(Some(Align::Min));
    }
    format_label(ui, style);
}

pub(in crate::editor) fn format_label(ui: &mut Ui, style: &mut LabelStyle) {
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(tr("Font"));
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            if ui
                .small_button(tr("Reset"))
                .on_hover_text(tr("Reset formatting"))
                .clicked()
            {
                *style = LabelStyle::default();
            }
        });
    });
    egui::ComboBox::from_id_salt("label-font")
        .width(ui.available_width())
        .selected_text(style.font.name())
        .show_ui(ui, |ui| {
            for font in LabelFont::ALL {
                let sample = LabelStyle {
                    font,
                    size: 12,
                    bold: false,
                    ..Default::default()
                };
                ui.selectable_value(
                    &mut style.font,
                    font,
                    RichText::new(font.name()).font(label_font(sample)),
                );
            }
        });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        ui.add(
            egui::DragValue::new(&mut style.size)
                .range(LabelStyle::SIZES)
                .suffix(" pt"),
        )
        .on_hover_text(tr("Font size"));
        let initial = |name| RichText::new(tr(name).chars().next().unwrap().to_string());
        for (name, value, sample) in [
            ("Bold", &mut style.bold, initial("Bold").font(bold(16.))),
            (
                "Italic",
                &mut style.italic,
                initial("Italic").font(label_font(LabelStyle {
                    size: 12,
                    italic: true,
                    bold: false,
                    ..Default::default()
                })),
            ),
            (
                "Underline",
                &mut style.underline,
                initial("Underline").size(15.).underline(),
            ),
        ] {
            let response = ui
                .add_sized(vec2(34., 30.), egui::Button::new(sample).selected(*value))
                .on_hover_text(tr(name));
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    ui.is_enabled(),
                    *value,
                    tr(name),
                )
            });
            if response.clicked() {
                *value = !*value;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        for (value, label) in [
            (LabelAlign::Left, "Left"),
            (LabelAlign::Center, "Centre"),
            (LabelAlign::Right, "Right"),
        ] {
            ui.selectable_value(&mut style.align, value, tr(label));
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(tr("Text colour"));
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            ui.color_edit_button_srgb(&mut style.color);
        });
    });
    ui.horizontal(|ui| {
        let mut opaque = style.background.is_some();
        if ui.checkbox(&mut opaque, tr("Background")).changed() {
            style.background = opaque.then_some([255; 3]);
        }
        if let Some(color) = &mut style.background {
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                ui.color_edit_button_srgb(color);
            });
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Angle"));
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            ui.add(
                egui::DragValue::new(&mut style.angle)
                    .range(-360.0..=360.0)
                    .speed(1.)
                    .suffix("°"),
            );
        });
    });
    ui.separator();
}
