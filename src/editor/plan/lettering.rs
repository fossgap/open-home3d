use super::*;
use egui::{
    Align,
    epaint::TextShape,
    text::{LayoutJob, TextFormat},
};

/// Return the exact local box for pointer tests. A label's insertion point
/// remains fixed while its type, alignment and direction change.
pub(super) fn draw(p: &Painter, at: Pos2, text: &str, style: &LabelStyle, selected: bool) -> Rect {
    let ink = rgb(style.color);
    let font = label_font(p.ctx(), style);
    let em = font.size;
    let align = match style.align {
        LabelAlign::Left => Align::Min,
        LabelAlign::Center => Align::Center,
        LabelAlign::Right => Align::Max,
    };
    let mut format = TextFormat::simple(font, ink);
    if style.underline {
        format.underline = Stroke::new((em * 0.055).max(1.), ink);
    }
    let mut job = LayoutJob::simple_format(text.to_owned(), format);
    job.halign = align;
    let g = p.layout_job(job);
    let anchor = Align2([align, Align::Center]);
    let rect = anchor.anchor_size(at, g.size());
    let bounds = rect.expand2(vec2(em * 0.3, em * 0.12));
    let angle = style.angle.to_radians() as f32;
    let transform = egui::emath::Rot2::from_angle(angle);
    let corners = [
        bounds.left_top(),
        bounds.right_top(),
        bounds.right_bottom(),
        bounds.left_bottom(),
    ]
    .map(|pt| at + transform * (pt - at));
    if let Some(background) = style.background {
        p.add(Shape::convex_polygon(
            corners.to_vec(),
            rgb(background),
            Stroke::NONE,
        ));
    }
    let pos = rect.min - g.rect.min.to_vec2();
    p.add(TextShape::new(pos, g, ink).with_angle_and_anchor(angle, anchor));
    if selected {
        p.add(Shape::closed_line(
            corners.to_vec(),
            Stroke::new(1.5_f32, BLUE),
        ));
    }
    bounds.translate(-at.to_vec2())
}
