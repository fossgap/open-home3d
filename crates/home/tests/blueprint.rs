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
fn calibrated_window_and_door_produce_two_editable_rooms() {
    let p = two_rooms();
    let options = TraceOptions {
        openings: true,
        ..Default::default()
    };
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
            kind: OpeningKind::Door,
            offset: 10.,
            width: 890.,
        }],
    };
    assert!(q.preview(0, &[invalid]).is_err());
    assert!(q.levels[0].walls.is_empty());
    assert!(trace_blueprint(&q, 1, 100, 400.).is_err());
}
