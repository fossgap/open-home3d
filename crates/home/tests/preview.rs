use home_model::{Project, render::*};

#[test]
fn one_frame_uses_the_export_path_and_checks_the_camera_track() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frame.png");
    let p = Project::duplex();
    let shots = &p.levels[0].shots;
    let first = shots[0];
    let last = *shots.last().unwrap();
    let cfg = Settings {
        width: 128,
        height: 72,
        samples: 4,
        device: RenderDevice::Cpu,
        all_levels: true,
        ..Default::default()
    };
    let exact = |shot, cfg| {
        capture(&p, 0, shot, cfg, &path, &Progress::default()).unwrap();
        image::open(&path).unwrap().to_rgba8()
    };
    let frame = |cfg, num| {
        let progress = Progress::default();
        let image = render_frame(&p, 0, first, cfg, num, &progress).unwrap();
        assert_eq!(progress.fraction(), 1.);
        assert_eq!(progress.backend(), "CPU");
        image
    };
    assert_eq!(frame(cfg, 0), exact(first, cfg));
    let panorama = Settings {
        media: Media::Panorama,
        height: 64,
        ..cfg
    };
    assert_eq!(frame(panorama, 0), exact(first, panorama));
    let movie = Settings {
        media: Media::Movie,
        seconds: 1,
        fps: 7,
        ..cfg
    };
    assert_eq!(frame(movie, 0), exact(first, cfg));
    assert_ne!(frame(movie, 3), frame(movie, 0));
    assert_eq!(frame(movie, 6), exact(last, cfg));
    assert!(render_frame(&p, 0, first, movie, 7, &Progress::default()).is_err());
    let cancelled = Progress::default();
    cancelled.cancel();
    assert!(render_frame(&p, 0, first, cfg, 0, &cancelled).is_err());
}
