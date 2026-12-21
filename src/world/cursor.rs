//! Some Linux themes (including Adwaita) alias "move" to the default arrow.
//! Keep egui's move intent, but give the window a native four-way pointer.
use super::*;
use bevy::window::{CursorIcon, CustomCursor, CustomCursorImage, PrimaryWindow};
use bevy_egui::{EguiOutput, egui};
use std::sync::LazyLock;

// Match larger accessibility pointers as well as HiDPI displays.
static POINTER_SIZE: LazyLock<u16> = LazyLock::new(|| {
    std::env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(32)
        .max(32)
});

pub(super) fn move_pointer(
    output: Single<&EguiOutput, With<PrimaryEguiContext>>,
    editor: Res<Editor>,
    mut windows: Query<(&Window, &mut CursorIcon), With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut icons: Local<HashMap<u16, CursorIcon>>,
) {
    if output.platform_output.cursor_icon != egui::CursorIcon::Move {
        return;
    }
    let Ok((window, mut cursor)) = windows.single_mut() else {
        return;
    };
    let size = (f32::from(*POINTER_SIZE) * window.scale_factor())
        .round()
        .clamp(24., 128.) as u16;
    let icon = icons.entry(size).or_insert_with(|| {
        let image = Image::new(
            Extent3d {
                width: size.into(),
                height: size.into(),
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            arrow_pixels(size, editor.display == "X11"),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD,
        );
        CursorIcon::Custom(CustomCursor::Image(CustomCursorImage {
            handle: images.add(image),
            hotspot: (size / 2, size / 2),
            ..default()
        }))
    });
    if *cursor != *icon {
        *cursor = icon.clone();
    }
}

fn arrow_pixels(size: u16, premultiply: bool) -> Vec<u8> {
    // Sample one arm in a 32-point square and reflect it onto all four
    // axes. A white shaft and navy outline stay visible on light and dark
    // surfaces. Average 4 × 4 samples per pixel for the diagonal tips.
    const SAMPLES: u16 = 4;
    const COUNT: u16 = SAMPLES * SAMPLES;
    let step = 32. / f32::from(size * SAMPLES);
    let distance =
        |p: u16, sample: u16| ((f32::from(p * SAMPLES + sample) + 0.5) * step - 16.).abs();
    let mut pixels = Vec::with_capacity(usize::from(size).pow(2) * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut filled, mut white) = (0, 0);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let (u, v) = (distance(x, sx), distance(y, sy));
                    let (along, across) = (u.max(v), u.min(v));
                    let inside = |shaft, shoulder, tip| {
                        if along < shoulder {
                            across < shaft
                        } else {
                            along + across < tip
                        }
                    };
                    filled += u16::from(inside(3., 8.5, 15.25));
                    white += u16::from(inside(1.75, 9.75, 13.5));
                }
            }
            // Winit 0.30 writes Xcursor's premultiplied pixels verbatim.
            // Its Wayland backend does the multiplication itself.
            let divisor = if premultiply { COUNT } else { filled.max(1) };
            let channel = |ink: u16| ((ink * (filled - white) + 255 * white) / divisor) as u8;
            pixels.extend([
                channel(15),
                channel(37),
                channel(69),
                (255 * filled / COUNT) as u8,
            ]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_has_a_solid_centre_and_matching_edges_on_both_displays() {
        for size in [32, 40, 48, 64, 96, 128] {
            let x11 = arrow_pixels(size, true);
            let wayland = arrow_pixels(size, false);
            let centre = usize::from(size) / 2;
            let hot = (centre * usize::from(size) + centre) * 4;
            assert_eq!(x11.len(), usize::from(size).pow(2) * 4);
            assert_eq!(&x11[hot..hot + 4], &[255; 4]);
            assert_eq!(&x11[..4], &[0; 4]);
            for (a, b) in x11.chunks_exact(4).zip(wayland.chunks_exact(4)) {
                assert_eq!(a[3], b[3]);
                for c in 0..3 {
                    let premultiplied = (u16::from(b[c]) * u16::from(b[3]) / 255) as u8;
                    assert!(a[c].abs_diff(premultiplied) <= 1);
                }
            }
        }
    }
}
