use home_model::{render::*, scene::*, *};
use std::fs;

#[test]
fn ambient_day_light_night_panorama_and_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("view.png");
    let mut p = Project::example();
    let cfg = Settings {
        width: 192,
        height: 108,
        samples: 3,
        ..Settings::default()
    };
    let shot = cfg.default_shot(&p, &p.levels[0]);
    let progress = Progress::default();
    capture(&p, 0, shot, cfg, &file, &progress).unwrap();
    assert_eq!(progress.fraction(), 1.);
    let original = fs::read(&file).unwrap();
    assert!(capture_checked(&p, 0, shot, cfg, &file, &progress, false).is_err());
    assert_eq!(original, fs::read(&file).unwrap());
    let day = image::open(&file).unwrap().to_rgb8();
    assert_eq!(day.dimensions(), (192, 108));
    assert_ne!(day[(72, 48)], day[(0, 0)]);
    let avg = |img: &image::RgbImage| {
        img.as_raw().iter().map(|&v| v as f64).sum::<f64>() / img.as_raw().len() as f64
    };
    p.sun.hour = 0.;
    capture(&p, 0, shot, cfg, &file, &progress).unwrap();
    let night = image::open(&file).unwrap().to_rgb8();
    assert!(avg(&day) > avg(&night) + 40.);
    let pano = Settings {
        media: Media::Panorama,
        height: 96,
        ..cfg
    };
    capture(
        &p,
        0,
        pano.default_shot(&p, &p.levels[0]),
        pano,
        &file,
        &progress,
    )
    .unwrap();
    assert_eq!(
        image::open(&file).unwrap().to_rgb8().dimensions(),
        (192, 96)
    );
    let before = fs::read(&file).unwrap();
    progress.cancel();
    assert!(capture(&p, 0, shot, cfg, &file, &progress).is_err());
    assert_eq!(fs::read(file).unwrap(), before);
}
#[test]
fn camera_views_persist_and_interpolate() {
    let mut p = Project::prototype();
    let a = Shot {
        pose: CameraPose::walk(
            pt(1900., 1560.),
            std::f32::consts::FRAC_PI_2,
            0.,
            false,
            &p.levels[0],
        ),
        cutaway: false,
    };
    let b = Shot {
        pose: CameraPose::walk(
            pt(6340., 1560.),
            -std::f32::consts::FRAC_PI_2,
            0.,
            false,
            &p.levels[0],
        ),
        cutaway: false,
    };
    let between = tween(a, b, 0.5);
    assert!(between.pose.valid());
    assert!((between.pose.eye.x - 4.12).abs() < 0.00001);
    p.levels[0].shots = vec![a, b];
    assert_eq!(
        storage::decode(std::io::Cursor::new(storage::bytes(&p).unwrap())).unwrap(),
        p
    );
    p.levels[0].shots[0].pose.target = a.pose.eye;
    assert!(p.validate().is_err())
}
#[test]
#[ignore = "needs local FFmpeg and ffprobe"]
fn movie_through_a_door() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Walk.mp4");
    let mut p = Project::prototype();
    for x in [2200., 4200., 5600.] {
        let pose = CameraPose::walk(
            pt(x, 1560.),
            std::f32::consts::FRAC_PI_2,
            0.,
            false,
            &p.levels[0],
        );
        p.levels[0].shots.push(Shot {
            pose,
            cutaway: false,
        })
    }
    let cfg = Settings {
        media: Media::Movie,
        device: RenderDevice::Cpu,
        width: 320,
        height: 180,
        samples: 1,
        seconds: 2,
        fps: 12,
        resume: false,
        all_levels: false,
    };
    capture(
        &p,
        0,
        p.levels[0].shots[0],
        cfg,
        &path,
        &Progress::default(),
    )
    .unwrap();
    let probe = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,nb_frames,width,height",
            "-of",
            "json",
        ])
        .arg(&path)
        .output()
        .unwrap();
    let info: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let stream = &info["streams"][0];
    assert!(matches!(
        stream["codec_name"].as_str(),
        Some("h264" | "av1")
    ));
    assert_eq!(stream["nb_frames"], "24");
    assert_eq!(stream["width"], 320);
    assert_eq!(stream["height"], 180);
}

#[test]
fn edit_reuses_only_unchanged_meshes() {
    let mut p = Project::example();
    let before = p.levels[0].clone();
    let first = Scene::build(&p, 0);
    let id = before.items[1].id;
    let generations: std::collections::BTreeSet<_> =
        first.parts.iter().map(|s| s.generation).collect();
    Command::Move {
        id,
        delta: pt(250., 0.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let next = Scene::update(&p, 0, Some((before, first)));
    let full = Scene::build(&p, 0);
    assert_eq!(next.parts.len(), full.parts.len());
    for (a, b) in next.parts.iter().zip(full.parts) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.vertices, b.vertices);
        assert_eq!(a.id != id, generations.contains(&a.generation));
    }
    let old = p.levels[0].clone();
    p.levels[0].layers[1].hidden = true;
    let hidden = Scene::update(&p, 0, Some((old, next)));
    assert!(
        hidden
            .parts
            .iter()
            .all(|s| p.levels[0].item(s.id).is_none())
    );
}
#[test]
fn calendar_sunrise_orientation_and_seasons() {
    let mut sun = Sun {
        latitude: 0.,
        longitude: 0.,
        hour: 12.,
        ..Default::default()
    };
    sun.set_date(2024, 2, 29);
    assert_eq!((sun.day, sun.date(), sun.days()), (60, (2, 29), 366));
    sun.set_date(2100, 2, 29);
    assert_eq!((sun.day, sun.date(), sun.days()), (59, (2, 28), 365));
    sun.set_date(2026, 3, 20);
    assert!(sun.direction()[1] > 0.998);
    sun.hour = 6.;
    assert!(sun.direction()[0] > 0.99);
    sun.north = 90.;
    assert!(sun.direction()[2] > 0.99);
    sun.north = 0.;
    sun.hour = 12.;
    sun.latitude = 48.86;
    sun.set_date(2026, 6, 21);
    let summer = sun.direction()[1].asin().to_degrees();
    sun.set_date(2026, 12, 21);
    let winter = sun.direction()[1].asin().to_degrees();
    assert!((summer - 64.6).abs() < 0.3 && (winter - 17.7).abs() < 0.3);
    sun.longitude = 180.;
    assert!(sun.direction()[1] < 0.);
}
#[test]
fn lights_respect_dimming_colours_hidden_layers_and_offsets() {
    let mut p = Project::blank();
    p.add_item(0, "lamp", pt(1000., 2000.)).unwrap();
    let mut settings = LampSettings {
        color: [255, 0, 0],
        power: 50,
    };
    p.levels[0].items[0].lamp = Some(settings);
    p.levels[0].elevation = 3000.;
    let s = Scene::all_levels(&p);
    assert_eq!(s.lights[0].radiance().to_array(), [0.5, 0., 0.]);
    assert!(s.lights[0].position.y > 4.);
    p.levels[0].layers[1].hidden = true;
    assert!(Scene::all_levels(&p).lights.is_empty());
    p.levels[0].layers[1].hidden = false;
    settings.power = 0;
    p.levels[0].items[0].lamp = Some(settings);
    assert!(Scene::build(&p, 0).lights.is_empty());
}

#[test]
fn distant_models_preserve_origin_and_scale_without_touching_exports() {
    let p = Project::blank();
    for kind in ["chair", "dining", "desk", "stool", "coffee", "bed"] {
        let mut item = make(kind, 1, pt(1300., 2700.)).unwrap();
        item.elevation = 173.;
        item.angle = 90.;
        let full = furniture_mesh(&item, &p).0;
        let small = distant_furniture(&item, &p).unwrap();
        assert!(small.triangle_count() < full.triangle_count(), "{kind}");
        let (lo, hi) = full.bounds();
        let (a, b) = small.bounds();
        assert!(
            a.distance(lo) < 0.02 && b.distance(hi) < 0.02,
            "{kind} {a:?} {b:?} {lo:?} {hi:?}"
        );
        assert_eq!(small.id, item.id);
        assert_eq!(full.vertices, furniture_mesh(&item, &p).0.vertices);
    }
}

#[test]
fn glass_and_frame_have_one_cutaway_rule() {
    let p = Project::example();
    let scene = Scene::build(&p, 0);
    let mut checked = 0;
    for glass in scene.parts.iter().filter(|p| p.role.is_glass()) {
        let frame = scene
            .parts
            .iter()
            .find(|f| f.id == glass.id && !f.role.is_glass())
            .unwrap();
        let normal = frame
            .role
            .exterior()
            .expect("windows in the example are exterior");
        let eye = glam::vec3(normal.x, 0., normal.y);
        assert!(glass.visible(eye, false));
        assert!(glass.visible(-eye, true));
        assert!(!glass.visible(eye, true));
        assert_eq!(frame.visible(eye, true), glass.visible(eye, true));
        checked += 1;
    }
    assert!(checked >= 3);
}

#[test]
fn shared_wall_takes_room_specific_paint_without_filling_the_doorway() {
    let home = Project::prototype();
    let w = &home.levels[0].walls[6];
    let room = home.levels[0]
        .rooms
        .iter()
        .find(|r| r.name == "Bedroom")
        .unwrap();
    assert_eq!(w.room_side(room), WallSide::Left);
    let palette = assistant::suggest(&home, 0, "Paint the bedroom walls blue", 0, None).unwrap();
    let split = home.preview(0, &palette).unwrap();
    let wall = split.levels[0].wall(w.id).unwrap();
    let changed = split.levels[0].room(room.id).unwrap().wall_finish(wall);
    assert_ne!(changed.color, w.surface.color);
    // Taking off the room's paint reveals the original wall finish.
    assert_eq!(wall.face(WallSide::Left), &w.surface);
    assert_eq!(wall.face(WallSide::Right), &w.surface);
    let scene = Scene::build(&split, 0);
    let panels: Vec<_> = scene.parts.iter().filter(|part| part.id == w.id).collect();
    let paint = panels
        .iter()
        .find(|part| part.surface.color == changed.color)
        .unwrap();
    assert!(paint.vertices.iter().all(|v| v.normal.x > 0.99));
    assert!(panels.iter().all(|p| {
        p.intersect(glam::vec3(3.2, 1.6, 1.56), glam::Vec3::X)
            .is_none()
    }));
    let file = storage::bytes(&split).unwrap();
    let roundtrip = storage::decode(std::io::Cursor::new(file)).unwrap();
    assert_eq!(roundtrip, split);
    let common = roundtrip
        .preview(
            0,
            &[Command::Paint {
                id: w.id,
                color: [33, 66, 99],
            }],
        )
        .unwrap();
    assert_eq!(
        common.levels[0]
            .surface_part(w.id, SurfacePart::Room(room.id))
            .unwrap()
            .color,
        [33, 66, 99]
    );
    let repainted = common.levels[0].wall(w.id).unwrap();
    assert_eq!(repainted.surface.color, [33, 66, 99]);
    for side in [WallSide::Left, WallSide::Right] {
        assert_eq!(repainted.face(side).color, [33, 66, 99]);
    }
    assert_eq!(repainted.baseboards, w.baseboards);
    assert_eq!(repainted.openings, w.openings);
}

#[test]
fn ambient_contacts_follow_visible_furniture_and_keep_thresholds_clear() {
    let mut p = Project::prototype();
    let map = ContactMap::build(&p.levels[0]).unwrap();
    let alpha = |map: &ContactMap, x, z| {
        let uv = map.uv(glam::vec2(x, z));
        let px = uv * glam::vec2(map.image.width() as f32, map.image.height() as f32);
        map.image.get_pixel(px.x as u32, px.y as u32)[3]
    };
    assert_eq!(alpha(&map, 4.12, 1.56), 0);
    assert!(alpha(&map, 4.03, 0.6) > 20);
    assert_eq!(alpha(&map, 1.3, 1.3), 0);
    p.add_item(0, "chair", pt(1300., 1300.)).unwrap();
    let added = ContactMap::build(&p.levels[0]).unwrap();
    assert!(alpha(&added, 1.3, 1.3) > 120);
    p.levels[0].layers[1].hidden = true;
    assert_eq!(map.image, ContactMap::build(&p.levels[0]).unwrap().image);
    p.levels[0].layers[0].hidden = true;
    assert!(ContactMap::build(&p.levels[0]).is_none());
    assert!(ContactMap::build(&Project::stress(200).levels[0]).is_none());
}

#[test]
fn indirect_daylight_changes_a_wall_outside_the_sun_beam() {
    // Look north. The large window in the south wall stays behind the
    // camera. High summer sun cannot illuminate the opposite wall directly.
    let mut p = Project::prototype();
    p.sun.latitude = 33.;
    p.sun.hour = 12.;
    p.sun.day = 172;
    let cfg = Settings {
        width: 144,
        height: 82,
        samples: 8,
        ..Settings::default()
    };
    let shot = Shot {
        pose: CameraPose::walk(pt(2060., 2760.), 0., 0., false, &p.levels[0]),
        cutaway: false,
    };
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("daylight.png");
    let render_wall = |p: &Project| {
        capture(p, 0, shot, cfg, &file, &Progress::default()).unwrap();
        let image = image::open(&file).unwrap().to_rgb8();
        let wall = image::imageops::crop_imm(&image, 52, 33, 40, 16).to_image();
        let sum: usize = wall.as_raw().iter().map(|&v| v as usize).sum();
        sum as f32 / wall.as_raw().len() as f32
    };
    let enclosed = render_wall(&p);
    let mut opening = Opening::new(p.id(), OpeningKind::Window, 2060.);
    opening.width = 3180.;
    opening.sill = 300.;
    opening.height = 1950.;
    p.levels[0].walls[4].openings.push(opening);
    let day = render_wall(&p);
    assert!(day > enclosed + 4., "Window {day}, blank wall {enclosed}");
    let bytes = fs::read(&file).unwrap();
    assert_eq!(day, render_wall(&p));
    assert_eq!(bytes, fs::read(&file).unwrap());
    p.sun.hour = 0.;
    let night = render_wall(&p);
    assert!(night + 40. < day);
}

#[test]
fn connected_stairwell_changes_the_view_from_both_landings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stairs.png");
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(5500., 6000.)).unwrap();
    p.add_level("Landing", 2800., Some(0)).unwrap();
    p.add_item(0, "stairs", pt(2400., 3000.)).unwrap();
    // Look up through the bottom ceiling, then down through the top floor.
    for (level, z, pitch) in [(0, 4800., 0.65), (1, 1200., -0.85)] {
        let shot = Shot {
            pose: CameraPose::walk(
                pt(2400., z),
                if level == 0 { 0. } else { std::f32::consts::PI },
                pitch,
                false,
                &p.levels[level],
            ),
            cutaway: false,
        };
        let draw = |p: &Project, all_levels| {
            let cfg = Settings {
                width: 144,
                height: 80,
                samples: 1,
                all_levels,
                ..Settings::default()
            };
            capture(p, level, shot, cfg, &path, &Progress::default()).unwrap();
            image::open(&path).unwrap().to_rgb8()
        };
        let closed = draw(&p, false);
        let connected = draw(&p, true);
        let changed = closed
            .pixels()
            .zip(connected.pixels())
            .filter(|(left, right)| left != right)
            .count();
        assert!(
            changed > 150,
            "only {changed} pixels on level {level} changed"
        );
        // Viewpoints and lights use local coordinates, even in a basement.
        let mut shifted = p.clone();
        for l in &mut shifted.levels {
            l.elevation -= 2800.;
        }
        assert_eq!(draw(&shifted, true), connected);
    }
}

#[test]
#[ignore = "needs local FFmpeg"]
fn resumable_export_checks_every_frame_and_only_clears_after_publication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Tour.mp4");
    let file = storage::sidecar(&path, ".oh3d-frames");
    let p = Project::duplex();
    let cfg = Settings {
        width: 128,
        height: 72,
        seconds: 1,
        fps: 4,
        samples: 1,
        media: Media::Movie,
        device: RenderDevice::Cpu,
        all_levels: true,
        resume: true,
    };
    let shot = p.levels[0].shots[0];
    let progress = Progress::default();
    // A competing file appears during a render. Refusal to replace it must
    // retain the completed frames too.
    fs::write(&path, "do not replace").unwrap();
    let result = capture_checked(&p, 0, shot, cfg, &path, &progress, false);
    assert!(result.unwrap_err().contains("already exists"));
    assert_eq!(fs::read(&path).unwrap(), b"do not replace");
    assert_eq!(progress.reused_frames(), 0);
    let mut original = fs::read(&file).unwrap();
    assert_eq!(original.len() as u64, cfg.checkpoint_bytes());
    assert!(
        capture(
            &p,
            0,
            shot,
            Settings { samples: 4, ..cfg },
            &path,
            &progress
        )
        .is_err()
    );
    assert!(capture(&p, 1, shot, cfg, &path, &progress).is_err());
    let mut other = p.clone();
    other.sun.hour += 1.;
    assert!(capture(&other, 0, shot, cfg, &path, &progress).is_err());
    assert_eq!(original, fs::read(&file).unwrap());
    // Damage the second frame and interrupt the last one mid-write.
    original[128 * 72 * 4 + 400] ^= 1;
    original.truncate(original.len() - 20);
    fs::write(&file, original).unwrap();
    capture(&p, 0, shot, cfg, &path, &progress).unwrap();
    assert_eq!(progress.reused_frames(), 2);
    assert_eq!(progress.fraction(), 1.);
    assert!(!file.exists());
    let recovered = fs::read(&path).unwrap();
    capture(
        &p,
        0,
        shot,
        Settings {
            resume: false,
            ..cfg
        },
        &path,
        &progress,
    )
    .unwrap();
    assert_eq!(progress.reused_frames(), 0);
    assert_eq!(recovered, fs::read(&path).unwrap());
    assert!(!file.exists());
}
