//! Furniture grips use the same local axes for drawing, picking and resizing.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Grip {
    Turn,
    Left,
    Right,
    Top,
    Bottom,
    Corner,
}

impl Grip {
    fn direction(self) -> Point {
        match self {
            Self::Left => pt(-1., 0.),
            Self::Right => pt(1., 0.),
            Self::Turn | Self::Top => pt(0., -1.),
            Self::Bottom => pt(0., 1.),
            Self::Corner => pt(1., 1.),
        }
    }

    pub(super) fn resize_cursor(self, angle: f64) -> CursorIcon {
        let degrees = angle + self.direction().to_angle().to_degrees();
        match (degrees.rem_euclid(180.) / 45.).round() as i32 {
            1 => CursorIcon::ResizeNwSe,
            2 => CursorIcon::ResizeVertical,
            3 => CursorIcon::ResizeNeSw,
            _ => CursorIcon::ResizeHorizontal,
        }
    }

    pub(super) fn resize(self, item: &mut Item, motion: Point, grid: f64) {
        // Work from the press, including any offset within the hit target.
        // Project before snapping so a sideways drag never leaks into depth.
        let angle = item.angle.to_radians();
        let direction = self.direction();
        let mut change = rotate(motion, -angle) * direction;
        if self == Self::Corner {
            // The original corner scales both dimensions about the centre.
            change *= 2.;
        }
        let dimension = |old: f64, delta: f64| {
            if delta.abs() < grid * 0.5 {
                old
            } else {
                (((old + delta) / grid).round() * grid).max(10.)
            }
        };
        let old = pt(item.width, item.depth);
        item.width = dimension(old.x, change.x);
        item.depth = dimension(old.y, change.y);
        if self != Self::Corner {
            // Translate by half the actual size change to pin the far edge,
            // including when the pointer goes past the minimum size.
            let delta = pt(item.width, item.depth) - old;
            item.pos += rotate(direction * delta * 0.5, angle);
        }
    }
}

pub(super) struct Handle {
    pub grip: Grip,
    pub base: Pos2,
    pub at: Pos2,
}

pub(super) fn furniture_handles(item: &Item, map: Map) -> [Handle; 6] {
    use Grip::*;
    let half = pt(item.width, item.depth) * 0.5;
    let px = 1. / f64::from(map.k);
    // Keep the centre available for moving even at overview zoom. Short
    // stems connect any offset grips to the true selection outline.
    let extent = half.max(Point::splat(13. * px));
    let screen = |v| map.to_px(item.pos + rotate(v, item.angle.to_radians()));
    [Turn, Left, Right, Top, Bottom, Corner].map(|grip| {
        let direction = grip.direction();
        let mut tip = extent * direction;
        if grip == Turn {
            tip.y -= 25. * px;
        }
        Handle {
            grip,
            base: screen(half * direction),
            at: screen(tip),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Grip::*;

    #[test]
    fn cursors_follow_the_edge_normal_at_any_heading() {
        use CursorIcon::*;
        for (angle, width, depth) in [
            (0., ResizeHorizontal, ResizeVertical),
            (-90., ResizeVertical, ResizeHorizontal),
            (32., ResizeNwSe, ResizeNeSw),
            (-45., ResizeNeSw, ResizeNwSe),
            (180., ResizeHorizontal, ResizeVertical),
        ] {
            for grip in [Left, Right] {
                assert_eq!(grip.resize_cursor(angle), width);
            }
            for grip in [Top, Bottom] {
                assert_eq!(grip.resize_cursor(angle), depth);
            }
        }
    }

    #[test]
    fn opposite_edge_stays_fixed_even_when_dragging_past_it() {
        let mut original = make("sofa", 2, pt(213., 407.)).unwrap();
        original.width = 1200.;
        original.depth = 835.;
        original.angle = 37.;
        let angle = original.angle.to_radians();
        let corners = original.points();
        for (side, fixed, motion, size) in [
            (Left, [1, 2], pt(-226., 315.), (1450., 835.)),
            (Right, [0, 3], pt(-2000., 0.), (10., 835.)),
            (Top, [2, 3], pt(400., 122.), (1200., 700.)),
            (Bottom, [0, 1], pt(-80., 103.), (1200., 950.)),
        ] {
            let mut item = original.clone();
            side.resize(&mut item, rotate(motion, angle), 50.);
            assert_eq!((item.width, item.depth), size);
            for k in fixed {
                assert!(item.points()[k].distance(corners[k]) < 1e-8);
            }
        }
        let mut item = original.clone();
        Bottom.resize(&mut item, rotate(pt(750., 0.), angle), 50.);
        assert_eq!(item, original);
        Corner.resize(&mut item, rotate(pt(110., -90.), angle), 50.);
        assert_eq!(item.pos, original.pos);
        assert_eq!((item.width, item.depth), (1400., 650.));
    }
}
