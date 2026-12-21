mod families;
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
    for edit in controls(ui, &[style]) {
        edit.apply(style);
    }
}

/// Each control sets one attribute, even when the previous values differ.
/// Reset is the only gesture that replaces a whole style.
#[derive(Debug)]
pub(super) enum Edit {
    Reset,
    Font(LabelFont),
    Size(u8),
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Colour(Paint),
    Opaque(bool),
    Fill(Paint),
    Align(LabelAlign),
    Angle(f64),
}

impl Edit {
    pub(super) fn apply(&self, style: &mut LabelStyle) {
        match *self {
            Self::Reset => *style = LabelStyle::default(),
            Self::Font(ref font) => style.font.clone_from(font),
            Self::Size(size) => style.size = size,
            Self::Bold(bold) => style.bold = bold,
            Self::Italic(italic) => style.italic = italic,
            Self::Underline(underline) => style.underline = underline,
            Self::Colour(color) => style.color = color,
            Self::Opaque(true) => {
                style.background.get_or_insert([255; 3]);
            }
            Self::Opaque(false) => style.background = None,
            Self::Fill(color) => style.background = Some(color),
            Self::Align(align) => style.align = align,
            Self::Angle(angle) => style.angle = angle,
        }
    }
}

fn emphasis(
    ui: &mut Ui,
    name: &str,
    mut values: impl Iterator<Item = bool>,
    sample: RichText,
) -> Option<bool> {
    let first = values.next()?;
    let mixed = values.any(|v| v != first);
    let active = first && !mixed;
    let label = if mixed {
        format!("{} · {}", tr(name), tr("Mixed"))
    } else {
        tr(name).into()
    };
    let response = ui
        .add_sized(vec2(34., 30.), egui::Button::new(sample).selected(active))
        .on_hover_text(&label);
    if mixed {
        let centre = response.rect.center_bottom() - vec2(0., 3.);
        let dx = vec2(7., 0.);
        ui.painter()
            .line_segment([centre - dx, centre + dx], Stroke::new(2.0_f32, BLUE));
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), active, &label)
    });
    response.clicked().then_some(!active)
}

fn size(ui: &mut Ui, mut values: impl Iterator<Item = u8>) -> Option<Edit> {
    let first = values.next()?;
    let mixed = values.any(|v| v != first);
    let mut choice = None;
    let mut drag = egui::DragValue::from_get_set(|v| {
        if let Some(value) = v {
            choice = Some(value.round() as u8);
        }
        f64::from(choice.unwrap_or(first))
    })
    .range(LabelStyle::SIZES)
    .max_decimals(0)
    .clamp_existing_to_range(false)
    .update_while_editing(false);
    if mixed {
        drag = drag.custom_formatter(|_, _| tr("Mixed").into());
    } else {
        drag = drag.suffix(" pt");
    }
    let field = ui.add(drag).on_hover_text(tr("Font size"));
    accessibility::field(&field, "Font size", false);
    choice
        .filter(|&value| mixed || value != first)
        .map(Edit::Size)
}

pub(super) fn controls(ui: &mut Ui, styles: &[&LabelStyle]) -> Vec<Edit> {
    let Some(&first) = styles.first() else {
        return vec![];
    };
    let mut edits = Vec::new();
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(tr("Font"));
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            if ui
                .small_button(tr("Reset"))
                .on_hover_text(tr("Reset formatting"))
                .clicked()
            {
                edits.push(Edit::Reset);
            }
        });
    });
    let family = styles
        .iter()
        .all(|s| s.font == first.font)
        .then_some(&first.font);
    edits.extend(families::choose(ui, family).map(Edit::Font));
    if let Some(font) = family
        && font.resolve(first.bold, first.italic).is_none()
    {
        ui.label(sub("Font unavailable. Using Lato on this computer."));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        edits.extend(size(ui, styles.iter().map(|s| s.size)));
        let initial = |name| RichText::new(tr(name).chars().next().unwrap().to_string());
        let italic = label_font(
            ui.ctx(),
            &LabelStyle {
                size: 12,
                italic: true,
                bold: false,
                ..Default::default()
            },
        );
        edits.extend(
            emphasis(
                ui,
                "Bold",
                styles.iter().map(|s| s.bold),
                initial("Bold").font(bold(16.)),
            )
            .map(Edit::Bold),
        );
        edits.extend(
            emphasis(
                ui,
                "Italic",
                styles.iter().map(|s| s.italic),
                initial("Italic").font(italic),
            )
            .map(Edit::Italic),
        );
        edits.extend(
            emphasis(
                ui,
                "Underline",
                styles.iter().map(|s| s.underline),
                initial("Underline").size(15.).underline(),
            )
            .map(Edit::Underline),
        );
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        for (value, label) in [
            (LabelAlign::Left, "Left"),
            (LabelAlign::Center, "Centre"),
            (LabelAlign::Right, "Right"),
        ] {
            let selected = styles.iter().all(|s| s.align == value);
            if ui.selectable_label(selected, tr(label)).clicked() && !selected {
                edits.push(Edit::Align(value));
            }
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(tr("Text colour"));
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            edits.extend(
                common::colour(ui, "Text colour", styles.iter().map(|s| s.color)).map(Edit::Colour),
            );
        });
    });
    ui.horizontal(|ui| {
        edits.extend(
            common::check(
                ui,
                "Background",
                styles.iter().map(|s| s.background.is_some()),
                false,
            )
            .map(Edit::Opaque),
        );
        if styles.iter().all(|s| s.background.is_some()) {
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                edits.extend(
                    common::colour(ui, "Background", styles.iter().filter_map(|s| s.background))
                        .map(Edit::Fill),
                );
            });
        }
    });
    edits.extend(
        common::quantity(
            ui,
            "Angle",
            styles.iter().map(|s| s.angle),
            -360.0..=360.0,
            common::Unit::Number("°"),
        )
        .map(Edit::Angle),
    );
    ui.separator();
    edits
}
