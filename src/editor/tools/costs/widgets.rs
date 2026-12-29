use super::*;

/// Format an amount that is already in the reporting currency.
pub(super) fn amount(money: &Exchange, value: f64) -> String {
    format!("{}{}", locale::money(value), money.suffix())
}

pub(super) fn balance_text(money: &Exchange, left: f64) -> String {
    if left == 0. {
        return tr("On budget").into();
    }
    let message = if left < 0. {
        "{value} over budget"
    } else {
        "{value} under budget"
    };
    locale::with_value(message, amount(money, left.abs()))
}

pub(super) fn quantity(n: f64) -> String {
    format!("{n:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

pub(super) fn dimensions(size: [f64; 3], imperial: bool) -> String {
    if imperial {
        size.map(|x| length_text(x, true)).join(" × ")
    } else {
        format!("{} mm", size.map(quantity).join(" × "))
    }
}

pub(super) fn unit_name(m: &Material, unit: Unit, count: f64) -> &'static str {
    let one = count == 1.;
    tr(match unit {
        Unit::Pack => {
            if one {
                "pack"
            } else {
                "packs"
            }
        }
        Unit::Tile if m.surface.is_plank_floor() => {
            if one {
                "plank"
            } else {
                "planks"
            }
        }
        Unit::Tile => {
            if one {
                "tile"
            } else {
                "tiles"
            }
        }
        Unit::Tin => {
            if one {
                "tin"
            } else {
                "tins"
            }
        }
        Unit::Litre => "L",
        other => other.label(),
    })
}

pub(super) fn material_name(m: &Material) -> String {
    let profile = m
        .profile
        .map(|[d, h]| format!(" {d} × {h} mm"))
        .unwrap_or_default();
    format!("{}{profile} · {}", tr(m.work.label()), tr(&m.name))
}

pub(super) fn colour(m: &Material) -> String {
    let [r, g, b] = m.surface.representative_color();
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub(super) fn net(m: &Material) -> String {
    if m.work == Work::Baseboard {
        format!("{:.2} m", m.length)
    } else {
        format!("{:.2} m²", m.area)
    }
}

pub(super) fn clipped(ui: &mut Ui, label: &str, font: FontId, color: Color) {
    ui.add(egui::Label::new(RichText::new(label).font(font).color(color)).truncate())
        .on_hover_text(label);
}

pub(super) fn nav_button(ui: &mut Ui, page: Page, selected: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 37.), Sense::click());
    row_background(ui, r, &response, selected);
    let color = if selected || response.hovered() || response.has_focus() {
        BLUE
    } else {
        INK
    };
    icon(
        ui.painter(),
        Rect::from_center_size(r.left_center() + vec2(19., 0.), Vec2::splat(18.)),
        page.icon(),
        color,
    );
    let name = tr(page.label());
    row_text(
        ui,
        Rect::from_min_max(r.min + vec2(38., 0.), r.max - vec2(4., 0.)),
        name,
        bold(14.5),
        color,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            name,
        )
    });
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub(super) fn entry(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    value: &mut String,
    limit: usize,
    focus: bool,
) -> bool {
    let field = ui.add(
        egui::TextEdit::singleline(value)
            .char_limit(limit)
            .hint_text(tr(hint))
            .margin(egui::Margin::symmetric(8, 6))
            .desired_width(f32::INFINITY),
    );
    accessibility::field(&field, label, focus);
    field.changed()
}

pub(super) fn caption(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(tr(label)).font(bold(14.)).color(INK));
}

pub(super) fn decimal(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    suffix: &str,
    places: usize,
) -> bool {
    caption(ui, label);
    let field = ui.add_sized(
        vec2(ui.available_width(), 29.),
        egui::DragValue::new(value)
            .custom_parser(measure::amount)
            .speed(if places > 0 { 0.1 } else { 1. })
            .max_decimals(places)
            .range(range)
            .clamp_existing_to_range(false)
            .update_while_editing(false)
            .suffix(suffix),
    );
    accessibility::field(&field, label, false);
    field.changed()
}

pub(super) fn price(ui: &mut Ui, label: &str, value: &mut f64, money: &Exchange) -> bool {
    let mut display = *value * money.factor();
    caption(ui, label);
    let field = ui.add_sized(
        vec2(ui.available_width(), 29.),
        egui::DragValue::new(&mut display)
            .range(0.0..=1e9 * money.factor())
            .speed(0.1)
            .fixed_decimals(2)
            .custom_formatter(|n, _| locale::money(n))
            .clamp_existing_to_range(false)
            .update_while_editing(false)
            .custom_parser(measure::amount)
            .suffix(money.suffix()),
    );
    accessibility::field(&field, label, false);
    if field.changed() {
        *value = (display / money.factor()).min(1e9);
        true
    } else {
        false
    }
}

pub(super) fn percentage(ui: &mut Ui, label: &str, value: &mut f64) -> bool {
    decimal(ui, label, value, 0.0..=100., " %", 2)
}

pub(super) fn select<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    selected: &mut T,
    choices: &[T],
    name: impl Fn(T) -> &'static str,
) -> bool {
    let start = *selected;
    let popup = egui::ComboBox::from_id_salt(label)
        .selected_text(tr(name(*selected)))
        .width(ui.available_width())
        .truncate()
        .show_ui(ui, |ui| {
            for &choice in choices {
                ui.selectable_value(selected, choice, tr(name(choice)));
            }
        });
    accessibility::choice(&popup.response, label, tr(name(*selected)));
    start != *selected
}

/// Label first, value right-aligned on the same baseline. The row can be
/// activated anywhere, including over the amount.
pub(super) fn detail_row(
    ui: &mut Ui,
    label: &str,
    detail: &str,
    value: &str,
    swatch: Option<Paint>,
) -> bool {
    line_row(ui, label, detail, value, swatch, None)
}

pub(super) fn line_row(
    ui: &mut Ui,
    label: &str,
    detail: &str,
    value: &str,
    swatch: Option<Paint>,
    expanded: Option<bool>,
) -> bool {
    let height = if detail.is_empty() { 31. } else { 46. };
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if ui.is_rect_visible(r) {
        row_background(ui, r, &response, false);
        let color = if response.hovered() || response.has_focus() {
            BLUE
        } else {
            INK
        };
        let mut start = r.left() + 5.;
        if let Some(tint) = swatch {
            let square = Rect::from_center_size(pos2(start + 12., r.center().y), Vec2::splat(23.));
            ui.painter().rect_filled(square, 4, rgb(tint));
            outline(ui.painter(), square, 4, Stroke::new(1.0_f32, DIVIDER));
            start += 34.;
        }
        let edge = r.right() - 28.;
        let money = ui.painter().layout_no_wrap(value.into(), bold(14.5), color);
        let w = money.size().x.min(r.width() * 0.49);
        let x = edge - w;
        let y = r.center().y;
        let row = |offset: f32| {
            Rect::from_min_max(
                pos2(start, y + offset - 10.),
                pos2(x - 8., y + offset + 10.),
            )
        };
        row_text(
            ui,
            row(if detail.is_empty() { 0. } else { -9. }),
            label,
            if detail.is_empty() {
                FontId::proportional(14.5)
            } else {
                bold(14.5)
            },
            color,
        );
        if !detail.is_empty() {
            row_text(ui, row(10.), detail, FontId::proportional(13.), MUTED);
        }
        row_text(
            ui,
            Rect::from_min_max(pos2(x, r.top()), pos2(edge + 1., r.bottom())),
            value,
            bold(14.5),
            color,
        );
        icon(
            ui.painter(),
            Rect::from_center_size(r.right_center() - vec2(11., 0.), Vec2::splat(15.)),
            if expanded == Some(true) {
                "Down"
            } else {
                "Next"
            },
            MUTED,
        );
    }
    let mut full = format!("{label}   {value}\n{detail}");
    if let Some(open) = expanded {
        full.push_str("   ·   ");
        full.push_str(tr(if open {
            "Hide measurements"
        } else {
            "Show measurements"
        }));
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &full)
    });
    response
        .on_hover_text(full)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub(super) fn pair(ui: &mut Ui, left: &str, right: &str, color: Color) {
    ui.horizontal(|ui| {
        ui.label(tr(left));
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            clipped(ui, right, bold(15.), color);
        });
    });
}

pub(super) fn right_button(ui: &mut Ui, label: &str) -> bool {
    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
        ui.button(tr(label)).clicked()
    })
    .inner
}

pub(super) fn confirmation(ui: &mut Ui, message: &str, action: &str, confirm: &mut bool) -> bool {
    let mut yes = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr(message));
        yes = ui.button(RichText::new(tr(action)).color(RED)).clicked();
        if ui.button(tr("Cancel")).clicked() || yes {
            *confirm = false;
        }
    });
    yes
}
