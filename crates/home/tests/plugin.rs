use home_model::{plugin::*, *};
#[test]
fn plugins_expand_to_reviewable_undoable_edits() {
    let p = Project::prototype();
    let mut h = History::new(p.clone());
    let reading = Plugin::parse(include_bytes!(
        "../../../examples/plugins/reading-corner.json"
    ))
    .unwrap();
    let mut args = reading.defaults();
    args.insert("rotation".into(), -15.5);
    let commands = reading.expand(&args, None).unwrap();
    let draft = p.preview(0, &commands).unwrap();
    assert_eq!(draft.levels[0].items.len(), 3);
    assert_eq!(draft.levels[0].items[0].angle, -15.5);
    assert!(p.levels[0].items.is_empty());
    h.commit(&reading.name, draft).unwrap();
    assert!(h.undo());
    assert_eq!(h.project(), &p);
    let cabinet = Plugin::parse(include_bytes!(
        "../../../examples/plugins/fitted-cabinet.json"
    ))
    .unwrap();
    let mut fitted = p.clone();
    let item = fitted.add_item(0, "wardrobe", Point::ZERO).unwrap();
    let changes = cabinet.expand(&cabinet.defaults(), Some(item)).unwrap();
    let edited = fitted.preview(0, &changes).unwrap();
    let options = edited.levels[0].item(item).unwrap().cabinet().unwrap();
    assert_eq!(options.bays.len(), 3);
    assert_eq!(options.bays[1].drawers, 2);
    assert_eq!(options.pull, Pull::Knob);
    let spec = Plugin::parse(include_bytes!("../../../examples/plugins/partition.json")).unwrap();
    assert!(spec.expand(&Arguments::new(), None).is_err());
    let cmds = spec.expand(&Arguments::new(), Some(8)).unwrap();
    let draft = p.preview(0, &cmds).unwrap();
    assert_eq!(draft.levels[0].wall(8).unwrap().a.x, 4370.);
    let mut params = spec.defaults();
    params.insert("dx".into(), 4500.);
    assert!(spec.expand(&params, Some(8)).is_err());
    assert!(spec.expand(&args, Some(8)).is_err());
}
#[test]
fn bad_plugins_and_undeclared_commands_are_rejected() {
    for raw in [
        r#"{"version":1,"name":"x","commands":[{"op":"run","command":"foo"}]}"#,
        r#"{"version":1,"name":"x","commands":[{"op":"move","id":"$missing","delta":[2,0]}]}"#,
        r#"{"version":2,"name":"x","commands":[{"op":"delete","id":9}]}"#,
        r#"{"version":1,"name":"x","commands":[]}"#,
        r#"{"version":1,"name":"x","commands":[{"op":"delete","id":8}],"path":"home"}"#,
    ] {
        assert!(Plugin::parse(raw.as_bytes()).is_err())
    }
    assert!(Plugin::parse(&vec![1; 300000]).is_err())
}

#[test]
fn scripts_query_room_geometry_expand_loops_and_cannot_override_history() {
    let p = Project::prototype();
    let rooms = Plugin::parse(include_bytes!("../../../examples/plugins/room-areas.json")).unwrap();
    let labels = rooms
        .run(&p, 0, &Arguments::from([("minimum".into(), 10.)]), None)
        .unwrap();
    assert_eq!(labels.len(), 1);
    let next = p.preview(0, &labels).unwrap();
    assert!(next.levels[0].notes[0].text.contains("12"));
    assert!(p.levels[0].notes.is_empty());
    let row = Plugin::parse(include_bytes!("../../../examples/plugins/shelf-row.json")).unwrap();
    let room = p.levels[0].rooms.iter().find(|r| r.area() == 12.).unwrap();
    let changes = row.run(&p, 0, &row.defaults(), Some(room.id)).unwrap();
    assert_eq!(changes.len(), 3);
    let design = p.preview(0, &changes).unwrap();
    for piece in &design.levels[0].items {
        assert!(inside(piece.pos, &room.points));
        assert!(collisions(&design.levels[0], piece).is_empty());
    }
    assert!(
        row.run(&p, 0, &Arguments::from([("count".into(), 12.)]), None)
            .is_err()
    );
}
#[test]
fn script_limits_and_invalid_edits_are_enforced() {
    let p = Project::prototype();
    for code in [
        "loop { }",
        "import \"file\" as bad;",
        "eval(\"loop {}\")",
        "read_file(\"test\")",
        "42",
        "[#{op:\"delete\", id:99999}]",
        "[#{op:\"write\", path:\"test\"}]",
        "let a=[]; for n in 0..700 {a.push(#{op:\"delete\",id:9});} a",
    ] {
        let bytes =
            serde_json::to_vec(&serde_json::json!({"version":2,"name":"reject","script":[code]}))
                .unwrap();
        assert!(
            Plugin::parse(&bytes)
                .and_then(|spec| spec.run(&p, 0, &Arguments::new(), None))
                .is_err(),
            "{code}"
        );
    }
}
