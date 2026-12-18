//! A short bilateral filter for low-sample ambient and area-light noise.
//! Weight by colour distance as well as position so a frame, window or tile
//! edge cannot bleed into a contrasting neighbour.
use super::media::{Media, Progress, Settings};
use crate::Result;
use rayon::prelude::*;

pub(super) fn smooth(source: Vec<u8>, cfg: Settings, progress: &Progress) -> Result<Vec<u8>> {
    if cfg.samples == 1 {
        return Ok(source);
    }
    let w = cfg.width as usize;
    let h = cfg.height as usize;
    let span = 3. * (57. / (cfg.samples as f32).sqrt()).clamp(7., 38.).powi(2);
    let mut buffer = vec![0; source.len()];
    buffer
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .try_for_each(|(y, row)| -> Result<()> {
            progress.check()?;
            for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                let idx = (y * w + x) * 4;
                let central = &source[idx..idx + 3];
                let mut weight = 0.;
                let mut total = [0.; 3];
                for dy in -1isize..=1 {
                    let ny = y.saturating_add_signed(dy).min(h - 1);
                    for dx in -1isize..=1 {
                        let nx = if cfg.media == Media::Panorama {
                            (x as isize + dx).rem_euclid(w as isize) as usize
                        } else {
                            x.saturating_add_signed(dx).min(w - 1)
                        };
                        let index = (ny * w + nx) * 4;
                        let rgb = &source[index..index + 3];
                        let error = (0..3)
                            .map(|k| (central[k] as f32 - rgb[k] as f32).powi(2))
                            .sum::<f32>();
                        let spatial = (2 - dx.abs()) * (2 - dy.abs());
                        let k = spatial as f32 * (1. - error / span).max(0.).powi(2);
                        for i in 0..3 {
                            total[i] += rgb[i] as f32 * k;
                        }
                        weight += k;
                    }
                }
                for i in 0..3 {
                    pixel[i] = (total[i] / weight).round() as u8;
                }
                pixel[3] = 255;
            }
            Ok(())
        })?;
    Ok(buffer)
}

#[test]
fn smoothing_keeps_edges_and_wraps_only_in_panoramas() {
    let cfg = Settings {
        width: 64,
        height: 32,
        samples: 4,
        ..Settings::default()
    };
    let raw: Vec<u8> = (0..64 * 32)
        .flat_map(|i| {
            let v = match i % 64 {
                0 => 118,
                1..=28 => 110,
                29..=62 => 2,
                _ => 100,
            };
            [v, v, v, 255]
        })
        .collect();
    let progress = Progress::default();
    let image = smooth(raw.clone(), cfg, &progress).unwrap();
    assert!(image[0] < 118 && image[0] > 110);
    assert_eq!(image[4 * 28], 110);
    assert_eq!(image[4 * 29], 2);
    assert_eq!(image[4 * 63], 100);
    let panoramic = smooth(
        raw,
        Settings {
            media: Media::Panorama,
            ..cfg
        },
        &progress,
    )
    .unwrap();
    assert!(panoramic[0] < image[0] && panoramic[4 * 63] > 100);
}
