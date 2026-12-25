use home_model::{assistant::suggest, *};
#[test]
fn laptop_uses_the_named_rotated_surface_and_stays_editable() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4600., 4200.)).unwrap();
    let request = "Add a laptop on the standing desk";
    assert!(suggest(&p, 0, request, 0, None).is_err());
    p.add_item(0, "desk", pt(1000., 650.)).unwrap();
    let id = p.add_item(0, "standing", pt(2500., 2100.)).unwrap();
    let desk = &mut p.levels[0].items[1];
    desk.angle = 38.;
    desk.height = 1043.;
    desk.elevation = 35.;
    let cmd = suggest(&p, 0, request, 0, None).unwrap();
    let mut placed = p.preview(0, &cmd).unwrap();
    let l = &placed.levels[0];
    let i = l.items.last().unwrap();
    assert_eq!(i.kind, "laptop");
    assert_eq!((i.angle, i.elevation), (38., 1078.));
    assert_eq!(l.support_at(i).unwrap().id, id);
    let id = i.id;
    let slide = Command::Move {
        id,
        delta: pt(1520., 0.),
    };
    let ground = placed.preview(0, std::slice::from_ref(&slide)).unwrap();
    assert_eq!(ground.levels[0].item(id).unwrap().elevation, 0.);
    placed.levels[0].items.last_mut().unwrap().elevation = 1500.;
    let other = placed.preview(0, &[slide]).unwrap();
    assert_eq!(other.levels[0].item(id).unwrap().elevation, 1500.);
}
#[test]
fn overhead_fixtures_follow_the_same_slope_as_the_ceiling() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4000., 3000.)).unwrap();
    let l = &mut p.levels[0];
    l.rooms[0].slope = 830.;
    for w in &mut l.walls {
        w.height = 2800.;
        w.end_height = 2800.;
    }
    let mut p = p
        .preview(
            0,
            &[Command::Place {
                elevation: None,
                kind: "pendant".into(),
                at: pt(2000., 1600.),
                angle: 0.,
            }],
        )
        .unwrap();
    let i = &p.levels[0].items[0];
    assert!((i.elevation + i.height - 3215.).abs() < 0.01);
    Command::Move {
        id: i.id,
        delta: pt(900., 0.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let l = &p.levels[0];
    let i = &l.items[0];
    assert!(i.elevation + i.height > 3300.);
    assert_eq!(i.elevation + i.height, l.ceiling_at(i.pos));
}
#[test]
fn supports_reject_overhangs_and_select_the_highest_worktop() {
    let mut p = Project::blank();
    p.add_item(0, "counter", Point::ZERO).unwrap();
    let top = p.add_item(0, "worktop", Point::ZERO).unwrap();
    p.levels[0].items[1].elevation = p.levels[0].items[0].height;
    let id = p.next_id;
    let p = p
        .preview(
            0,
            &[Command::Place {
                elevation: None,
                kind: "kettle".into(),
                at: pt(50., 70.),
                angle: 0.,
            }],
        )
        .unwrap();
    let l = &p.levels[0];
    let item = l.item(id).unwrap();
    assert_eq!(item.elevation, l.items[0].height + l.items[1].height);
    assert_eq!(l.support_at(item).unwrap().id, top);
    let table = make("round", 120, Point::ZERO).unwrap();
    let probe = make("books", 121, pt(table.width * 0.36, 0.)).unwrap();
    assert!(table.contains(probe.pos));
    assert!(!table.supports(&probe))
}
