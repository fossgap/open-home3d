use super::*;
use egui::{FontData, FontDefinitions, FontFamily, StrokeKind, TextStyle};
pub const INK: Color = Color::from_rgb(28, 44, 63);
pub const NAVY: Color = Color::from_rgb(24, 43, 69);
pub const MUTED: Color = Color::from_rgb(83, 101, 121);
pub const DIVIDER: Color = Color::from_rgb(210, 219, 229);
pub const BLUE: Color = Color::from_rgb(30, 93, 196);
pub const LIGHT: Color = Color::from_rgb(231, 241, 255);
pub const PAPER: Color = Color::from_rgb(247, 249, 252);
pub const WHITE: Color = Color::WHITE;
pub const RED: Color = Color::from_rgb(171, 53, 32);
pub const UV: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2 { x: 1., y: 1. },
};
pub fn rgb([r, g, b]: Paint) -> Color {
    Color::from_rgb(r, g, b)
}
fn font_name(style: &LabelStyle) -> String {
    if let LabelFont::System(name) = &style.font {
        return format!("installed:{}:{}:{name}", style.bold, style.italic);
    }
    format!(
        "{}{}{}",
        style.font.name(),
        if style.bold { " bold" } else { "" },
        if style.italic { " italic" } else { "" }
    )
}

type PendingFonts = HashMap<String, FontData>;

fn pending_fonts() -> egui::Id {
    egui::Id::new("plan typefaces")
}

pub fn label_font(ctx: &egui::Context, style: &LabelStyle) -> FontId {
    let name = font_name(style);
    let mut family = FontFamily::Name(name.as_str().into());
    if matches!(style.font, LabelFont::System(_))
        && !ctx.fonts(|f| f.definitions().families.contains_key(&family))
    {
        if let Some((bytes, index)) = style.font.resolve(style.bold, style.italic) {
            ctx.data_mut(|d| {
                d.get_temp_mut_or_default::<PendingFonts>(pending_fonts())
                    .entry(name)
                    .or_insert_with(|| FontData {
                        index,
                        ..FontData::from_static(bytes)
                    });
            });
        }
        // New egui families become available on the next pass. Also use
        // this matching bundled face if the requested family is absent.
        let fallback = LabelStyle {
            bold: style.bold,
            italic: style.italic,
            ..Default::default()
        };
        family = FontFamily::Name(font_name(&fallback).into());
    }
    // Match the physical size on a 96 dpi desktop and a 72 pt/in sheet.
    FontId::new(f32::from(style.size) * (96. / 72.), family)
}

/// Install all newly visible faces together so opening a home with many
/// fonts rebuilds the atlas once and preserves the normal glyph fallbacks.
pub fn install_label_fonts(ctx: &egui::Context) {
    let Some(pending) = ctx.data_mut(|d| d.remove_temp::<PendingFonts>(pending_fonts())) else {
        return;
    };
    let mut fonts = ctx.fonts(|f| f.definitions().clone());
    for (name, data) in pending {
        let mut list = fonts.families[&FontFamily::Proportional].clone();
        list.insert(0, name.clone());
        fonts.font_data.insert(name.clone(), data.into());
        fonts.families.insert(FontFamily::Name(name.into()), list);
    }
    ctx.set_fonts(fonts);
    ctx.request_repaint();
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Lato bold".into()))
}
pub fn title(s: impl Into<String>) -> RichText {
    RichText::new(tr(&s.into())).font(bold(17.)).color(INK)
}
pub fn sub(s: impl Into<String>) -> RichText {
    RichText::new(tr(&s.into())).size(13.).color(MUTED)
}

/// A rule after the caption keeps related fields together without boxing
/// each group. Its length follows the translated text and the sidebar width.
pub fn section(ui: &mut Ui, label: &str) {
    ui.add_space(8.);
    let response = ui.label(RichText::new(tr(label)).font(bold(14.)).color(INK));
    let y = response.rect.center().y;
    let left = response.rect.right() + 10.;
    if ui.max_rect().right() > left {
        ui.painter().line_segment(
            [pos2(left, y), pos2(ui.max_rect().right(), y)],
            Stroke::new(1.0_f32, DIVIDER),
        );
    }
    ui.add_space(2.);
}

/// Only elide the drawn caption. The accessible name and hover text on
/// the parent control must retain the full name.
pub fn row_text(ui: &Ui, rect: Rect, text: &str, font: FontId, color: Color) {
    let width = rect.width().max(1.);
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        rect.left_center() - vec2(0., galley.size().y * 0.5),
        galley,
        color,
    );
}

pub fn row_background(ui: &Ui, r: Rect, response: &egui::Response, selected: bool) {
    if selected || response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(r, 5, if selected { LIGHT } else { PAPER });
    }
    if response.has_focus() {
        outline(ui.painter(), r, 5, Stroke::new(1.5_f32, BLUE));
    }
}
/// Keep the title bar and closing control visible at minimum window height.
/// Only the longer dialogs need their own scroll region on small screens.
pub fn dialog<'a>(ctx: &egui::Context, label: &str, natural_height: f32) -> egui::Window<'a> {
    let win = egui::Window::new(tr(label));
    let height = ctx.content_rect().height();
    if height < natural_height + 50. {
        let fit = (height - 95.).max(200.);
        win.default_height(fit).max_height(fit).vscroll(true)
    } else {
        win
    }
}
pub fn configure(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for family in LabelFont::ALL {
        for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
            let style = LabelStyle {
                font: family.clone(),
                bold,
                italic,
                ..Default::default()
            };
            let name = font_name(&style);
            fonts.font_data.insert(
                name.clone(),
                FontData::from_static(family.with_fallback(bold, italic).0).into(),
            );
            let mut list = fallback.clone();
            list.insert(0, name.clone());
            fonts.families.insert(FontFamily::Name(name.into()), list);
        }
    }
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "Lato".into());
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::light());
    ctx.style_mut(|s| {
        s.text_styles.insert(TextStyle::Heading, bold(19.));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Button, bold(14.));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(13.));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(13.));
        s.spacing.item_spacing = vec2(7., 7.);
        s.spacing.interact_size.y = 29.;
        s.spacing.button_padding = vec2(9., 6.);
        s.spacing.menu_margin = egui::Margin::same(7);
        s.spacing.combo_width = 100.;
        s.spacing.slider_width = 112.;
        s.visuals.panel_fill = WHITE;
        s.visuals.window_fill = WHITE;
        s.visuals.window_corner_radius = egui::CornerRadius::same(9);
        s.visuals.window_stroke = Stroke::new(1.0_f32, DIVIDER);
        s.visuals.extreme_bg_color = WHITE;
        s.visuals.faint_bg_color = PAPER;
        s.visuals.selection.bg_fill = LIGHT;
        s.visuals.selection.stroke = Stroke::new(1.0_f32, BLUE);
        s.visuals.hyperlink_color = BLUE;
        let w = &mut s.visuals.widgets;
        for v in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            v.corner_radius = egui::CornerRadius::same(5);
            v.expansion = 0.;
            v.fg_stroke = Stroke::new(1.35_f32, INK);
            v.bg_stroke = Stroke::new(1.0_f32, DIVIDER);
            v.weak_bg_fill = PAPER;
            v.bg_fill = WHITE;
        }
        w.hovered.weak_bg_fill = LIGHT;
        w.hovered.bg_stroke = Stroke::new(1.0_f32, BLUE);
        w.inactive.bg_fill = Color::from_rgb(225, 232, 241);
        w.hovered.bg_fill = Color::from_rgb(194, 213, 242);
        w.active.bg_fill = LIGHT;
        w.active.weak_bg_fill = LIGHT;
        w.active.bg_stroke = Stroke::new(1.0_f32, BLUE);
        w.open.weak_bg_fill = LIGHT;
    })
}
pub fn outline(p: &egui::Painter, r: Rect, radius: u8, stroke: Stroke) {
    p.rect_stroke(r, radius, stroke, StrokeKind::Inside);
}
pub fn icon(p: &egui::Painter, rect: Rect, name: &str, color: Color) {
    let origin = rect.min;
    let size = rect.size().min_elem() / 24.;
    let pt = |x: f32, y: f32| origin + vec2(x, y) * size;
    let s = Stroke::new((1.85 * size).max(1.3), color);
    let path = |a: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            a.iter().map(|&(x, y)| pt(x, y)).collect(),
            s,
        ));
    };
    let circle = |x: f32, y: f32, r: f32| {
        p.circle_stroke(pt(x, y), r * size, s);
    };
    let line = |x1, y1, x2, y2| {
        p.line_segment([pt(x1, y1), pt(x2, y2)], s);
    };
    match name {
        "Show" | "Hide" => {
            path(&[
                (2., 12.),
                (5., 8.),
                (8., 6.),
                (12., 5.),
                (16., 6.),
                (19., 8.),
                (22., 12.),
                (19., 16.),
                (16., 18.),
                (12., 19.),
                (8., 18.),
                (5., 16.),
                (2., 12.),
            ]);
            circle(12., 12., 3.2);
            if name == "Hide" {
                line(3., 3., 21., 21.);
            }
        }
        "Locked" | "Unlocked" => {
            outline(p, Rect::from_min_max(pt(5., 10.), pt(19., 21.)), 2, s);
            path(&[
                (8., 10.),
                (8., 6.),
                (9., 4.),
                (12., 3.),
                (15., 4.),
                (16., 6.),
            ]);
            if name == "Locked" {
                line(16., 6., 16., 10.);
            }
            line(12., 14., 12., 17.);
        }
        "Pencil" => {
            path(&[
                (4., 16.),
                (17., 3.),
                (21., 7.),
                (8., 20.),
                (3., 21.),
                (4., 16.),
            ]);
            line(14., 6., 18., 10.);
        }
        "Previous" => path(&[(15., 5.), (8., 12.), (15., 19.)]),
        "Next" => path(&[(9., 5.), (16., 12.), (9., 19.)]),
        "Up" => path(&[(5., 15.), (12., 8.), (19., 15.)]),
        "Down" => path(&[(5., 9.), (12., 16.), (19., 9.)]),
        "Check" => path(&[(4., 12.), (10., 18.), (20., 6.)]),
        "History" => {
            path(&[(3., 5.), (3., 10.), (8., 10.)]);
            path(&[
                (3., 10.),
                (5., 6.),
                (8., 4.),
                (12., 3.),
                (16., 4.),
                (19., 6.),
                (21., 10.),
                (21., 14.),
                (19., 18.),
                (16., 20.),
                (12., 21.),
                (8., 20.),
                (5., 18.),
            ]);
            path(&[(12., 7.), (12., 12.), (16., 14.)]);
        }
        "Shopping" => {
            path(&[
                (2., 4.),
                (5., 4.),
                (8., 16.),
                (19., 16.),
                (22., 8.),
                (6., 8.),
            ]);
            circle(9., 20., 1.3);
            circle(18., 20., 1.3);
        }
        "Supplier" => {
            path(&[(4., 11.), (4., 21.), (20., 21.), (20., 11.)]);
            path(&[
                (2., 9.),
                (5., 3.),
                (19., 3.),
                (22., 9.),
                (22., 11.),
                (2., 11.),
                (2., 9.),
            ]);
            path(&[(9., 21.), (9., 15.), (15., 15.), (15., 21.)]);
            line(9., 4., 8., 10.);
            line(15., 4., 16., 10.);
        }
        "Costs" => {
            outline(p, Rect::from_min_max(pt(5., 3.), pt(19., 21.)), 2, s);
            line(8., 7., 16., 7.);
            for x in [8.5, 12., 15.5] {
                for y in [11., 14., 17.] {
                    p.circle_filled(pt(x, y), size * 1.1, color);
                }
            }
        }
        "Files" => {
            path(&[(8., 6.), (8., 2.), (20., 2.), (20., 18.), (16., 18.)]);
            outline(p, Rect::from_min_max(pt(4., 6.), pt(16., 22.)), 1, s);
            line(7., 11., 13., 11.);
            line(7., 15., 12., 15.);
        }
        "Camera" => {
            path(&[
                (2., 7.),
                (7., 7.),
                (9., 4.),
                (15., 4.),
                (17., 7.),
                (22., 7.),
                (22., 20.),
                (2., 20.),
                (2., 7.),
            ]);
            circle(12., 13., 4.);
        }
        "Tour" => {
            circle(12., 12., 9.);
            line(3., 12., 21., 12.);
            path(&[
                (12., 3.),
                (15., 7.),
                (16., 12.),
                (15., 17.),
                (12., 21.),
                (9., 17.),
                (8., 12.),
                (9., 7.),
                (12., 3.),
            ]);
        }
        "Visitor height" => {
            circle(8., 4.5, 2.5);
            path(&[
                (3., 13.),
                (3., 11.),
                (5., 9.),
                (11., 9.),
                (13., 11.),
                (13., 13.),
            ]);
            path(&[(6., 12.), (6., 22.)]);
            path(&[(10., 12.), (10., 22.)]);
            line(19., 2., 19., 22.);
            path(&[(16., 5.), (19., 2.), (22., 5.)]);
            path(&[(16., 19.), (19., 22.), (22., 19.)]);
        }
        "Attach image" => {
            path(&[
                (20., 11.),
                (11., 20.),
                (8.7, 21.5),
                (5.5, 21.5),
                (3., 20.),
                (1.8, 17.5),
                (2., 14.6),
                (3.3, 12.5),
                (13., 2.8),
                (15.3, 1.9),
                (17.6, 2.4),
                (19., 4.),
                (19.2, 6.1),
                (18.3, 8.),
                (9., 17.3),
                (7.5, 17.7),
                (6.2, 16.9),
                (6., 15.4),
                (6.7, 14.4),
                (15., 6.),
            ]);
        }
        "Remove image" => {
            line(5., 5., 19., 19.);
            line(5., 19., 19., 5.);
        }
        "brand" => {
            path(&[
                (2., 10.),
                (12., 2.),
                (22., 10.),
                (22., 21.),
                (14., 21.),
                (14., 13.),
                (9., 13.),
                (9., 21.),
                (2., 21.),
                (2., 10.),
            ]);
            line(2., 10., 9., 13.);
            line(14., 13., 22., 10.);
            line(12., 2., 12., 8.);
        }
        "Rectangle selection" => {
            path(&[(7., 3.), (3., 3.), (3., 7.)]);
            path(&[(17., 3.), (21., 3.), (21., 7.)]);
            path(&[(3., 17.), (3., 21.), (7., 21.)]);
            line(10., 3., 14., 3.);
            line(3., 10., 3., 14.);
            line(21., 10., 21., 13.);
            line(10., 21., 13., 21.);
            path(&[(12., 11.), (22., 16.), (18., 17.), (17., 21.), (12., 11.)]);
        }
        "Select" => path(&[
            (4., 3.),
            (20., 12.),
            (13., 13.),
            (17., 20.),
            (14., 22.),
            (10., 15.),
            (6., 20.),
            (4., 3.),
        ]),
        "Wall" => {
            path(&[
                (3., 20.),
                (3., 4.),
                (21., 4.),
                (21., 9.),
                (8., 9.),
                (8., 20.),
                (3., 20.),
            ]);
            line(5., 6., 8., 9.)
        }
        "Room" => {
            outline(p, Rect::from_min_max(pt(3., 4.), pt(21., 20.)), 1, s);
            path(&[(9., 4.), (9., 11.), (3., 11.)]);
            line(14., 20., 14., 14.)
        }
        "Door" => {
            path(&[(3., 21.), (3., 3.), (17., 3.), (17., 21.)]);
            line(1., 21., 22., 21.);
            line(12., 12., 14., 12.);
            line(8., 3., 8., 21.)
        }
        "Window" => {
            outline(p, Rect::from_min_max(pt(3., 3.), pt(21., 21.)), 1, s);
            line(12., 4., 12., 20.);
            line(3., 11., 21., 11.)
        }
        "Measure" => {
            path(&[(2., 16.), (16., 2.), (22., 8.), (8., 22.), (2., 16.)]);
            for i in [6., 10., 14.] {
                line(i, 18. - i, i + 2.6, 20.6 - i)
            }
        }
        "Floor" => {
            path(&[
                (3., 9.),
                (11., 3.),
                (21., 8.),
                (18., 19.),
                (6., 21.),
                (3., 9.),
            ]);
            for (x, y) in [(3., 9.), (11., 3.), (21., 8.), (18., 19.), (6., 21.)] {
                p.circle_filled(pt(x, y), 2.3 * size, color);
            }
        }
        "Text" => {
            path(&[(4., 8.), (4., 4.), (20., 4.), (20., 8.)]);
            line(12., 4., 12., 21.);
            line(8., 21., 16., 21.)
        }
        "Save" => {
            path(&[
                (4., 3.),
                (16., 3.),
                (21., 8.),
                (21., 21.),
                (4., 21.),
                (4., 3.),
            ]);
            path(&[(8., 3.), (8., 10.), (16., 10.), (16., 3.)]);
            path(&[(8., 21.), (8., 14.), (17., 14.), (17., 21.)])
        }
        "Export" => {
            path(&[(4., 14.), (4., 21.), (20., 21.), (20., 14.)]);
            line(12., 16., 12., 3.);
            path(&[(6., 9.), (12., 3.), (18., 9.)])
        }
        "Undo" | "Redo" => {
            let sign = if name == "Undo" { 1. } else { -1. };
            let x = |n: f32| 12. + sign * n;
            path(&[(x(-3.), 3.), (x(-9.), 9.), (x(-3.), 15.)]);
            path(&[
                (x(-9.), 9.),
                (x(4.), 9.),
                (x(8.), 12.),
                (x(8.), 16.),
                (x(5.), 19.),
                (x(0.), 19.),
            ])
        }
        "Search" => {
            circle(10., 10., 6.6);
            line(15., 15., 21., 21.)
        }
        "Fit" => {
            for i in [-1., 1.] {
                for j in [-1., 1.] {
                    path(&[
                        (12. + i * 3., 12. + j * 9.),
                        (12. + i * 9., 12. + j * 9.),
                        (12. + i * 9., 12. + j * 3.),
                    ])
                }
            }
        }
        "Add" | "Minus" => {
            line(4., 12., 20., 12.);
            if name == "Add" {
                line(12., 4., 12., 20.)
            }
        }
        "Assistant" => {
            path(&[
                (10., 3.),
                (12.5, 10.),
                (20., 12.),
                (12.5, 14.),
                (10., 21.),
                (8., 14.),
                (1., 12.),
                (8., 10.),
                (10., 3.),
            ]);
            line(19., 2., 19., 8.);
            line(16., 5., 22., 5.)
        }
        "Layers" => {
            path(&[(2., 8.), (12., 3.), (22., 8.), (12., 13.), (2., 8.)]);
            for y in [12., 16.] {
                path(&[(2., y), (12., y + 5.), (22., y)])
            }
        }
        "Plan" | "Split" | "3D" | "Panel" => {
            if name == "3D" {
                path(&[
                    (3., 7.),
                    (12., 2.),
                    (21., 7.),
                    (21., 17.),
                    (12., 22.),
                    (3., 17.),
                    (3., 7.),
                    (12., 12.),
                    (21., 7.),
                ]);
                line(12., 12., 12., 22.)
            } else {
                outline(p, Rect::from_min_max(pt(2., 4.), pt(22., 20.)), 2, s);
                let x = if name == "Panel" { 8. } else { 12. };
                line(x, 4., x, 20.);
                if name == "Plan" {
                    line(2., 11., 12., 11.);
                    line(12., 15., 22., 15.)
                }
            }
        }
        "Sun" => {
            circle(12., 12., 4.5);
            for k in 0..8 {
                let (x, y) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                line(12. + x * 7., 12. + y * 7., 12. + x * 11., 12. + y * 11.)
            }
        }
        "Close" => {
            line(5., 5., 19., 19.);
            line(5., 19., 19., 5.)
        }
        "Help" => {
            circle(12., 12., 9.);
            path(&[
                (9., 9.),
                (10., 7.),
                (14., 7.),
                (15., 9.),
                (14., 11.),
                (12., 12.),
                (12., 14.),
            ]);
            p.circle_filled(pt(12., 17.), size * 1.1, color);
        }
        _ => (),
    }
}
pub fn control(ui: &mut Ui, name: &str, label: &str, on: bool, dark: bool) -> egui::Response {
    let label = tr(label);
    let font = bold(14.);
    let pad = if name.is_empty() {
        ui.spacing().button_padding.x + 1.
    } else {
        10.
    };
    let w = if label.is_empty() {
        30.
    } else {
        let text = ui
            .painter()
            .layout_no_wrap(label.to_string(), font.clone(), INK);
        text.size().x + if name.is_empty() { pad * 2. } else { 41. }
    };
    let (r, response) = ui.allocate_exact_size(vec2(w, 31.), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            on,
            if label.is_empty() { tr(name) } else { label },
        )
    });
    let focus = response.hovered() || response.has_focus();
    let (fill, fg) = if dark {
        if on {
            (WHITE, NAVY)
        } else {
            (
                if focus {
                    Color::from_rgb(55, 78, 107)
                } else {
                    Color::TRANSPARENT
                },
                WHITE,
            )
        }
    } else if on {
        (BLUE, WHITE)
    } else if focus {
        (LIGHT, BLUE)
    } else {
        (Color::TRANSPARENT, INK)
    };
    ui.painter().rect_filled(r, 5, fill);
    if response.has_focus() {
        outline(
            ui.painter(),
            r.expand(1.),
            5,
            Stroke::new(1.7_f32, if dark { WHITE } else { BLUE }),
        )
    }
    if !name.is_empty() {
        icon(
            ui.painter(),
            Rect::from_center_size(
                pos2(
                    r.left() + if label.is_empty() { 15. } else { 17. },
                    r.center().y,
                ),
                Vec2::splat(18.),
            ),
            name,
            fg,
        )
    }
    if !label.is_empty() {
        ui.painter().text(
            pos2(r.right() - pad, r.center().y),
            Align2::RIGHT_CENTER,
            label,
            font,
            fg,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
pub fn primary(ui: &mut Ui, label: &str) -> egui::Response {
    let response = ui.add(
        egui::Button::new(RichText::new(tr(label)).font(bold(14.)).color(WHITE))
            .fill(BLUE)
            .stroke(Stroke::NONE)
            .min_size(vec2(68., 32.)),
    );
    // Keep keyboard focus visible even at the edge of a scroll area.
    if response.has_focus() {
        outline(
            ui.painter(),
            response.rect.shrink(2.),
            4,
            Stroke::new(1.5_f32, WHITE),
        );
    }
    response
}
pub fn area(ui: &mut Ui, id: impl std::hash::Hash, r: Rect) -> Ui {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child
}
pub fn note_box(ui: &mut Ui, text: impl AsRef<str>) {
    egui::Frame::new()
        .fill(LIGHT)
        .inner_margin(10)
        .corner_radius(5)
        .show(ui, |ui| {
            ui.label(RichText::new(tr(text.as_ref())).color(INK).size(13.5));
        });
}
