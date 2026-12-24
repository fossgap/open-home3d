//! Fields shared by the batch inspectors. A mixed field only produces a
//! change after explicit input, even when that input equals the first value.
use super::*;

pub(super) fn check(
    ui: &mut Ui,
    label: &str,
    mut values: impl Iterator<Item = bool>,
    focus: bool,
) -> Option<bool> {
    let first = values.next()?;
    let mixed = values.any(|v| v != first);
    let mut value = first && !mixed;
    let field = ui.add(egui::Checkbox::new(&mut value, tr(label)).indeterminate(mixed));
    if focus {
        field.request_focus();
    }
    field.changed().then_some(value)
}

pub(super) fn colour(
    ui: &mut Ui,
    label: &str,
    mut values: impl Iterator<Item = Paint>,
) -> Option<Paint> {
    let mut color = values.next()?;
    let other = values.find(|v| *v != color);
    let field = ui.color_edit_button_srgb(&mut color);
    if other.is_some() && !field.changed() {
        accessibility::choice(&field, label, tr("Mixed"));
    } else {
        let [r, g, b] = color;
        accessibility::choice(&field, label, format_args!("#{r:02X}{g:02X}{b:02X}"));
    }
    if field.changed() {
        return Some(color);
    }
    if let Some(other) = other {
        let r = field.rect.shrink(2.);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![r.right_top(), r.right_bottom(), r.left_bottom()],
            rgb(other),
            Stroke::NONE,
        ));
        field.on_hover_text(tr("Mixed"));
    } else {
        field.on_hover_text(tr(label));
    }
    None
}

#[derive(Clone, Copy)]
pub(super) enum Unit<'a> {
    Length(bool),
    Number(&'static str),
    Price(&'a estimate::Exchange),
}

pub(super) fn quantity(
    ui: &mut Ui,
    label: &str,
    mut values: impl Iterator<Item = f64>,
    range: std::ops::RangeInclusive<f64>,
    unit: Unit<'_>,
) -> Option<f64> {
    let initial = values.next()?;
    let mixed = values.any(|v| v != initial);
    let currency;
    let (factor, speed, suffix) = match unit {
        Unit::Length(true) => (25.4, 0.25, " in"),
        Unit::Length(false) => (1., 5., " mm"),
        Unit::Number(suffix) => (1., 1., suffix),
        Unit::Price(money) => {
            currency = money.suffix();
            (1. / money.factor(), 0.1, currency.as_str())
        }
    };
    let mut edit = None;
    ui.horizontal(|ui| {
        field_label(ui, label);
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            let mut field = egui::DragValue::from_get_set(|input| {
                if let Some(n) = input {
                    edit = Some((n * factor).clamp(*range.start(), *range.end()));
                }
                edit.unwrap_or(initial) / factor
            })
            .range(*range.start() / factor..=*range.end() / factor)
            .clamp_existing_to_range(false)
            .speed(speed)
            .update_while_editing(false);
            if let Unit::Length(imp) = unit {
                field = field
                    .max_decimals(if imp { 2 } else { 1 })
                    .custom_parser(move |s| measure::length(s, imp).map(|mm| mm / factor));
            }
            if matches!(unit, Unit::Price(_)) {
                field = field
                    .fixed_decimals(2)
                    .custom_formatter(|n, _| locale::money(n))
                    .custom_parser(measure::amount);
            }
            if mixed {
                field = field.custom_formatter(|_, _| tr("Mixed").into());
            } else {
                field = field.suffix(suffix);
            }
            let response = ui.add_sized(vec2(107., 27.), field);
            accessibility::field(&response, label, false);
        });
    });
    edit.filter(|&n| mixed || n != initial)
}
