use home_model::{exchange::*, *};
use image::{Rgba, RgbaImage};

fn paper() -> RgbaImage {
    RgbaImage::from_pixel(800, 400, Rgba([255; 4]))
}
fn ink(img: &mut RgbaImage, a: u32, b: u32, w: u32, h: u32) {
    for x in a..a + w {
        for y in b..b + h {
            img[(x, y)] = Rgba([22, 22, 22, 255])
        }
    }
}
fn home(img: RgbaImage) -> Project {
    let mut p = Project::blank();
    let asset = p
        .asset(
            png(&img).unwrap(),
            "Floor".into(),
            "image/png",
            "Test",
            "Owned",
        )
        .unwrap();
    p.levels[0].blueprint = Some(Blueprint {
        pdf: None,
        correction: None,
        asset,
        original: None,
        origin: pt(-260., -260.),
        width: 8000.,
        opacity: 0.6,
    });
    p
}
fn two_rooms() -> Project {
    let mut img = paper();
    ink(&mut img, 20, 20, 70, 12);
    ink(&mut img, 240, 20, 516, 12);
    ink(&mut img, 90, 25, 150, 2); // a thin rail inside the window gap
    ink(&mut img, 20, 332, 736, 12);
    ink(&mut img, 20, 20, 12, 324);
    ink(&mut img, 744, 20, 12, 324);
    ink(&mut img, 432, 20, 12, 117);
    ink(&mut img, 432, 227, 12, 117);
    ink(&mut img, 440, 137, 2, 68); // a thin door leaf
    home(img)
}

#[test]
fn blueprint_ink_on_blue_stock_and_transparent_layers_matches_black_ink() {
    let source = two_rooms();
    let options = TraceOptions {
        openings: true,
        ..Default::default()
    };
    let expected = source
        .preview(0, &trace_plan(&source, 0, options).unwrap())
        .unwrap();
    let original = &source.levels[0].blueprint.as_ref().unwrap().asset;
    let reference = decode_image(&source.assets[original].bytes).unwrap();
    for (paper, stroke, ink, shadows) in [
        (
            [14, 51, 125, 255],
            [233, 247, 254, 255],
            TraceInk::Light,
            false,
        ),
        ([0, 0, 0, 255], [255; 4], TraceInk::Light, false),
        ([0; 4], [255, 255, 255, 230], TraceInk::Light, true),
        ([255, 255, 255, 0], [4, 20, 33, 248], TraceInk::Dark, false),
        ([58, 58, 58, 255], [12, 12, 12, 255], TraceInk::Dark, true),
    ] {
        let mut photo = reference.clone();
        for p in photo.pixels_mut() {
            p.0 = if p[0] == 255 { paper } else { stroke };
        }
        let bytes = png(&photo).unwrap();
        let p = home(photo);
        let id = &p.levels[0].blueprint.as_ref().unwrap().asset;
        for ink in [TraceInk::Auto, ink] {
            let display = blueprint_image(&bytes, ink).unwrap();
            assert_eq!(display[(0, 0)][3], paper[3]);
            assert_eq!(display[(23, 23)][3], stroke[3]);
            assert!(display[(23, 23)][0] < 48);
            let commands = trace_plan(
                &p,
                0,
                TraceOptions {
                    ink,
                    shadows,
                    ..options
                },
            )
            .unwrap();
            let draft = p.preview(0, &commands).unwrap();
            let l = &draft.levels[0];
            assert_eq!(l.walls, expected.levels[0].walls, "{ink:?} on {paper:?}");
            assert_eq!(l.rooms, expected.levels[0].rooms);
            assert_eq!(draft.assets[id].bytes.as_slice(), bytes);
        }
    }
}

#[test]
fn calibrated_window_and_door_produce_two_editable_rooms() {
    let p = two_rooms();
    assert!(has_opening_gaps(
        &trace_candidates(&p, 0, TraceOptions::default()).unwrap()
    ));
    let options = TraceOptions {
        openings: true,
        ..Default::default()
    };
    assert!(!has_opening_gaps(
        &trace_candidates(&p, 0, options).unwrap()
    ));
    let commands = trace_plan(&p, 0, options).unwrap();
    assert_eq!(commands.len(), 5, "{commands:?}");
    let mut draft = p.preview(0, &commands).unwrap();
    let l = &draft.levels[0];
    assert_eq!(l.walls.len(), 5);
    assert_eq!(l.rooms.len(), 2, "{commands:?}");
    assert!(l.walls.iter().all(|w| w.thickness == 120.));
    let partition = l.walls.iter().find(|w| w.a == pt(4120., 0.)).unwrap();
    assert_eq!(partition.b, pt(4120., 3120.));
    let door = &partition.openings[0];
    assert_eq!(
        (door.kind, door.offset, door.width),
        (OpeningKind::Door, 1560., 900.)
    );
    let top = l.walls.iter().find(|w| w.b == pt(7240., 0.)).unwrap();
    let window = &top.openings[0];
    assert_eq!(
        (window.kind, window.offset, window.width),
        (OpeningKind::Window, 1390., 1500.)
    );
    let areas = |p: &Project| {
        let mut sizes: Vec<f64> = p.levels[0].rooms.iter().map(Room::area).collect();
        sizes.sort_by(f64::total_cmp);
        sizes
    };
    assert_eq!(areas(&draft), vec![9., 12.]);
    let (id, cut) = (partition.id, door.id);
    assert!(can_walk(l, pt(4120., 1560.), 160.));
    draft.move_wall(0, id, pt(250., 0.), None).unwrap();
    assert_eq!(areas(&draft), vec![8.25, 12.75]);
    assert_eq!(draft.levels[0].opening(cut).unwrap().0.id, id);
    let mut history = History::new(p.clone());
    history
        .commit("Accept adjusted plan", draft.clone())
        .unwrap();
    assert!(history.undo());
    assert_eq!(&p, history.project());
    assert!(history.redo());
    assert_eq!(&draft, history.project());
}
#[test]
fn tracing_can_keep_gaps_and_estimate_double_outlines_or_solid_thickness() {
    let p = two_rooms();
    let plain = trace_blueprint(&p, 0, 100, 700.).unwrap();
    assert!(
        plain
            .iter()
            .all(|c| matches!(c,Command::AddWall{openings,..} if openings.is_empty()))
    );
    let mut img = paper();
    ink(&mut img, 15, 20, 500, 2);
    ink(&mut img, 15, 38, 500, 2);
    ink(&mut img, 15, 200, 500, 17);
    let q = home(img);
    let result = q
        .preview(0, &trace_blueprint(&q, 0, 110, 700.).unwrap())
        .unwrap();
    let walls = &result.levels[0].walls;
    assert_eq!(walls.len(), 2);
    assert_eq!(walls[0].thickness, 200.);
    assert_eq!(walls[0].a.y, 40.);
    assert_eq!(walls[1].thickness, 170.);
    let commands = trace_plan(
        &q,
        0,
        TraceOptions {
            thickness: false,
            ..Default::default()
        },
    )
    .unwrap();
    let result = q.preview(0, &commands).unwrap();
    assert_eq!(result.levels[0].walls.len(), 3);
    assert!(
        result.levels[0]
            .walls
            .iter()
            .all(|w| w.thickness == THICKNESS)
    );
}

#[test]
fn isolated_scale_bars_stay_available_for_review_without_adding_a_wall() {
    for (steps, reverse, vertical) in [
        (3, false, false),
        (4, true, false),
        (5, true, true),
        (8, false, true),
    ] {
        let mut img = paper();
        ink(&mut img, 50, 40, 350, 12);
        ink(&mut img, 50, 40, 12, 300);
        ink(&mut img, 388, 40, 12, 300);
        ink(&mut img, 50, 328, 350, 12);
        let mut bar = |t: u32, n: u32, len, width| {
            if vertical {
                ink(&mut img, 583 + n, 60 + t, width, len);
            } else {
                ink(&mut img, 453 + t, 191 + n, len, width);
            }
        };
        bar(0, 0, 32 * steps, 2);
        bar(0, 10, 32 * steps, 2);
        for i in 0..steps {
            if (i % 2 == 0) != reverse {
                bar(i * 32, 0, 32, 12);
            }
        }
        let p = home(img);
        let review = trace_candidates(&p, 0, TraceOptions::default()).unwrap();
        let walls = review
            .iter()
            .filter(|c| c.enabled)
            .map(|c| c.command.clone())
            .collect::<Vec<_>>();
        assert_eq!(walls.len(), 4, "{review:?}");
        assert_eq!(p.preview(0, &walls).unwrap().levels[0].rooms.len(), 1);
        assert!(
            review.iter().any(|c| !c.enabled
                && matches!(c.recognition.as_ref().unwrap().mark, ScanMark::Dimension))
        );
        let raw = trace_plan(
            &p,
            0,
            TraceOptions {
                recognize: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(raw.len() > walls.len());
    }
}

#[test]
fn a_framed_scale_gap_is_not_a_door_or_a_reason_to_drop_a_real_gap() {
    let mut img = paper();
    ink(&mut img, 50, 40, 650, 12);
    ink(&mut img, 50, 40, 12, 190);
    ink(&mut img, 688, 40, 12, 190);
    ink(&mut img, 50, 218, 650, 12);
    // Both have equally spaced 720 mm blocks in the bottom margin.
    // Only the second gap has thin lines across its two outer edges.
    for (x, y) in [(65, 354), (492, 370)] {
        ink(&mut img, x, y, 72, 12);
        ink(&mut img, x + 144, y, 72, 12);
    }
    ink(&mut img, 564, 370, 72, 1);
    ink(&mut img, 564, 381, 72, 1);
    let review = trace_candidates(
        &home(img),
        0,
        TraceOptions {
            openings: true,
            ..Default::default()
        },
    )
    .unwrap();
    let gaps = review
        .iter()
        .filter_map(|c| {
            let Command::AddWall {
                a, ref openings, ..
            } = c.command
            else {
                return None;
            };
            (!openings.is_empty()).then_some((a.x, c.enabled))
        })
        .collect::<Vec<_>>();
    assert_eq!(gaps.len(), 2, "{review:?}");
    assert!(gaps.iter().any(|&(x, on)| x < 1000. && on));
    assert!(gaps.iter().any(|&(x, on)| x > 4000. && !on));
}

#[test]
fn bathroom_fixtures_and_section_guides_do_not_introduce_walls() {
    let house = Project::townhouse();
    let paper = Paper {
        size: [297., 420.],
        view: SheetView::Set,
        section: 0.53,
        section_b: 0.44,
        angle: 24.,
        ..Paper::default()
    };
    let page = Drawing::page(&house, 0, paper, true, 2).unwrap();
    let options = TraceOptions {
        openings: true,
        ..TraceOptions::default()
    };
    // The finer print also resolves individual dashes of the section cuts.
    for pixels in [2000, 3200] {
        let mut p = home(page.raster(pixels).unwrap());
        p.levels[0].blueprint.as_mut().unwrap().width = page.page.x * page.scale;
        let commands = trace_plan(&p, 0, options).unwrap();
        let traced = p.preview(0, &commands).unwrap();
        let level = &traced.levels[0];
        let openings = level.walls.iter().map(|w| w.openings.len()).sum::<usize>();
        assert_eq!(
            (level.walls.len(), level.rooms.len(), openings),
            (6, 3, 8),
            "{pixels}px"
        );
    }
}

#[test]
fn drawing_does_not_bridge_corner_gaps_and_legacy_commands_still_work() {
    let mut img = paper();
    ink(&mut img, 10, 75, 180, 12);
    ink(&mut img, 290, 75, 180, 12);
    ink(&mut img, 178, 75, 12, 125);
    ink(&mut img, 290, 75, 12, 125);
    let q = home(img);
    let commands = trace_plan(
        &q,
        0,
        TraceOptions {
            openings: true,
            ..Default::default()
        },
    )
    .unwrap();
    let r = q.preview(0, &commands).unwrap();
    assert_eq!(r.levels[0].walls.len(), 4);
    assert!(r.levels[0].walls.iter().all(|w| w.openings.is_empty()));
    let old: Command = serde_json::from_str(r#"{"op":"add_wall","a":[0,0],"b":[3000,0]}"#).unwrap();
    assert_eq!(old, Command::wall(Point::ZERO, pt(3000., 0.)));
    let invalid = Command::AddWall {
        a: Point::ZERO,
        b: pt(1800., 0.),
        thickness: Some(95.),
        openings: vec![WallCut {
            height: None,
            sill: None,
            swing: None,
            kind: OpeningKind::Door,
            offset: 10.,
            width: 890.,
        }],
    };
    assert!(q.preview(0, &[invalid]).is_err());
    assert!(q.levels[0].walls.is_empty());
    assert!(trace_blueprint(&q, 1, 100, 400.).is_err());
    let mut before = q.clone();
    let path = std::path::Path::new("missing.png");
    assert!(set_blueprint(&mut before, 1, path, 6000.).is_err());
    assert!(set_blueprint(&mut before, 0, path, f64::NAN).is_err());
    assert_eq!(before, q);
}

/// Paint a centreline plan at a known physical scale, independently of
/// tracing, image resampling and the project's own wall mesh.
fn tilted(angle: f64, openings: bool, shadow: bool) -> Project {
    let (sin, cos) = angle.to_radians().sin_cos();
    let mut img = paper();
    let mut seed = 83891u32;
    for (x, y, p) in img.enumerate_pixels_mut() {
        let q = pt(x as f64 + 0.5 - 400., y as f64 + 0.5 - 200.);
        let u = (q.x * cos + q.y * sin).abs();
        let v = -q.x * sin + q.y * cos;
        let mut dark = u <= 156. && v.abs() <= 86. && (u >= 144. || v.abs() >= 74.);
        if openings && u < 45. && (74. ..=86.).contains(&v.abs()) {
            dark = (v + 80.).abs() < 1.
        }
        let mut lum = if dark { 20 } else { 240 };
        if shadow {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            if seed.is_multiple_of(333) {
                lum = 255 - lum
            }
            lum = (lum as f64 * (0.25 + 0.75 * y as f64 / 400.)) as u8;
        }
        *p = Rgba([lum, lum, lum, 255]);
    }
    home(img)
}

#[test]
fn tilted_scans_stay_registered_with_the_page_at_any_angle() {
    for degrees in [2., -3., 12., -29., 45., -45., 60., -70., 89.] {
        let p = tilted(degrees, false, false);
        let commands =
            trace_plan(&p, 0, TraceOptions::default()).unwrap_or_else(|e| panic!("{degrees}: {e}"));
        let q = p
            .preview(0, &commands)
            .unwrap_or_else(|e| panic!("{degrees}: {e}, {commands:?}"));
        let level = &q.levels[0];
        assert_eq!(
            (level.walls.len(), level.rooms.len()),
            (4, 1),
            "{degrees}: {commands:?}"
        );
        for w in &level.walls {
            assert!((w.thickness - 120.).abs() <= 3., "{degrees}: {commands:?}");
            let radius = w.a.distance(pt(3740., 1740.));
            assert!((radius - 1700.).abs() < 15., "{degrees}: {commands:?}");
        }
        assert!(
            (level.area() - 2.88 * 1.48).abs() < 0.04,
            "{degrees}: {} {commands:?}",
            level.area()
        );
    }
}

#[test]
fn extract_a_door_and_a_window_under_shadows_and_speckle() {
    for angle in [17., -23., 45., -45., 72., 2.5] {
        let p = tilted(angle, true, true);
        let options = TraceOptions {
            openings: true,
            shadows: true,
            ..Default::default()
        };
        let commands = trace_plan(&p, 0, options).unwrap_or_else(|e| panic!("{angle}: {e}"));
        let q = p
            .preview(0, &commands)
            .unwrap_or_else(|e| panic!("{angle}: {e} {commands:?}"));
        let l = &q.levels[0];
        assert_eq!(
            (l.walls.len(), l.rooms.len()),
            (4, 1),
            "{angle}: {commands:?}"
        );
        let cuts: Vec<_> = l.walls.iter().flat_map(|w| &w.openings).collect();
        assert_eq!(cuts.len(), 2, "{angle}: {commands:?}");
        for kind in [OpeningKind::Door, OpeningKind::Window] {
            assert!(
                cuts.iter().any(|o| o.kind == kind
                    && (o.width - 900.).abs() <= 20.
                    && (o.offset - 1500.).abs() <= 15.),
                "{angle}: {commands:?}"
            );
        }
    }
}

#[test]
fn connect_a_chamfer_to_the_straight_sides_of_the_same_floor() {
    let mut image = paper();
    for (x, y, p) in image.enumerate_pixels_mut() {
        let q = pt(x as f64 + 0.5, y as f64 + 0.5) - pt(26., 26.);
        let corner = pt(600., 0.);
        let cut = pt(720., 120.);
        if (q.x >= -6.
            && q.y >= -6.
            && q.x <= 726.
            && q.y <= 318.
            && (q.x <= 6.
                || q.y >= 306.
                || (q.y <= 6. && q.x <= corner.x)
                || (q.x >= 714. && q.y >= cut.y)))
            || q.distance(corner.lerp(
                cut,
                ((q - corner).dot(cut - corner) / (cut - corner).length_squared()).clamp(0., 1.),
            )) <= 6.
        {
            *p = Rgba([20, 20, 20, 255])
        }
    }
    let p = home(image);
    let commands = trace_plan(&p, 0, TraceOptions::default()).unwrap();
    let floor = &p.preview(0, &commands).unwrap().levels[0];
    assert_eq!(
        (floor.walls.len(), floor.rooms.len()),
        (5, 1),
        "{commands:?}"
    );
    let walls = trace_plan(
        &p,
        0,
        TraceOptions {
            angles: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        walls
            .iter()
            .all(|w| matches!(w,Command::AddWall{a,b,..} if a.x==b.x || a.y==b.y))
    );
}

#[test]
fn wall_cuts_allow_door_handing_and_preserve_unannotated_legacy_cuts() {
    let line = r#"{"op":"add_wall","a":[50,100],"b":[4250,100],"openings":[
        {"kind":"door","width":900,"offset":800,"swing":{"flip":true,"right":true}},
        {"kind":"door","width":1550,"offset":2900,"swing":{"double":true}}
    ]}"#;
    let cmd = serde_json::from_str::<Command>(line).unwrap();
    let home = Project::blank();
    let draft = home.preview(0, &[cmd]).unwrap();
    let cuts = &draft.levels[0].walls[0].openings;
    assert!(cuts[0].flip && cuts[0].joinery.right);
    assert_eq!(cuts[1].joinery.style, DoorStyle::Double);
    let invalid = serde_json::from_str::<Command>(&line.replace("door", "window")).unwrap();
    assert!(home.preview(0, &[invalid]).is_err());
    let legacy = line.replace(",\"swing\":{\"double\":true}", "");
    let cmd = serde_json::from_str::<Command>(&legacy).unwrap();
    let draft = home.preview(0, &[cmd]).unwrap();
    assert_eq!(
        draft.levels[0].walls[0].openings[1].joinery,
        Joinery::default()
    );
}

#[test]
fn recognition_distinguishes_a_pale_window_from_a_wide_open_passage() {
    let mut image = paper();
    for (x, w) in [(15, 122), (295, 177), (631, 139)] {
        ink(&mut image, x, 44, w, 12);
    }
    for y in 49..51 {
        for x in 137..295 {
            image[(x, y)] = Rgba([52, 136, 188, 255]);
        }
    }
    let p = home(image);
    let opts = TraceOptions {
        openings: true,
        ..Default::default()
    };
    let raw = trace_plan(
        &p,
        0,
        TraceOptions {
            recognize: false,
            ..opts
        },
    )
    .unwrap();
    let Command::AddWall { openings, .. } = &raw[0] else {
        panic!()
    };
    assert_eq!(openings[0].kind, OpeningKind::Passage);
    let candidates = trace_candidates(&p, 0, opts).unwrap();
    assert_eq!(candidates.len(), 1);
    let info = candidates[0].recognition.as_ref().unwrap();
    assert_eq!(info.opening_scores.len(), 2);
    let Command::AddWall { openings, .. } = &candidates[0].command else {
        panic!()
    };
    assert_eq!(openings[0].kind, OpeningKind::Window);
    assert_eq!(openings[1].kind, OpeningKind::Passage);
    assert_eq!(openings[0].width, 1580.);
    assert_eq!(openings[1].width, 1590.);
}
