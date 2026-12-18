#![cfg(feature = "gpu")]
use home_model::{render::*, *};
use std::fs;

#[test]
#[ignore = "needs a Vulkan compute device, software is sufficient"]
fn vulkan_traces_tiled_views_and_stops_before_publishing() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::example();
    let path = dir.path().join("view.png");
    let run = |cfg: Settings| {
        let progress = Progress::default();
        capture(
            &p,
            0,
            cfg.default_shot(&p, &p.levels[0]),
            cfg,
            &path,
            &progress,
        )
        .unwrap();
        assert_eq!(progress.fraction(), 1.);
        if cfg.device == RenderDevice::Gpu {
            assert!(progress.backend().starts_with("Vulkan"));
        }
        image::open(&path).unwrap().to_rgb8()
    };
    for media in [Media::Still, Media::Panorama] {
        let cfg = Settings {
            width: 324,
            height: if media == Media::Panorama { 162 } else { 182 },
            samples: 1,
            media,
            device: RenderDevice::Cpu,
            ..Default::default()
        };
        let cpu = run(cfg);
        let gpu = run(Settings {
            device: RenderDevice::Gpu,
            ..cfg
        });
        let err = cpu
            .as_raw()
            .iter()
            .zip(gpu.as_raw())
            .map(|(&c, &g)| c.abs_diff(g) as f32)
            .sum::<f32>()
            / (gpu.as_raw().len() as f32);
        assert!(err < 1., "{media:?} colour difference {err}");
    }
    let cfg = Settings {
        width: 128,
        height: 72,
        samples: 7,
        device: RenderDevice::Gpu,
        ..Default::default()
    };
    let interior = dir.path().join("inside.png");
    let shot = scene::Shot {
        pose: cfg.entrance(&p, &p.levels[0]),
        cutaway: false,
    };
    let draw = |device| {
        capture(
            &p,
            0,
            shot,
            Settings { device, ..cfg },
            &interior,
            &Progress::default(),
        )
        .unwrap();
        image::open(&interior).unwrap().to_rgb8()
    };
    let cpu = draw(RenderDevice::Cpu);
    let gpu = draw(RenderDevice::Gpu);
    let delta = cpu
        .as_raw()
        .iter()
        .zip(gpu.as_raw())
        .map(|(&c, &g)| c.abs_diff(g) as f32)
        .sum::<f32>()
        / (gpu.as_raw().len() as f32);
    assert!(delta < 6., "Diffuse lighting colour difference {delta}");
    let image = run(cfg);
    assert_eq!(image, run(cfg));
    assert_ne!(image[(0, 0)], image[(64, 36)]);
    let before = fs::read(&path).unwrap();
    let cfg = Settings {
        width: 1920,
        height: 1080,
        samples: 128,
        ..cfg
    };
    let progress = Progress::default();
    let outcome = std::thread::scope(|s| {
        let task = s.spawn(|| {
            capture(
                &p,
                0,
                cfg.default_shot(&p, &p.levels[0]),
                cfg,
                &path,
                &progress,
            )
        });
        let start = std::time::Instant::now();
        while progress.fraction() == 0. && !task.is_finished() && start.elapsed().as_secs() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        progress.cancel();
        task.join().unwrap()
    });
    assert!(progress.fraction() > 0. && progress.fraction() < 1.);
    assert!(outcome.unwrap_err().contains("cancelled"));
    assert_eq!(before, fs::read(&path).unwrap());
}
