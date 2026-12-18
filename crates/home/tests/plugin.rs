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
